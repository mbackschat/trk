//! `trk sprint`, `docs/specs/sprints.md`.
use super::{Exit, issues, reading, session::Session, show};
use crate::rules::{self, Amount, Issue, Sprint, SprintEdit, SprintReport, Time, Tracker};
use clap::Args;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, process::Command, time::Duration};

/// As many open issues as a report shows.
const MOST: usize = 10;

#[derive(Args)]
#[command(after_help = r#"Examples:
  trk sprint --start 2027-01-04 --weeks 2      plans twelve sprints of two weeks
  trk set 17 18 --sprint current               puts issues into one
  trk sprint                                   how the current one stands
  trk sprint previous --label api              the report of the last one for one team"#)]
pub struct Sprints {
    /// current, next, previous or S4 [default: the current one]
    which: Option<String>,
    /// The first day of the next one, for example 2027-01-04. The others follow, and a current one ends the day before
    #[arg(long, value_name = "DATE")]
    start: Option<String>,
    /// How long each takes that has not begun [default: 2]
    #[arg(long, value_name = "N")]
    weeks: Option<u32>,
    /// Weeks between two of them [default: 0]
    #[arg(long, value_name = "N")]
    pause: Option<u32>,
    /// How many are planned that have not begun [default: 12]
    #[arg(long, value_name = "N")]
    plan: Option<usize>,
    /// What this one is about, or '' for nothing
    #[arg(long, value_name = "TEXT")]
    goal: Option<String>,
    /// Another last day for this one
    #[arg(long, value_name = "DATE")]
    last: Option<String>,
    /// Count only issues with all of these labels, for example those of one team
    #[arg(long, value_name = "NAMES", value_delimiter = ',', conflicts_with_all = ["start", "weeks", "pause", "plan", "goal", "last", "ics"])]
    label: Vec<String>,
    /// One line for each
    #[arg(long, conflicts_with_all = ["which", "ics"])]
    all: bool,
    /// All of them as iCalendar, for the calendar of a team
    #[arg(long, conflicts_with_all = ["which", "json"])]
    ics: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

impl Sprints {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let mut edit = SprintEdit {
            start: self.start,
            weeks: self.weeks,
            pause: self.pause,
            plan: self.plan,
            which: self.which.clone(),
            goal: self.goal,
            last: self.last,
            ..SprintEdit::default()
        };
        let layout = edit.start.is_some() || edit.weeks.is_some() || edit.pause.is_some() || edit.plan.is_some();
        if layout && self.which.is_some() {
            return Err(Exit::usage("--start, --weeks, --pause and --plan are about all sprints to come. For one of them: trk sprint S4 --last DATE"));
        }
        if self.json && self.ics {
            return Err(Exit::usage("--ics has a format of its own"));
        }
        if layout || edit.goal.is_some() || edit.last.is_some() {
            s.refresh(Duration::from_secs(30))?;
            let tracker = s.tracker()?;
            edit.today = issues::planning::today(&s, &tracker)?;
            let zone = tracker.planning.zone.as_deref();
            for day in rules::sprint_days(&tracker, &edit, s.context.now) {
                let at = midnight(&day, zone)?;
                edit.midnights.insert(day, at);
            }
            let changed = s.change(|copy, context| rules::edit_sprints(copy, context, &edit), |_| "sprints changed".into())?;
            let all = s.copy_all()?;
            let every = |_: &Issue| true;
            let full = |sprint: &&Sprint| record(&changed, sprint, &rules::sprint_report(&changed, &all, sprint, s.context.now, every), s.context.now);
            if !layout {
                let sprint = changed.find_sprint(self.which.as_deref().unwrap_or("current"), s.context.now)?;
                if self.json {
                    return Ok(full(&sprint).to_string());
                }
                return Ok(line(&changed, &all, sprint, s.context.now));
            }
            let coming: Vec<_> = changed.sprints().iter().filter(|sprint| !sprint.has_ended(s.context.now)).collect();
            if self.json {
                return Ok(Value::Array(coming.iter().map(full).collect()).to_string());
            }
            return Ok(match coming[..] {
                [] => "no further sprints\n".into(),
                [one] => line(&changed, &all, one, s.context.now),
                [first, .., last] => {
                    let more = format!("({} in all, up to {} on {}: trk sprint --all)\n", coming.len(), last.name(), last.last);
                    line(&changed, &all, first, s.context.now) + &line(&changed, &all, coming[1], s.context.now) + &more
                }
            });
        }
        let age = s.refresh(issues::READ)?;
        let (tracker, now) = (s.tracker()?, s.context.now);
        if self.ics {
            return Ok(calendar(&tracker, now));
        }
        let all = s.copy_all()?;
        let labels = rules::LabelScope::new(&self.label, &[], &[], None, None).map_err(Exit::usage)?.resolve(&tracker)?;
        let report = |sprint: &Sprint| rules::sprint_report(&tracker, &all, sprint, now, |issue| labels.matches(issue));
        if self.all {
            if self.json {
                issues::current(&age)?;
                let list = tracker.sprints().iter().map(|sprint| record(&tracker, sprint, &report(sprint), now));
                return Ok(Value::Array(list.collect()).to_string());
            }
            let lines: String = tracker.sprints().iter().map(|sprint| short(sprint, &report(sprint), now)).collect();
            return Ok(age + if lines.is_empty() { tracker.find_sprint("current", now).err().unwrap_or_default() } else { lines }.as_str());
        }
        let found = match &self.which {
            Some(name) => tracker.find_sprint(name, now)?,
            // During a pause people look ahead, and after the last one back.
            None => tracker
                .find_sprint("current", now)
                .or_else(|why| tracker.find_sprint("next", now).or_else(|_| tracker.find_sprint("previous", now)).map_err(|_| why))?,
        };
        let report = report(found);
        if self.json {
            issues::current(&age)?;
            return Ok(record(&tracker, found, &report, now).to_string());
        }
        if let Some(reader) = reading::Reader::here() {
            return Ok(age + &for_a_person(&reader, &tracker, &all, found, &report, now));
        }
        Ok(age + &whole(&tracker, &all, found, &report, now))
    }
}

