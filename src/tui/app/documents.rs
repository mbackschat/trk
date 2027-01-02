//! The documents of the checkout: read and searched in a tab of their own, and decided there (UI-51).
use super::{App, Effect, Item, Opened, Shown, said::Said, sign};
use crate::{
    rules::Waits,
    tui::{
        decide::{Choice, Dialog, Means, Order, Pick},
        draw::Stage,
        keys::{Act, View},
    },
    work::By,
};
use std::sync::Arc;

pub const PROPOSED: &str = "Proposed";
const ACCEPTED: &str = "Accepted";
const REJECTED: &str = "Rejected";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    pub path: String,
    pub title: String,
    /// How far it is, in its own words. Empty if it says nothing about that.
    pub status: String,
    pub text: String,
    /// Where the text for people begins.
    pub body: usize,
    /// The same in small letters, to be searched.
    pub small: String,
    /// It is longer than what is shown.
    pub is_cut: bool,
    /// The issues that it names.
    pub issues: Vec<u64>,
    /// What it says has taken its place.
    pub successor: Option<String>,
    /// Others with the same number.
    pub twins: Vec<String>,
    /// Others do not have it so yet.
    pub uncommitted: bool,
    /// Its place among all that were ever seen here, which stays the same.
    pub place: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Documents {
    pub all: Vec<Document>,
    /// So many more were not read.
    pub left: usize,
}

/// One that is listed: its place among the present ones, and the line in which a search has found it if its name does not say that.
pub type Paper = (usize, Option<String>);

/// What the word of a document means. None for one that only its project knows.
pub fn stage(status: &str) -> Option<Stage> {
    match status.to_lowercase().as_str() {
        "proposed" | "draft" | "open" | "under discussion" | "in review" => Some(Stage::Person),
        "accepted" | "approved" | "decided" | "implemented" | "final" => Some(Stage::Done),
        "rejected" | "declined" | "withdrawn" | "superseded" | "deprecated" | "obsolete" => Some(Stage::Dropped),
        _ => None,
    }
}

impl Documents {
    /// What fits these words, as they are listed: decisions that wait first, then the others that say how far they are, then the rest by folder.
    fn shelves(&self, words: &[String]) -> Vec<(By, Vec<Paper>)> {
        let mut shelves: Vec<(By, Vec<Paper>)> = Vec::new();
        for (at, one) in self.all.iter().enumerate() {
            let name = format!("{} {}", one.title, one.path).to_lowercase();
            let is_named = |word: &String| name.contains(word.as_str());
            if !words.iter().all(|word| is_named(word) || one.small.contains(word.as_str())) {
                continue;
            }
            let hidden = words.iter().find(|word| !is_named(word));
            let line = hidden.and_then(|word| one.text.lines().find(|line| line.to_lowercase().contains(word.as_str()))).map(|line| line.trim().to_owned());
            let by = if one.status.is_empty() {
                By::Folder(one.path.rsplit_once('/').map_or("", |(folder, _)| folder).to_owned())
            } else {
                By::Status(one.status.clone())
            };
            match shelves.iter_mut().find(|(known, _)| *known == by) {
                Some((_, papers)) => papers.push((at, line)),
                None => shelves.push((by, vec![(at, line)])),
            }
        }
        shelves.sort_by_cached_key(|(by, _)| match by {
            By::Status(status) => match stage(status) {
                Some(Stage::Person) => (0, status.clone()),
                None => (1, status.clone()),
                Some(Stage::Done) => (2, status.clone()),
                Some(_) => (3, status.clone()),
            },
            By::Folder(folder) => (4, folder.clone()),
            _ => (5, String::new()),
        });
        shelves
    }
}

impl Shown {
    /// The documents that fit the words of the search. Its options are about issues and leave them alone.
    pub(super) fn shelve(&mut self) {
        let words = if self.searched { self.words.as_slice() } else { &[] };
        self.shelves = self.documents.as_ref().map(|documents| documents.shelves(words)).unwrap_or_default();
    }

    pub fn document(&self, place: usize) -> Option<&Document> {
        self.documents.as_ref()?.all.iter().find(|one| one.place == place)
    }

    /// The issues that a document names and that there are. Most name a few, and a long list of them says nothing.
    pub fn named_in(&self, document: &Document) -> Vec<u64> {
        const MOST: usize = 30;
        document.issues.iter().copied().filter(|number| self.issues.iter().any(|known| known.number == *number)).take(MOST).collect()
    }
}

impl App {
    /// Asks for the documents, unless that is under way.
    pub(super) fn wants_documents(&mut self) -> Option<Effect> {
        (!std::mem::replace(&mut self.listing, true)).then_some(Effect::Documents)
    }

    /// They are read when somebody looks at them or searches, because that takes processes.
    pub(super) fn needs_documents(&mut self) -> Option<Effect> {
        let searched = self.documents.is_none() && self.shown.as_ref().is_some_and(|shown| shown.searched);
        if self.view == View::Documents || searched { self.wants_documents() } else { None }
    }

