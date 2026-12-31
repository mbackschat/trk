//! The states of a project beside the usual ones, and where new issues begin, `docs/specs/states.md`.
use super::{Actor, Category, Context, Decision, End, Issue, State, Tracker, View, decide, labels, records::state, refuse, work::Work};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// What people have decided about a state. The key, the category and the actor never change, because issues, times and claims depend on them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StateInfo {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// They still find it and belong to nobody else.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub former: BTreeSet<String>,
    /// As `#rrggbb`, for programs that show colors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// Who answers for what arrives here, in turn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub deciders: Vec<String>,
}

/// Where a new issue begins if nobody says a state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrivals {
    pub state: String,
    /// Only issues of these members, or of all agents. Those of others begin in Backlog. Empty means everybody.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<String>,
}

/// Stands for the agents of all members.
const AGENTS: &str = "agents";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StateEdit {
    pub category: Option<Category>,
    pub actor: Option<Actor>,
    pub rename: Option<String>,
    pub description: Option<String>,
    /// Behind this state of the same category. An empty name puts it first.
    pub after: Option<String>,
    pub archived: Option<bool>,
    pub color: Option<String>,
    /// Whose new issues begin here. Empty means everybody.
    pub arrivals: Option<Vec<String>>,
    pub deciders: Option<Vec<String>>,
}

/// Words with a meaning of their own where a state can be named.
const RESERVED: [&str; 5] = ["none", "any", "open", "closed", "all"];

pub fn category_word(category: Category) -> &'static str {
    match category {
        Category::Backlog => "backlog",
        Category::Unstarted => "unstarted",
        Category::Started => "started",
        Category::Completed => "completed",
        Category::Canceled => "canceled",
        Category::Duplicate => "duplicate",
    }
}

pub fn actor_word(actor: Actor) -> &'static str {
    match actor {
        Actor::Nobody => "nobody",
        Actor::Agent => "agent",
        Actor::Person => "person",
    }
}

/// Who can have to act next in a state that a project adds. The first one is meant if nobody says it. A started state for agents would wait for
/// ever, because a claim always leads to In Progress.
fn actors(category: Category) -> &'static [Actor] {
    match category {
        Category::Backlog => &[Actor::Nobody, Actor::Person],
        Category::Unstarted => &[Actor::Agent, Actor::Person],
        Category::Started => &[Actor::Person, Actor::Nobody],
        _ => &[Actor::Nobody],
    }
}

impl Tracker {
    pub fn state_info(&self, key: &str) -> Option<&StateInfo> {
        self.policy.as_ref().and_then(|policy| policy.states.get(key))
    }

    pub fn arrivals(&self) -> Option<&Arrivals> {
        self.policy.as_ref().and_then(|policy| policy.arrivals.as_ref())
    }

    /// Where an issue begins that says nothing about it.
    pub fn first_state(&self, context: &Context) -> String {
        let meant = |name: &String| if name == AGENTS { context.agent.is_some() } else { labels::same(name, &context.member) };
        let arrivals = self.arrivals().filter(|arrivals| arrivals.from.is_empty() || arrivals.from.iter().any(meant));
        arrivals.map_or(state::BACKLOG, |arrivals| &arrivals.state).to_owned()
    }

