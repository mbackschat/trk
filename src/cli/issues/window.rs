//! Sorted, counted and continued lists (CL-40).
use super::{Exit, List};
use crate::rules::{self, Issue, Tracker, Within, state};
use clap::Args;
use serde_json::json;
use std::{cmp::Ordering, collections::BTreeMap, ops::Range};

#[derive(Args)]
pub struct Window {
    /// manual, number, title, state, priority, due, estimate, created, updated, closed, assignee, milestone or parent. Add :desc to reverse
    #[arg(long, value_name = "FIELD", conflicts_with_all = ["ready", "waiting"])]
    sort: Option<Sort>,
    /// Only how many match, by state
    #[arg(long, conflicts_with_all = ["json", "brief", "markdown", "after", "before", "sort"])]
    pub(super) count: bool,
    /// Read in pages: start, then the cursor each page names
    #[arg(long, value_name = "CURSOR", conflicts_with_all = ["before", "markdown"])]
    after: Option<String>,
    /// The page that ends at this cursor
    #[arg(long, value_name = "CURSOR", conflicts_with = "markdown")]
    before: Option<String>,
}

impl Window {
    /// Whether the reply is something else than the issues themselves.
    pub(super) fn shapes(&self) -> bool {
        self.count || self.after.is_some() || self.before.is_some()
    }
}

#[derive(Clone, Copy)]
enum Field {
    Manual,
    Number,
    Title,
    State,
    Priority,
    Due,
    Estimate,
    Created,
    Updated,
    Closed,
    Assignee,
    Milestone,
    Parent,
}

#[derive(Clone)]
struct Sort {
    text: String,
    field: Field,
    descending: bool,
}

impl std::str::FromStr for Sort {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let (name, descending) = text.strip_suffix(":desc").map_or((text, false), |name| (name, true));
        let field = match name {
            "manual" => Field::Manual,
            "number" => Field::Number,
            "title" => Field::Title,
            "state" => Field::State,
            "priority" => Field::Priority,
            "due" => Field::Due,
            "estimate" => Field::Estimate,
            "created" => Field::Created,
            "updated" => Field::Updated,
            "closed" => Field::Closed,
            "assignee" => Field::Assignee,
            "milestone" => Field::Milestone,
            "parent" => Field::Parent,
            _ => {
                return Err(
                    "use manual, number, title, state, priority, due, estimate, created, updated, closed, assignee, milestone or parent, optionally with :desc"
                        .into(),
                );
            }
        };
        Ok(Self { text: text.into(), field, descending })
    }
}

/// Issues without a value come last in both directions, and equal ones in the order of their numbers.
fn by<T: Ord>(descending: bool, a: Option<T>, b: Option<T>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            if descending {
                b.cmp(&a)
            } else {
                a.cmp(&b)
            }
        }
        (a, b) => a.is_none().cmp(&b.is_none()),
    }
}

/// One page of a selection, and where it lies.
pub struct Page {
    pub range: Range<usize>,
    pub total: usize,
    previous: Option<String>,
    next: Option<String>,
}

impl Window {
    pub fn sorted(&self) -> bool {
        self.sort.is_some()
    }

    pub fn sort(&self, tracker: &Tracker, issues: &mut [Issue]) {
        let Some(Sort { field, descending, .. }) = self.sort else { return };
        let place = |i: &Issue| tracker.states.iter().position(|t| t.key == i.state);
        issues.sort_by(|a, b| {
            let order = match field {
                Field::Manual => by(descending, Some(rules::placed(a, Within::Manual)), Some(rules::placed(b, Within::Manual))),
                Field::Number => by(descending, Some(a.number), Some(b.number)),
                Field::Title => by(descending, Some(a.title.to_lowercase()), Some(b.title.to_lowercase())),
                Field::State => by(descending, place(a), place(b)),
                Field::Priority => {
                    let given = |i: &Issue| (i.priority != 0).then_some(i.priority);
                    let place = |i: &Issue| Some(rules::placed(i, Within::Priority));
                    by(descending, given(a), given(b)).then_with(|| by(false, place(a), place(b)))
                }
                Field::Due => by(descending, a.due.as_ref(), b.due.as_ref()),
                Field::Estimate => by(descending, a.estimate, b.estimate),
                Field::Created => by(descending, Some(a.created), Some(b.created)),
                Field::Updated => by(descending, Some(a.updated), Some(b.updated)),
                Field::Closed => by(descending, a.completed.or(a.canceled), b.completed.or(b.canceled)),
                Field::Assignee => by(descending, a.assignee.as_ref().map(|n| n.to_lowercase()), b.assignee.as_ref().map(|n| n.to_lowercase())),
                Field::Milestone => by(descending, a.milestone, b.milestone),
                Field::Parent => {
                    let place = |i: &Issue| Some(rules::placed(i, Within::Parent));
                    by(descending, a.parent, b.parent).then_with(|| by(false, place(a), place(b)))
                }
            };
            order.then(a.number.cmp(&b.number))
        });
    }

