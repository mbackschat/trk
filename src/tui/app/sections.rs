//! What belongs together in a list, and sections that are folded to one line (UI-48).
use super::{App, Effect, Item, Known, Shown, said::Said, sign};
use crate::{
    rules::Issue,
    tui::{
        decide::{Choice, Dialog, Means, Pick},
        draw::Stage,
        keys::{Act, View},
        row,
    },
    work::{By, Page, Row, Section},
};

/// What the list of the work is sectioned by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sections {
    #[default]
    State,
    Milestone,
    Label,
    Assignee,
    Parent,
}

impl Sections {
    pub const ALL: [Self; 5] = [Self::State, Self::Milestone, Self::Label, Self::Assignee, Self::Parent];

    pub fn name(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Milestone => "Milestone",
            Self::Label => "Label",
            Self::Assignee => "Assignee",
            Self::Parent => "Parent",
        }
    }

    /// Several for an issue with several labels, which is looked for under each of them.
    fn of(self, issue: &Issue) -> Vec<By> {
        match self {
            Self::State => vec![By::State(issue.state.clone())],
            Self::Milestone => vec![By::Milestone(issue.milestone)],
            Self::Label if issue.labels.is_empty() => vec![By::Label(None)],
            Self::Label => issue.labels.iter().map(|key| By::Label(Some(key.clone()))).collect(),
            Self::Assignee => vec![By::Assignee(issue.assignee.clone())],
            Self::Parent => vec![By::Parent(issue.parent)],
        }
    }
}

impl Shown {
    /// The list of the work in the sections that were chosen. What was closed a short time ago stays at its end.
    pub(super) fn gather(&mut self) {
        let page = self.found.as_ref().map_or(&self.work, |found| &found.work);
        // What nobody has planned has a tab of its own. The board has a column for it all the same, out of which it can be carried.
        if self.by == Sections::State {
            self.sectioned = Some(Page { sections: page.sections.iter().filter(|section| self.is_planned(&section.by)).cloned().collect() });
            return;
        }
        let (closed, others): (Vec<&Section>, Vec<&Section>) = page.sections.iter().partition(|section| section.by == By::Closed);
        let mut sections: Vec<Section> = Vec::new();
        for row in others.into_iter().filter(|section| self.is_planned(&section.by)).flat_map(|section| &section.rows) {
            for by in self.by.of(&row.issue) {
                match sections.iter_mut().find(|section| section.by == by) {
                    Some(section) => section.rows.push(row.clone()),
                    None => sections.push(Section { by, rows: vec![row.clone()] }),
                }
            }
        }
        for section in sections.iter_mut().filter(|_| self.found.is_some()) {
            section.rows.sort_by_key(|row| self.rank.get(&row.issue.number));
        }
        // What belongs to none comes last.
        sections.sort_by_cached_key(|section| match &section.by {
            By::Milestone(Some(number)) => (false, self.tracker.milestones.iter().position(|one| one.number == *number).unwrap_or(usize::MAX), String::new()),
            By::Label(Some(key)) => (false, 0, self.tracker.label_name(key).to_lowercase()),
            By::Assignee(Some(name)) => (false, 0, name.to_lowercase()),
            By::Parent(Some(number)) => (false, usize::try_from(*number).unwrap_or(usize::MAX), String::new()),
            _ => (true, 0, String::new()),
        });
        sections.extend(closed.into_iter().cloned());
        self.sectioned = Some(Page { sections });
    }

    /// Whether the issues of this state belong into the list of the work.
    pub(super) fn is_planned(&self, by: &By) -> bool {
        !matches!(by, By::State(key) if self.tracker.is_unplanned(key))
    }

