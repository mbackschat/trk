//! Estimates and due dates, `docs/specs/issues.md#estimates-and-due-dates`.
use super::{Issue, Rule, Time, Tracker, refuse};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What the tracker has decided about them. Nothing decided means whole numbers and UTC.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Planning {
    /// One of [`SCALES`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<String>,
    /// The two largest steps of a scale too.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub larger: bool,
    /// Whether work can be estimated as nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub zero: bool,
    /// Where a day begins and ends, such as `Europe/Berlin`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// Work of the first open milestone comes first (MI-11).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub in_order: bool,
    /// Within a priority, work comes in the order that people have given it (PO-05).
    #[serde(rename = "priorities_in_order", skip_serializing_if = "std::ops::Not::not")]
    pub placed: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// As in Linear. T-shirts are the Fibonacci numbers with names.
pub const SCALES: [&str; 6] = ["numbers", "off", "linear", "fibonacci", "exponential", "shirts"];
const SHIRTS: [&str; 7] = ["XS", "S", "M", "L", "XL", "XXL", "XXXL"];
const FIBONACCI: [u32; 7] = [1, 2, 3, 5, 8, 13, 21];
const LARGEST: u32 = 1000;

impl Planning {
    pub(super) fn is_usual(&self) -> bool {
        *self == Self::default()
    }

    pub fn scale(&self) -> &str {
        self.scale.as_deref().unwrap_or(SCALES[0])
    }

    /// The steps of a scale. `None` for any whole number.
    fn steps(&self) -> Option<&'static [u32]> {
        let all: &'static [u32] = match self.scale() {
            "linear" => &[1, 2, 3, 4, 5, 6, 7],
            "fibonacci" | "shirts" => &FIBONACCI,
            "exponential" => &[1, 2, 4, 8, 16, 32, 64],
            "off" => return Some(&[]),
            _ => return None,
        };
        Some(if self.larger { all } else { &all[..5] })
    }

    /// Whether an estimate that is there already is one this tracker would accept now.
    pub fn accepts(&self, estimate: u32) -> bool {
        match self.steps() {
            None => estimate <= LARGEST,
            Some([]) => false,
            Some(steps) => steps.contains(&estimate) || estimate == 0 && self.zero,
        }
    }

    /// `5`, or `L (5)` with T-shirts. One that does not fit the scale any more is shown as it is.
    pub fn show(&self, estimate: u32) -> String {
        let shirt = FIBONACCI.iter().position(|n| *n == estimate).filter(|_| self.scale() == "shirts" && self.accepts(estimate));
        shirt.map_or_else(|| estimate.to_string(), |i| format!("{} ({estimate})", SHIRTS[i]))
    }

    pub(super) fn estimate(&self, text: &str) -> Rule<Option<u32>> {
        let text = text.trim();
        if text.eq_ignore_ascii_case("none") {
            return Ok(None);
        }
        let shirt = SHIRTS.iter().position(|s| s.eq_ignore_ascii_case(text)).filter(|_| self.scale() == "shirts").map(|i| FIBONACCI[i]);
        if let Some(estimate) = shirt.or_else(|| text.parse().ok()).filter(|n| self.accepts(*n)) {
            return Ok(Some(estimate));
        }
        if self.steps().is_some_and(<[u32]>::is_empty) {
            return refuse("this tracker does not estimate. A person can change that with trk settings --estimates");
        }
        refuse(format!("no estimate {text:?}. Valid: {}, or none", self.choices()))
    }

    pub(super) fn choices(&self) -> String {
        match self.steps() {
            None => format!("a whole number up to {LARGEST}"),
            Some(steps) => {
                let zero = if self.zero { "0, " } else { "" };
                format!("{zero}{}", steps.iter().map(|n| self.show(*n)).collect::<Vec<_>>().join(", "))
            }
        }
    }
}

/// A calendar date. It means the same day for everybody, so it is no instant and is never converted.
pub(super) fn date(text: &str) -> Rule<Option<String>> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    match day(text) {
        Some(_) => Ok(Some(text.into())),
        None => refuse(format!("no date {text:?}. Write it like 2026-12-31, or none")),
    }
}

/// Days since 1970.
pub(super) fn day(date: &str) -> Option<u64> {
    let at: Time = Some(date).filter(|d| d.len() == 10).and_then(|d| format!("{d}T00:00:00Z").parse().ok())?;
    Some(at.0 / 86_400)
}

