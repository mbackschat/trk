//! `trk state`, `docs/specs/states.md`.
use super::{
    Exit, count,
    issues::{READ, current},
    session::Session,
};
use crate::rules::{self, Actor, Category, StateEdit, Tracker};
use clap::Args;
use serde_json::json;

const CATEGORIES: [Category; 6] = [Category::Backlog, Category::Unstarted, Category::Started, Category::Completed, Category::Canceled, Category::Duplicate];
const ACTORS: [Actor; 3] = [Actor::Nobody, Actor::Agent, Actor::Person];

#[derive(Args)]
pub struct States {
    /// An existing state, or a new one together with --category
    name: Option<String>,
    /// Add it as one of these. Decides which times and rules apply
    #[arg(long, value_parser = ["backlog", "unstarted", "started", "completed", "canceled"])]
    category: Option<String>,
    /// Who has to act on an issue in it
    #[arg(long, value_parser = ["nobody", "agent", "person"])]
    next: Option<String>,
    /// Another name. Issues keep the state, and the earlier name still finds it
    #[arg(long, value_name = "NAME")]
    rename: Option<String>,
    /// What it stands for, or '' for nothing
    #[arg(long, value_name = "TEXT")]
    description: Option<String>,
    /// Its place in lists: behind this state of the same category, or '' for the first
    #[arg(long, value_name = "NAME")]
    after: Option<String>,
    /// As #4a90e2, for programs that show it, or '' for none
    #[arg(long)]
    color: Option<String>,
    /// New issues of these begin here if nobody says a state: everybody, agents or members
    #[arg(long, value_name = "NAMES")]
    first_for: Option<String>,
    /// Who answers for what arrives in it, in turn, or '' for nobody
    #[arg(long, value_name = "NAMES")]
    who: Option<String>,
    /// Nothing further goes into it. What is in it stays
    #[arg(long, conflicts_with = "restore")]
    archive: bool,
    /// Use an archived one again
    #[arg(long)]
    restore: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

impl States {
    fn edit(&self) -> StateEdit {
        let named = |wanted: &Option<String>| wanted.clone();
        StateEdit {
            category: named(&self.category).and_then(|word| CATEGORIES.into_iter().find(|c| rules::category_word(*c) == word)),
            actor: named(&self.next).and_then(|word| ACTORS.into_iter().find(|a| rules::actor_word(*a) == word)),
            rename: self.rename.clone(),
            description: self.description.clone(),
            after: self.after.clone(),
            archived: (self.archive || self.restore).then_some(self.archive),
            color: self.color.clone(),
            arrivals: self.first_for.as_deref().map(|names| if names.eq_ignore_ascii_case("everybody") { Vec::new() } else { list(names) }),
            deciders: self.who.as_deref().map(list),
        }
    }

    pub fn run(&self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let mut age = String::new();
        let edit = self.edit();
        let tracker = match &self.name {
            Some(_) if edit == StateEdit::default() => return Err(Exit::usage("say what to change, such as --rename, or see all with trk state")),
            Some(name) => s.change(|copy, context| rules::edit_state(copy, context, name, &edit), |_| "states".into())?,
            None if edit != StateEdit::default() => return Err(Exit::usage("name the state")),
            None => {
                age = s.refresh(READ)?;
                s.tracker()?
            }
        };
        let open = s.copy_open()?;
        let next = |key: &str| tracker.next_decider(key, open.iter());
        let there = |key: &str| open.iter().filter(|issue| issue.state == key).count();
        if self.json {
            current(&age)?;
            let row = |state: &rules::State| {
                let info = tracker.state_info(&state.key).cloned().unwrap_or_default();
                json!({
                    "key": state.key, "name": state.name, "category": state.category, "next": state.actor, "open_issues": there(&state.key),
                    "description": info.description, "former": info.former, "archived": info.archived, "color": info.color, "who": info.deciders, "next_in_turn": next(&state.key),
                    "first_for": first_for(&tracker, &state.key),
                })
            };
            return Ok(json!(tracker.states.iter().map(row).collect::<Vec<_>>()).to_string());
        }
        let line = |state: &rules::State| line(&tracker, state, there(&state.key), next(&state.key));
        let Some(name) = &self.name else { return Ok(age + &tracker.states.iter().map(line).collect::<String>()) };
        let name = self.rename.as_ref().unwrap_or(name);
        let key = rules::state_key(&tracker, name)?;
        Ok(tracker.state(&key).map(line).unwrap_or_default())
    }
}

fn list(names: &str) -> Vec<String> {
    names.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

/// Whose issues begin there. If only those of some begin elsewhere, the others still do so in Backlog.
fn first_for(tracker: &Tracker, key: &str) -> Option<String> {
    match tracker.arrivals() {
        Some(arrivals) if arrivals.state == key => Some(if arrivals.from.is_empty() { "everybody".into() } else { arrivals.from.join(" and ") }),
        Some(arrivals) => (key == "backlog" && !arrivals.from.is_empty()).then(|| "others".into()),
        None => (key == "backlog").then(|| "everybody".into()),
    }
}

fn line(tracker: &Tracker, state: &rules::State, open: usize, next: Option<String>) -> String {
    let info = tracker.state_info(&state.key).cloned().unwrap_or_default();
    let mut facts = vec![rules::category_word(state.category).to_owned()];
    facts.extend((state.actor != Actor::Nobody).then(|| format!("waits for {}", rules::actor_word(state.actor))));
    facts.extend((open > 0).then(|| count(open, "issue")));
    facts.extend(first_for(tracker, &state.key).map(|who| format!("new issues of {who} begin here")));
    facts.extend(next.map(|next| match info.deciders.as_slice() {
        [only] => format!("{only} decides"),
        several => format!("decided in turn by {}, next {next}", several.join(" and ")),
    }));
    facts.extend(info.archived.then(|| "archived".to_owned()));
    let text = if info.description.is_empty() { String::new() } else { format!(". {}", info.description) };
    format!("{}  {}{text}\n", state.name, facts.join(", "))
}
