//! The day it is for a tracker, and its settings (PL-02, PL-03).
use super::{Exit, READ, Session};
use crate::rules::{self, SCALES, Tracker};
use clap::Args;
use std::{path::Path, process::Command};

const ZONES: &str = "/usr/share/zoneinfo";

/// The system knows the rules for each zone. Asked only if the tracker has one, because that takes a process.
pub fn today(s: &Session, tracker: &Tracker) -> Result<String, Exit> {
    let Some(zone) = &tracker.planning.zone else { return Ok(s.context.now.to_string()[..10].to_owned()) };
    let said = Command::new("date").arg("+%Y-%m-%d").env("TZ", zone).output().ok().filter(|o| o.status.success());
    let day = said.and_then(|o| String::from_utf8(o.stdout).ok()).map(|text| text.trim().to_owned()).filter(|day| rules::days_after(day, 0).is_some());
    day.ok_or_else(|| format!("cannot tell what day it is in {zone}, because the program date does not say it").into())
}

/// Today and the last day that is meant.
pub(super) fn until(s: &Session, tracker: &Tracker, when: &str) -> Result<(String, String), Exit> {
    let today = today(s, tracker)?;
    let wrong = || Exit::usage(format!("--due takes overdue, a period such as 7d or 2w, or a date such as 2026-12-31, not {when:?}"));
    let last = if when.eq_ignore_ascii_case("overdue") {
        // The day before today, as the text that sorts just below it.
        rules::Time(s.context.now.since(&today).map_err(Exit::usage)?.0 - 86_400).to_string()[..10].to_owned()
    } else if let Some((count, days)) = when.strip_suffix('d').map(|n| (n, 1)).or_else(|| when.strip_suffix('w').map(|n| (n, 7))) {
        let days = count.parse::<u64>().ok().and_then(|n| n.checked_mul(days)).filter(|n| *n < 100_000).ok_or_else(wrong)?;
        rules::days_after(&today, days).ok_or_else(wrong)?
    } else {
        rules::days_after(when, 0).ok_or_else(wrong)?
    };
    Ok((today, last))
}

#[derive(Args)]
pub struct Settings {
    /// The last sub-issue that closes also closes its parent, as Done if one of them is done, otherwise as Canceled
    #[arg(long, value_name = "BOOL")]
    close_parents: Option<bool>,
    /// A parent that is Done closes its open sub-issues, unless one still needs somebody
    #[arg(long, value_name = "BOOL")]
    close_children: Option<bool>,
    /// Whether a person can accept work with open points, with --despite and a reason
    #[arg(long, value_name = "BOOL")]
    exceptions: Option<bool>,
    /// Whether an agent can record with --told what a person said to a question that stops the work
    #[arg(long, value_name = "BOOL")]
    told_answers: Option<bool>,
    /// numbers (any), linear (1 to 5), fibonacci (1, 2, 3, 5, 8), exponential (1, 2, 4, 8, 16), shirts (XS to XL) or off
    #[arg(long, value_name = "SCALE")]
    estimates: Option<String>,
    /// Also the two next larger steps of the scale
    #[arg(long, value_name = "BOOL")]
    larger_estimates: Option<bool>,
    /// Whether a scale has 0 too
    #[arg(long, value_name = "BOOL")]
    zero_estimates: Option<bool>,
    /// Where a day ends for due dates, for example Europe/Berlin
    #[arg(long, value_name = "ZONE")]
    time_zone: Option<String>,
    /// Whether trk next takes work of the first open milestone first, after urgent work
    #[arg(long, value_name = "BOOL")]
    milestones_in_order: Option<bool>,
    /// Whether trk next follows the order that trk set --within priority gives issues of one priority
    #[arg(long, value_name = "BOOL")]
    priorities_in_order: Option<bool>,
    /// Make colleagues known who have not written anything yet
    #[arg(long, value_name = "NAMES", value_delimiter = ',')]
    add_member: Vec<String>,
    /// Take out a name that no open issue uses
    #[arg(long, value_name = "NAMES", value_delimiter = ',')]
    remove_member: Vec<String>,
}

