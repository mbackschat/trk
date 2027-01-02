//! What the screen has read, and the lists of the tabs made from it.
use super::{Documents, Paper, Sections};
use crate::{
    rules::{self, Issue, SCHEDULED, Time, Tracker},
    tracker::Collected,
    tui::{
        complete,
        draw::Theme,
        keys::View,
        settings::{File, groups},
    },
    work::{By, Figures, Page, Progress, Row, Section},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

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
    /// What nobody has planned yet, in the same way.
    pub backlog: Page,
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
    /// The files with settings that hold here.
    pub files: Vec<File>,
    /// The program that opens a whole issue.
    pub editor: String,
    /// What was searched, and all issues that fit, also closed ones if they were asked for.
    pub filter: String,
    pub fits: Page,
    /// Whether something is hidden, which a sorting alone never does.
    pub searched: bool,
    /// What each tab shows of that while a search or sorting is active. Empty until it has been read.
    pub found: Option<Box<Found>>,
    /// The documents of the checkout, if they have been read, and how they are listed. Whoever reads the tracker leaves them out.
    pub documents: Option<Arc<Documents>>,
    pub shelves: Vec<(By, Vec<Paper>)>,
    /// What the list of the work is sectioned by, and that list.
    pub by: Sections,
    pub sectioned: Option<Page>,
    /// The place of each issue if the search asks for an order, and otherwise nothing.
    pub rank: BTreeMap<u64, usize>,
    /// The words of the search in small letters, without its options.
    pub words: Vec<String>,
    pub figures: Figures,
    /// Who looks at it.
    pub member: String,
    /// Why nothing could be searched with it.
    pub wrong: Option<String>,
    /// What can be written there.
    pub options: crate::tui::complete::Known,
}

/// The figures are about issues and no list of them.
static NO_ROWS: Page = Page { sections: Vec::new() };

impl Shown {
    /// What the title of the window says, for somebody who looks at another one.
    pub fn window(&self) -> String {
        match self.count(View::You).1 {
            0 => format!("trk {}", self.tracker.key),
            1 => format!("trk {} · 1 waits for you", self.tracker.key),
            n => format!("trk {} · {n} wait for you", self.tracker.key),
        }
    }

    /// What somebody has begun and not finished: it is held or waits for a person.
    pub fn begun(&self) -> Vec<&Issue> {
        let rows = [&self.claims, &self.decisions].into_iter().flat_map(|page| &page.sections).flat_map(|section| &section.rows);
        let all: BTreeMap<u64, &Issue> = rows.map(|row| (row.issue.number, &row.issue)).collect();
        rules::begun(&all.into_values().collect::<Vec<_>>())
    }

    /// The issues of a tab. None for the milestones, which have a list of their own.
    pub fn list(&self, view: View) -> Option<&Page> {
        let (decisions, claims, work, order, backlog, sprints) = match &self.found {
            Some(found) => (&found.decisions, &found.claims, &found.work, &found.order, &found.backlog, &found.sprints),
            None => (&self.decisions, &self.claims, &self.work, &self.order, &self.backlog, &self.sprints),
        };
        Some(match view {
            View::You => decisions,
            View::Agents => claims,
            View::Work => self.sectioned.as_ref().unwrap_or(work),
            View::Board => work,
            View::Order => order,
            View::Backlog => backlog,
            View::Sprint => sprints,
            View::Milestones => return None,
            View::Figures | View::Documents | View::Settings => &NO_ROWS,
        })
    }

    /// The same without the search.
    pub fn whole(&self, view: View) -> Option<&Page> {
        Some(match view {
            View::You => &self.decisions,
            View::Agents => &self.claims,
            View::Work | View::Board => &self.work,
            View::Order => &self.order,
            View::Backlog => &self.backlog,
            View::Sprint => &self.sprints,
            View::Figures | View::Documents | View::Settings => &NO_ROWS,
            View::Milestones => return None,
        })
    }

    /// The open issues without a milestone.
    pub fn loose(&self) -> &[Row] {
        self.found.as_ref().map_or(&self.loose, |found| &found.loose)
    }