    /// The requested page, if pages were asked for. A cursor stands for exactly the issues before it. Whatever changes behind them
    /// cannot repeat or skip one, and a change among them is refused instead of being passed over.
    pub fn page(&self, tracker: &Tracker, args: &List, members: [&Option<Option<String>>; 2], found: &[Issue]) -> Result<Option<Page>, Exit> {
        let Some(asked) = self.after.as_ref().or(self.before.as_ref()) else { return Ok(None) };
        if args.most() == 0 {
            return Err(Exit::usage("a page needs --limit 1 or more"));
        }
        let selection = json!([
            tracker.key,
            args.filter.key(),
            args.ready,
            args.waiting,
            args.all,
            args.state,
            args.priority,
            members,
            args.labels.label,
            args.labels.any_label,
            args.labels.unlabeled,
            args.milestone,
            args.project,
            args.link,
            args.parent,
            args.since,
            args.unmoved,
            args.due,
            self.sort.as_ref().map(|s| &s.text),
        ]);
        let cursor = |end: usize| {
            let read: Vec<u64> = found[..end].iter().map(|i| i.number).collect();
            format!("{end}-{}", &crate::tracker::digest(&json!([selection, read]))[..16])
        };
        let at = if asked == "start" {
            0
        } else {
            let end =
                asked.split_once('-').and_then(|(end, _)| end.parse::<usize>().ok()).ok_or_else(|| Exit::usage("a cursor is start or the one a page named"))?;
            if end > found.len() || cursor(end) != *asked {
                return Err(Exit::from(
                    "the issues before this cursor or the options changed. Repeat the options, or begin with --after start. --sort number moves least"
                        .to_owned(),
                ));
            }
            end
        };
        let range = if self.before.is_some() { at.saturating_sub(args.most())..at } else { at..found.len().min(at.saturating_add(args.most())) };
        Ok(Some(Page {
            total: found.len(),
            previous: (range.start > 0).then(|| cursor(range.start)),
            next: (range.end < found.len()).then(|| cursor(range.end)),
            range,
        }))
    }
}

impl Page {
    /// One line that says how to go on, or that this was all.
    pub fn line(&self) -> String {
        let place = match self.range.len() {
            0 => format!("none of {}", self.total),
            _ => format!("{}–{} of {}", self.range.start + 1, self.range.end, self.total),
        };
        match &self.next {
            Some(next) => format!("({place}, next: --after {next})\n"),
            None => format!("({place}, end)\n"),
        }
    }

    pub fn is_last(&self) -> bool {
        self.next.is_none()
    }

    pub fn json(&self, issues: &str) -> String {
        format!("{{\"total\":{},\"previous\":{},\"next\":{},\"issues\":{issues}}}", self.total, json!(self.previous), json!(self.next))
    }
}

/// `51: 40 Todo, 11 In Progress`, in the order of the workflow.
pub fn count(tracker: &Tracker, found: &[Issue], hidden: usize) -> String {
    let mut states = BTreeMap::new();
    for issue in found {
        states.entry(tracker.states.iter().position(|t| t.key == issue.state).unwrap_or(usize::MAX)).or_insert((0, tracker.state_name(&issue.state))).0 += 1;
    }
    let parts: Vec<_> = states.values().map(|(n, name)| format!("{n} {name}")).collect();
    let mut out = found.len().to_string();
    if !parts.is_empty() {
        out += &format!(": {}", parts.join(", "));
    }
    if hidden > 0 {
        out += &format!(" ({hidden} more in {}: --state backlog)", tracker.state_name(state::BACKLOG));
    }
    out + "\n"
}
