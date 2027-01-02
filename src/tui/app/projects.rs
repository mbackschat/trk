//! Going to another project of this computer. One is open at a time: this screen is left as with the key for quitting, and another one begins.
use super::{App, Effect, Leaving, Said};
use crate::tui::{
    decide::{Choice, Dialog, Means, Pick},
    keys::{Act, sign},
};
use std::path::PathBuf;
use tui_input::Input;

/// A tracker that was used on this computer, as seen from one repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    pub key: String,
    /// What the folder is called, and in which one it lies.
    pub name: String,
    pub around: String,
    pub folder: PathBuf,
    /// Its name in the configuration there, unless that does not have it any more.
    pub tracker: Option<String>,
    /// The one that is open.
    pub is_here: bool,
}

impl App {
    pub(super) fn choose_project(&mut self) -> Vec<Effect> {
        // What is known opens at once, because whoever types on means the list and no other keys. New ones are in it the next time.
        self.wants_projects = self.projects.is_empty();
        if self.wants_projects {
            self.message = Some(Said::told("looking for the projects of this computer …".into()));
        } else {
            self.list_projects();
        }
        vec![Effect::Projects]
    }

    pub(super) fn projects_read(&mut self, read: Result<Vec<Elsewhere>, String>) {
        let wanted = std::mem::take(&mut self.wants_projects) && self.dialog.is_none() && self.over.is_none() && self.shown.is_some();
        match read {
            Ok(projects) => self.projects = projects,
            Err(why) if wanted => return self.message = Some(Said::failed(why)),
            Err(_) => return,
        }
        if wanted {
            self.list_projects();
        }
    }

    fn list_projects(&mut self) {
        self.message = None;
        if !self.projects.iter().any(|one| !one.is_here) {
            return self.message = Some(Said::no("trk has been used in no other project on this computer".into()));
        }
        let wide = self.projects.iter().map(|one| one.key.len()).max().unwrap_or_default();
        let words = |one: &Elsewhere| format!("{:wide$}  {}{}  in {}", one.key, one.name, if one.is_here { ", current" } else { "" }, one.around);
        let choices = self.projects.iter().map(|one| Choice { words: words(one), means: Means::Elsewhere(one.clone()) }).collect();
        self.asked_about.clear();
        // The first one that is another.
        let row = self.projects.iter().position(|one| !one.is_here).unwrap_or_default();
        self.dialog = Some(Dialog::Choose { what: Pick::Elsewhere, choices, narrow: Input::default(), row });
    }

    /// First it is tried whether it can be opened, because this one is closed for it.
    pub(super) fn go_to(&mut self, to: Elsewhere) -> Vec<Effect> {
        self.dialog = None;
        if to.is_here {
            self.message = Some(Said::no(format!("{} is open already", to.key)));
            return Vec::new();
        }
        self.message = Some(Said::told(format!("looking at {} …", to.key)));
        self.trying = Some(to.clone());
        vec![Effect::Try(to)]
    }

    pub(super) fn tried(&mut self, to: Elsewhere, result: Result<(), String>) -> Vec<Effect> {
        // Another key was pressed since, so that is what somebody wants now.
        if self.trying.take_if(|trying| *trying == to).is_none() {
            return Vec::new();
        }
        if let Err(why) = result {
            self.message = Some(Said::failed(format!("{} cannot be opened: {why}", to.key)));
            return Vec::new();
        }
        (self.next, self.leaving) = (Some(to), Some(Leaving::Stored));
        self.leave()
    }

    /// What comes once everything is stored, and what the key for quitting does before that.
    pub(super) fn ends_with(&self) -> (String, String) {
        let quit = sign(Act::Quit);
        match &self.next {
            Some(next) => (format!("{} opens", next.key), format!("{quit} opens it at once")),
            None => ("this closes".into(), format!("{quit} again closes it at once")),
        }
    }

    pub(super) fn keeps(&self) -> String {
        // Nobody has pressed it yet on the way to another project.
        let goal = self.next.as_ref().map_or_else(|| "again closes this".into(), |next| format!("opens {}", next.key));
        format!("{} {goal} and keeps it here", sign(Act::Quit))
    }
}
