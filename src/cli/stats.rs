//! `trk stats`: figures about finished work, `docs/specs/budgets.md#what-is-recorded`.

use super::{Exit, markdown, session::Session, show};
use crate::rules::{self, Issue, Stats, Time, Tracker};
use clap::{Args, ValueEnum};
use serde_json::{Value, json};
use std::{collections::BTreeSet, time::Duration};

#[derive(Args)]
pub struct Figures {
    /// 12h, 7d, 4w or a date such as 2026-12-01
    #[arg(long, default_value = "30d", value_name = "PERIOD")]
    since: String,
    /// Only issues of this milestone: M1, a title or none
    #[arg(long, value_name = "NAME")]
    milestone: Option<String>,
    /// Only issues of this project, or none
    #[arg(long, value_name = "NAME")]
    project: Option<String>,
    /// One line for each. batch compares batches with single issues
    #[arg(long)]
    by: Option<By>,
    /// A table for people
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// Times in seconds, unknown values as null
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum By {
    Member,
    Agent,
    Label,
    Milestone,
    Week,
    Batch,
}

impl By {
    fn title(self) -> &'static str {
        match self {
            Self::Member => "Member",
            Self::Agent => "Agent",
            Self::Label => "Label",
            Self::Milestone => "Milestone",
            Self::Week => "Week",
            Self::Batch => "Batch",
        }
    }
}

const DAY: u64 = 86_400;

pub fn stats(args: &Figures) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let from = s.context.now.since(&args.since).map_err(Exit::usage)?;
    let age = s.refresh(Duration::from_secs(30))?;
    if args.json {
        super::issues::current(&age)?;
    }
    let (tracker, mut issues) = (s.tracker()?, s.copy_all()?);
    if let Some(wanted) = args.milestone.as_ref().map(|name| super::issues::milestone_filter(&tracker, name)).transpose()? {
        issues.retain(|i| i.milestone == wanted);
    }
    if let Some(wanted) = args.project.as_ref().map(|name| super::issues::project_filter(&tracker, name)).transpose()? {
        issues.retain(|i| tracker.project_of(i).map(|project| &project.key) == wanted.as_ref());
    }
    // What happens in this second belongs to the period.
    let to = s.context.now.plus(1);
    let all = rules::stats(&tracker, &issues, from, to, |_| true);
    let Some(by) = args.by else {
        return Ok(if args.json {
            row(None, &all).to_string()
        } else if args.markdown {
            age + &markdown::table(&head(""), &[cells("all", &all)])
        } else {
            age + &summary(from, &all)
        });
    };
    let lines: Vec<(String, Stats)> = if let By::Week = by {
        // 1970-01-01 was a Thursday.
        let monday = |at: Time| (at.0 / DAY).saturating_sub((at.0 / DAY + 3) % 7) * DAY;
        let weeks = (monday(from)..to.0).step_by(7 * DAY as usize);
        weeks
            .map(|week| {
                let (start, end) = (Time(week.max(from.0)), Time((week + 7 * DAY).min(to.0)));
                (format!("week of {}", &Time(week).to_string()[..10]), rules::stats(&tracker, &issues, start, end, |_| true))
            })
            .collect()
    } else {
        let names: BTreeSet<_> = issues.iter().flat_map(|i| lines(&tracker, by, i, &issues)).collect();
        let of = |name: &String| rules::stats(&tracker, &issues, from, to, |i| lines(&tracker, by, i, &issues).contains(name));
        names
            .iter()
            .map(|name| (name.clone(), of(name)))
            .filter(|(_, s)| s.created + s.finished + s.canceled + s.runs() + s.accepted + s.sent_back > 0)
            .collect()
    };
    if args.json {
        return Ok(Value::Array(lines.iter().map(|(name, s)| row(Some(name), s)).collect()).to_string());
    }
    if args.markdown {
        return Ok(age + &markdown::table(&head(by.title()), &lines.iter().map(|(name, s)| cells(name, s)).collect::<Vec<_>>()));
    }
    let line = |(name, s): &(String, Stats)| {
        let times = [("agent", s.agent_time), ("waiting", s.waiting_time), ("total", s.total_time)];
        let times = times.iter().filter_map(|(what, time)| Some(format!("{what} {}", duration((*time)?))));
        let times: Vec<_> = times.chain(token_cell(s).map(|amount| format!("tokens {amount}"))).collect();
        format!(
            "{name}: {} finished, {} sent back, {} stuck{}{}\n",
            s.finished,
            s.sent_back,
            s.stuck,
            if times.is_empty() { "" } else { "; " },
            times.join(", ")
        )
    };
    Ok(age + &if lines.is_empty() { "nothing happened in this period".into() } else { lines.iter().map(line).collect::<String>() })
}

