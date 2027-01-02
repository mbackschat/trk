//! Where the screen begins, and what it remembers of how somebody has left it.
use super::{
    app::{App, Item, Opened, Said, Sections},
    complete,
    keys::View,
};

/// What holds for all searches and until somebody changes it, so that it is remembered for the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stand {
    pub view: View,
    pub by: Sections,
    /// As `--sort` takes it.
    pub sort: Option<String>,
}

impl Default for Stand {
    fn default() -> Self {
        Self { view: View::You, by: Sections::default(), sort: None }
    }
}

/// What somebody has asked for when they started it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    pub stand: Stand,
    pub filter: String,
    /// An issue or a milestone that is opened over its list.
    pub open: Option<Item>,
    /// It follows the screen of another project, and this is what that has left to say.
    pub after: Option<String>,
}

const SORT: &[&str] = &["--sort"];

impl App {
    /// Before anything is read.
    pub fn begin(&mut self, start: Start) {
        self.message = start.after.filter(|said| !said.is_empty()).map(Said::told);
        (self.view, self.by, self.sort) = (start.stand.view, start.stand.by, start.stand.sort);
        self.sets(&start.filter);
        if let Some(item) = start.open {
            self.choose(item);
            self.opened = vec![Opened::of(item)];
        }
    }

    pub fn stand(&self) -> Stand {
        Stand { view: self.view, by: self.by, sort: self.sort.clone() }
    }

    /// What `trk ls` is asked: the search together with the sorting, which goes on when the search ends.
    pub fn query(&self) -> String {
        match &self.sort {
            // Somebody is just typing another one.
            Some(sort) if complete::values(&self.filter, SORT).is_empty() => {
                // Before the search, whose last option may still lack its value.
                let sort = complete::with("", SORT, std::slice::from_ref(sort));
                if self.filter.is_empty() { sort } else { format!("{sort} {}", self.filter) }
            }
            _ => self.filter.clone(),
        }
    }

    /// A sorting hides nothing, so it is no part of the search that `Esc` ends.
    pub(super) fn sets(&mut self, filter: &str) {
        // What another search finds is in sight again.
        self.families.retain(|(_, searched, _)| !searched);
        let sorted = complete::values(filter, SORT);
        if !sorted.is_empty() {
            self.sort = Some(sorted.join(","));
        }
        self.filter = complete::with(filter, SORT, &[]);
    }
}
