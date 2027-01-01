//! What is on the screen, and what a key or an answer changes about it. No terminal and no storage, so that a test can play it through.
use super::{
    decide::{self, Dialog, Matter, Order, Pick, What},
    keys::{self, Act, Place, View, sign},
    worker::{Delivery, Evidence},
};
use crate::{
    rules::{self, Action, Issue, Moment, Obstacle, Reason, SCHEDULED, Time, Tracker, Waits, state},
    tracker::{Collected, Decided, Sent, Standing},
    work::{By, Detail, Page, Progress, Row, Section},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::{Duration, Instant},
};
use tui_input::Input;

mod answer;
mod filter;
mod form;
mod order;
mod plan;

pub use filter::Field;
pub use form::Part;

/// So long after the last key a decision can be taken back without a trace. Then it is sent with the others.
const THINK: Duration = Duration::from_secs(5);
/// What arrives within this time after a signal waits for the next one.
const CALLS_APART: Duration = Duration::from_secs(10);

pub const MINUTE: Duration = Duration::from_secs(60);
/// After this long without a key nobody is taken to look any more.
const UNUSED: Duration = Duration::from_secs(5 * 60);

/// When to fetch by itself: at most once a minute, and only while somebody uses the screen (UI-05).
pub struct Pace {
    used: Instant,
    fetched: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    No,
    Fetch,
    /// It would be time, but nobody is there.
    Unused,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Self { used: now, fetched: now }
    }

    pub fn used(&mut self, now: Instant) {
        self.used = now;
    }

    pub fn fetched(&mut self, now: Instant) {
        self.fetched = now;
    }

    pub fn due(&self, now: Instant) -> Due {
        match () {
            () if now.saturating_duration_since(self.fetched) < MINUTE => Due::No,
            () if now.saturating_duration_since(self.used) < UNUSED => Due::Fetch,
            () => Due::Unused,
        }
    }
}

/// One state of the tracker, as the views need it.
#[derive(Clone, Debug)]
pub struct Shown {
    pub tracker: Tracker,
    pub now: Time,
    pub decisions: Page,
    pub claims: Page,
    /// All open issues by state, and then what was closed a short time ago.
    pub work: Page,
    /// What the next claim of this member takes.
    pub next: Option<u64>,
    /// What agents can be given, by priority and in the order that people have given it.
    pub order: Page,
    pub sprints: Page,
    pub milestones: Vec<Progress>,
    /// Open issues in no milestone.
    pub loose: Vec<Row>,
    /// Which day it is where the tracker plans, if a date is shown.
    pub today: Option<String>,
    /// Why something that waits here is missing in it.
    pub remark: String,
    /// What was decided and is not stored yet, also on other screens of this clone.
    pub collected: Vec<Collected>,
    /// All of them, to choose from.
    pub issues: Vec<Known>,
    /// Texts that were not finished, by what they are for.
    pub drafts: BTreeMap<String, String>,
    /// The program that opens a whole issue.
    pub editor: String,
    /// What was searched, and all issues that fit, also closed ones if they were asked for.
    pub filter: String,
    pub fits: Page,
    /// What each tab shows of that while a search is active. Empty until it has been read.
    pub found: Option<Box<Found>>,
    /// The place of each issue if the search asks for an order, and otherwise nothing.
    pub rank: BTreeMap<u64, usize>,
    /// Who looks at it.
    pub member: String,
    /// Why nothing could be searched with it.
    pub wrong: Option<String>,
    /// What can be written there.
    pub options: super::complete::Known,
}

impl Shown {
    /// What somebody has begun and not finished: it is held or waits for a person.
    pub fn begun(&self) -> Vec<&Issue> {
        let rows = [&self.claims, &self.decisions].into_iter().flat_map(|page| &page.sections).flat_map(|section| &section.rows);
        let all: BTreeMap<u64, &Issue> = rows.map(|row| (row.issue.number, &row.issue)).collect();
        rules::begun(&all.into_values().collect::<Vec<_>>())
    }

    /// The issues of a tab. None for the milestones, which have a list of their own.
    pub fn list(&self, view: View) -> Option<&Page> {
        let (decisions, claims, work, order, sprints) = match &self.found {
            Some(found) => (&found.decisions, &found.claims, &found.work, &found.order, &found.sprints),
            None => (&self.decisions, &self.claims, &self.work, &self.order, &self.sprints),
        };
        Some(match view {
            View::You => decisions,
            View::Agents => claims,
            View::Work | View::Board => work,
            View::Order => order,
            View::Sprint => sprints,
            View::Milestones => return None,
        })
    }

    /// The same without the search.
    pub fn whole(&self, view: View) -> Option<&Page> {
        Some(match view {
            View::You => &self.decisions,
            View::Agents => &self.claims,
            View::Work | View::Board => &self.work,
            View::Order => &self.order,
            View::Sprint => &self.sprints,
            View::Milestones => return None,
        })
    }

    /// The open issues without a milestone.
    pub fn loose(&self) -> &[Row] {
        self.found.as_ref().map_or(&self.loose, |found| &found.loose)
    }

    /// How many rows a tab has, and how many without the search.
    pub fn count(&self, view: View) -> (usize, usize) {
        let rows = |page: &Page| page.sections.iter().filter(|section| section.by != By::Closed).map(|section| section.rows.len()).sum();
        let now = self.list(view).map_or_else(|| self.schedule().map(|(_, rows)| rows.len()).sum::<usize>() + self.loose().len(), rows);
        let all = self.whole(view).map_or_else(
            || {
                let open = self.milestones.iter().filter(|progress| progress.milestone.closed.is_none());
                open.map(|progress| progress.open.len().min(SCHEDULED)).sum::<usize>() + self.loose.len()
            },
            rows,
        );
        (now, all)
    }

    /// Keeps in every tab only what fits, or everything without a search.
    fn sift(&mut self, filter: &str) {
        let is_read = self.filter == filter;
        let numbers: BTreeSet<u64> = self.fits.sections.iter().filter(|_| is_read).flat_map(|section| &section.rows).map(|row| row.issue.number).collect();
        let fitting = |rows: &[Row]| rows.iter().filter(|row| numbers.contains(&row.issue.number)).cloned().collect::<Vec<_>>();
        // Within its section, which says what belongs together.
        let some = |rows: &[Row]| {
            let mut rows = fitting(rows);
            rows.sort_by_key(|row| self.rank.get(&row.issue.number));
            rows
        };
        let part = |page: &Page| {
            let sections = page.sections.iter().map(|section| Section { by: section.by.clone(), rows: some(&section.rows) });
            Page { sections: sections.filter(|section| !section.rows.is_empty()).collect() }
        };
        self.found = (!filter.is_empty()).then(|| {
            let milestones = self.milestones.iter().map(|progress| Progress { open: some(&progress.open), ..progress.clone() });
            Box::new(Found {
                decisions: part(&self.decisions),
                claims: part(&self.claims),
                // Here also closed issues can be found.
                work: part(&self.fits),
                // That tab is about the order in which agents take the work, so no other one is put over it.
                order: Page {
                    sections: self
                        .order
                        .sections
                        .iter()
                        .map(|section| Section { by: section.by.clone(), rows: fitting(&section.rows) })
                        .filter(|section| !section.rows.is_empty())
                        .collect(),
                },
                sprints: part(&self.sprints),
                milestones: milestones.filter(|progress| !progress.open.is_empty()).collect(),
                loose: some(&self.loose),
            })
        });
    }

    /// How many closed issues are not in sight, if the list of the work leads to them.
    pub fn earlier(&self, view: View) -> Option<usize> {
        let in_sight: usize = self.work.sections.iter().filter(|section| section.by == By::Closed).map(|section| section.rows.len()).sum();
        let all = self.issues.iter().filter(|issue| !issue.open).count();
        (view == View::Work && self.found.is_none()).then(|| all.saturating_sub(in_sight)).filter(|count| *count > 0)
    }