/// When a day begins. The system knows when the clocks change.
fn midnight(day: &str, zone: Option<&str>) -> Result<Time, Exit> {
    let Some(zone) = zone else { return format!("{day}T00:00:00Z").parse().map_err(|_| Exit::usage(format!("no date {day:?}"))) };
    // In some zones the clocks change at midnight, so that this hour does not exist.
    let said = ["00:00:00", "01:00:00"].iter().find_map(|hour| {
        let mut command = Command::new("date");
        let at = format!("{day} {hour}");
        if cfg!(target_os = "macos") {
            command.args(["-j", "-f", "%Y-%m-%d %H:%M:%S", &at, "+%s"]);
        } else {
            command.args(["-d", &at, "+%s"]);
        }
        let output = command.env("TZ", zone).output().ok().filter(|output| output.status.success())?;
        String::from_utf8(output.stdout).ok()?.trim().parse().ok().map(Time)
    });
    said.ok_or_else(|| format!("cannot tell when {day} begins in {zone}, because the program date does not say it").into())
}

/// `S3 2027-01-04 to 2027-01-17, 6 days left`
fn period(sprint: &Sprint, now: Time) -> String {
    let days = |seconds: u64| match seconds.div_ceil(86_400) {
        1 => "1 day".to_owned(),
        n => format!("{n} days"),
    };
    let place = if sprint.has_ended(now) {
        "ended".into()
    } else if now < sprint.starts {
        format!("begins in {}", days(sprint.starts.0 - now.0))
    } else {
        format!("{} left", days(sprint.ends.0 - now.0))
    };
    format!("{} {} to {}, {place}", sprint.name(), sprint.first, sprint.last)
}

fn goal(sprint: &Sprint) -> String {
    if sprint.goal.is_empty() { String::new() } else { format!("  {}", sprint.goal) }
}

