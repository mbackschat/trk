//! How long an issue was in each state, `docs/specs/issues.md#time-in-each-state`. Everything follows from its history.
use super::{Issue, Time};
use serde::Serialize;

/// From entering a state until leaving it. An issue can come back to a state, and each time counts for itself.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Visit {
    /// A key from the tracker's states.
    pub state: String,
    /// `None` if the history does not say it, as with an issue from another tool.
    pub from: Option<Time>,
    /// `None` for the present state.
    pub until: Option<Time>,
    /// Who brought it there.
    pub by: Option<String>,
}

impl Visit {
    pub fn seconds(&self, now: Time) -> Option<u64> {
        Some(self.until.unwrap_or(now).0.saturating_sub(self.from?.0))
    }
}

/// All of them, oldest first. The last one is the present state.
pub fn visits(issue: &Issue) -> Vec<Visit> {
    let mut changes = issue.history.iter().filter(|e| e.field == "state").peekable();
    // An imported issue is older than its first event here. Where it was until then, nobody knows.
    let created = issue.history.iter().find(|e| e.field == "created").filter(|e| e.at <= issue.created);
    let first = changes.peek().map_or(Some(issue.state.as_str()), |e| e.from.as_str()).unwrap_or_default().to_owned();
    let mut found = vec![Visit { state: first, from: created.map(|e| e.at), until: None, by: created.map(|e| e.by.clone()) }];
    for event in changes {
        let last = found.last_mut().expect("has the first one");
        last.until = Some(event.at);
        found.push(Visit { state: event.to.as_str().unwrap_or_default().to_owned(), from: Some(event.at), until: None, by: Some(event.by.clone()) });
    }
    if found.last().is_some_and(|last| last.state != issue.state) {
        // Somebody has changed the record without trk.
        found.push(Visit { state: issue.state.clone(), from: None, until: None, by: None });
    }
    found
}

/// Since when an issue is where it is now.
pub fn entered(issue: &Issue) -> Option<Time> {
    visits(issue).last().and_then(|visit| visit.from)
}

/// Still where it began and never put off, so neither a person nor a rule has decided about it (TG-04).
pub fn undecided(issue: &Issue) -> bool {
    visits(issue).len() == 1 && issue.history.iter().all(|event| event.field != "snoozed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Event;
    use serde_json::json;

    fn event(at: u64, field: &str, from: &str, to: &str) -> Event {
        Event { at: Time(at), by: "anna".into(), field: field.into(), from: json!(from), to: json!(to), other: Default::default() }
    }

    fn seconds(issue: &Issue) -> Vec<(String, Option<u64>)> {
        visits(issue).iter().map(|v| (v.state.clone(), v.seconds(Time(100)))).collect()
    }

    #[test]
    fn ti_01_every_visit_counts_for_itself_and_unknown_time_stays_unknown() {
        let mut issue = Issue { state: "review".into(), created: Time(10), history: vec![event(10, "created", "", "")], ..Issue::default() };
        assert_eq!(seconds(&issue), [("review".to_owned(), Some(90))]);
        issue.history.extend([
            event(20, "state", "todo", "review"),
            event(30, "priority", "low", "high"),
            event(30, "state", "review", "todo"),
            // Two changes in the same second.
            event(30, "state", "todo", "backlog"),
            event(60, "state", "backlog", "review"),
        ]);
        let expected = [("todo", 10), ("review", 10), ("todo", 0), ("backlog", 30), ("review", 40)];
        assert_eq!(seconds(&issue), expected.map(|(state, n)| (state.to_owned(), Some(n))));
        assert_eq!(entered(&issue), Some(Time(60)));
        // From another tool, where it was created earlier.
        issue.created = Time(1);
        assert_eq!(seconds(&issue)[0], ("todo".to_owned(), None));
        // Changed without trk.
        issue.state = "done".into();
        assert_eq!((seconds(&issue).last().unwrap(), entered(&issue)), (&("done".to_owned(), None), None));
    }
}