    /// How much of a section is done, and how much there is without what was dropped. None for a section of which that would say nothing.
    pub fn progress(&self, by: &By) -> Option<(usize, usize)> {
        if let By::Milestone(Some(number)) = by {
            return self.milestones.iter().find(|one| one.milestone.number == *number).map(|one| (one.done, one.all));
        }
        let belongs: Box<dyn Fn(&&Known) -> bool> = match by {
            By::Milestone(place) => Box::new(move |issue| issue.milestone == *place),
            By::Label(None) => Box::new(|issue| issue.labels.is_empty()),
            By::Label(Some(key)) => Box::new(move |issue| issue.labels.contains(key)),
            By::Assignee(name) => Box::new(move |issue| issue.assignee == *name),
            By::Parent(parent) => Box::new(move |issue| issue.parent == *parent),
            _ => return None,
        };
        // A milestone and a parent have all their parts. Otherwise the numbers are about what is listed.
        let counts = |issue: &&Known| matches!(by, By::Parent(Some(_))) || !self.tracker.is_unplanned(&issue.state);
        let belongs = |issue: &&Known| belongs(issue) && counts(issue);
        let done = self.issues.iter().filter(&belongs).filter(|issue| Stage::of_state(&self.tracker, &issue.state) == Stage::Done).count();
        Some((done, done + self.issues.iter().filter(&belongs).filter(|issue| issue.open).count()))
    }
}

/// A section of a tab, and whether it is folded.
pub type Fold = (View, By, bool);

/// A parent whose parts are folded: on which tab, and whether among what was searched.
pub type Family = (View, bool, u64);

/// What is open around the chosen row, the nearest first.
pub(super) enum Around {
    Parts {
        of: u64,
    },
    /// How many rows above the chosen one it stands.
    Parent {
        of: u64,
        above: usize,
    },
    Section(By),
}

/// A row that is in sight, and how it stands among its family.
pub struct Kin<'a> {
    pub row: &'a Row,
    /// How far below the parent that stands above it.
    pub depth: usize,
    /// Whether its parts are folded. None if none stands below it, or if this list does not fold them.
    pub folded: Option<bool>,
    /// How many stand below it, also those of its parts.
    pub parts: usize,
}

/// A part of the present list: what its rows have in common, and these.
pub type Band<'a> = (Option<By>, Vec<&'a Row>);

/// The same with what its rows are about.
type Items = (Option<By>, Vec<Item>);

