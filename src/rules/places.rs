//! The order that people give issues by hand, `docs/specs/issues.md#an-order-by-hand`.
use super::{Issue, Rule, Tracker, refuse, work::Work};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeSet, fmt};

/// A position such as `3.5`, between the issues 3 and 4. An issue without one stands at its own number, so that a move changes no other issue
/// and new issues come last. As text, because there is room between any two of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Place {
    whole: u64,
    /// Without zeros at its end. Compared as text, it is in the order of the numbers.
    part: String,
}

impl From<u64> for Place {
    fn from(whole: u64) -> Self {
        Self { whole, part: String::new() }
    }
}

impl From<Place> for String {
    fn from(place: Place) -> Self {
        place.to_string()
    }
}

impl TryFrom<String> for Place {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
        let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
        match whole.parse() {
            Ok(whole) if digits(part) => Ok(Self { whole, part: part.trim_end_matches('0').into() }),
            _ => Err(format!("{text:?} is no position")),
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}{}", self.whole, if self.part.is_empty() { "" } else { "." }, self.part)
    }
}

/// A short one that is after `low` and before `high`. Never a whole number, because that is the place of an issue.
fn between(low: &Place, high: &Place) -> Place {
    let digit = |text: &str, i: usize| text.as_bytes().get(i).map_or(0, |b| b - b'0');
    let mut limited = low.whole == high.whole;
    let mut part = String::new();
    for i in 0.. {
        let (from, to) = (digit(&low.part, i), if limited { digit(&high.part, i) } else { 10 });
        if to > from + 1 {
            part.push((b'0' + (from + to) / 2) as char);
            break;
        }
        part.push((b'0' + from) as char);
        limited &= from == to;
    }
    Place { whole: low.whole, part }
}

/// Three orders that know nothing of each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Within {
    #[default]
    Manual,
    /// Among the issues of the same priority.
    Priority,
    /// Among the sub-issues of the same parent.
    Parent,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manual: Option<Place>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Place>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Place>,
}

impl Places {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn of(&self, within: Within) -> Option<&Place> {
        match within {
            Within::Manual => self.manual.as_ref(),
            Within::Priority => self.priority.as_ref(),
            Within::Parent => self.parent.as_ref(),
        }
    }

    fn set(&mut self, within: Within, place: Place) {
        *match within {
            Within::Manual => &mut self.manual,
            Within::Priority => &mut self.priority,
            Within::Parent => &mut self.parent,
        } = Some(place);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Before,
    After,
}

/// Where an issue is moved to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Move {
    pub side: Side,
    /// `None` stands for all others.
    pub of: Option<u64>,
    pub within: Within,
    /// Issues that the same change moves after this one. They are not looked at, so that a repetition changes nothing.
    #[serde(skip)]
    pub skip: BTreeSet<u64>,
}

impl Move {
    /// The same move for each of several issues, which then stand there in the order in which they were given.
    pub(super) fn each(&self, numbers: &[u64], i: usize) -> Self {
        let mut one = self.clone();
        if i > 0 {
            (one.side, one.of) = (Side::After, Some(numbers[i - 1]));
        }
        one.skip = numbers[i + 1..].iter().copied().collect();
        one
    }
}

impl Within {
    pub fn read(text: Option<&str>) -> Result<Self, String> {
        match text.map(str::to_lowercase).as_deref() {
            None | Some("manual") => Ok(Self::Manual),
            Some("priority") => Ok(Self::Priority),
            Some("parent") => Ok(Self::Parent),
            Some(other) => Err(format!("no order {other:?}. Valid: manual, priority, parent")),
        }
    }
}

/// Sorts by hand. A move of several can end at equal places, where the number decides.
pub fn placed(issue: &Issue, within: Within) -> (Place, u64) {
    (issue.places.of(within).cloned().unwrap_or_else(|| issue.number.into()), issue.number)
}

impl Tracker {
    /// The place within a priority, if a person wants the work to follow it.
    pub fn placed(&self, issue: &Issue) -> Option<Place> {
        self.planning.placed.then(|| placed(issue, Within::Priority).0)
    }
}

impl Issue {
    /// A place among other sub-issues means nothing here.
    pub(super) fn move_under(&mut self, parent: Option<u64>) {
        if self.parent != parent {
            self.parent = parent;
            self.places.parent = None;
        }
    }

    pub(super) fn prioritize(&mut self, priority: u8) {
        if self.priority != priority {
            self.priority = priority;
            self.places.priority = None;
        }
    }
}

