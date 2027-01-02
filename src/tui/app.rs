//! What is on the screen, and what a key or an answer changes about it. No terminal and no storage, so that a test can play it through.

mod deciding;
mod documents;
mod moving;
mod sending;
mod shown;

use super::{
    Theme,
    decide::{self, Dialog, Order, What},
    keys::{self, Act, Place, View, sign},
    settings::Whose,
    worker::{Delivery, Evidence},
};
use crate::{
    rules::{Issue, Moment, Time},
    tracker::{Collected, Decided, Standing},
    work::{By, Detail},
};
pub use bar::{Bar, Scrolls};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};
pub use documents::{Document, Documents, Paper, stage as stage_of_status};
use notices::Topic;
use ratatui::layout::{Position, Rect};
pub use shown::{Known, Shown};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use tui_input::Input;

mod answer;
mod bar;
mod filter;
mod form;
mod milestones;
mod mouse;
mod notices;
mod offer;
mod order;
mod plan;
mod projects;
mod said;
mod sections;
mod settings;

pub use filter::Field;
pub use form::Part;
pub use milestones::About;
pub use mouse::Spot;
pub use offer::KeyLine;
pub use projects::Elsewhere;
pub use said::{Said, Tone};
use sections::{Family, Fold};
pub use sections::{Kin, Sections};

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

pub enum Message {
    Key(KeyEvent),
    Mouse(MouseEvent),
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
    /// What the file of the person says after it was edited.
    Theme(Theme),
    /// What there is to say about the colors that were chosen, or nothing.
    Colors(Result<(), String>),
    Loaded(Result<Box<Shown>, String>),
    /// None if the issue has gone.
    Issue(u64, Result<Option<Box<Detail>>, String>),
    Edited(Result<String, String>),
    Projects(Result<Vec<Elsewhere>, String>),
    Tried(Box<Elsewhere>, Result<(), String>),
    Documents(Result<Documents, String>),
    Fetched(Result<String, String>),
    /// The tracker was not reached, in words. What is shown can be old.
    CutOff(String),
    /// The program has been installed anew since it was started.
    Replaced,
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
    /// The documents of the checkout.
    Documents,
    EditDocument(String),
    /// The same with a file of the settings.
    EditSettings(Whose),
    /// The projects of this computer.
    Projects,
    /// Whether this one can be opened.
    Try(Elsewhere),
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
    /// Whether the terminal tells this screen about the mouse.
    Mouse(bool),
    /// Keep the colors that this person has chosen.
    Colors(Theme),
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// What was stored on the way out, in words.
    pub stored: Vec<String>,
    /// How many decisions are still only on this computer.
    pub decisions: usize,
    /// The issue of a change that was being stored.
    pub running: Option<u64>,
    /// The project that was chosen instead.
    pub next: Option<Elsewhere>,
}

/// A change on its way into the file that keeps decisions.
#[derive(Clone, Default)]
struct Storing {
    /// What it takes back, by numbers and in words.
    takes: Option<(Vec<u64>, String)>,
    /// What it keeps was decided with one key.
    together: bool,
    /// The texts it was made of, by place. If it is not kept, they are not finished again.
    texts: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Issue(u64),
    Milestone(u64),
    /// The way to what was closed earlier.
    Earlier,
    /// What a figure counts, by its place among all of them.
    Figure(usize),
    /// A folded section, by its place among those that were ever folded, which stays the same.
    Folded(usize),
    /// By its place among all that were ever seen, which stays the same.
    Document(usize),
    /// By its place among all of them, whatever a search shows.
    Setting(usize),
}

/// One opened page over the list. Esc goes back to the one below.
#[derive(Clone, Debug, PartialEq)]
pub struct Opened {
    pub item: Item,
    pub scroll: usize,
    /// Which of the issues named on it is chosen.
    pub link: Option<usize>,
    /// It begins where a search has found something.
    pub seeks: bool,
}