    /// Why nothing can go into this state any more.
    pub(super) fn closed_state(&self, key: &str) -> Option<String> {
        self.state_info(key).filter(|info| info.archived)?;
        Some(format!("the state {} is archived. Valid: {}", self.state_name(key), self.usable_states().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")))
    }

    /// Whether an issue in it is not planned yet.
    pub fn is_unplanned(&self, key: &str) -> bool {
        self.state(key).is_some_and(|state| state.category == Category::Backlog)
    }

    /// Whether somebody has to decide there if an issue is worth doing.
    pub(super) fn is_queue(&self, key: &str) -> bool {
        self.state(key).is_some_and(|state| state.category == Category::Backlog && state.actor == Actor::Person)
    }

    /// Who answers for the next arrival: whoever has the fewest open issues there, in the order of the list.
    pub fn next_decider<'a>(&self, key: &str, there: impl Iterator<Item = &'a Issue>) -> Option<String> {
        let names = &self.state_info(key)?.deciders;
        let mut counts = vec![0; names.len()];
        for issue in there.filter(|issue| issue.state == key && issue.is_open()) {
            if let Some(place) = names.iter().position(|name| issue.lead.as_ref() == Some(name)) {
                counts[place] += 1;
            }
        }
        let place = (0..names.len()).min_by_key(|place| counts[*place])?;
        Some(names[place].clone())
    }

    pub fn usable_states(&self) -> impl Iterator<Item = &State> + Clone {
        self.states.iter().filter(|state| self.state_info(&state.key).is_none_or(|info| !info.archived))
    }

    pub fn is_usual_state(key: &str) -> bool {
        Self::new("").states.iter().any(|state| state.key == key)
    }

    /// The key behind a key, a name or an earlier name.
    pub(super) fn find_state(&self, wanted: &str) -> Option<&State> {
        let wanted = wanted.trim();
        self.states
            .iter()
            .find(|state| state.key == wanted.to_lowercase())
            .or_else(|| self.states.iter().find(|state| labels::same(&state.name, wanted)))
            .or_else(|| {
                self.states.iter().find(|state| self.state_info(&state.key).is_some_and(|info| info.former.iter().any(|name| labels::same(name, wanted))))
            })
    }

    pub(super) fn sound_states(&self) -> bool {
        let Some(policy) = &self.policy else { return true };
        let begins = |state: &State| matches!(state.category, Category::Backlog | Category::Unstarted);
        let open = |key: &str| !policy.states.get(key).is_some_and(|info| info.archived);
        policy.states.keys().all(|key| self.state(key).is_some() && (open(key) || !Self::is_usual_state(key)))
            && policy.arrivals.as_ref().is_none_or(|arrivals| self.state(&arrivals.state).is_some_and(begins) && open(&arrivals.state))
    }
}

/// Adds a state or changes what may be changed of one.
pub fn edit_state(view: &dyn View, context: &Context, wanted: &str, edit: &StateEdit) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        if work.context.agent.is_some() {
            return refuse("only a person changes the states of a tracker, because they decide what waits for whom");
        }
        let tracker = &mut work.tracker;
        if tracker.policy.is_none() {
            return refuse("own states need format 3. Preview the conversion with trk upgrade");
        }
        let key = match tracker.find_state(wanted).cloned() {
            None => add(tracker, wanted, edit)?,
            Some(known) => {
                if edit.category.is_some_and(|c| c != known.category) || edit.actor.is_some_and(|a| a != known.actor) {
                    return refuse(format!(
                        "{} is {} and waits for {}. That cannot change, because issues, times and claims depend on it. Add another state and move the issues",
                        known.name,
                        category_word(known.category),
                        actor_word(known.actor)
                    ));
                }
                known.key
            }
        };
        if let Some(name) = edit.rename.as_deref().map(str::trim) {
            check_name(tracker, name, Some(&key))?;
            let state = tracker.states.iter_mut().find(|state| state.key == key).expect("found above");
            let old = std::mem::replace(&mut state.name, name.to_owned());
            let former = &mut info(tracker, &key).former;
            former.insert(old);
            former.retain(|other| !labels::same(other, name));
        }
        if let Some(text) = &edit.description {
            info(tracker, &key).description = text.trim().to_owned();
        }
        if let Some(color) = edit.color.as_deref().map(|color| color.trim().to_lowercase()) {
            let digits = color.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()));
            if digits.is_none() && !color.is_empty() {
                return refuse(format!("write a color like #4a90e2, not {color:?}"));
            }
            info(tracker, &key).color = Some(color).filter(|color| !color.is_empty());
        }
        if let Some(after) = &edit.after {
            place(tracker, &key, after)?;
        }
        if let Some(archived) = edit.archived {
            let name = tracker.state_name(&key).to_owned();
            if archived && Tracker::is_usual_state(&key) {
                return refuse(format!("commands move issues to {name}, so it always exists. It can have another name"));
            }
            if archived && tracker.arrivals().is_some_and(|arrivals| arrivals.state == key) {
                return refuse(format!("new issues begin in {name}. Choose another beginning first: trk state Backlog --first-for everybody"));
            }
            info(tracker, &key).archived = archived;
        }
        if let Some(from) = &edit.arrivals {
            let state = tracker.state(&key).expect("found above").clone();
            if !matches!(state.category, Category::Backlog | Category::Unstarted) {
                return refuse(format!("{} is {}. An issue begins in a backlog or unstarted state", state.name, category_word(state.category)));
            }
            if let Some(why) = tracker.closed_state(&key) {
                return refuse(why);
            }
            let from = known(tracker, from, &[AGENTS])?;
            if key == state::BACKLOG && !from.is_empty() {
                return refuse(format!("whatever begins nowhere else begins in {}. Name the other state and who it is for", state.name));
            }
            tracker.policy.as_mut().expect("checked above").arrivals = (key != state::BACKLOG).then(|| Arrivals { state: key.clone(), from });
        }
        if let Some(deciders) = &edit.deciders {
            let state = tracker.state(&key).expect("found above");
            if state.actor != Actor::Person && !deciders.is_empty() {
                return refuse(format!("nobody has to decide about an issue in {}. Name people for a state that waits for a person", state.name));
            }
            info(tracker, &key).deciders = known(tracker, deciders, &[])?;
        }
        tracker.policy.as_mut().expect("checked above").states.retain(|_, info| *info != StateInfo::default());
        Ok(tracker.clone())
    })
}

