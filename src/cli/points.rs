//! `trk points`, `docs/specs/issues.md#common-points`.
use super::{
    Exit,
    issues::{READ, current},
    session::Session,
};
use crate::rules::{self, CommonEdit, Mark, Tracker};
use clap::Args;
use serde_json::json;

#[derive(Args)]
pub struct Points {
    /// Another point that every issue has to meet. Can be repeated
    #[arg(long, value_name = "TEXT")]
    add: Vec<String>,
    /// The added ones are only for issues with this label
    #[arg(long, value_name = "NAME", requires = "add")]
    label: Option<String>,
    /// Another wording. It gets a new number, so that earlier confirmations do not count for it. Can be repeated
    #[arg(long, value_name = "P1=TEXT")]
    replace: Vec<String>,
    /// Points to remove, for example P2
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    remove: Vec<Mark>,
    /// These first, in this order
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    order: Vec<Mark>,
    /// As JSON
    #[arg(long)]
    json: bool,
}

impl Points {
    pub fn reading(&self) -> bool {
        self.add.is_empty() && self.replace.is_empty() && self.remove.is_empty() && self.order.is_empty()
    }

    pub fn run(self) -> Result<String, Exit> {
        let reading = self.reading();
        let common = |marks: &[Mark]| match marks.iter().find(|mark| matches!(mark, Mark::Own(_))) {
            Some(own) => Err(Exit::usage(format!("common points have names such as P{own}"))),
            None => Ok(Mark::common(marks)),
        };
        let replace = |text: &String| match text.split_once('=').and_then(|(point, text)| Some((point.parse().ok()?, text))) {
            Some((Mark::Common(point), text)) => Ok((point, text.to_owned())),
            _ => Err(Exit::usage(format!("write --replace P1=\"text\", not {text:?}"))),
        };
        let edit = CommonEdit {
            add: self.add.clone(),
            label: self.label.clone(),
            replace: self.replace.iter().map(replace).collect::<Result<_, _>>()?,
            remove: common(&self.remove)?,
            order: common(&self.order)?,
        };
        let mut s = Session::open()?;
        let mut age = String::new();
        let tracker = if reading {
            age = s.refresh(READ)?;
            s.tracker()?
        } else {
            s.change(|copy, context| rules::edit_common(copy, context, &edit), |_| "common points".into())?
        };
        if self.json {
            current(&age)?;
            let row = |p: &rules::CommonPoint| json!({"id": p.name(), "text": p.text, "label": p.label.as_deref().map(|key| tracker.label_name(key))});
            return Ok(json!(tracker.common_points().map(row).collect::<Vec<_>>()).to_string());
        }
        Ok(age + &list(&tracker))
    }
}

fn list(tracker: &Tracker) -> String {
    let line = |p: &rules::CommonPoint| {
        let label = p.label.as_deref().map(|key| format!("  (only {})", tracker.label_name(key))).unwrap_or_default();
        format!("{} {}{label}\n", p.name(), p.text)
    };
    let out: String = tracker.common_points().map(line).collect();
    if out.is_empty() { "no common points. Add one with trk points --add \"text\"".into() } else { out }
}