/// The day that is this many days after a date.
pub fn days_after(date: &str, days: u64) -> Option<String> {
    Some(Time(day(date)?.checked_add(days)?.checked_mul(86_400)?).to_string()[..10].to_owned())
}

/// `due 2026-12-31`, with what that means today. Closed work is not late any more.
pub fn due(issue: &Issue, today: &str) -> Option<String> {
    Some(distance(issue.due.as_deref()?, issue.is_open(), today))
}

/// The same for a milestone.
pub fn distance(date: &str, open: bool, today: &str) -> String {
    let days = |n: u64| if n == 1 { "1 day".to_owned() } else { format!("{n} days") };
    let distance = match (day(date), day(today)) {
        (Some(due), Some(today)) if open => match due.cmp(&today) {
            std::cmp::Ordering::Less => format!(", {} over", days(today - due)),
            std::cmp::Ordering::Equal => ", today".into(),
            std::cmp::Ordering::Greater => format!(", in {}", days(due - today)),
        },
        _ => String::new(),
    };
    format!("due {date}{distance}")
}

/// The day from today on, negative if it is over. None if one of them is no date.
pub fn days_until(date: &str, today: &str) -> Option<i64> {
    Some(day(date)?.cast_signed() - day(today)?.cast_signed())
}

/// Still in time on the day itself.
pub fn overdue(issue: &Issue, today: &str) -> bool {
    issue.is_open() && issue.due.as_deref().is_some_and(|due| due < today)
}

/// `estimate L (5)`
pub fn estimated(tracker: &Tracker, issue: &Issue) -> Option<String> {
    Some(format!("estimate {}", tracker.planning.show(issue.estimate?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(name: &str, larger: bool, zero: bool) -> Planning {
        Planning { scale: Some(name.into()), larger, zero, ..Planning::default() }
    }

    fn read(planning: &Planning, text: &str) -> Option<u32> {
        planning.estimate(text).ok().flatten()
    }

    #[test]
    fn pl_01_a_scale_accepts_its_steps_and_nothing_near_them() {
        let usual = Planning::default();
        assert_eq!((read(&usual, "0"), read(&usual, "12"), read(&usual, "1001"), read(&usual, "-1")), (Some(0), Some(12), None, None));
        for (name, valid, invalid) in [("linear", 5, 6), ("fibonacci", 8, 13), ("exponential", 16, 32)] {
            assert_eq!((read(&scale(name, false, false), &valid.to_string()), read(&scale(name, false, false), &invalid.to_string())), (Some(valid), None));
            assert_eq!(read(&scale(name, true, false), &invalid.to_string()), Some(invalid));
        }
        let shirts = scale("shirts", false, false);
        assert_eq!((read(&shirts, "l"), read(&shirts, "5"), read(&shirts, "4"), read(&shirts, "XXL")), (Some(5), Some(5), None, None));
        assert_eq!((shirts.show(5), shirts.show(4), scale("shirts", true, false).show(21)), ("L (5)".into(), "4".into(), "XXXL (21)".into()));
        // Nothing is not the same as unknown.
        assert_eq!((read(&scale("linear", false, false), "0"), read(&scale("linear", false, true), "0")), (None, Some(0)));
        assert!(scale("off", true, true).estimate("0").is_err() && scale("off", false, false).estimate("none").is_ok());
    }

    #[test]
    fn pl_02_a_due_date_is_a_day_and_over_when_the_day_is() {
        let mut issue = Issue { due: Some("2026-03-29".into()), ..Issue::default() };
        let said = |issue: &Issue, today: &str| (due(issue, today).unwrap(), overdue(issue, today));
        assert_eq!(said(&issue, "2026-03-28"), ("due 2026-03-29, in 1 day".into(), false));
        assert_eq!(said(&issue, "2026-03-29"), ("due 2026-03-29, today".into(), false));
        assert_eq!(said(&issue, "2026-04-01"), ("due 2026-03-29, 3 days over".into(), true));
        issue.completed = Some(Time(1));
        assert_eq!(said(&issue, "2026-04-01"), ("due 2026-03-29".into(), false));
        assert_eq!((days_after("2027-02-27", 2), days_after("2028-02-28", 1)), (Some("2027-03-01".into()), Some("2028-02-29".into())));
        for wrong in ["2026-02-30", "2026-2-3", "tomorrow", "2026-12-31T00:00:00Z", ""] {
            assert!(date(wrong).is_err(), "{wrong}");
        }
    }
}
