//! Points that every issue has to meet, `docs/specs/issues.md#common-points`.
//!
//! A number stands for one wording for good. Another wording gets another number, so a confirmation never counts for something that nobody
//! has confirmed. An issue holds only the confirmations.
use super::{Context, Decision, Issue, Rule, Time, Tracker, View, decide, refuse, work::Work};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, str::FromStr};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommonPoint {
    pub number: u64,
    pub text: String,
    /// The key of a label, if it is only for issues with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<Time>,
    /// The one with the new wording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<u64>,
}

/// Who has said that an issue meets a common point, or need not.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Confirmed {
    pub by: String,
    pub at: Time,
    /// The reason of a person why it does not apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exempt: Option<String>,
}

/// By the name of the point, such as `P1`.
pub type Confirmations = BTreeMap<String, Confirmed>;

impl CommonPoint {
    pub fn name(&self) -> String {
        format!("P{}", self.number)
    }
}

/// `3` is a point of the issue, `P3` a common one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Own(usize),
    Common(u64),
}

impl fmt::Display for Mark {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Own(n) => write!(f, "{n}"),
            Self::Common(n) => write!(f, "P{n}"),
        }
    }
}

impl FromStr for Mark {
    type Err = String;

    fn from_str(text: &str) -> std::result::Result<Self, String> {
        let text = text.trim();
        let mark = match text.strip_prefix(['P', 'p']) {
            Some(number) => number.parse().ok().map(Self::Common),
            None => text.parse().ok().map(Self::Own),
        };
        mark.ok_or_else(|| format!("{text:?} is no number of a point, such as 2 or P2"))
    }
}

impl Serialize for Mark {
    fn serialize<S: serde::Serializer>(&self, out: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::Own(n) => out.serialize_u64(*n as u64),
            Self::Common(_) => out.collect_str(self),
        }
    }
}

impl<'de> Deserialize<'de> for Mark {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> std::result::Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(input)?;
        let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl Mark {
    pub fn own(marks: &[Self]) -> Vec<usize> {
        marks.iter().filter_map(|mark| if let Self::Own(n) = mark { Some(*n) } else { None }).collect()
    }

    pub fn common(marks: &[Self]) -> Vec<u64> {
        marks.iter().filter_map(|mark| if let Self::Common(n) = mark { Some(*n) } else { None }).collect()
    }
}

/// Changes to the confirmations of an issue.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Confirm {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_met: Vec<u64>,
    /// With the reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exempt: Vec<(u64, String)>,
}

impl Tracker {
    fn every_common(&self) -> &[CommonPoint] {
        self.policy.as_ref().map_or(&[], |policy| &policy.points)
    }

    /// In the order that somebody has chosen.
    pub fn common_points(&self) -> impl Iterator<Item = &CommonPoint> {
        self.every_common().iter().filter(|point| point.retired.is_none())
    }

    /// Those that this issue has to meet. A part of a batch is handed over with it, so they are met once for the batch.
    pub fn common_for<'a>(&'a self, issue: &'a Issue, part: bool) -> impl Iterator<Item = &'a CommonPoint> {
        self.common_points().filter(move |point| !part && point.label.as_ref().is_none_or(|label| issue.labels.contains(label)))
    }

    fn common(&self, number: u64) -> std::result::Result<&CommonPoint, String> {
        let known = || self.common_points().map(|p| format!("{} {}", p.name(), p.text)).collect::<Vec<_>>().join("; ");
        let Some(point) = self.every_common().iter().find(|point| point.number == number) else {
            let known = known();
            return Err(format!("there is no common point P{number}. Valid: {}", if known.is_empty() { "none yet".into() } else { known }));
        };
        match point.replaced_by.and_then(|next| self.every_common().iter().find(|p| p.number == next)) {
            Some(next) if point.retired.is_some() => Err(format!("P{number} has another wording now. Check {} {}", next.name(), next.text)),
            None if point.retired.is_some() => Err(format!("P{number} does not apply any more. Leave it out")),
            _ => Ok(point),
        }
    }
}

/// `P2 Release notes are written`, for those that nobody has confirmed.
pub(super) fn open(work: &mut Work, number: u64) -> Rule<Vec<(Mark, String)>> {
    if work.tracker.common_points().next().is_none() {
        return Ok(Vec::new());
    }
    let parent = work.issue(number)?.parent;
    let part = match parent {
        Some(parent) => work.issue(parent)?.batch,
        None => false,
    };
    let issue = work.issue(number)?.clone();
    let open = work.tracker.common_for(&issue, part).filter(|point| !issue.confirmed.contains_key(&point.name()));
    Ok(open.map(|point| (Mark::Common(point.number), point.text.clone())).collect())
}