fn line(tracker: &Tracker, issues: &[Issue], sprint: &Sprint, now: Time) -> String {
    short(sprint, &rules::sprint_report(tracker, issues, sprint, now, |_| true), now)
}

fn short(sprint: &Sprint, found: &SprintReport, now: Time) -> String {
    format!("{} {}/{}{}\n", period(sprint, now), found.finished.issues, found.total.issues, goal(sprint))
}

fn record(tracker: &Tracker, sprint: &Sprint, found: &SprintReport, now: Time) -> Value {
    let names = |numbers: &[u64]| numbers.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>();
    let mut out = json!({
        "name": sprint.name(), "first": sprint.first, "last": sprint.last, "starts": sprint.starts, "ends": sprint.ends, "goal": sprint.goal,
        "ended": sprint.has_ended(now), "finished": found.finished, "total": found.total, "capacity": found.capacity,
    });
    let lists: BTreeMap<_, _> = [
        ("planned", &found.planned),
        ("carried_in", &found.carried_in),
        ("later", &found.later),
        ("taken_out", &found.taken_out),
        ("done", &found.done),
        ("canceled", &found.canceled),
        ("open", &found.open),
        ("afterwards", &found.afterwards),
        ("outside", &found.outside),
    ]
    .into_iter()
    .collect();
    for (name, numbers) in lists {
        out[name] = json!(names(numbers));
    }
    out
}

/// How it stands in one call, or how it stood when it ended (BU-79).
fn whole(tracker: &Tracker, issues: &[Issue], sprint: &Sprint, found: &SprintReport, now: Time) -> String {
    let (ended, begun) = (sprint.has_ended(now), sprint.starts <= now);
    let mut out = period(sprint, now) + &goal(sprint) + "\n";
    if begun {
        let of = |a: Amount, b: Amount| if b.points == 0 { format!("{} of {}", a.issues, b.issues) } else { format!("{} of {}", a.words(), b.words()) };
        let _ = write!(out, "finished {}; planned {}", of(found.finished, found.total), found.planned.len());
    } else {
        let _ = write!(out, "planned {}", found.total.words());
    }
    for (numbers, words) in [(&found.carried_in, "carried over"), (&found.later, "added later"), (&found.taken_out, "taken out"), (&found.canceled, "canceled")]
    {
        if !numbers.is_empty() {
            let _ = write!(out, ", {} {words}", numbers.len());
        }
    }
    out.push('\n');
    match &found.capacity {
        Some(capacity) => {
            let _ = writeln!(out, "capacity about {}, as in {}", capacity.amount.words(), capacity.of.join(", "));
        }
        None if !ended => out += "capacity: unknown until a sprint has ended\n",
        None => {}
    }
    let names = |numbers: &[u64]| {
        let more = if numbers.len() > MOST { format!(" and {} more", numbers.len() - MOST) } else { String::new() };
        numbers.iter().take(MOST).map(|n| tracker.name(*n)).collect::<Vec<_>>().join(" ") + &more
    };
    let last = tracker.sprints().last().is_some_and(|last| last.has_ended(now));
    if ended {
        for (numbers, words) in [
            (&found.done, "finished"),
            (&found.open, if tracker.sprints().last() == Some(sprint) { "not finished" } else { "not finished, so carried over" }),
            (&found.taken_out, "taken out"),
            (&found.afterwards, "finished after the end"),
        ] {
            if !numbers.is_empty() {
                let _ = writeln!(out, "{words}: {}", names(numbers));
            }
        }
    } else {
        let mut open: Vec<_> = issues.iter().filter(|issue| found.open.contains(&issue.number)).collect();
        open.sort_by_key(|issue| (tracker.states.iter().rev().position(|state| state.key == issue.state), tracker.turn(issue, now), issue.number));
        out.extend(open.iter().take(MOST).map(|issue| show::line(tracker, issue) + "\n"));
        if open.len() > MOST {
            let _ = writeln!(out, "({} more: trk ls --sprint {})", open.len() - MOST, sprint.name());
        }
    }
    if !found.outside.is_empty() {
        let _ = writeln!(out, "finished without a sprint: {}", names(&found.outside));
    }
    // Those who look back at an older one do not ask what comes next.
    out.extend(tracker.find_sprint("next", now).err().filter(|_| !ended || last).map(|why| why + "\n"));
    out
}