/// What a command and the screen do alike.
pub fn change_settings(
    s: &mut Session,
    wanted: &rules::Settings,
    check: impl Fn(&dyn rules::View, rules::Decision<Tracker>) -> crate::storage::Result<rules::Decision<Tracker>>,
) -> Result<Tracker, Exit> {
    if let Some(zone) = &wanted.zone {
        // An unknown one would silently be UTC.
        let plain = !zone.is_empty() && !zone.starts_with('/') && zone.split('/').all(|part| !part.is_empty() && !part.starts_with('.'));
        if zone != "UTC" && !(plain && Path::new(ZONES).join(zone).is_file()) {
            return Err(Exit::usage(format!("no time zone {zone:?} in {ZONES}. Write it like Europe/Berlin")));
        }
    }
    Ok(s.change(|copy, context| check(copy, rules::set_settings(copy, context, wanted)?), |_| "settings".into())?)
}

/// What somebody has estimated is not changed behind their back.
pub fn beside_scale(s: &Session, tracker: &Tracker, wanted: &rules::Settings) -> Result<String, Exit> {
    if wanted.estimates.is_none() && wanted.larger.is_none() && wanted.zero.is_none() {
        return Ok(String::new());
    }
    let other: Vec<_> =
        s.copy_all()?.into_iter().filter(|i| i.estimate.is_some_and(|n| !tracker.planning.accepts(n))).map(|i| tracker.name(i.number)).collect();
    if other.is_empty() {
        return Ok(String::new());
    }
    let more = if other.len() > 10 { format!(" and {} more", other.len() - 10) } else { String::new() };
    Ok(format!("\nkept although not on this scale: {}{more}", other[..other.len().min(10)].join(", ")))
}

pub fn settings(args: Settings) -> Result<String, Exit> {
    let wanted = rules::Settings {
        close_parents: args.close_parents,
        close_children: args.close_children,
        exceptions: args.exceptions,
        told_answers: args.told_answers,
        estimates: args.estimates,
        larger: args.larger_estimates,
        zero: args.zero_estimates,
        zone: args.time_zone,
        in_order: args.milestones_in_order,
        placed: args.priorities_in_order,
        add_members: args.add_member,
        remove_members: args.remove_member,
    };
    let changes = wanted != rules::Settings::default();
    let mut s = Session::open()?;
    let mut age = String::new();
    let tracker = if changes {
        change_settings(&mut s, &wanted, |_, decision| Ok(decision))?
    } else {
        age = s.refresh(READ)?;
        s.tracker()?
    };
    let words = |on: bool| if on { "closes" } else { "does not close" };
    let (families, planning) = (&tracker.families, &tracker.planning);
    let also = [(planning.larger, " with larger steps"), (planning.zero, " and 0")].into_iter().filter(|(on, _)| *on).map(|(_, text)| text).collect::<String>();
    let out = format!(
        "{age}finished work goes to {} (trk finish-state)\nthe last sub-issue {} its parent (--close-parents)\na parent that is Done {} its sub-issues (--close-children)\nopen points {} (--exceptions)\nan answer to a blocking question {} (--told-answers)\nestimates: {}{} (--estimates {})\na day ends in {} (--time-zone)\ntrk next {} the order of the milestones (--milestones-in-order)\nand {} an order by hand within a priority (--priorities-in-order)\nmembers: {} (--add-member)",
        tracker.state_name(&tracker.finish_state),
        words(families.close_parents),
        words(families.close_children),
        if families.strict { "stop everybody from accepting the work" } else { "can be accepted by a person, with --despite and a reason" },
        if tracker.answers_at_terminal { "comes from a person at the terminal" } else { "can be recorded by the agent that was told it" },
        planning.scale(),
        if planning.scale() == SCALES[0] { "" } else { &also },
        SCALES.join("|"),
        planning.zone.as_deref().unwrap_or("UTC"),
        if planning.in_order { "follows" } else { "does not follow" },
        if planning.placed { "follows" } else { "does not follow" },
        tracker.members.iter().map(String::as_str).collect::<Vec<_>>().join(", "),
    );
    Ok(out + &beside_scale(&s, &tracker, &wanted)?)
}