/// Members as they are written here, each once. `words` can stand for members.
fn known(tracker: &Tracker, wanted: &[String], words: &[&str]) -> super::Rule<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    for wanted in wanted {
        let word = words.iter().find(|word| labels::same(word, wanted)).map(|word| (*word).to_owned());
        let Some(name) = word.or_else(|| tracker.members.iter().find(|name| labels::same(name, wanted)).cloned()) else {
            let valid: Vec<_> = words.iter().map(|word| (*word).to_owned()).chain(tracker.members.iter().cloned()).collect();
            return refuse(format!("unknown member \"{wanted}\". Valid: {}", valid.join(", ")));
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

fn info<'a>(tracker: &'a mut Tracker, key: &str) -> &'a mut StateInfo {
    tracker.policy.as_mut().expect("only with a policy").states.entry(key.to_owned()).or_default()
}

fn check_name(tracker: &Tracker, name: &str, own: Option<&str>) -> super::Rule<()> {
    if !labels::valid(name) || RESERVED.iter().any(|word| labels::same(word, name)) {
        return refuse(format!("a state needs a name of one line without commas, and not one of {}", RESERVED.join(", ")));
    }
    match tracker.find_state(name).filter(|other| Some(other.key.as_str()) != own) {
        Some(other) => refuse(format!("{name} already means the state {}. Choose another name", other.name)),
        None => Ok(()),
    }
}

fn add(tracker: &mut Tracker, name: &str, edit: &StateEdit) -> super::Rule<String> {
    let name = name.trim();
    let Some(category) = edit.category else {
        let names: Vec<_> = tracker.usable_states().map(|s| s.name.as_str()).collect();
        return refuse(format!(
            "there is no state \"{name}\". Valid: {}. To add it, say what it is: --category backlog, unstarted, started, completed or canceled",
            names.join(", ")
        ));
    };
    check_name(tracker, name, None)?;
    if category == Category::Duplicate {
        return refuse("a duplicate names its original, so there is only one such state");
    }
    let allowed = actors(category);
    let actor = edit.actor.unwrap_or(allowed[0]);
    if !allowed.contains(&actor) {
        let words: Vec<_> = allowed.iter().map(|actor| actor_word(*actor)).collect();
        return refuse(format!("an added {} state can wait for {}, not {}", category_word(category), words.join(" or "), actor_word(actor)));
    }
    let word: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let word = Some(word.split_whitespace().collect::<Vec<_>>().join("-")).filter(|word| !word.is_empty()).unwrap_or_else(|| "state".into());
    let key = std::iter::once(word.clone()).chain((2..).map(|n| format!("{word}-{n}"))).find(|key| tracker.find_state(key).is_none()).expect("endless");
    let place = tracker.states.iter().rposition(|state| state.category == category).map_or(tracker.states.len(), |last| last + 1);
    tracker.states.insert(place, State { key: key.clone(), name: name.to_owned(), category, actor, other: Default::default() });
    Ok(key)
}