/// The lines an issue counts in. A part of a batch belongs to whoever worked on the batch.
fn lines(tracker: &Tracker, by: By, issue: &Issue, all: &[Issue]) -> Vec<String> {
    let batch = issue.parent.and_then(|parent| all.iter().find(|i| i.number == parent && i.batch));
    let work = batch.unwrap_or(issue);
    match by {
        By::Member => vec![work.assignee.clone().unwrap_or_else(|| "nobody".into())],
        By::Agent => vec![work.runs.last().map_or("not claimed".into(), |run| run.agent.clone().unwrap_or_else(|| "by hand".into()))],
        By::Label if issue.labels.is_empty() => vec!["no label".into()],
        By::Label => tracker.label_names(&issue.labels).into_iter().map(str::to_owned).collect(),
        By::Milestone => vec![show::milestone(tracker, issue).unwrap_or_else(|| "no milestone".into())],
        By::Batch => vec![if work.batch { "in batches".into() } else { "single".into() }],
        By::Week => Vec::new(),
    }
}

fn summary(from: Time, s: &Stats) -> String {
    let times: Vec<_> = [(s.agent_time, "with the agent"), (s.waiting_time, "waiting for a person"), (s.total_time, "from new to done")]
        .iter()
        .filter_map(|(time, what)| Some(format!("{} {what}", duration((*time)?))))
        .collect();
    let mut out = format!("since {}: {} created, {} finished, {} canceled, {} open now\n", show::moment(from), s.created, s.finished, s.canceled, s.open);
    out += &format!("runs: {} ended: {} handed over, {} stuck, {} released, {} expired\n", s.runs(), s.handed_over, s.stuck, s.released, s.expired);
    out += &format!("reviews: {} accepted, {} sent back\n", s.accepted, s.sent_back);
    if !times.is_empty() {
        out += &format!("median per finished issue: {}\n", times.join(", "));
    }
    if let Some(tokens) = s.tokens {
        out += &format!("tokens: {tokens}\n");
    }
    if let Some(info) = unknown(s) {
        out += &format!("tokens: {info}\n");
    }
    out
}

fn unknown(s: &Stats) -> Option<String> {
    let n = s.runs_without_tokens;
    match (n, s.runs()) {
        (0, _) => None,
        (1, 1) => Some("unknown for 1 run".into()),
        (_, all) if n == all => Some(format!("unknown for all {all} runs")),
        (_, all) => Some(format!("unknown for {n} of {all} runs")),
    }
}

fn token_cell(s: &Stats) -> Option<String> {
    match (s.tokens.map(|tokens| tokens.to_string()), unknown(s)) {
        (Some(total), Some(info)) => Some(format!("{total}, {info}")),
        (total, info) => total.or(info),
    }
}

const HEAD: [&str; 10] = ["Finished", "Created", "Handed over", "Stuck", "Accepted", "Sent back", "Agent", "Waiting", "Total", "Tokens"];

fn head(first: &str) -> [&str; 11] {
    std::array::from_fn(|i| if i == 0 { first } else { HEAD[i - 1] })
}

fn cells(name: &str, s: &Stats) -> Vec<String> {
    let counts = [s.finished, s.created, s.handed_over, s.stuck, s.accepted, s.sent_back].map(|n| n.to_string());
    let times = [s.agent_time, s.waiting_time, s.total_time].map(|t| t.map(duration).unwrap_or_default());
    [name.to_owned()].into_iter().chain(counts).chain(times).chain([token_cell(s).unwrap_or_default()]).collect()
}

fn row(name: Option<&String>, stats: &Stats) -> Value {
    let mut row = json!(stats);
    if let Some(name) = name {
        row["name"] = json!(name);
    }
    row
}

pub fn duration(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / DAY, seconds / 3_600 % 24, seconds / 60 % 60);
    match (days, hours, minutes) {
        (0, 0, 0) => format!("{seconds}s"),
        (0, 0, _) => format!("{minutes}m"),
        (0, _, _) => format!("{hours}h {minutes}m"),
        _ => format!("{days}d {hours}h"),
    }
}

#[cfg(test)]
mod tests {
    use crate::usage::{Count, Tokens};

    /// The figures of the first run with a real agent.
    #[test]
    fn tokens_are_rounded_to_the_nearest_thousand() {
        assert_eq!(
            Tokens { input: Count::Exact(20_256), cached: Count::Exact(259_663), output: Count::Exact(2_014) }.to_string(),
            "20k input, 260k cached input, 2k output"
        );
    }
}