    /// Whether the search has asked for closed issues too. They belong to no count of the open ones.
    pub fn finds_closed(&self) -> bool {
        let rows = self.found.iter().flat_map(|found| &found.work.sections).flat_map(|section| &section.rows);
        rows.into_iter().any(|row| !row.issue.is_open())
    }

    /// The last closed one first. A search is about issues and leaves them out.
    pub fn closed_milestones(&self) -> impl Iterator<Item = &Progress> {
        let all = if self.found.is_some() { &[][..] } else { &self.milestones };
        let mut closed: Vec<_> = all.iter().filter(|progress| progress.milestone.closed.is_some()).collect();
        closed.sort_by_key(|progress| std::cmp::Reverse(progress.milestone.closed));
        closed.into_iter()
    }

    /// Each open milestone with the first of its issues, as `trk milestone --steps` lists them.
    pub fn schedule(&self) -> impl Iterator<Item = (&Progress, &[Row])> {
        let all = self.found.as_ref().map_or(&self.milestones, |found| &found.milestones);
        let open = all.iter().filter(|progress| progress.milestone.closed.is_none());
        open.map(|progress| (progress, &progress.open[..progress.open.len().min(SCHEDULED)]))
    }
}

/// The lists of all tabs with only what fits the search.
#[derive(Clone, Debug)]
pub struct Found {
    pub decisions: Page,
    pub claims: Page,
    pub work: Page,
    pub order: Page,
    pub sprints: Page,
    pub milestones: Vec<Progress>,
    pub loose: Vec<Row>,
}

/// An issue to choose from a list.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub number: u64,
    pub title: String,
    pub open: bool,
    pub state: String,
}

pub enum Message {
    Key(KeyEvent),
    Paste(String),
    /// What is kept on this computer after a decision.
    Collected(Result<Vec<Collected>, String>),
    Sent(Result<Option<Delivery>, String>),
    Commits(Evidence),
    /// Issues that may be about the same as this title, the most similar first.
    Alike(String, Vec<u64>),
    /// What the last change of this person was, or why it cannot be taken back.
    Undoable(Result<Undoable, String>),
    Ran(Order, Result<String, String>),
    /// An unfinished text is safe on this computer.
    TextKept,
    /// Something that was typed could not be kept.
    NotKept(String),
    Loaded(Result<Box<Shown>, String>),
    /// None if the issue has gone.
    Issue(u64, Result<Option<Box<Detail>>, String>),
    Edited(Result<String, String>),
    Fetched(Result<String, String>),
    /// Fetching has stopped until the next key.
    Unused,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Load {
        anew: bool,
        filter: String,
    },
    Fetch,
    Issue(u64),
    /// Give the terminal to the editor.
    Edit(u64),
    /// Keep these on this computer, in place of earlier ones.
    Decide {
        instead_of: Vec<u64>,
        decided: Vec<Decided>,
        /// The unfinished texts that have become these decisions.
        texts: Vec<String>,
    },
    /// Those of this screen, or also what others have left.
    Send {
        all: bool,
    },
    Commits,
    /// Keep a text that is not finished. An empty one is forgotten.
    Keep {
        place: String,
        text: String,
    },
    Alike(String),
    Undoable(Vec<u64>),
    /// Stores something at once.
    Run(Order),
    /// Into the clipboard.
    Copy(String),
    Suspend,
    Quit,
}

/// What the last changes of this person to some issues were.
#[derive(Clone, Debug, PartialEq)]
pub struct Undoable {
    /// Each with its fields and its time in words.
    pub changes: Vec<(u64, Moment, String)>,
    /// Why the others cannot be taken back.
    pub left: Vec<(u64, String)>,
}

/// What a person who has left has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// How many decisions are still only on this computer.
    pub decisions: usize,
    /// The issue of a change that was being stored.
    pub running: Option<u64>,
}

/// A change on its way into the file that keeps decisions.
#[derive(Default)]
struct Storing {
    /// What it takes back, by numbers and in words.
    takes: Option<(Vec<u64>, String)>,
    /// What it keeps was decided with one key.
    together: bool,
    /// The texts it was made of, by place. If it is not kept, they are not finished again.
    texts: Vec<(String, String)>,
}

/// A text over everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    Help,
    Commands,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Issue(u64),
    Milestone(u64),
    /// The way to what was closed earlier.
    Earlier,
}

/// One opened page over the list. Esc goes back to the one below.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub item: Item,
    pub scroll: usize,
    /// Which of the issues named on it is chosen.
    pub link: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Leaving {
    /// Once everything has been stored.
    Stored,
    /// Once it is safe on this computer.
    Kept,
    /// The person knows that something is not stored.
    Warned,
}

pub struct App {
    pub shown: Option<Box<Shown>>,
    pub detail: Option<Box<Detail>>,
    pub view: View,
    /// The chosen row of each view. It follows the issue, not the place, when the list changes. An issue can wait for several decisions and then
    /// has as many rows, so they are counted.
    chosen: [Option<(Item, usize)>; View::TABS.len()],
    pub opened: Vec<Opened>,
    /// With how far it is scrolled.
    pub over: Option<(Over, usize)>,
    pub message: Option<String>,
    /// Tells its decisions from those of another screen in the same clone.
    pub screen: String,
    pub dialog: Option<Dialog>,
    /// The issue of the dialog as it was when that was opened. What is decided there is bound to it, whatever has been loaded since (UI-03).
    asked_about: Vec<Issue>,
    /// Texts that are not finished, as they are kept on this computer.
    drafts: BTreeMap<String, String>,
    /// Since when the present text differs from that.
    typed: Option<Instant>,
    restored: bool,
    /// The next key applies to all of them.
    pub selected: BTreeSet<u64>,
    /// The present search, as words or options of `trk ls`. It narrows all tabs until Esc.
    pub filter: String,
    /// What was searched and chosen before somebody began to type, for when they stop.
    before: (String, [Option<(Item, usize)>; View::TABS.len()]),
    /// What is chosen for the new issue that is being written.
    draft: decide::Draft,
    /// The same of the one that is being kept, until that is done.
    unsaved: Option<decide::Draft>,
    /// Similar issues, and for which title.
    pub alike: (String, Vec<u64>),
    /// Something is being stored that was not collected first, and about which issue.
    running: Option<u64>,
    storing: VecDeque<Storing>,
    /// Issues that were moved up or down while an earlier decision was still being kept.
    moves: Vec<(Vec<u64>, bool)>,
    /// Decisions that were made with one key, by their numbers, so that they are also taken back with one.
    together: Vec<Vec<u64>>,
    /// How many texts are on their way into that file.
    keeping: usize,
    /// Asked for with S, and waiting until the network is free.
    wanted: bool,
    /// Something was decided after that S, which has its seconds to think again.
    later: bool,
    /// The chosen issue or the selected ones that have left the list since the last key, so that the next key would mean others.
    gone: Option<String>,
    pub sending: bool,
    pub hold: bool,
    /// Why the last attempt to send has reached nobody.
    pub problem: Option<String>,
    /// When to send by itself, and the seconds until then as they are shown.
    due: Option<Instant>,
    pub left: Option<u64>,
    /// What was stored last from here, for its commands.
    pub stored: Vec<Collected>,
    /// A new issue that has just been stored from here. It is chosen where it stands, unless a key comes first, which would then be for it.
    arrived: Option<u64>,
    /// The issues of these until the next look. That they leave the list then is no surprise.
    own: BTreeSet<u64>,
    leaving: Option<Leaving>,
    /// By issue, and when they were read. A project can have a long history, so they are read again only for newer work.
    pub commits: Option<Evidence>,
    asked: BTreeSet<(u64, Option<Time>)>,
    /// What waited for a person at the last look. None before the first one, which is no news.
    waited: Option<BTreeSet<String>>,
    /// Why to call the person, and when that was done last.
    news: Vec<String>,
    called: Option<Instant>,
    pub fetching: bool,
    fetched: bool,
    /// The person has asked for it, so its end is said as well.
    refreshed: bool,
    pub unused: bool,
    /// The present search stands in the dialog, and the next character begins another one.
    pub replaces: bool,
    /// What the last drawing had room for, for a page up or down and the end of a text.
    pub height: usize,
    pub length: usize,
    pub width: usize,
}