    pub(super) fn documents_read(&mut self, read: Result<Documents, String>) {
        self.listing = false;
        let mut read = match read {
            Ok(read) => read,
            Err(why) => {
                // Only whoever looks at them has to know.
                if self.view == View::Documents {
                    self.message = Some(Said::failed(why));
                }
                self.documents.get_or_insert_default();
                self.arrange();
                return;
            }
        };
        for one in &mut read.all {
            one.place = self.paths.iter().position(|path| *path == one.path).unwrap_or_else(|| {
                self.paths.push(one.path.clone());
                self.paths.len() - 1
            });
        }
        let row = self.row();
        self.documents = Some(Arc::new(read));
        self.arrange();
        let items = self.items();
        if self.view == View::Documents && !items.iter().any(|item| Some(*item) == self.chosen[self.view as usize]) {
            self.chosen[self.view as usize] = items.get(row.min(items.len().saturating_sub(1))).copied();
        }
    }

    /// The document of the page or the chosen row.
    fn document_here(&self) -> Option<&Document> {
        let Some(Item::Document(place)) = self.subject() else { return None };
        self.shown.as_ref()?.document(place)
    }

    /// The path of the proposal that the chosen row of the first tab asks about.
    fn proposed_here(&self) -> Option<String> {
        let waits = self.view == View::You && self.opened.is_empty() && self.selected.is_empty();
        let asks = self.about().filter(|_| waits)?.asks.as_ref()?;
        (asks.kind == Waits::Document).then(|| asks.name.clone())
    }

    /// Whether this key decides about a document here.
    pub(super) fn decides_document(&self) -> bool {
        self.proposed_here().is_some() || self.document_here().is_some_and(|one| !one.status.is_empty())
    }

    pub(super) fn is_on_document(&self) -> bool {
        matches!(self.subject(), Some(Item::Document(_)))
    }

    /// If the key is for the chosen document, this has done it.
    pub(super) fn on_document(&mut self, act: Act) -> Option<Vec<Effect>> {
        let to = match act {
            Act::Accept => Some(ACCEPTED),
            Act::SendBack => Some(REJECTED),
            _ => None,
        };
        if let Some((to, path)) = to.and_then(|to| Some((to, self.proposed_here()?))) {
            return Some(self.run(Order::Status { path, was: PROPOSED.into(), to: to.into() }));
        }
        let one = self.document_here()?;
        let (path, was) = (one.path.clone(), one.status.clone());
        Some(match act {
            Act::Accept | Act::SendBack | Act::Sort if was.is_empty() => {
                self.message = Some(Said::no(format!("{path} has no line Status, so there is nothing to decide about it")));
                Vec::new()
            }
            Act::Accept | Act::SendBack => {
                let to = to.expect("both have one");
                if let Some(next) = &one.successor {
                    self.message = Some(Said::no(format!("{next} has taken the place of this one, so only that can be decided")));
                    Vec::new()
                } else if was == to {
                    self.message = Some(Said::no(format!("it says {was} already. {} gives it another status", sign(Act::Sort))));
                    Vec::new()
                } else {
                    self.run(Order::Status { path, was, to: to.into() })
                }
            }
            Act::Sort => {
                let mut words: Vec<String> = [PROPOSED, ACCEPTED, REJECTED].map(str::to_owned).into();
                // Those that this project uses as well.
                let others = self.documents.iter().flat_map(|documents| &documents.all).map(|one| &one.status).filter(|status| !status.is_empty());
                others.for_each(|status| {
                    if !words.contains(status) {
                        words.push(status.clone())
                    }
                });
                words.retain(|word| *word != was);
                let means = |to: &String| Means::Status { path: path.clone(), was: was.clone(), to: to.clone() };
                self.asked_about.clear();
                self.dialog = Some(Dialog::choose(Pick::Status, words.iter().map(|to| Choice { words: to.clone(), means: means(to) }).collect()));
                Vec::new()
            }
            Act::Edit | Act::Editor => vec![Effect::EditDocument(path)],
            Act::Copy => {
                let texts = [path.clone(), format!("trk ls --link {path} --all")];
                let choices = texts.map(|text| Choice { words: text.clone(), means: Means::Copy(text) });
                self.asked_about.clear();
                self.dialog = Some(Dialog::choose(Pick::Copy, choices.into()));
                Vec::new()
            }
            Act::Open if self.opened.is_empty() => {
                let item = self.subject()?;
                // A search is about a passage of it, so that is where somebody wants to read.
                let seeks = self.shown.as_ref().is_some_and(|shown| shown.searched && !shown.words.is_empty());
                self.opened.push(Opened { seeks, ..Opened::of(item) });
                Vec::new()
            }
            _ => return None,
        })
    }
}