pub(super) fn confirm(work: &mut Work, number: u64, wanted: &Confirm) -> Rule<()> {
    if !wanted.exempt.is_empty() && work.context.agent.is_some() {
        return refuse("only a person decides that a common point does not apply. Ask with trk ask, or say why with trk stuck");
    }
    for n in wanted.met.iter().chain(wanted.exempt.iter().map(|(n, _)| n)) {
        work.tracker.common(*n)?;
    }
    let (by, at) = (work.context.by(), work.context.now);
    let confirmed = &mut work.issue(number)?.confirmed;
    for n in &wanted.not_met {
        confirmed.remove(&format!("P{n}"));
    }
    for n in &wanted.met {
        // The first confirmation is the evidence. Repeating it is not another one.
        confirmed.entry(format!("P{n}")).or_insert_with(|| Confirmed { by: by.clone(), at, exempt: None });
    }
    for (n, reason) in &wanted.exempt {
        let reason = reason.trim();
        if reason.is_empty() {
            return refuse(format!("say why P{n} does not apply: --exempt P{n}=\"reason\""));
        }
        let name = format!("P{n}");
        if confirmed.get(&name).is_none_or(|known| known.exempt.as_deref() != Some(reason)) {
            confirmed.insert(name, Confirmed { by: by.clone(), at, exempt: Some(reason.into()) });
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommonEdit {
    pub add: Vec<String>,
    /// For all that are added.
    pub label: Option<String>,
    pub replace: Vec<(u64, String)>,
    pub remove: Vec<u64>,
    /// These first. The others follow in the order they have.
    pub order: Vec<u64>,
}

pub fn edit_common(view: &dyn View, context: &Context, edit: &CommonEdit) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let now = work.context.now;
        let before = work.tracker.clone();
        let tracker = &mut work.tracker;
        if tracker.policy.is_none() {
            return refuse("common points need format 3. Preview the conversion with trk upgrade");
        }
        let label = edit.label.as_deref().map(|name| tracker.leaf(name).and_then(|()| tracker.label(name))).transpose()?;
        let mut points = tracker.every_common().to_vec();
        let clean = |text: &str| -> Rule<String> {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() { refuse("a common point needs a text") } else { Ok(text) }
        };
        let next = |points: &[CommonPoint]| points.iter().map(|p| p.number).max().unwrap_or(0) + 1;
        let find = |points: &[CommonPoint], number: u64| {
            points.iter().position(|p| p.number == number).ok_or_else(|| format!("there is no common point P{number}. See trk points"))
        };
        for (number, text) in &edit.replace {
            let (text, at) = (clean(text)?, find(&points, *number)?);
            let successor = points[at].replaced_by.and_then(|n| points.iter().find(|p| p.number == n));
            if points[at].text == text || successor.is_some_and(|p| p.text == text) {
                continue;
            }
            if points[at].retired.is_some() {
                return refuse(format!("P{number} does not apply any more. Add another one with --add"));
            }
            let new = CommonPoint { number: next(&points), text, label: points[at].label.clone(), retired: None, replaced_by: None };
            (points[at].retired, points[at].replaced_by) = (Some(now), Some(new.number));
            points.insert(at + 1, new);
        }
        for number in &edit.remove {
            let at = find(&points, *number)?;
            points[at].retired = points[at].retired.or(Some(now));
        }
        for text in &edit.add {
            let text = clean(text)?;
            if points.iter().any(|p| p.retired.is_none() && p.text == text && p.label == label) {
                continue;
            }
            points.push(CommonPoint { number: next(&points), text, label: label.clone(), retired: None, replaced_by: None });
        }
        if !edit.order.is_empty() {
            for number in &edit.order {
                find(&points, *number)?;
            }
            points.sort_by_key(|p| edit.order.iter().position(|n| *n == p.number).unwrap_or(usize::MAX));
        }
        tracker.policy.as_mut().expect("checked above").points = points;
        if *tracker != before && work.context.agent.is_some() {
            return refuse("only a person changes the points that every issue has to meet");
        }
        Ok(work.tracker.clone())
    })
}

impl super::allocation::Policy {
    /// A label that is merged takes its points along.
    pub(super) fn move_points(&mut self, from: &str, to: Option<&String>) {
        for point in self.points.iter_mut().filter(|p| p.label.as_deref() == Some(from)) {
            point.label = to.cloned();
        }
    }

    pub(super) fn sound_points(&self) -> bool {
        let mut numbers = std::collections::BTreeSet::new();
        self.points.iter().all(|p| p.number > 0 && numbers.insert(p.number) && !p.text.trim().is_empty())
    }
}