impl App {
    /// All parts of the present list, also folded ones with their rows.
    pub fn sections(&self) -> Vec<Band<'_>> {
        let Some(shown) = &self.shown else { return Vec::new() };
        match self.page() {
            // A search is about what waits. Otherwise what the others do and have done stands below it.
            Some(page) if self.view == View::You => {
                let waiting: Vec<&Row> = page.sections.iter().flat_map(|section| &section.rows).collect();
                let mut all = Vec::new();
                if !waiting.is_empty() || shown.ending().next().is_some() {
                    all.push((Some(By::Waiting), waiting));
                }
                if !shown.searched {
                    let closed = shown.work.sections.iter().filter(|section| section.by == By::Closed);
                    let lately = [(By::Worked, shown.claims.sections.iter().collect::<Vec<_>>()), (By::Closed, closed.collect())];
                    let lately = lately.map(|(by, sections)| (Some(by), sections.into_iter().flat_map(|section| &section.rows).collect::<Vec<_>>()));
                    all.extend(lately.into_iter().filter(|(_, rows)| !rows.is_empty()));
                }
                all
            }
            Some(page) => {
                page.sections.iter().map(|section| (Some(section.by.clone()).filter(|by| *by != By::Nothing), section.rows.iter().collect())).collect()
            }
            None => {
                let milestones = shown.schedule().map(|(progress, rows)| (Some(By::Milestone(Some(progress.milestone.number))), rows.iter().collect()));
                let loose: Option<Band> = (!shown.loose().is_empty()).then(|| (Some(By::Milestone(None)), shown.loose().iter().collect()));
                milestones.chain(loose).collect()
            }
        }
    }

    /// The same for every tab. Documents are no issues, and have no rows with what can be done about one.
    pub(super) fn bands(&self) -> Vec<Items> {
        if let (View::Documents, Some(shown)) = (self.view, &self.shown) {
            let place = |at: usize| shown.documents.as_ref().and_then(|documents| documents.all.get(at)).map(|one| Item::Document(one.place));
            return shown.shelves.iter().map(|(by, papers)| (Some(by.clone()), papers.iter().filter_map(|(at, _)| place(*at)).collect())).collect();
        }
        let items = |rows| self.in_sight(rows).iter().map(|row| Item::Issue(row.issue.number)).collect::<Vec<_>>();
        let mut bands: Vec<Items> = self.sections().into_iter().map(|(by, rows)| (by, items(rows))).collect();
        // A milestone that waits for its end is no issue, and waits for a person all the same.
        if let (Some((Some(By::Waiting), waiting)), Some(shown)) = (bands.first_mut(), &self.shown) {
            waiting.extend(shown.ending().map(|(progress, _)| Item::Milestone(progress.milestone.number)));
        }
        bands
    }

    /// Which parents are folded here. What a search finds is in sight, until somebody folds it there.
    fn family_of(&self, number: u64) -> Family {
        (self.view, self.shown.as_ref().is_some_and(|shown| shown.searched), number)
    }

    /// The rows of a section without those below a folded parent, each with its place in its family.
    pub fn family<'a>(&self, rows: &[&'a Row]) -> Vec<Kin<'a>> {
        // The others are in an order that says something, or have a parent in each row anyway.
        let folds = matches!(self.view, View::Work | View::Backlog | View::Sprint);
        let depths = row::depths(rows.iter().copied());
        let (mut kin, mut at) = (Vec::new(), 0);
        while at < rows.len() {
            let parts = depths[at + 1..].iter().take_while(|depth| **depth > depths[at]).count();
            let folded = (folds && parts > 0).then(|| self.families.contains(&self.family_of(rows[at].issue.number)));
            kin.push(Kin { row: rows[at], depth: depths[at], folded, parts });
            at += if folded == Some(true) { parts + 1 } else { 1 };
        }
        kin
    }

    pub(super) fn in_sight<'a>(&self, rows: Vec<&'a Row>) -> Vec<&'a Row> {
        // This is asked for with every key, and most often nothing is folded.
        if self.families.is_empty() { rows } else { self.family(&rows).into_iter().map(|kin| kin.row).collect() }
    }

    /// The chosen issue, if it has parts below it that can be folded.
    pub(super) fn parent_here(&self) -> Option<u64> {
        let Some(Item::Issue(number)) = self.subject() else { return None };
        let (place, _) = self.section_here()?;
        let sections = self.sections();
        let family = self.family(&sections.get(place)?.1);
        family.iter().any(|kin| kin.row.issue.number == number && kin.folded.is_some()).then_some(number)
    }

    /// Folds the parts of an issue, or opens them.
    pub(super) fn fold_family(&mut self, number: u64) -> Vec<Effect> {
        let one = self.family_of(number);
        match self.families.iter().position(|other| *other == one) {
            Some(at) => drop(self.families.remove(at)),
            None => self.families.push(one),
        }
        self.look()
    }

    /// Each tab has its own, so that none changes another one.
    pub fn is_folded(&self, by: &By) -> bool {
        self.folds.iter().any(|(view, one, folded)| *folded && *view == self.view && one == by)
    }

    /// What a folded section is called among the rows. A milestone has a row of its own anyway.
    pub(super) fn folded(&self, by: &By) -> Option<Item> {
        match by {
            By::Milestone(Some(number)) if self.view == View::Milestones => Some(Item::Milestone(*number)),
            _ => self.folds.iter().position(|(view, one, _)| *view == self.view && one == by).map(Item::Folded),
        }
    }

    pub(in crate::tui) fn section_of(&self, item: Item) -> Option<&By> {
        let Item::Folded(place) = item else { return None };
        self.folds.get(place).map(|(_, by, _)| by)
    }

    /// The issues of a folded section.
    pub fn within(&self, item: Item) -> Option<(By, Vec<u64>)> {
        let by = self.section_of(item)?;
        let rows = self.sections().into_iter().find(|(one, _)| one.as_ref() == Some(by)).map(|(_, rows)| rows).unwrap_or_default();
        Some((by.clone(), rows.iter().map(|row| row.issue.number).collect()))
    }

    /// The section that the chosen row is in, by its place.
    pub(super) fn section_here(&self) -> Option<(usize, Option<By>)> {
        let chosen = self.row();
        let mut from = 0;
        for (place, (by, rows)) in self.bands().into_iter().enumerate() {
            let own = self.rows_of(by.as_ref(), &rows).len();
            if (from..from + own).contains(&chosen) {
                return Some((place, by.filter(|_| !rows.is_empty())));
            }
            from += own;
        }
        None
    }

    /// The rows of a part as they are in sight.
    pub(super) fn rows_of(&self, by: Option<&By>, rows: &[Item]) -> Vec<Item> {
        let head = by.and_then(|by| self.folded(by)).filter(|item| matches!(item, Item::Milestone(_)));
        match by.filter(|by| !rows.is_empty() && self.is_folded(by)) {
            Some(by) => self.folded(by).into_iter().collect(),
            None => head.into_iter().chain(rows.iter().copied()).collect(),
        }
    }

    /// Folds a section, or opens it. What was chosen in it goes with it.
    pub(super) fn fold(&mut self, by: &By) -> Vec<Effect> {
        self.set_folded(by, !self.is_folded(by));
        self.stay_with(by)
    }

    fn set_folded(&mut self, by: &By, now: bool) {
        match self.folds.iter_mut().find(|(view, one, _)| *view == self.view && one == by) {
            Some((.., folded)) => *folded = now,
            None => self.folds.push((self.view, by.clone(), now)),
        }
    }

    /// Chooses the first row of a section, which is the section itself if it is folded.
    fn stay_with(&mut self, by: &By) -> Vec<Effect> {
        let mut from = 0;
        for (one, rows) in self.bands() {
            if one.as_ref() == Some(by) {
                break;
            }
            from += self.rows_of(one.as_ref(), &rows).len();
        }
        self.chosen[self.view as usize] = self.items().get(from).copied();
        self.look()
    }

    /// The same with a key: the parts of the chosen row if it has any, and otherwise its section.
    pub(super) fn fold_here(&mut self) -> Vec<Effect> {
        if self.is_side_by_side() {
            return Vec::new();
        }
        if let Some(number) = self.parent_here() {
            return self.fold_family(number);
        }
        match self.section_here().and_then(|(_, by)| by) {
            Some(by) => self.fold(&by),
            None => {
                self.message = Some(Said::no("there are no issues here to fold".into()));
                Vec::new()
            }
        }
    }

    /// What the left arrow folds: the nearest thing around the chosen row that is open.
    pub(super) fn around(&self) -> Option<Around> {
        if self.view == View::Board {
            return None;
        }
        if let Some(number) = self.parent_here().filter(|number| !self.families.contains(&self.family_of(*number))) {
            return Some(Around::Parts { of: number });
        }
        let (place, by) = self.section_here()?;
        if let Some(Item::Issue(number)) = self.subject() {
            let sections = self.sections();
            let family = self.family(&sections.get(place)?.1);
            let at = family.iter().position(|kin| kin.row.issue.number == number)?;
            if let Some(up) = (0..at).rev().find(|up| family[*up].folded.is_some() && family[*up].depth < family[at].depth) {
                return Some(Around::Parent { of: family[up].row.issue.number, above: at - up });
            }
        }
        by.filter(|by| !self.is_folded(by)).map(Around::Section)
    }

    pub(super) fn fold_around(&mut self) -> Vec<Effect> {
        match self.around() {
            Some(Around::Parts { of }) => self.fold_family(of),
            Some(Around::Parent { of, above }) => {
                let row = self.row().saturating_sub(above);
                self.chosen[self.view as usize] = self.items().get(row).copied();
                self.fold_family(of)
            }
            Some(Around::Section(by)) => self.fold(&by),
            None => Vec::new(),
        }
    }

    /// The way back from the left arrow. Where nothing is folded it opens the page, which the same arrow closes.
    pub(super) fn unfold_or_open(&mut self) -> Vec<Effect> {
        if let Some(number) = self.parent_here().filter(|number| self.families.contains(&self.family_of(*number))) {
            return self.fold_family(number);
        }
        match self.section_here().and_then(|(_, by)| by).filter(|by| self.is_folded(by)) {
            Some(by) => self.fold(&by),
            None => self.press(Act::Open),
        }
    }

    /// A column would stay as wide as before and only hide what is in it.
    fn is_side_by_side(&mut self) -> bool {
        let is_board = self.view == View::Board;
        if is_board {
            self.message = Some(Said::no(format!("columns cannot be folded. {} lists the same issues in sections", sign(Act::View(View::Work)))));
        }
        is_board
    }

    /// Folds all sections if one is open, for a look at how far each of them is, and otherwise opens all.
    pub(super) fn fold_all(&mut self) -> Vec<Effect> {
        if self.is_side_by_side() {
            return Vec::new();
        }
        let here = self.section_here().and_then(|(_, by)| by);
        let all: Vec<By> = self.bands().into_iter().filter(|(_, rows)| !rows.is_empty()).filter_map(|(by, _)| by).collect();
        let Some(first) = all.first().cloned() else { return self.fold_here() };
        let is_open = all.iter().any(|by| !self.is_folded(by));
        all.iter().for_each(|by| self.set_folded(by, is_open));
        self.stay_with(&here.unwrap_or(first))
    }

    /// An issue that has just arrived is not hidden.
    pub(super) fn unfold_for(&mut self, number: u64) {
        let by = self.sections().into_iter().find(|(_, rows)| rows.iter().any(|row| row.issue.number == number)).and_then(|(by, _)| by);
        if let Some(by) = by.filter(|by| self.is_folded(by)) {
            self.set_folded(&by, false);
        }
        let mut next = Some(number);
        while let Some(parent) = next.and_then(|number| self.shown.as_ref()?.issues.iter().find(|one| one.number == number)?.parent) {
            let one = self.family_of(parent);
            self.families.retain(|other| *other != one);
            next = Some(parent);
        }
    }

    pub(super) fn choose_sections(&mut self) -> Vec<Effect> {
        if self.view != View::Work {
            self.message = Some(Said::no(format!("only the list of {} can be sectioned in another way", sign(Act::View(View::Work)))));
            return Vec::new();
        }
        let choices = Sections::ALL.into_iter().map(|section| Choice { words: section.name().into(), means: Means::Sections(section) }).collect();
        let row = Sections::ALL.iter().position(|section| *section == self.by).unwrap_or_default();
        self.dialog = Some(Dialog::Choose { what: Pick::Sections, choices, narrow: tui_input::Input::default(), row });
        self.asked_about.clear();
        Vec::new()
    }

    pub(super) fn list_by(&mut self, by: Sections) -> Vec<Effect> {
        (self.by, self.dialog) = (by, None);
        if let Some(shown) = &mut self.shown {
            shown.by = by;
            shown.gather();
        }
        // The chosen issue stays chosen, and is in sight wherever it stands now.
        if let Some(Item::Issue(number)) = self.subject() {
            self.unfold_for(number);
        }
        self.tops.borrow_mut().retain(|(view, _), _| *view != self.view as usize);
        self.look()
    }

    /// From a number in the line of the project to what it counts.
    pub(super) fn show_found(&mut self, filter: String) -> Vec<Effect> {
        self.view = View::Work;
        self.selected.clear();
        self.narrow(filter)
    }

    pub(super) fn show_milestone(&mut self, number: u64) -> Vec<Effect> {
        self.view = View::Milestones;
        self.selected.clear();
        self.chosen[self.view as usize] = Some((Item::Milestone(number), 0));
        self.look()
    }
}