/// Moves one issue. The others keep their places, also those that nobody sees at the moment, because they are closed or in Backlog.
pub(super) fn put(work: &mut Work, number: u64, wanted: &Move) -> Rule<()> {
    let name = work.name(number);
    let own = work.issue(number)?.clone();
    if let Some(of) = wanted.of.filter(|of| *of == number || wanted.skip.contains(of)) {
        return refuse(format!("{} cannot stand {} itself", work.name(of), wanted.side.word()));
    }
    if wanted.within == Within::Parent && own.parent.is_none() {
        return refuse(format!("{name} is not a sub-issue, so it has no place within a parent"));
    }
    if let Some(of) = wanted.of {
        let other = work.issue(of)?.clone();
        let other_name = work.name(of);
        if wanted.within == Within::Priority && other.priority != own.priority {
            return refuse(format!("{name} and {other_name} have different priorities. Set the priority in the same call, or leave out --within priority"));
        }
        if wanted.within == Within::Parent && other.parent != own.parent {
            return refuse(format!(
                "{name} and {other_name} are not sub-issues of the same issue. Set the parent in the same call, or leave out --within parent"
            ));
        }
    }
    let mut row = row(work, &own, wanted)?;
    row.sort_unstable();
    let at = match (wanted.of, wanted.side) {
        (None, Side::Before) => 0,
        (None, Side::After) => row.len(),
        (Some(of), side) => row.iter().position(|(_, n)| *n == of).map_or(row.len(), |i| i + usize::from(side == Side::After)),
    };
    let now = placed(&own, wanted.within);
    if row[..at].last().is_none_or(|low| *low < now) && row.get(at).is_none_or(|high| now < *high) {
        return Ok(());
    }
    let mut low = at.checked_sub(1).map_or_else(Place::default, |i| row[i].0.clone());
    // Those with the same place as the one before make room, in the order that they have.
    let tied = row[at..].iter().take_while(|(place, _)| *place == low).count();
    let high = row.get(at + tied).map_or_else(|| (low.whole + 1).into(), |(place, _)| place.clone());
    for n in std::iter::once(number).chain(row[at..at + tied].iter().map(|(_, n)| *n)) {
        low = between(&low, &high);
        work.issue(n)?.places.set(wanted.within, low.clone());
    }
    Ok(())
}

impl Side {
    fn word(self) -> &'static str {
        if self == Self::Before { "before" } else { "after" }
    }
}

/// All others of the same order, with their places.
fn row(work: &mut Work, own: &Issue, wanted: &Move) -> Rule<Vec<(Place, u64)>> {
    let within = wanted.within;
    let mut row = Vec::new();
    // Only what the order needs, because a tracker can have very many closed issues.
    for record in work.view.all_issues()? {
        let Some(number) = record["number"].as_u64().filter(|n| *n != own.number && !wanted.skip.contains(n) && !work.has(*n)) else { continue };
        let same = match within {
            Within::Manual => true,
            Within::Priority => record["priority"].as_u64() == Some(own.priority.into()),
            Within::Parent => record["parent"].as_u64() == own.parent,
        };
        if same {
            let place = serde_json::from_value::<Places>(record.get("places").cloned().unwrap_or(Value::Object(Default::default())));
            row.push((place.unwrap_or_default().of(within).cloned().unwrap_or_else(|| number.into()), number));
        }
    }
    let known = work.known().filter(|other| other.number != own.number && !wanted.skip.contains(&other.number));
    let same = |other: &&Issue| match within {
        Within::Manual => true,
        Within::Priority => other.priority == own.priority,
        Within::Parent => other.parent == own.parent,
    };
    row.extend(known.filter(same).map(|other| placed(other, within)));
    Ok(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(text: &str) -> Place {
        text.to_owned().try_into().unwrap()
    }

    #[test]
    fn po_01_there_is_room_between_any_two_places() {
        for (low, high, found) in [
            ("3", "4", "3.5"),
            ("3", "9", "3.5"),
            ("3.5", "4", "3.7"),
            ("3", "3.1", "3.05"),
            ("3.9", "4", "3.95"),
            ("3.19", "3.2", "3.195"),
            ("3.5", "3.51", "3.505"),
            ("0", "0.5", "0.2"),
        ] {
            let new = between(&place(low), &place(high));
            assert_eq!(new, place(found), "between {low} and {high}");
            assert!(place(low) < new && new < place(high));
        }
        // Always at the same spot, from both sides.
        let (mut low, mut high) = (place("3"), place("4"));
        for i in 0..400 {
            let new = between(&low, &high);
            assert!(low < new && new < high && !new.part.is_empty());
            if i % 3 == 0 { low = new } else { high = new }
        }
        assert!(low.to_string().len() < 150, "{low}");
        assert!(["", "x", "3.x", "-1", "3.5.1", "3,5"].iter().all(|text| Place::try_from((*text).to_owned()).is_err()));
        assert_eq!(place("3.50"), place("3.5"));
        assert!(place("9") < place("10") && place("3.09") < place("3.1"));
    }
}