impl Opened {
    pub fn of(item: Item) -> Self {
        Self { item, scroll: 0, link: None, seeks: false }
    }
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

#[derive(Clone)]
pub struct App {
    pub shown: Option<Box<Shown>>,
    pub detail: Option<Box<Detail>>,
    pub view: View,
    /// The chosen row of each view. It follows the issue, not the place, when the list changes. An issue can wait for several decisions and then
    /// has as many rows, so they are counted.
    chosen: [Option<(Item, usize)>; View::TABS.len()],
    pub opened: Vec<Opened>,
    /// The commands for what was decided lie over everything else, and this is how far they are scrolled.
    pub over: Option<usize>,
    pub message: Option<Said>,
    pub theme: Theme,
    /// Whether NO_COLOR is set, which wins over what was chosen.
    pub plain: bool,
    /// Tells its decisions from those of another screen in the same clone.
    pub screen: String,
    pub dialog: Option<Dialog>,
    /// The issue of the dialog as it was when that was opened. What is decided there is bound to it, whatever has been loaded since (UI-03).
    asked_about: Vec<Issue>,
    /// What a form is about, if that is no issue.
    pub form_about: About,
    /// The milestone as its author has read it when they began to write.
    goal_was: Option<serde_json::Value>,
    /// The title of a new milestone, until it is there.
    begun: Option<String>,
    /// Texts that are not finished, as they are kept on this computer.
    drafts: BTreeMap<String, String>,
    /// Since when the present text differs from that.
    typed: Option<Instant>,
    restored: bool,
    /// The next key applies to all of them.
    pub selected: BTreeSet<u64>,
    /// The present search, as words or options of `trk ls`. It narrows all tabs until Esc.
    pub filter: String,
    /// What the lists are sorted by, as `--sort` takes it. It stays when a search ends.
    pub sort: Option<String>,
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
    moves: Vec<(Vec<u64>, order::Move)>,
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
    /// Where to, if it is not the end. It means nothing without the line above.
    next: Option<Elsewhere>,
    /// Those of this computer, as far as they have been read.
    pub(super) projects: Vec<Elsewhere>,
    wants_projects: bool,
    visit: settings::Visit,
    /// It is being looked at whether this one can be opened.
    trying: Option<Elsewhere>,
    /// What was stored after the person had asked to leave.
    parting: Vec<String>,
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
    /// The line of each issue that the page names.
    pub named: Vec<usize>,
    pub width: usize,
    /// A list has its page beside it, and not over it.
    pub two_panes: bool,
    /// What the last drawing has put where. Drawing only reads the state, and this is the one thing that it finds out.
    spots: RefCell<Vec<(Rect, Spot)>>,
    /// The first visible line of each list, so that it stands still as long as the chosen row is in sight.
    pub tops: RefCell<BTreeMap<(usize, usize), usize>>,
    pointer: Option<Position>,
    held: Option<mouse::Held>,
    pulled: Option<bar::Pulled>,
    pub notices: notices::Notices,
    /// The last fetch has not reached the tracker.
    is_cut_off: bool,
    /// The first line that is seen of a box, and which one that was. Its chosen line is always in sight.
    pub box_top: (String, usize),
    /// The chosen row has come from the mouse and stands where it is.
    pub by_mouse: bool,
    /// Which time the figures are about, by its place among those to choose from.
    pub period: usize,
    /// What the list of the work is listed by, and which sections of which tab were folded, and are now.
    pub by: Sections,
    folds: Vec<Fold>,
    /// The parents whose parts are folded.
    pub(super) families: Vec<Family>,
    /// None until somebody wants to see them, and whether they are being read.
    documents: Option<Arc<Documents>>,
    listing: bool,
    /// All that were ever seen, in the order in which they came.
    paths: Vec<String>,
    /// Where a held issue would stand: the row, and whether after it.
    pub landing: Option<(usize, bool)>,
    pub without_mouse: bool,
    /// How far the page beside the list is scrolled, and which one.
    beside: (Option<Item>, usize),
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
            theme: Theme::default(),
            plain: false,
            screen: String::new(),
            dialog: None,
            asked_about: Vec::new(),
            form_about: About::default(),
            goal_was: None,
            begun: None,
            drafts: BTreeMap::new(),
            typed: None,
            restored: false,
            selected: BTreeSet::new(),
            filter: String::new(),
            sort: None,
            before: Default::default(),
            draft: decide::Draft::default(),
            unsaved: None,
            arrived: None,
            alike: (String::new(), Vec::new()),
            running: None,
            visit: settings::Visit::default(),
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
            next: None,
            projects: Vec::new(),
            wants_projects: false,
            trying: None,
            parting: Vec::new(),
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
            two_panes: false,
            named: Vec::new(),
            spots: RefCell::default(),
            tops: RefCell::default(),
            pointer: None,
            held: None,
            pulled: None,
            notices: Default::default(),
            is_cut_off: false,
            box_top: Default::default(),
            by_mouse: false,
            period: 1,
            by: Sections::default(),
            // What is closed is no work any more. One row says how much it was.
            folds: vec![(View::Work, By::Closed, true)],
            families: Vec::new(),
            documents: None,
            listing: false,
            paths: Vec::new(),
            landing: None,
            without_mouse: false,
            beside: (None, 0),
        }
    }
}