/// Lists show the states in this order. Between categories it is fixed, because it is the way of an issue.
fn place(tracker: &mut Tracker, key: &str, after: &str) -> super::Rule<()> {
    let index = tracker.states.iter().position(|state| state.key == key).expect("found above");
    let category = tracker.states[index].category;
    let target = if after.trim().is_empty() {
        None
    } else {
        let Some(other) = tracker.find_state(after).filter(|other| other.category == category) else {
            let names: Vec<_> = tracker.states.iter().filter(|s| s.category == category && s.key != key).map(|s| s.name.as_str()).collect();
            return refuse(format!(
                "{after:?} is no other {} state. Valid: {}",
                category_word(category),
                if names.is_empty() { "none".into() } else { names.join(", ") }
            ));
        };
        Some(other.key.clone())
    };
    if target.as_deref() == Some(key) {
        return Ok(());
    }
    let state = tracker.states.remove(index);
    let to = match target {
        Some(target) => tracker.states.iter().position(|state| state.key == target).expect("found above") + 1,
        None => tracker.states.iter().position(|state| state.category == category).unwrap_or(index),
    };
    tracker.states.insert(to, state);
    Ok(())
}

/// A state in which a rule of the project may put incoming work. Starting work is a claim, and accepting it needs its points (TG-02).
pub fn begins(tracker: &Tracker, name: &str) -> std::result::Result<String, String> {
    let early = |category| matches!(category, Category::Backlog | Category::Unstarted);
    let key = super::state_key(tracker, name)?;
    if let Some(reason) = tracker.closed_state(&key) {
        return Err(reason);
    }
    if tracker.state(&key).is_some_and(|state| early(state.category)) {
        return Ok(key);
    }
    let names: Vec<_> = tracker.usable_states().filter(|state| early(state.category)).map(|state| state.name.as_str()).collect();
    Err(format!("{} is no state in which work waits to begin. Valid: {}", tracker.state_name(&key), names.join(", ")))
}

/// Names who answers for an issue that arrives where somebody has to decide. `from` is the queue it comes out of: whoever answered for it there
/// does not take it along, but a lead that people have chosen stays.
pub(super) fn arrive(work: &mut Work, number: u64, from: Option<&str>) -> super::Rule<()> {
    let issue = work.issue(number)?.clone();
    let of = |work: &Work, key: &str| work.tracker.state_info(key).map(|info| info.deciders.clone()).unwrap_or_default();
    if let Some(lead) = &issue.lead
        && (of(work, &issue.state).contains(lead) || !from.is_some_and(|from| of(work, from).contains(lead)))
    {
        return Ok(());
    }
    // Loads all open issues, so only where it matters.
    if of(work, &issue.state).is_empty() {
        return Ok(());
    }
    let tracker = work.tracker.clone();
    let there = work.open()?.into_values().filter(|other| other.number != number);
    if let Some(next) = tracker.next_decider(&issue.state, there) {
        work.issue(number)?.lead = Some(next);
    }
    Ok(())
}

/// How far an issue is for whoever watches the work, whatever the project calls its states: open, working, asked for a person's answer, or
/// finished, which is handed over or closed.
pub fn stage(tracker: &Tracker, issue: &Issue) -> &'static str {
    let Some(state) = tracker.state(&issue.state) else { return "open" };
    let handed_over = || state.key == state::REVIEW || issue.runs.last().is_some_and(|run| run.end == Some(End::Finished));
    match (state.category, state.actor) {
        (category, _) if category.closed() => "finished",
        (Category::Started, Actor::Agent) => "working",
        (Category::Started | Category::Unstarted, Actor::Person) => {
            if handed_over() {
                "finished"
            } else {
                "asked"
            }
        }
        _ => "open",
    }
}