impl Default for App {
    fn default() -> Self {
        Self {
            shown: None,
            detail: None,
            view: View::You,
            chosen: [None; View::TABS.len()],
            opened: Vec::new(),
            over: None,
            message: None,
            screen: String::new(),
            dialog: None,
            asked_about: Vec::new(),
            drafts: BTreeMap::new(),
            typed: None,
            restored: false,
            selected: BTreeSet::new(),
            filter: String::new(),
            before: Default::default(),
            draft: decide::Draft::default(),
            unsaved: None,
            arrived: None,
            alike: (String::new(), Vec::new()),
            running: None,
            storing: VecDeque::new(),
            moves: Vec::new(),
            together: Vec::new(),
            keeping: 0,
            wanted: false,
            later: false,
            gone: None,
            sending: false,
            hold: false,
            problem: None,
            due: None,
            left: None,
            stored: Vec::new(),
            own: BTreeSet::new(),
            leaving: None,
            commits: None,
            asked: BTreeSet::new(),
            waited: None,
            news: Vec::new(),
            called: None,
            fetching: true,
            fetched: false,
            refreshed: false,
            unused: false,
            replaces: false,
            height: 1,
            length: 0,
            width: 0,
        }
    }
}

impl App {
    pub fn of(screen: String) -> Self {
        Self { screen, ..Self::default() }
    }

    pub fn place(&self) -> Place {
        match (&self.over, &self.dialog, self.opened.is_empty()) {
            (Some(_), ..) => Place::Help,
            (_, Some(Dialog::Write { what: What::Filter, .. }), _) => Place::Search,
            (_, Some(Dialog::Write { .. }), _) if self.part().is_some() => Place::New,
            _ if self.part().is_some() => Place::NewChoice,
            (_, Some(Dialog::Write { .. }), _) => Place::Write,
            (_, Some(Dialog::Points { .. }), _) => Place::Points,
            (_, Some(Dialog::Choose { .. }), _) => Place::Choose,
            (_, Some(Dialog::Check { .. }), _) => Place::Check,
            (_, Some(Dialog::Sure { .. }), _) => Place::Sure,
            (_, Some(Dialog::Note(_)), _) => Place::Note,
            (.., false) => Place::Issue,
            _ if self.view == View::Board => Place::Board,
            _ => Place::List,
        }
    }

    /// The tabs that this project needs.
    pub fn tabs(&self) -> impl Iterator<Item = View> {
        let sprints = self.shown.as_ref().is_some_and(|shown| !shown.tracker.sprints().is_empty());
        View::TABS.into_iter().filter(move |tab| *tab != View::Sprint || sprints)
    }

    /// The page of the present list. The schedule has a list of its own.
    pub fn page(&self) -> Option<&Page> {
        self.shown.as_ref()?.list(self.view)
    }

    /// The issues of the present list, from the first row to the last.
    fn rows(&self) -> Vec<&Row> {
        match self.page() {
            Some(page) => page.sections.iter().flat_map(|section| &section.rows).collect(),
            None => self.shown.iter().flat_map(|shown| shown.schedule().flat_map(|(_, rows)| rows).chain(shown.loose())).collect(),
        }
    }

    /// What the rows are about, each with how many before it are about the same.
    pub fn items(&self) -> Vec<(Item, usize)> {
        let issue = |row: &Row| Item::Issue(row.issue.number);
        let items: Vec<_> = match self.page() {
            Some(_) => {
                let earlier = self.shown.as_ref().and_then(|shown| shown.earlier(self.view)).map(|_| Item::Earlier);
                self.rows().into_iter().map(issue).chain(earlier).collect()
            }
            None => {
                let part = |(progress, rows): (&Progress, &[Row])| {
                    std::iter::once(Item::Milestone(progress.milestone.number)).chain(rows.iter().map(issue)).collect::<Vec<_>>()
                };
                let closed = |shown: &Shown| shown.closed_milestones().map(|progress| Item::Milestone(progress.milestone.number)).collect::<Vec<_>>();
                self.shown.iter().flat_map(|shown| shown.schedule().flat_map(part).chain(shown.loose().iter().map(issue)).chain(closed(shown))).collect()
            }
        };
        let mut counted = BTreeMap::new();
        let mut before = |item: &Item| {
            let seen = counted.entry(*item).or_insert(0);
            *seen += 1;
            *seen - 1
        };
        items.into_iter().map(|item| (item, before(&item))).collect()
    }

    /// The chosen row by its place in the list.
    pub fn row(&self) -> usize {
        self.place_of(&self.items())
    }

    /// Whether it stands among what was closed a short time ago.
    fn is_recent(&self, item: Item) -> bool {
        let sections = self.page().into_iter().flat_map(|page| &page.sections).filter(|section| section.by == By::Closed);
        sections.flat_map(|section| &section.rows).any(|row| Item::Issue(row.issue.number) == item)
    }

    /// A new issue is in sight in each tab that has it, and otherwise it is said where it is.
    fn choose_arrived(&mut self) {
        let Some(number) = self.arrived.filter(|number| self.shown.iter().any(|shown| shown.issues.iter().any(|issue| issue.number == *number))) else {
            return;
        };
        self.arrived = None;
        let here = self.view;
        for view in View::TABS {
            self.view = view;
            if self.items().contains(&(Item::Issue(number), 0)) {
                self.chosen[view as usize] = Some((Item::Issue(number), 0));
            }
        }
        self.view = here;
        let Some(shown) = self.shown.as_ref().filter(|_| !self.items().contains(&(Item::Issue(number), 0))) else { return };
        let name = shown.tracker.name(number);
        let hidden = self.rows().is_empty()
            || shown.list(View::Work).is_some_and(|page| !page.sections.iter().any(|section| section.rows.iter().any(|row| row.issue.number == number)));
        self.message = Some(if hidden && shown.found.is_some() {
            format!("{name} is stored, and your search does not show it. {} shows all", sign(Act::Clear))
        } else {
            format!("{name} is stored and chosen in {}", sign(Act::View(View::Work)))
        });
    }

    fn place_of(&self, items: &[(Item, usize)]) -> usize {
        items.iter().position(|item| Some(*item) == self.chosen[self.view as usize]).unwrap_or_default()
    }

    /// What the page beside or over the list is about.
    pub fn subject(&self) -> Option<Item> {
        match self.opened.last() {
            Some(opened) => Some(opened.item),
            None => {
                let items = self.items();
                items.get(self.place_of(&items)).map(|(item, _)| *item)
            }
        }
    }

    /// The issues named on the present page, in the order in which they are drawn.
    pub fn links(&self) -> Vec<u64> {
        match self.subject() {
            Some(Item::Milestone(number)) => {
                let progress = self.shown.iter().flat_map(|shown| &shown.milestones).find(|progress| progress.milestone.number == number);
                progress.iter().flat_map(|progress| &progress.open).map(|row| row.issue.number).collect()
            }
            Some(Item::Issue(number)) => {
                let detail = self.detail.iter().find(|detail| detail.row.issue.number == number);
                detail.iter().flat_map(|detail| &detail.relations).filter(|one| one.issue.is_some()).map(|one| one.number).collect()
            }
            Some(Item::Earlier) | None => Vec::new(),
        }
    }