/// The same as [`whole`] with a heading for each part.
fn for_a_person(reader: &reading::Reader, tracker: &Tracker, issues: &[Issue], sprint: &Sprint, found: &SprintReport, now: Time) -> String {
    let ended = sprint.has_ended(now);
    let mut facts = vec![("Period", period(sprint, now).trim_start_matches(&sprint.name()).trim().to_owned())];
    if sprint.starts <= now {
        facts.push(("Finished", format!("{} of {}", found.finished.words(), found.total.words())));
    }
    facts.push(("Planned", if sprint.starts <= now { found.planned.len().to_string() } else { found.total.words() }));
    match &found.capacity {
        Some(capacity) => facts.push(("Capacity", format!("about {}, as in {}", capacity.amount.words(), capacity.of.join(", ")))),
        None if !ended => facts.push(("Capacity", "unknown until a sprint has ended".into())),
        None => {}
    }
    for (name, numbers) in [("Carried over", &found.carried_in), ("Added later", &found.later), ("Taken out", &found.taken_out), ("Canceled", &found.canceled)]
    {
        if !numbers.is_empty() {
            facts.push((name, numbers.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ")));
        }
    }
    let rows =
        |numbers: &[u64]| numbers.iter().filter_map(|n| issues.iter().find(|issue| issue.number == *n)).map(|issue| reading::row(tracker, issue)).collect();
    let mut open: Vec<_> = issues.iter().filter(|issue| found.open.contains(&issue.number)).collect();
    open.sort_by_key(|issue| (tracker.states.iter().rev().position(|state| state.key == issue.state), tracker.turn(issue, now), issue.number));
    let lists = [
        (if ended { "Not finished" } else { "Open issues" }, open.into_iter().map(|issue| reading::row(tracker, issue)).collect()),
        ("Finished", rows(&found.done)),
        ("Finished after the end", rows(&found.afterwards)),
        ("Finished without a sprint", rows(&found.outside)),
    ];
    reader.plan(&format!("Sprint {}", sprint.name()), &facts, ("Goal", &sprint.goal), &lists)
}

/// RFC 5545. The day after the last one ends an entry that takes whole days.
fn calendar(tracker: &Tracker, now: Time) -> String {
    let compact = |text: &str| text.replace(['-', ':'], "");
    let mut lines = vec!["BEGIN:VCALENDAR".to_owned(), "VERSION:2.0".into(), "PRODID:-//trk//sprints//EN".into()];
    for sprint in tracker.sprints() {
        let end = rules::days_after(&sprint.last, 1).unwrap_or_else(|| sprint.last.clone());
        let words =
            format!("{} {}{}", tracker.key, sprint.name(), goal(sprint)).replace('\\', "\\\\").replace(',', "\\,").replace(';', "\\;").replace('\n', "\\n");
        lines.extend([
            "BEGIN:VEVENT".into(),
            format!("UID:{}-{}@trk", tracker.key, sprint.name()),
            format!("DTSTAMP:{}", compact(&now.to_string())),
            format!("DTSTART;VALUE=DATE:{}", compact(&sprint.first)),
            format!("DTEND;VALUE=DATE:{}", compact(&end)),
            format!("SUMMARY:{words}"),
            "TRANSP:TRANSPARENT".into(),
            "END:VEVENT".into(),
        ]);
    }
    lines.push("END:VCALENDAR".into());
    lines.iter().map(|line| fold(line) + "\r\n").collect()
}

/// No line may have more than 75 bytes. The rest goes on after a space.
fn fold(line: &str) -> String {
    let (mut out, mut length) = (String::new(), 0);
    for letter in line.chars() {
        if length + letter.len_utf8() > 74 {
            out += "\r\n ";
            length = 1;
        }
        out.push(letter);
        length += letter.len_utf8();
    }
    out
}
