//! What a person changes in the settings on the screen, by the same rules as the commands for it.
use super::{Exit, issues, session::Session};
use crate::{rules, tui::settings::Change};

/// What there is to know about it afterwards, if anything.
pub fn stored(change: &Change, read: &Option<String>) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let now = |tracker: &rules::Tracker| change.replaces(tracker);
    match change {
        Change::State(name, edit) => {
            s.change(|copy, context| rules::unless_changed(copy, read, now, rules::edit_state(copy, context, name, edit)?), |_| "states".into())?
        }
        Change::Labels(group, mode, names) => s.change(
            |copy, context| rules::unless_changed(copy, read, now, rules::define_labels(copy, context, group.as_deref(), *mode, names)?),
            |_| "labels".into(),
        )?,
        Change::Label(name, edit) => {
            s.change(|copy, context| rules::unless_changed(copy, read, now, rules::edit_label(copy, context, name, edit)?), |_| format!("label {name}"))?
        }
        Change::Points(edit) => {
            s.change(|copy, context| rules::unless_changed(copy, read, now, rules::edit_common(copy, context, edit)?), |_| "common points".into())?
        }
        Change::Finish(state) => {
            s.change(|copy, context| rules::unless_changed(copy, read, now, rules::set_finish_state(copy, context, state)?), |_| "finish state".into())?
        }
        Change::Settings(wanted) => {
            let tracker = issues::planning::change_settings(&mut s, wanted, |copy, decision| rules::unless_changed(copy, read, now, decision))?;
            return issues::planning::beside_scale(&s, &tracker, wanted);
        }
    };
    Ok(String::new())
}