    pub fn update(&mut self, message: Message) -> Vec<Effect> {
        match message {
            Message::Key(key) => {
                let (before, act) = (self.looks(), keys::act(self.place(), key));
                let effects = self.key(key);
                if let Some(why) = self.unanswered(&before, act, key, &effects) {
                    self.message = Some(why);
                }
                // No other key of this place opens a box by itself, so nothing else can be lost here.
                if act.is_some_and(Act::asks)
                    && self.dialog.is_none()
                    && effects.is_empty()
                    && let Some(why) = self.message.take()
                {
                    self.dialog = Some(Dialog::Note(why));
                }
                effects
            }
            Message::Paste(text) => match self.dialog.as_mut().and_then(Dialog::typed) {
                Some(input) => {
                    if std::mem::take(&mut self.replaces) {
                        *input = Input::default();
                    }
                    decide::paste(input, &text);
                    self.follow()
                }
                None => Vec::new(),
            },
            Message::Collected(kept) => {
                let stored = self.storing.pop_front().unwrap_or_default();
                let mut effects = Vec::new();
                match (kept, &mut self.shown) {
                    (Ok(kept), Some(shown)) => {
                        if let Some((numbers, words)) = stored.takes {
                            let still = kept.iter().any(|one| numbers.contains(&one.number));
                            self.message = Some(if still { "it is on its way and cannot be taken back now".into() } else { format!("taken back: {words}") });
                        }
                        if stored.together {
                            let new = |one: &&Collected| one.screen == self.screen && shown.collected.iter().all(|old| old.number != one.number);
                            self.together.push(kept.iter().filter(new).map(|one| one.number).collect());
                        }
                        shown.collected = kept;
                        self.unsaved = None;
                        self.arrange();
                        effects.extend(self.reorder());
                    }
                    (Err(why), _) => {
                        self.moves.clear();
                        let again = if stored.texts.is_empty() { "" } else { ". Your text is still there when you press the same key again" };
                        self.message = Some(format!("this was not kept: {why}{again}"));
                        self.leaving = None;
                        self.draft = self.unsaved.take().unwrap_or_else(|| std::mem::take(&mut self.draft));
                        effects.extend(self.unfinish(stored.texts));
                    }
                    _ => {}
                }
                effects.extend(self.leave());
                effects
            }
            Message::Sent(result) => self.sent(result),
            Message::Alike(title, numbers) => {
                self.alike = (title, numbers);
                Vec::new()
            }
            Message::Undoable(found) => {
                self.undoable(found);
                Vec::new()
            }
            Message::Ran(order, result) => self.ran(&order, result),
            Message::TextKept => {
                self.keeping = self.keeping.saturating_sub(1);
                self.leave()
            }
            Message::NotKept(why) => {
                self.keeping = self.keeping.saturating_sub(1);
                // Whoever leaves now would lose it.
                self.leaving = None;
                self.message = Some(format!("what you type is not kept: {why}"));
                Vec::new()
            }
            Message::Commits(commits) => {
                self.commits = Some(commits);
                Vec::new()
            }
            Message::Loaded(Ok(mut shown)) => {
                // It can have been read before the confirmation arrived. No number is used twice.
                shown.collected.retain(|one| !self.stored.iter().any(|stored| stored.number == one.number));
                let (row, before) = (self.row(), self.items().get(self.row()).map(|(item, _)| *item));
                let was_closed = before.is_some_and(|item| self.is_recent(item));
                let mut own = std::mem::take(&mut self.own);
                own.extend(self.collected().iter().filter(|one| one.standing == Standing::Sent).filter_map(|one| one.decision.issue));
                // What an edit or a fetch has just said is worth more.
                self.message = self.message.take().or_else(|| Some(shown.remark.clone()).filter(|remark| !remark.is_empty()));
                // Whoever has asked for another list is not surprised by it.
                let asked = self.shown.as_ref().is_some_and(|before| before.filter != shown.filter);
                // It is corrected where it was typed. A reply to an earlier search changes nothing.
                if self.searches() {
                    // An option is wrong until it is finished. What was found before stays until then.
                    if let Some(old) = self.shown.as_mut().filter(|_| shown.wrong.take().is_some()) {
                        (shown.filter, shown.fits, shown.rank) = (old.filter.clone(), old.fits.clone(), std::mem::take(&mut old.rank));
                    }
                } else if let Some(why) = shown.wrong.clone().filter(|_| shown.filter == self.filter) {
                    let input = Input::new(std::mem::take(&mut self.filter));
                    if self.dialog.is_none() {
                        self.dialog = Some(Dialog::Write { what: What::Filter, input, wrong: Some(why) });
                    }
                }
                self.shown = Some(shown);
                self.arrange();
                self.notice();
                self.restore();
                // A selected issue that is not there any more must not give its key to the row that happens to be chosen.
                let listed = self.selectable();
                let lost: Vec<u64> = self.selected.difference(&listed).copied().collect();
                self.selected.retain(|number| listed.contains(number));
                if let Some(shown) = self.shown.as_ref().filter(|_| !lost.is_empty()) {
                    self.gone = Some(crate::tui::draw::names(&shown.tracker, &lost));
                }
                // An issue that has left the list gives its place to the next one.
                self.choose_arrived();
                let items = self.items();
                // Nobody who has accepted something wants to be taken to the end of the list, where it stands now.
                let has_closed = before.is_some_and(|item| !was_closed && self.is_recent(item));
                // A search that finds nothing leaves the choice, which is there again after it.
                if !items.is_empty() && (has_closed || !items.iter().any(|item| Some(*item) == self.chosen[self.view as usize])) {
                    self.chosen[self.view as usize] = items.get(row.min(items.len().saturating_sub(1))).copied();
                    if let (Some(Item::Issue(number)), Some(shown)) = (before.filter(|_| self.opened.is_empty()), &self.shown)
                        && !asked
                        && !own.contains(&number)
                        && self.subject() != before
                    {
                        self.gone = Some(shown.tracker.name(number));
                    }
                }
                let mut effects = self.look();
                if self.leaving == Some(Leaving::Warned) && !self.unfinished() {
                    effects.push(Effect::Quit);
                }
                effects
            }
            Message::Loaded(Err(why)) | Message::Issue(_, Err(why)) => {
                self.message = Some(why);
                Vec::new()
            }
            Message::Issue(number, Ok(detail)) => {
                // The person may have gone on in the meantime.
                if self.subject() == Some(Item::Issue(number)) {
                    if detail.is_none() {
                        self.message = Some("this issue does not exist any more".into());
                    }
                    let link = self.link_number();
                    self.detail = detail;
                    // The chosen name stays chosen, also when another one has come before it.
                    let place = link.and_then(|number| self.links().iter().position(|other| *other == number));
                    if let Some(opened) = self.opened.last_mut() {
                        opened.link = place;
                    }
                    return self.evidence();
                }
                Vec::new()
            }
            Message::Edited(result) => {
                self.message = Some(result.unwrap_or_else(|why| why).trim().to_owned());
                self.returned();
                vec![self.load(true)]
            }
            Message::Fetched(result) => {
                self.fetching = false;
                // What others did before the screen was opened is on it now.
                if !std::mem::replace(&mut self.fetched, true) {
                    self.waited = None;
                }
                let done = std::mem::take(&mut self.refreshed).then(|| "fetched, this is the newest state".to_owned());
                self.message = Some(result.unwrap_or_else(|why| why)).filter(|said| !said.is_empty()).or(self.message.take()).or(done);
                let mut effects = self.leave();
                effects.push(self.load(true));
                effects
            }
            Message::Unused => {
                self.unused = true;
                Vec::new()
            }
        }
    }

