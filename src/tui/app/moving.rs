//! Which row, card or link is chosen, and how the choice moves.
use super::{App, Effect, Item, said::Said};
use crate::{
    tui::{
        decide::Dialog,
        figures,
        keys::{Act, View, sign},
    },
    work::{By, Page, Row},
};
use std::collections::BTreeMap;

impl App {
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
    pub(super) fn rows(&self) -> Vec<&Row> {
        self.sections().into_iter().filter(|(by, _)| !by.as_ref().is_some_and(|by| self.is_folded(by))).flat_map(|(_, rows)| self.in_sight(rows)).collect()
    }

    /// What the rows are about, each with how many before it are about the same.
    pub fn items(&self) -> Vec<(Item, usize)> {
        let rows = self.bands().into_iter().flat_map(|(by, rows)| self.rows_of(by.as_ref(), &rows));
        let items: Vec<_> = match (&self.shown, self.view) {
            (None, _) => Vec::new(),
            (Some(shown), View::Figures) => {
                let areas = figures::areas(shown, self.period);
                areas.iter().flat_map(|area| &area.entries).filter_map(|entry| entry.item).collect()
            }
            (Some(shown), View::Settings) => {
                shown.settings(self.theme).into_iter().flat_map(|group| group.settings).map(|one| Item::Setting(one.place)).collect()
            }
            (Some(shown), View::Milestones) => rows.chain(shown.closed_milestones().map(|progress| Item::Milestone(progress.milestone.number))).collect(),
            (Some(shown), view) => rows.chain(shown.earlier(view).map(|_| Item::Earlier)).collect(),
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

    /// Whether the chosen row stands among what is not to be done here: what others work on, or what was closed a short time ago.
    pub(super) fn is_apart(&self) -> bool {
        matches!(self.section_here(), Some((_, Some(By::Worked | By::Closed))))
    }

    /// A new issue is in sight in each tab that has it, and otherwise it is said where it is.
    pub(super) fn choose_arrived(&mut self) {
        let Some(number) = self.arrived.filter(|number| self.shown.iter().any(|shown| shown.issues.iter().any(|issue| issue.number == *number))) else {
            return;
        };
        self.arrived = None;
        let here = self.view;
        for view in View::TABS {
            self.view = view;
            self.unfold_for(number);
            if self.items().contains(&(Item::Issue(number), 0)) {
                self.chosen[view as usize] = Some((Item::Issue(number), 0));
            }
        }
        self.view = here;
        let Some(shown) = self.shown.as_ref().filter(|_| !self.items().contains(&(Item::Issue(number), 0))) else { return };
        let name = shown.tracker.name(number);
        let is_planned = shown.issues.iter().any(|issue| issue.number == number && !shown.tracker.is_unplanned(&issue.state));
        let home = if is_planned { View::Work } else { View::Backlog };
        let hidden = self.rows().is_empty()
            || shown.list(home).is_some_and(|page| !page.sections.iter().any(|section| section.rows.iter().any(|row| row.issue.number == number)));
        self.message = Some(Said::done(if hidden && shown.searched {
            format!("{name} is stored, and your search does not show it. {} shows all", sign(Act::Clear))
        } else {
            format!("{name} is stored and chosen in {}", sign(Act::View(home)))
        }));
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
                let open = progress.iter().flat_map(|progress| &progress.open).map(|row| row.issue.number);
                open.chain(self.shown.iter().flat_map(|shown| shown.closed_in(number))).collect()
            }
            Some(Item::Issue(number)) => {
                let detail = self.detail.iter().find(|detail| detail.row.issue.number == number);
                detail.iter().flat_map(|detail| &detail.relations).filter(|one| one.issue.is_some()).map(|one| one.number).collect()
            }
            Some(Item::Figure(place)) => {
                self.shown.as_ref().and_then(|shown| figures::behind(shown, self.period, place)).map(|(_, issues)| issues).unwrap_or_default()
            }
            Some(item @ Item::Folded(_)) => self.within(item).map(|(_, issues)| issues).unwrap_or_default(),
            Some(Item::Document(place)) => self.shown.as_ref().and_then(|shown| Some(shown.named_in(shown.document(place)?))).unwrap_or_default(),
            Some(Item::Earlier | Item::Setting(_)) | None => Vec::new(),
        }
    }

    pub(super) fn link_number(&self) -> Option<u64> {
        self.links().get(self.opened.last()?.link?).copied()
    }

    /// Asks for what the page needs and the lists do not have.
    /// The first row of it in the present tab.
    pub(in crate::tui) fn choose(&mut self, item: Item) {
        self.chosen[self.view as usize] = Some((item, 0));
    }

    pub(super) fn look(&self) -> Vec<Effect> {
        match self.subject() {
            Some(Item::Issue(number)) => vec![Effect::Issue(number)],
            _ => Vec::new(),
        }
    }

    pub(super) fn link(&mut self, step: isize) {
        let count = self.links().len();
        let Some(opened) = self.opened.last_mut().filter(|_| count > 0) else { return };
        opened.link = Some(match opened.link {
            None if step > 0 => 0,
            None => count - 1,
            Some(now) => (now as isize + step).rem_euclid(count as isize) as usize,
        });
    }

    /// One row or line further. On a page it goes through the issues that are named there once there is nothing more to scroll, and from the
    /// first on where the page is a list of them.
    pub(super) fn line(&mut self, by: isize) -> Vec<Effect> {
        let is_text = self.dialog.is_none() && self.over.is_none();
        let Some(opened) = self.opened.last_mut().filter(|_| is_text) else { return self.go(by) };
        let is_list = matches!(opened.item, Item::Figure(_) | Item::Folded(_));
        let seen = opened.scroll..opened.scroll + self.height.max(1);
        let is_end = seen.end >= self.length;
        let next = match opened.link {
            Some(now) => now.checked_add_signed(by),
            None if by > 0 && (is_end || is_list) => self.named.iter().position(|line| *line >= seen.start),
            None => None,
        };
        if let Some(next) = next.filter(|next| self.named.get(*next).is_some_and(|line| is_list || seen.contains(line))) {
            opened.link = Some(next);
            return Vec::new();
        }
        // The last one stays chosen, as the last row of a list does.
        if by > 0 && is_end { Vec::new() } else { self.go(by) }
    }

    /// Moves the chosen row, or scrolls the text that has the keys.
    pub(super) fn go(&mut self, by: isize) -> Vec<Effect> {
        let moved = |now: usize, last: usize| (now as isize).saturating_add(by).clamp(0, last as isize) as usize;
        let last = self.length.saturating_sub(self.height);
        if let Some(scroll) = &mut self.over {
            *scroll = moved(*scroll, last);
            return Vec::new();
        }
        match &mut self.dialog {
            Some(Dialog::Points { own, row, .. }) => {
                *row = moved(*row, own.len().saturating_sub(1));
                return Vec::new();
            }
            Some(dialog @ (Dialog::Choose { .. } | Dialog::Check { .. } | Dialog::Keys { .. })) => {
                let last = dialog.visible().len().saturating_sub(1);
                if let Dialog::Choose { row, .. } | Dialog::Check { row, .. } | Dialog::Keys { row, .. } = dialog {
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
}