    /// How many rows a tab has, and how many without the search.
    pub fn count(&self, view: View) -> (usize, usize) {
        if view == View::Documents {
            let all = self.documents.as_ref().map_or(0, |documents| documents.all.len());
            return (self.shelves.iter().map(|(_, papers)| papers.len()).sum(), all);
        }
        if view == View::Settings {
            let count = |words: &[String]| groups(&self.facts(Theme::default()), &self.files, words).iter().map(|group| group.settings.len()).sum();
            return (count(if self.searched { &self.words } else { &[] }), count(&[]));
        }
        let counts = |section: &&Section| section.by != By::Closed && (view != View::Work || self.is_planned(&section.by));
        let rows = |page: &Page| page.sections.iter().filter(counts).map(|section| section.rows.len()).sum();
        // An issue with two labels stands in two sections, and is still one. The board never has sections of its own.
        let now = self
            .list(if view == View::Work { View::Board } else { view })
            .map_or_else(|| self.schedule().map(|(_, rows)| rows.len()).sum::<usize>() + self.loose().len(), rows);
        let all = self.whole(view).map_or_else(
            || {
                let open = self.milestones.iter().filter(|progress| progress.milestone.closed.is_none());
                open.map(|progress| progress.open.len().min(SCHEDULED)).sum::<usize>() + self.loose.len()
            },
            rows,
        );
        if view == View::You {
            let proposed = self.milestones.iter().filter(|progress| progress.proposed.is_some()).count();
            return (now + self.ending().count(), all + proposed);
        }
        (now, all)
    }

    /// Keeps in every tab only what fits, or everything without a search.
    pub(super) fn sift(&mut self, filter: &str) {
        let is_read = self.filter == filter;
        // A sorting alone hides nothing.
        self.searched = !complete::with(filter, &["--sort"], &[]).is_empty();
        let searched = self.searched;
        let numbers: BTreeSet<u64> = self.fits.sections.iter().filter(|_| is_read).flat_map(|section| &section.rows).map(|row| row.issue.number).collect();
        let fitting = |rows: &[Row]| rows.iter().filter(|row| !searched || numbers.contains(&row.issue.number)).cloned().collect::<Vec<_>>();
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
        // These two are an order that people have made, so no other one is put over it.
        let ranked = |page: &Page| {
            let sections = page.sections.iter().map(|section| Section { by: section.by.clone(), rows: fitting(&section.rows) });
            Page { sections: sections.filter(|section| !section.rows.is_empty()).collect() }
        };
        // By another sorting nothing is put in order until that is known.
        self.found = (searched || is_read && !filter.is_empty()).then(|| {
            let milestones = self.milestones.iter().map(|progress| Progress { open: some(&progress.open), ..progress.clone() });
            Box::new(Found {
                decisions: part(&self.decisions),
                claims: part(&self.claims),
                // Here also closed issues can be found.
                work: part(if searched { &self.fits } else { &self.work }),
                order: ranked(&self.order),
                backlog: ranked(&self.backlog),
                sprints: part(&self.sprints),
                milestones: milestones.filter(|progress| !searched || !progress.open.is_empty()).collect(),
                loose: some(&self.loose),
            })
        });
        self.gather();
        self.shelve();
    }

    /// How many closed issues are not in sight, if the list of the work leads to them.
    pub fn earlier(&self, view: View) -> Option<usize> {
        let in_sight: usize = self.work.sections.iter().filter(|section| section.by == By::Closed).map(|section| section.rows.len()).sum();
        let all = self.issues.iter().filter(|issue| !issue.open).count();
        (view == View::Work && !self.searched).then(|| all.saturating_sub(in_sight)).filter(|count| *count > 0)
    }

    /// Whether the search has asked for closed issues too. They belong to no count of the open ones.
    pub fn finds_closed(&self) -> bool {
        let rows = self.found.iter().flat_map(|found| &found.work.sections).flat_map(|section| &section.rows);
        rows.into_iter().any(|row| !row.issue.is_open())
    }

    /// What is closed in a milestone, the last one first.
    pub fn closed_in(&self, milestone: u64) -> Vec<u64> {
        let mut closed: Vec<u64> = self.issues.iter().filter(|issue| !issue.open && issue.milestone == Some(milestone)).map(|issue| issue.number).collect();
        closed.sort_unstable_by(|a, b| b.cmp(a));
        closed
    }

    /// The milestones that wait for their end, each with who proposes it. A search is about issues and leaves them out.
    pub fn ending(&self) -> impl Iterator<Item = (&Progress, &rules::Event)> {
        let all = if self.searched { &[][..] } else { &self.milestones };
        all.iter().filter_map(|progress| Some((progress, progress.proposed.as_ref()?)))
    }

    /// The last closed one first. A search is about issues and leaves them out.
    pub fn closed_milestones(&self) -> impl Iterator<Item = &Progress> {
        let all = if self.searched { &[][..] } else { &self.milestones };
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
    pub backlog: Page,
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
    pub parent: Option<u64>,
    pub milestone: Option<u64>,
    /// By their keys.
    pub labels: BTreeSet<String>,
    pub assignee: Option<String>,
}