    fn key(&mut self, key: KeyEvent) -> Vec<Effect> {
        self.message = None;
        self.arrived = None;
        self.unused = false;
        (self.due, self.left) = (None, None);
        // A key in a dialog is about the issue of the dialog.
        let gone = self.gone.take_if(|_| self.dialog.is_none());
        let replaces = std::mem::take(&mut self.replaces);
        // Only what belongs to a sentence stays in the box.
        if matches!(self.dialog, Some(Dialog::Note(_))) && !matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Enter | KeyCode::Esc) {
            self.dialog = None;
        }
        let act = keys::act(self.place(), key);
        let decides =
            matches!(act, Some(Act::Accept | Act::SendBack | Act::Answer | Act::Sort | Act::Plan(_) | Act::Mark | Act::Copy | Act::Document | Act::Release));
        if let Some(gone) = gone.filter(|_| decides) {
            let now: Vec<u64> = self.meant().iter().map(|row| row.issue.number).collect();
            let now = self.shown.as_ref().map(|shown| crate::tui::draw::names(&shown.tracker, &now)).unwrap_or_default();
            // It can be back by now, such as an issue that was released and claimed again.
            if !now.is_empty() && now != gone {
                self.message = Some(format!("{gone} has just left the list. This is {now} now, so press the key again if you mean it"));
                return Vec::new();
            }
        }
        if act != Some(Act::Quit) {
            self.leaving = None;
        }
        if let Some(act) = act {
            return self.act(act);
        }
        match self.dialog.as_mut().and_then(Dialog::typed) {
            Some(input) => {
                let types = matches!(key.code, KeyCode::Char(_)) && !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
                if replaces && (types || key.code == KeyCode::Backspace) {
                    *input = Input::default();
                }
                decide::write(input, key);
                self.follow()
            }
            None => Vec::new(),
        }
    }

    /// The person was somewhere else, so the time to think again about a decision begins anew.
    pub fn returned(&mut self) {
        (self.due, self.left) = (None, None);
    }

    fn load(&self, anew: bool) -> Effect {
        Effect::Load { anew, filter: self.filter.clone() }
    }

    fn link_number(&self) -> Option<u64> {
        self.links().get(self.opened.last()?.link?).copied()
    }

    /// Asks for what the page needs and the lists do not have.
    fn look(&self) -> Vec<Effect> {
        match self.subject() {
            Some(Item::Issue(number)) => vec![Effect::Issue(number)],
            _ => Vec::new(),
        }
    }

    fn act(&mut self, act: Act) -> Vec<Effect> {
        let page = self.height.saturating_sub(1).max(1);
        match act {
            Act::Quit => {
                // Once more means it.
                self.leaving = Some(if self.leaving.is_some() { Leaving::Kept } else { Leaving::Stored });
                return self.leave();
            }
            Act::Leave => {
                self.leaving = Some(Leaving::Kept);
                return self.leave();
            }
            Act::Accept => return self.accept(),
            Act::SendBack => return self.send_back(),
            Act::Answer => return self.answer(),
            Act::Sort => return self.sort(),
            Act::TakeBack => return self.take_back(),
            Act::SendNow => return self.send_now(),
            Act::Hold => {
                self.hold = !self.hold;
                self.wanted = false;
                self.message =
                    Some(if self.hold { format!("decisions are held until {}", sign(Act::SendNow)) } else { "decisions are sent by themselves again".into() });
            }
            Act::Commands => self.over = Some((Over::Commands, 0)),
            Act::Enter => return self.enter(),
            // What is marked is taken with every key that goes on.
            Act::Confirm if matches!(self.dialog, Some(Dialog::Choose { .. })) => return self.along(true),
            Act::Confirm => {
                if let Some(Dialog::Points { own, row, .. }) = &mut self.dialog
                    && let Some((.., checked)) = own.get_mut(*row)
                {
                    *checked = !*checked;
                } else {
                    self.toggle();
                }
            }
            Act::NewLine => {
                if let Some(Dialog::Write { input, .. }) = &mut self.dialog {
                    decide::paste(input, "\n");
                }
            }
            Act::Forward | Act::Backward => return self.along(act == Act::Forward),
            Act::Close => return self.close(),
            Act::Mark => return self.mark(),
            // The line of the search promises that, and what is selected stays.
            Act::Clear if !self.filter.is_empty() => return self.narrow(String::new()),
            Act::Clear => self.selected.clear(),
            Act::Plan(what) => return self.plan(what),
            Act::Raise => return self.shift(true),
            Act::Lower => return self.shift(false),
            Act::New => return self.begin_new(),
            Act::Copy => return self.copy(),
            Act::Document => return self.document(),
            Act::Release => return self.release(),
            Act::Fields => return self.fields(),
            Act::Filter => {
                // As in the address bar of a browser: it can be refined, and typing begins another one.
                self.replaces = !self.filter.is_empty();
                let input = Input::new(self.filter.clone());
                self.dialog = Some(Dialog::Write { what: What::Filter, input, wrong: None });
                self.before = (self.filter.clone(), self.chosen);
                self.asked_about.clear();
            }
            Act::MoveLeft => return self.carry(false),
            Act::MoveRight => return self.carry(true),
            Act::Left => return self.across(-1),
            Act::Right => return self.across(1),
            Act::Suspend => return vec![Effect::Suspend],
            Act::Refresh if self.fetching => {}
            Act::Refresh => {
                (self.fetching, self.refreshed) = (true, true);
                return vec![Effect::Fetch];
            }
            Act::Help => self.over = Some((Over::Help, 0)),
            Act::Back if self.over.is_some() => self.over = None,
            Act::Back => {
                self.opened.pop();
                return self.look();
            }
            Act::View(_) | Act::NextView | Act::PreviousView => {
                let tabs: Vec<View> = self.tabs().collect();
                let here = tabs.iter().position(|tab| *tab == self.view).unwrap_or_default();
                let to = match act {
                    Act::View(view) => view,
                    Act::NextView => tabs[(here + 1) % tabs.len()],
                    _ => tabs[(here + tabs.len() - 1) % tabs.len()],
                };
                if !tabs.contains(&to) {
                    self.message = self.shown.as_ref().and_then(|shown| shown.tracker.find_sprint("current", shown.now).err());
                    return Vec::new();
                }
                self.view = to;
                // What cannot be seen is not to be changed in passing.
                self.selected.clear();
                self.opened.clear();
                return self.look();
            }
            Act::Edit => return self.begin_correction(),
            Act::Ask => {
                if let Some(row) = self.single() {
                    self.write(vec![row.issue], What::Ask);
                }
            }
            Act::Down | Act::Up if matches!(self.dialog, Some(Dialog::Write { .. })) => return self.along_rows(act == Act::Down),
            Act::Editor => match self.subject() {
                Some(Item::Issue(number)) => return vec![Effect::Edit(number)],
                Some(Item::Milestone(_)) => self.message = Some("a milestone has no text to edit here. trk milestone M1 --description changes it".into()),
                Some(Item::Earlier) | None => {}
            },
            Act::Open if self.subject() == Some(Item::Earlier) => return self.narrow("--state closed".into()),
            Act::Open => {
                let subject = match self.opened.last() {
                    Some(opened) => opened.link.and_then(|link| self.links().get(link).copied()).map(Item::Issue),
                    None => self.subject(),
                };
                if let Some(item) = subject {
                    self.opened.push(Opened { item, scroll: 0, link: None });
                    return self.look();
                }
            }
            Act::NextLink => self.link(1),
            Act::PreviousLink => self.link(-1),
            Act::Down => return self.go(1),
            Act::Up => return self.go(-1),
            Act::PageDown => return self.go(page as isize),
            Act::PageUp => return self.go(-(page as isize)),
            Act::First => return self.go(isize::MIN),
            Act::Last => return self.go(isize::MAX),
        }
        Vec::new()
    }

    fn link(&mut self, step: isize) {
        let count = self.links().len();
        let Some(opened) = self.opened.last_mut().filter(|_| count > 0) else { return };
        opened.link = Some(match opened.link {
            None if step > 0 => 0,
            None => count - 1,
            Some(now) => (now as isize + step).rem_euclid(count as isize) as usize,
        });
    }

    /// Moves the chosen row, or scrolls the text that has the keys.
    fn go(&mut self, by: isize) -> Vec<Effect> {
        let moved = |now: usize, last: usize| (now as isize).saturating_add(by).clamp(0, last as isize) as usize;
        let last = self.length.saturating_sub(self.height);
        if let Some((_, scroll)) = &mut self.over {
            *scroll = moved(*scroll, last);
            return Vec::new();
        }
        match &mut self.dialog {
            Some(Dialog::Points { own, row, .. }) => {
                *row = moved(*row, own.len().saturating_sub(1));
                return Vec::new();
            }
            Some(dialog @ (Dialog::Choose { .. } | Dialog::Check { .. })) => {
                let last = dialog.visible().len().saturating_sub(1);
                if let Dialog::Choose { row, .. } | Dialog::Check { row, .. } = dialog {
                    *row = moved(*row, last);
                }
                return Vec::new();
            }
            _ => {}
        }
        if let Some(opened) = self.opened.last_mut() {
            opened.scroll = moved(opened.scroll, last);
            opened.link = None;
            return Vec::new();
        }
        let items = self.items();
        if items.is_empty() {
            return Vec::new();
        }
        self.chosen[self.view as usize] = Some(items[moved(self.place_of(&items), items.len() - 1)]);
        self.look()
    }

    /// The issue that a key is about, with what can be done with it. On a page it is that one, in a list the chosen row.
    fn about(&self) -> Option<&Row> {
        let Some(Item::Issue(number)) = self.subject() else { return None };
        // An issue with two questions has two rows, and the chosen one is meant.
        let place = self.items().iter().take(self.row()).filter(|(item, _)| matches!(item, Item::Issue(_))).count();
        let row = if self.opened.is_empty() { self.rows().get(place).copied() } else { None };
        row.or_else(|| self.detail.iter().map(|detail| &detail.row).find(|row| row.issue.number == number))
    }

    /// Something is being stored at once, which takes as long as the network does.
    pub fn is_storing(&self) -> bool {
        self.running.is_some()
    }

    /// Asked for with S while something else has to end first.
    pub fn goes_next(&self) -> bool {
        self.wanted && !self.sending
    }

    pub fn collected(&self) -> &[Collected] {
        self.shown.as_ref().map_or(&[], |shown| &shown.collected)
    }

    pub fn leaves(&self) -> Left {
        Left { decisions: self.collected().len(), running: self.running }
    }

    fn waiting(&self) -> bool {
        self.collected().iter().any(|one| one.standing == Standing::Waiting && one.screen == self.screen)
    }

    /// Why this cannot be done now, in words for somebody at a screen.
    fn refuse(&mut self, reason: &Reason, number: u64) {
        let Some(shown) = &self.shown else { return };
        let (tracker, name) = (&shown.tracker, shown.tracker.name(number));
        self.message = Some(match reason {
            Reason::NotFinished => format!("nobody has handed {name} over yet"),
            Reason::NothingAsked => format!("{name} has no open question"),
            Reason::NotClaimed => format!("nobody works on {name}"),
            Reason::OpenPoints(_) => format!("{name} has open points"),
            Reason::Obstacle(Obstacle::Held { member, .. }) => format!("{member} works on {name}. trk release {number} would end that"),
            Reason::Obstacle(Obstacle::Question(question)) => format!("question {question} of {name} needs its answer first: {}", sign(Act::Answer)),
            Reason::Obstacle(Obstacle::PartOf(batch)) => format!("{name} is decided with its batch {}", tracker.name(*batch)),
            Reason::Obstacle(other) => other.text(tracker, number, 3),
        });
    }

    /// What is shown of an issue is from before the decision that is on its way, and a second one would be bound to that and refused.
    fn is_free(&mut self, number: u64) -> bool {
        let sent = self.collected().iter().any(|one| one.decision.issue == Some(number) && one.standing == Standing::Sent);
        if let Some(shown) = self.shown.as_ref().filter(|_| sent) {
            self.message = Some(format!("the last decision about {} is still on its way. Try again when it is stored", shown.tracker.name(number)));
        }
        !sent
    }

    /// The meant issues if this can be done with each of them. Otherwise it is said why not, and nothing is decided.
    fn can(&mut self, action: Action) -> Option<Vec<Row>> {
        let rows = self.meant();
        for row in &rows {
            if !self.is_free(row.issue.number) {
                return None;
            }
            if let Some(Err(reason)) = row.can.get(&action) {
                self.refuse(reason, row.issue.number);
                return None;
            }
        }
        Some(rows).filter(|rows| !rows.is_empty())
    }

    /// The one meant issue, for what cannot be done with several at once.
    fn single(&mut self) -> Option<Row> {
        let mut rows = self.meant();
        if rows.len() > 1 {
            self.message = Some(format!("this goes one issue at a time, and {} are selected", rows.len()));
            return None;
        }
        rows.pop()
    }

    fn accept(&mut self) -> Vec<Effect> {
        let mut rows = self.meant();
        if let [row] = rows.as_mut_slice()
            && let Some(Err(Reason::OpenPoints(open))) = row.can.get(&Action::Accept)
        {
            let number = row.issue.number;
            if self.is_free(number) {
                let own = open.iter().filter(|(one, _)| *one == number).flat_map(|(_, points)| points).map(|(mark, text)| (*mark, text.clone(), false));
                let parts = open.iter().filter(|(one, _)| *one != number).cloned().collect();
                self.dialog = Some(Dialog::Points { own: own.collect(), parts, row: 0 });
                self.asked_about = vec![row.issue.clone()];
            }
            return Vec::new();
        }
        let (Some(rows), Some(shown)) = (self.can(Action::Accept), &self.shown) else { return Vec::new() };
        let decided = rows.iter().map(|row| (Matter::State, decide::accept(&shown.tracker, &row.issue, &[]))).collect();
        self.collect(decided, Vec::new())
    }

    fn send_back(&mut self) -> Vec<Effect> {
        if let Some(rows) = self.can(Action::SendBack) {
            self.write(rows.into_iter().map(|row| row.issue).collect(), What::SendBack);
        }
        Vec::new()
    }

    fn answer(&mut self) -> Vec<Effect> {
        let rows = self.meant();
        let [row] = rows.as_slice() else {
            let asks = |row: &Row| row.may(Action::Answer) || row.issue.questions().iter().any(|question| question.answers.is_empty());
            if rows.iter().any(asks) {
                self.message = Some(format!("each question needs an answer of its own, and {} issues are selected", rows.len()));
            } else if !rows.is_empty() {
                self.write(rows.into_iter().map(|row| row.issue).collect(), What::Comment);
            }
            return Vec::new();
        };
        let (row, number) = (row.clone(), row.issue.number);
        if let Some(asked) = row.asks.as_ref().filter(|_| Self::is_document(&row)) {
            self.message = Some(format!("write its status into {}", asked.name));
            return Vec::new();
        }
        let mine: Vec<_> = self.collected().iter().filter(|one| one.decision.issue == Some(number) && !matches!(one.standing, Standing::Refused(_))).collect();
        let open = |question: usize| !mine.iter().any(|one| decide::answers(&one.decision, question));
        let asked: Vec<usize> =
            row.issue.questions().iter().enumerate().filter(|(_, question)| question.answers.is_empty()).map(|(index, _)| index + 1).collect();
        let first = row.asks.as_ref().and_then(|asked| asked.question).filter(|question| asked.contains(question));
        match first.into_iter().chain(row.issue.blocking_question()).chain(asked.iter().copied()).find(|question| open(*question)) {
            Some(question) => self.write(vec![row.issue], What::Answer(question)),
            None if asked.is_empty() && row.may(Action::Answer) => {
                if self.is_free(number) {
                    self.write(vec![row.issue], What::GoOn);
                }
            }
            None if asked.is_empty() => self.write(vec![row.issue], What::Comment),
            None => self.message = Some(format!("it is answered. {} takes the answer back", sign(Act::TakeBack))),
        }
        Vec::new()
    }

    fn sort(&mut self) -> Vec<Effect> {
        if let Some(rows) = self.can(Action::Move)
            && let Some(shown) = &self.shown
        {
            let waits = rows.iter().all(|row| row.asks.is_some());
            let handed_over = rows.iter().any(|row| !matches!(row.can.get(&Action::Accept), Some(Err(Reason::NotFinished))));
            let issues: Vec<Issue> = rows.into_iter().map(|row| row.issue).collect();
            self.dialog = Some(Dialog::choose(Pick::State, decide::states(&shown.tracker, &issues, (waits, handed_over))));
            self.asked_about = issues;
        }
        Vec::new()
    }

    fn write(&mut self, about: Vec<Issue>, what: What) {
        let input = Input::new(self.beginning(&about, &what));
        self.dialog = Some(Dialog::Write { what, input, wrong: None });
        self.asked_about = about;
    }

    /// Shows in every tab only what these words and options of `trk ls` choose.
    /// Whether somebody is typing a search.
    pub fn searches(&self) -> bool {
        matches!(self.dialog, Some(Dialog::Write { what: What::Filter, wrong: None, .. }))
    }

    /// What is typed is at work while it is typed: the lists follow a search, and a title brings similar ones.
    pub(super) fn follow(&mut self) -> Vec<Effect> {
        let Some(Dialog::Write { what: What::Filter, input, wrong }) = &mut self.dialog else { return self.look_alike() };
        *wrong = None;
        let filter = input.value().trim().to_owned();
        if filter == self.filter {
            return Vec::new();
        }
        self.filter = filter;
        vec![self.load(false)]
    }

    fn narrow(&mut self, filter: String) -> Vec<Effect> {
        if let Some(shown) = &mut self.shown {
            shown.sift(&filter);
        }
        (self.filter, self.dialog) = (filter, None);
        self.opened.clear();
        vec![self.load(false)]
    }

    fn enter(&mut self) -> Vec<Effect> {
        if self.part().is_some() {
            return self.store_new();
        }
        let Some(shown) = &self.shown else { return Vec::new() };
        let tracker = &shown.tracker;
        let done = match self.dialog.clone() {
            None | Some(Dialog::Note(_)) => Ok(Vec::new()),
            Some(Dialog::Choose { .. } | Dialog::Check { .. }) => Ok(self.chosen()),
            Some(Dialog::Sure { order, .. }) => Ok(self.run(order)),
            Some(Dialog::Write { what: What::Filter, input, .. }) => {
                let filter = input.value().trim().to_owned();
                Ok(self.narrow(filter))
            }
            Some(Dialog::Write { what: What::Document(question), input, .. }) => match (input.value().trim(), self.asked_about.first()) {
                ("", _) | (_, None) => Err(format!("It needs a file. {} closes this", sign(Act::Close))),
                (path, Some(issue)) => Ok(self.run(Order::Document { issue: issue.number, question, path: path.to_owned() })),
            },
            Some(Dialog::Write { what: What::Ask, input, .. }) => match (input.value().trim(), self.asked_about.first().map(|issue| issue.number)) {
                ("", _) | (_, None) => Err(format!("It needs some words. {} closes this", sign(Act::Close))),
                (text, Some(issue)) => {
                    let text = text.to_owned();
                    // Kept until it is stored, because the network can fail.
                    let mut effects = self.keep();
                    effects.extend(self.run(Order::Ask { issue, text }));
                    Ok(effects)
                }
            },
            Some(Dialog::Write { what, input, .. }) => {
                let matter = |one: Decided| (decide::matter(&one), one);
                let entries = self.asked_about.iter().map(|issue| what.entry(tracker, issue, input.value()).map(matter));
                entries.collect::<Result<Vec<_>, _>>().map(|decided| {
                    let place = what.place(&self.asked_about);
                    self.dialog = None;
                    self.collect(decided, place.map(|place| (place, input.value().to_owned())).into_iter().collect())
                })
            }
            Some(Dialog::Points { own, parts, .. }) => {
                let met: Vec<_> = own.iter().filter(|(.., checked)| *checked).map(|(mark, ..)| *mark).collect();
                let Some(issue) = self.asked_about.first() else { return Vec::new() };
                if met.len() == own.len() && parts.is_empty() {
                    let decided = decide::accept(tracker, issue, &met);
                    self.dialog = None;
                    Ok(self.collect(vec![(Matter::State, decided)], Vec::new()))
                } else if tracker.families.strict {
                    Err("In this project each point has to be met before work is accepted".into())
                } else {
                    let issue = issue.clone();
                    Ok(self.next_question(vec![issue], What::Despite(met)))
                }
            }
        };
        done.unwrap_or_else(|why| {
            match &mut self.dialog {
                Some(Dialog::Write { wrong, .. }) => *wrong = Some(why),
                _ => self.message = Some(why),
            }
            Vec::new()
        })
    }

    fn next_undecided(&mut self, decided: &[Decided]) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        let known: Vec<&Decided> =
            shown.collected.iter().filter(|one| !matches!(one.standing, Standing::Refused(_))).map(|one| &one.decision).chain(decided).collect();
        let is_open = |row: &Row| {
            let about = known.iter().filter(|one| one.issue == Some(row.issue.number));
            let question = row.asks.as_ref().filter(|asked| asked.kind != Waits::Document).and_then(|asked| asked.question);
            !about.into_iter().any(|one| question.map_or_else(|| decide::about_state(one), |question| decide::answers(one, question)))
        };
        let rows: Vec<bool> = shown.decisions.sections.iter().flat_map(|section| &section.rows).map(is_open).collect();
        let now = self.row();
        let next = (now + 1..rows.len()).chain(0..now).find(|place| rows[*place]);
        if let Some(next) = next {
            self.chosen[self.view as usize] = self.items().get(next).copied();
        }
        self.look()
    }

    fn take_back(&mut self) -> Vec<Effect> {
        if !self.storing.is_empty() {
            self.message = Some(format!("the last decision is just being kept. Press {} again", sign(Act::TakeBack)));
            return Vec::new();
        }
        let subject = self.subject();
        let mine = |one: &&Collected| subject == one.decision.issue.map(Item::Issue);
        let free = |one: &&Collected| one.standing != Standing::Sent;
        let last = self.collected().iter().rev().filter(free);
        let found = last.clone().find(mine).or_else(|| last.clone().find(|one| one.screen == self.screen || matches!(one.standing, Standing::Refused(_))));
        let Some(shown) = &self.shown else { return Vec::new() };
        if let Some(one) = found {
            let group = self.together.iter().find(|group| group.contains(&one.number));
            let those: Vec<&Collected> = self
                .collected()
                .iter()
                .filter(free)
                .filter(|other| other.number == one.number || group.is_some_and(|group| group.contains(&other.number)))
                .collect();
            let issues: Vec<u64> = those.iter().filter_map(|one| one.decision.issue).collect();
            let name = if issues.is_empty() { "the new issue".into() } else { crate::tui::draw::names(&shown.tracker, &issues) };
            let (numbers, words) =
                (those.iter().map(|one| one.number).collect::<Vec<_>>(), format!("{name} → {}", decide::words(&shown.tracker, &one.decision)));
            self.storing.push_back(Storing { takes: Some((numbers.clone(), words)), ..Storing::default() });
            return vec![Effect::Decide { instead_of: numbers, decided: Vec::new(), texts: Vec::new() }];
        }
        if self.collected().is_empty() {
            return self.undo();
        }
        let sent = self.collected().iter().any(|one| one.standing == Standing::Sent);
        let why = if sent { "it is on its way and cannot be taken back now" } else { "choose the issue whose decision is to be taken back" };
        self.message = Some(why.into());
        Vec::new()
    }

    fn send_now(&mut self) -> Vec<Effect> {
        self.hold = false;
        self.problem = None;
        if self.sending || self.fetching || !self.storing.is_empty() {
            // They go with the next tick after it.
            (self.wanted, self.later) = (true, false);
            return Vec::new();
        }
        if !self.collected().iter().any(|one| !matches!(one.standing, Standing::Refused(_))) {
            self.message = Some(if self.collected().is_empty() {
                "there is nothing to send".into()
            } else {
                format!("a refused decision has to be made again, or {} takes it back", sign(Act::TakeBack))
            });
            return Vec::new();
        }
        self.sending = true;
        vec![Effect::Send { all: true }]
    }

    /// Asked all the time. Sends what was decided here five seconds after the last key, and what may have been lost on its way earlier.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        let kept = self.keep_in_time(now);
        kept.into_iter().chain(self.send_in_time(now)).collect()
    }

    fn send_in_time(&mut self, now: Instant) -> Vec<Effect> {
        self.left = None;
        let unknown = self.collected().iter().any(|one| one.standing == Standing::Sent);
        let free = !self.sending && self.storing.is_empty() && self.dialog.is_none();
        // What is asked for goes into a queue behind a fetch, and until its turn the person may have held everything or decided more.
        if free && !self.fetching && self.wanted && !self.later {
            self.wanted = false;
            // What it was about may have gone with the request before it.
            return if self.collected().iter().any(|one| !matches!(one.standing, Standing::Refused(_))) { self.send_now() } else { Vec::new() };
        }
        let quiet = free && !self.hold && !self.unused;
        if !quiet || !(unknown || self.waiting()) {
            self.due = None;
            return Vec::new();
        }
        // Without a connection it is tried again now and then, not all the time.
        let pause = if self.problem.is_some() { MINUTE } else { THINK };
        let due = *self.due.get_or_insert(now + pause);
        if now >= due && !self.fetching {
            (self.due, self.sending, self.later) = (None, true, false);
            return vec![Effect::Send { all: std::mem::take(&mut self.wanted) }];
        }
        self.left = Some(due.saturating_duration_since(now).as_secs() + 1);
        Vec::new()
    }

    /// Remembers what has come to wait for this person since the last look.
    fn notice(&mut self) {
        let Some(shown) = &self.shown else { return };
        let rows = shown.decisions.sections.iter().flat_map(|section| &section.rows);
        let asked: Vec<_> = rows.filter_map(|row| row.asks.as_ref()).map(|asked| (format!("{:?} {}", asked.kind, asked.name), asked)).collect();
        if let Some(before) = &self.waited {
            let new = asked.iter().filter(|(key, asked)| asked.calls && !before.contains(key));
            self.news.extend(new.map(|(_, asked)| asked.name.clone()));
        }
        self.waited = Some(asked.into_iter().map(|(key, _)| key).collect());
    }

    /// Whether to call the person now. Several arrivals are one call.
    pub fn calls(&mut self, now: Instant) -> bool {
        let early = self.called.is_some_and(|called| now.saturating_duration_since(called) < CALLS_APART);
        if self.news.is_empty() || early {
            return false;
        }
        self.called = Some(now);
        let news = std::mem::take(&mut self.news);
        let more = if news.len() > 3 { format!(" and {} more", news.len() - 3) } else { String::new() };
        self.message = Some(format!("new for you: {}{more}", news[..news.len().min(3)].join(", ")));
        true
    }

    fn sent(&mut self, result: Result<Option<Delivery>, String>) -> Vec<Effect> {
        self.sending = false;
        self.problem = None;
        let going = self.leaving.take();
        // Asked for before it was known that something is wrong.
        self.wanted &= matches!(result, Ok(None | Some(Delivery { sent: Sent::Stored(_), .. })));
        let several = |count: usize| if count == 1 { "1 decision".into() } else { format!("{count} decisions") };
        match result {
            // Another screen is at it, or it has just stored them. Then the next look shows that nothing is left.
            Ok(None) if going.is_some() => {
                self.leaving = Some(Leaving::Warned);
                self.message = Some(format!("another screen is sending. This closes when all is stored, and {} again closes it at once", sign(Act::Quit)));
            }
            Ok(None) => self.message = Some("another screen is sending, so this waits for it".into()),
            Ok(Some(Delivery { sent: Sent::Stored(created), decisions })) => {
                if let Some(shown) = &mut self.shown {
                    shown.collected.retain(|one| !decisions.iter().any(|stored| stored.number == one.number));
                }
                let names: Vec<_> = created.iter().filter_map(|(_, number)| Some(self.shown.as_ref()?.tracker.name(*number))).collect();
                let new = if names.is_empty() { String::new() } else { format!(", new: {}", names.join(", ")) };
                self.message = Some(format!("{} stored{new}. {} shows the commands", several(decisions.len()), sign(Act::Commands)));
                self.stored = decisions;
                for one in &mut self.stored {
                    let number = created.iter().find(|(decision, _)| *decision == one.number).map(|(_, issue)| *issue);
                    one.decision.issue = one.decision.issue.or(number);
                }
                self.own = self.stored.iter().filter_map(|one| one.decision.issue).collect();
                self.arrived =
                    created.last().map(|(_, number)| *number).filter(|_| self.opened.is_empty() && self.dialog.is_none() && self.selected.is_empty());
                self.leaving = going;
            }
            Ok(Some(Delivery { sent: Sent::Refused(why, at_fault), .. })) => {
                // Nothing goes by itself now, because the person may want to see first what has changed.
                self.hold = true;
                let first = at_fault.first().map_or(why, |(_, why)| why.clone());
                self.message = Some(format!("nothing was stored: {first}. {} sends the others", sign(Act::SendNow)));
            }
            Ok(Some(Delivery { sent: Sent::NotSent(why), .. })) | Err(why) => {
                self.message = Some(format!("not sent, it is tried again: {why}"));
                self.problem = Some(why);
            }
            Ok(Some(Delivery { sent: Sent::Unknown(why), .. })) => {
                self.message = Some(format!("nobody knows yet whether it has arrived, so it is asked again: {why}"));
                self.problem = Some(why);
            }
        }
        if going.is_some() && self.leaving.is_none() {
            self.leaving = Some(Leaving::Warned);
            self.message = self.message.take().map(|said| format!("{said}. {} again closes this and keeps it here", sign(Act::Quit)));
        }
        let mut effects = if self.leaving == Some(Leaving::Warned) { Vec::new() } else { self.leave() };
        effects.push(self.load(false));
        effects
    }

    /// Whether something that was decided here is not stored, or may not be.
    fn unfinished(&self) -> bool {
        self.collected().iter().any(|one| one.standing == Standing::Sent || one.screen == self.screen)
    }

    /// Goes on with leaving, if that was asked for and nothing holds it up.
    fn leave(&mut self) -> Vec<Effect> {
        let Some(leaving) = self.leaving else { return Vec::new() };
        if !self.storing.is_empty() || self.keeping > 0 {
            return Vec::new();
        }
        let open = self.unfinished();
        match leaving {
            Leaving::Kept => return vec![Effect::Quit],
            _ if self.running.is_some() => self.message = Some(format!("it is being stored, then this closes. {} again closes it at once", sign(Act::Quit))),
            Leaving::Stored | Leaving::Warned if !open => return vec![Effect::Quit],
            Leaving::Stored if self.sending => self.message = Some(format!("it is being sent, then this closes. {} again closes it at once", sign(Act::Quit))),
            Leaving::Stored if self.waiting() && !self.hold && self.problem.is_none() => {
                self.message = Some(format!("it is being sent, then this closes. {} again closes it at once", sign(Act::Quit)));
                if self.fetching {
                    return Vec::new();
                }
                self.sending = true;
                return vec![Effect::Send { all: false }];
            }
            Leaving::Stored | Leaving::Warned => {
                self.leaving = Some(Leaving::Warned);
                self.message =
                    Some(format!("not everything is stored. {} sends it, {} again closes this and keeps it here", sign(Act::SendNow), sign(Act::Quit)));
            }
        }
        Vec::new()
    }

    /// Commits are read once, and again for work that was handed over later, that waited for finished work or that goes on beside other work.
    fn evidence(&mut self) -> Vec<Effect> {
        let Some(detail) = &self.detail else { return Vec::new() };
        let row = &detail.row;
        let finished = row.may(Action::SendBack) || row.issue.state == state::DONE || detail.delivered().next().is_some();
        // Two that work at the same time can change the same files.
        let beside = row.issue.run().is_some() && self.shown.iter().any(|shown| shown.begun().iter().any(|other| other.number != row.issue.number));
        let key = (row.issue.number, row.issue.runs.last().and_then(|run| run.ended));
        if !(finished || beside) || !self.asked.insert(key) {
            return Vec::new();
        }
        vec![Effect::Commits]
    }
}