impl App {
    pub fn of(screen: String) -> Self {
        Self { screen, ..Self::default() }
    }

    pub fn place(&self) -> Place {
        match (&self.over, &self.dialog, self.opened.is_empty()) {
            (Some(_), ..) => Place::Commands,
            (_, Some(Dialog::Write { what: What::Filter, .. }), _) => Place::Search,
            (_, Some(Dialog::Write { .. }), _) if self.part().is_some() => Place::New,
            _ if self.part().is_some() => Place::NewChoice,
            (_, Some(Dialog::Write { .. }), _) => Place::Write,
            (_, Some(Dialog::Points { .. }), _) => Place::Points,
            (_, Some(Dialog::Choose { .. }), _) => Place::Choose,
            (_, Some(Dialog::Check { .. }), _) => Place::Check,
            (_, Some(Dialog::Keys { .. }), _) => Place::Keys,
            (_, Some(Dialog::Sure { .. }), _) => Place::Sure,
            (_, Some(Dialog::Note(_)), _) => Place::Note,
            (.., false) => Place::Issue,
            _ if self.view == View::Board => Place::Board,
            _ => Place::List,
        }
    }

    pub fn update(&mut self, message: Message) -> Vec<Effect> {
        match message {
            Message::Key(key) => {
                let (before, act) = (self.looks(), keys::act(self.place(), key));
                let effects = self.key(key);
                if let Some(why) = self.unanswered(&before, act, key, &effects) {
                    self.message = Some(Said::no(why));
                }
                // No other key of this place opens a box by itself, so nothing else can be lost here.
                if act.is_some_and(Act::asks)
                    && self.dialog.is_none()
                    && effects.is_empty()
                    && let Some(why) = self.message.take()
                {
                    self.dialog = Some(Dialog::Note(why.words));
                }
                effects
            }
            Message::Mouse(event) => self.mouse(event),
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
                            self.message = Some(if still {
                                Said::no("it is on its way and cannot be taken back now".into())
                            } else {
                                Said::done(format!("taken back: {words}"))
                            });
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
                        self.message = Some(Said::failed(format!("this was not kept: {why}{again}")));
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
            Message::Theme(theme) => {
                self.theme = theme;
                Vec::new()
            }
            Message::Colors(result) => {
                if let Err(why) = result {
                    self.message = Some(Said::failed(format!("the colors hold only until you leave: {why}")));
                }
                Vec::new()
            }
            Message::NotKept(why) => {
                self.keeping = self.keeping.saturating_sub(1);
                // Whoever leaves now would lose it.
                self.leaving = None;
                self.message = Some(Said::failed(format!("what you type is not kept: {why}")));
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
                let was_apart = before.is_some() && self.is_apart();
                let mut own = std::mem::take(&mut self.own);
                own.extend(self.collected().iter().filter(|one| one.standing == Standing::Sent).filter_map(|one| one.decision.issue));
                // What an edit or a fetch has just said is worth more.
                self.message = self.message.take().or_else(|| Some(Said::told(shown.remark.clone())).filter(|remark| !remark.is_empty()));
                // Whoever has asked for another list is not surprised by it.
                let asked = self.shown.as_ref().is_some_and(|before| before.filter != shown.filter);
                // It is corrected where it was typed. A reply to an earlier search changes nothing.
                if self.searches() {
                    // An option is wrong until it is finished. What was found before stays until then.
                    if let Some(old) = self.shown.as_mut().filter(|_| shown.wrong.take().is_some()) {
                        (shown.filter, shown.fits, shown.rank) = (old.filter.clone(), old.fits.clone(), std::mem::take(&mut old.rank));
                    }
                } else if let Some(why) = shown.wrong.clone().filter(|_| shown.filter == self.query()) {
                    let input = Input::new(self.query());
                    (self.filter, self.sort) = (String::new(), None);
                    if self.dialog.is_none() {
                        self.dialog = Some(Dialog::Write { what: What::Filter, input, wrong: Some(why) });
                    }
                }
                let is_first = self.shown.is_none();
                let known = self.shown.replace(shown);
                self.arrange();
                if let Some(Opened { item: Item::Issue(number), .. }) = self.opened.first().filter(|_| is_first) {
                    self.unfold_for(*number);
                }
                let called = self.news.len();
                self.notice();
                if let Some(known) = known {
                    let called = self.news[called..].to_vec();
                    self.notice_changes(&known, &called);
                }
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
                self.choose_new_milestone();
                self.renew_setting();
                let items = self.items();
                // Nobody who has accepted something wants to be taken to the end of the list, where it stands now.
                let goes_apart = !was_apart && before.is_some() && self.is_apart();
                // A search that finds nothing leaves the choice, which is there again after it.
                if !items.is_empty() && (goes_apart || !items.iter().any(|item| Some(*item) == self.chosen[self.view as usize])) {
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
                // A change of the search alone changes no file.
                if !asked || self.documents.is_none() {
                    effects.extend(self.needs_documents());
                }
                if self.leaving == Some(Leaving::Warned) && !self.unfinished() {
                    effects.push(Effect::Quit);
                }
                effects
            }
            Message::Loaded(Err(why)) | Message::Issue(_, Err(why)) => {
                self.message = Some(Said::failed(why));
                Vec::new()
            }
            Message::Issue(number, Ok(detail)) => {
                // The person may have gone on in the meantime.
                if self.subject() == Some(Item::Issue(number)) {
                    if detail.is_none() {
                        self.message = Some(Said::no("this issue does not exist any more".into()));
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
                self.message = Some(result.map_or_else(Said::failed, Said::done)).filter(|said| !said.trim().is_empty());
                self.returned();
                vec![self.load(true)]
            }
            Message::Projects(read) => {
                self.projects_read(read);
                Vec::new()
            }
            Message::Tried(to, result) => self.tried(*to, result),
            Message::Documents(read) => {
                self.documents_read(read);
                Vec::new()
            }
            Message::Replaced => {
                self.notices.say(Topic::Program, "another trk is installed now. Start the screen again to use it");
                Vec::new()
            }
            Message::CutOff(why) => {
                // Whoever has asked is told all of it. Otherwise it is said once, and not again each minute.
                if std::mem::take(&mut self.refreshed) {
                    self.message = Some(Said::told(why));
                } else if !self.is_cut_off {
                    self.notices.say(Topic::Connection, &format!("the tracker is not reached, so this can be old. {} says why", sign(Act::Refresh)));
                }
                self.is_cut_off = true;
                self.after_fetch()
            }
            Message::Fetched(result) => {
                if result.is_ok() && std::mem::take(&mut self.is_cut_off) {
                    self.notices.say(Topic::Connection, "the tracker is reached again");
                }
                let done = std::mem::take(&mut self.refreshed).then(|| Said::done("fetched, this is the newest state".into()));
                self.message = Some(result.map_or_else(Said::failed, Said::told)).filter(|said| !said.is_empty()).or(self.message.take()).or(done);
                self.after_fetch()
            }
            Message::Unused => {
                self.unused = true;
                Vec::new()
            }
        }
    }

    fn after_fetch(&mut self) -> Vec<Effect> {
        self.fetching = false;
        // What others did before the screen was opened is on it now.
        if !std::mem::replace(&mut self.fetched, true) {
            self.waited = None;
        }
        let mut effects = self.leave();
        effects.push(self.load(true));
        effects
    }

    fn key(&mut self, key: KeyEvent) -> Vec<Effect> {
        self.message = None;
        self.arrived = None;
        self.unused = false;
        self.by_mouse = false;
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
                self.message = Some(Said::no(format!("{gone} has just left the list. This is {now} now, so press the key again if you mean it")));
                return Vec::new();
            }
        }
        self.trying = None;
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

    fn load(&self, anew: bool) -> Effect {
        Effect::Load { anew, filter: self.query() }
    }

    fn act(&mut self, act: Act) -> Vec<Effect> {
        let page = self.height.saturating_sub(1).max(1);
        if let Some(effects) = self.on_milestone(act).or_else(|| self.on_document(act)) {
            return effects;
        }
        match act {
            Act::Quit => {
                if self.leaving.is_none() {
                    self.next = None;
                }
                // Once more means it.
                self.leaving = Some(if self.leaving.is_some() { Leaving::Kept } else { Leaving::Stored });
                return self.leave();
            }
            Act::Leave => {
                self.next = None;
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
                self.message = Some(Said::done(if self.hold {
                    format!("decisions are held until {}", sign(Act::SendNow))
                } else {
                    "decisions are stored by themselves again".into()
                }));
            }
            Act::Commands => self.over = Some(0),
            Act::Enter if matches!(self.dialog, Some(Dialog::Keys { .. })) => return self.run_key(),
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
            Act::Clear if !self.filter.is_empty() => {
                // The row that is shown as chosen can be only the first of those found, as long as no other one was.
                let items = self.items();
                if let Some(item) = items.get(self.row()) {
                    self.chosen[self.view as usize] = Some(*item);
                }
                return self.narrow(String::new());
            }
            Act::Clear => self.selected.clear(),
            Act::Plan(what) => return self.plan(what),
            Act::Raise => return self.shift(true),
            Act::Lower => return self.shift(false),
            Act::Sections => return self.choose_sections(),
            Act::Fold => return self.fold_here(),
            Act::FoldAll => return self.fold_all(),
            Act::New => return self.begin_new(),
            Act::NewMilestone => return self.begin_milestone(),
            Act::Only => return self.only_milestone(),
            Act::Copy => return self.copy(),
            Act::Document => return self.document(),
            Act::Release => return self.release(),
            Act::Mouse => return self.switch_mouse(),
            Act::Projects => return self.choose_project(),
            Act::Fields if matches!(self.view, View::Documents | View::Settings) => {
                let what = if self.view == View::Settings { "Settings" } else { "Documents" };
                self.message = Some(Said::no(format!("those are fields of issues. {what} are found by their words: {}", sign(Act::Filter))));
            }
            Act::Fields => {
                self.opened.clear();
                return if self.view == View::Figures { self.periods() } else { self.fields() };
            }
            Act::Filter => {
                self.opened.clear();
                // As in the address bar of a browser: it can be refined, and typing begins another one.
                self.replaces = !self.filter.is_empty();
                let input = Input::new(self.filter.clone());
                self.dialog = Some(Dialog::Write { what: What::Filter, input, wrong: None });
                self.before = (self.filter.clone(), self.chosen);
                self.asked_about.clear();
            }
            Act::MoveLeft => return self.carry(false),
            Act::MoveRight => return self.carry(true),
            Act::Left if self.view != View::Board => return self.fold_around(),
            Act::Right if self.view != View::Board => return self.unfold_or_open(),
            Act::Left => return self.across(-1),
            Act::Right => return self.across(1),
            Act::Suspend => return vec![Effect::Suspend],
            Act::Refresh if self.fetching => {}
            Act::Refresh => {
                (self.fetching, self.refreshed) = (true, true);
                return vec![Effect::Fetch];
            }
            Act::Help if self.shown.is_none() => {}
            Act::Help => self.all_keys(),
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
                    self.message = self.shown.as_ref().and_then(|shown| shown.tracker.find_sprint("current", shown.now).err()).map(Said::no);
                    return Vec::new();
                }
                self.view = to;
                // What cannot be seen is not to be changed in passing.
                self.selected.clear();
                self.opened.clear();
                let mut effects = self.look();
                effects.extend(self.needs_documents());
                return effects;
            }
            Act::Edit | Act::Editor | Act::Open if matches!(self.subject(), Some(Item::Setting(_))) => {
                let Some(Item::Setting(place)) = self.subject() else { return Vec::new() };
                return self.change_setting(place);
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
                Some(Item::Milestone(_)) => self.message = Some(Said::no(format!("{} edits a milestone", sign(Act::Edit)))),
                Some(Item::Earlier | Item::Figure(_) | Item::Folded(_) | Item::Document(_) | Item::Setting(_)) | None => {}
            },
            Act::Open if matches!(self.subject(), Some(Item::Folded(_))) => return self.fold_here(),
            Act::Open if self.subject() == Some(Item::Earlier) => return self.narrow("--state closed".into()),
            Act::Open => {
                let subject = match self.opened.last() {
                    Some(opened) => opened.link.and_then(|link| self.links().get(link).copied()).map(Item::Issue),
                    None => self.subject(),
                };
                if let Some(item) = subject {
                    self.opened.push(Opened::of(item));
                    return self.look();
                }
            }
            Act::NextLink => self.link(1),
            Act::PreviousLink => self.link(-1),
            Act::Down | Act::Up => return self.line(if act == Act::Down { 1 } else { -1 }),
            Act::PageDown => return self.go(page as isize),
            Act::PageUp => return self.go(-(page as isize)),
            Act::First => return self.go(isize::MIN),
            Act::Last => return self.go(isize::MAX),
        }
        Vec::new()
    }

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

    /// Shows in every tab only what these words and options of `trk ls` choose.
    fn narrow(&mut self, filter: String) -> Vec<Effect> {
        self.sets(&filter);
        let query = self.query();
        if let Some(shown) = &mut self.shown {
            shown.sift(&query);
        }
        self.dialog = None;
        self.opened.clear();
        vec![self.load(false)]
    }
}
