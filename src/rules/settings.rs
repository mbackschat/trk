//! What holds for the whole tracker, `docs/specs/cli.md#settings-of-a-tracker`.
use super::{Context, Decision, Tracker, View, decide, people::find, planning::SCALES, refuse};
use crate::storage::Result;

/// Whatever is `None` stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub close_parents: Option<bool>,
    pub close_children: Option<bool>,
    /// Whether a person may accept work with open points.
    pub exceptions: Option<bool>,
    /// Whether an agent may record what a person told it as the answer to a blocking question.
    pub told_answers: Option<bool>,
    pub estimates: Option<String>,
    pub larger: Option<bool>,
    pub zero: Option<bool>,
    /// The caller has checked that it exists.
    pub zone: Option<String>,
    pub in_order: Option<bool>,
    pub placed: Option<bool>,
    pub add_members: Vec<String>,
    pub remove_members: Vec<String>,
}

/// Only a person decides these, because they change what counts as finished, late or valid for everybody.
/// What was decided on a value that somebody has changed since then is refused with the new one. `now` finds that value.
pub fn unless_changed<T>(view: &dyn View, read: &Option<String>, now: impl Fn(&Tracker) -> Option<String>, decision: Decision<T>) -> Result<Decision<T>> {
    let now = now(&super::settings(view.record("tracker")?.unwrap_or_default()).map_err(crate::storage::Error::Denied)?);
    if now == *read || !matches!(decision, Decision::Change(..)) {
        return Ok(decision);
    }
    let now = now.filter(|now| !now.is_empty()).unwrap_or_else(|| "nothing".into());
    Ok(Decision::Refuse(format!("somebody has changed it since you have read it. Now it says: {now}").into()))
}

pub fn set_settings(view: &dyn View, context: &Context, wanted: &Settings) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let before = work.tracker.clone();
        work.tracker.answers_at_terminal = wanted.told_answers.map_or(before.answers_at_terminal, |allowed| !allowed);
        let (families, planning) = (&mut work.tracker.families, &mut work.tracker.planning);
        families.close_parents = wanted.close_parents.unwrap_or(families.close_parents);
        families.close_children = wanted.close_children.unwrap_or(families.close_children);
        families.strict = wanted.exceptions.map_or(families.strict, |allowed| !allowed);
        if let Some(name) = &wanted.estimates {
            let Some(scale) = SCALES.into_iter().find(|s| s.eq_ignore_ascii_case(name)) else {
                return refuse(format!("no scale {name:?}. Valid: {}", SCALES.join(", ")));
            };
            planning.scale = Some(scale.to_owned()).filter(|s| s != SCALES[0]);
        }
        planning.larger = wanted.larger.unwrap_or(planning.larger);
        planning.zero = wanted.zero.unwrap_or(planning.zero);
        if let Some(zone) = &wanted.zone {
            planning.zone = Some(zone.clone()).filter(|z| z != "UTC");
        }
        planning.in_order = wanted.in_order.unwrap_or(planning.in_order);
        planning.placed = wanted.placed.unwrap_or(planning.placed);
        for name in wanted.add_members.iter().map(|name| name.trim()) {
            if name.is_empty() || name.contains(char::is_control) {
                return refuse("a member needs a name of one line, as in their own setting \"member\"");
            }
            if find("member", name, work.tracker.members.iter()).is_err() {
                work.tracker.members.insert(name.to_owned());
            }
        }
        for name in &wanted.remove_members {
            let name = find("member", name, work.tracker.members.iter())?;
            if name == work.context.member {
                return refuse("your own name stays, because this change is yours as well");
            }
            let names = |field: &Option<String>| field.as_ref() == Some(&name);
            let named = work.open()?.values().find(|i| names(&i.assignee) || names(&i.lead) || i.run().is_some_and(|run| run.member == name)).map(|i| i.number);
            if let Some(number) = named {
                return refuse(format!("{} still names {name} as assignee or lead", work.name(number)));
            }
            let decides = work.tracker.states.iter().find(|s| work.tracker.state_info(&s.key).is_some_and(|info| info.deciders.contains(&name)));
            if let Some(state) = decides {
                return refuse(format!("{name} still decides in {}. Change that with trk state", state.name));
            }
            if let Some(project) = work.tracker.projects().find(|project| project.closed.is_none() && names(&project.lead)) {
                return refuse(format!("{name} is in charge of {0}. Name somebody else with trk project \"{0}\" --lead", project.name));
            }
            work.tracker.members.remove(&name);
        }
        if work.tracker != before && work.context.agent.is_some() {
            return refuse("only a person changes the settings of a tracker");
        }
        Ok(work.tracker.clone())
    })
}
