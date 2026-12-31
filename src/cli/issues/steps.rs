//! `trk ls --steps` and `--together`.
use super::{Exit, Session, brief::Projection, show};
use crate::rules::{self, Issue, Tracker};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

type Reply = (String, Vec<(u64, super::Shown)>);

/// Puts the open issues into their order. Those that wait for each other come last.
pub fn sorted(s: &Session, issues: &mut Vec<Issue>) -> Result<(BTreeSet<u64>, rules::Order), Exit> {
    issues.retain(Issue::is_open);
    let listed: BTreeSet<u64> = issues.iter().map(|i| i.number).collect();
    let order = rules::order(&s.copy, &s.context, &listed, s.queue(false)?.as_ref())?;
    issues.sort_by_key(|issue| order.steps.get(&issue.number).and_then(|step| step.step).unwrap_or(usize::MAX));
    Ok((listed, order))
}

/// The same for programs: the chosen fields of each issue, its step and what it waits for, with states.
pub(super) fn json(s: &Session, tracker: &Tracker, mut issues: Vec<Issue>, limit: usize, fields: &Projection) -> Result<Reply, Exit> {
    let (_, order) = sorted(s, &mut issues)?;
    if issues.len() > limit {
        return Err(Exit::usage(format!("{0} issues match. Set --limit {0} or filter", issues.len())));
    }
    let (rows, evidence) = fields.render(s, tracker, &issues)?;
    let mut rows: Vec<Value> = serde_json::from_str(&rows).map_err(|e| e.to_string())?;
    for (row, issue) in rows.iter_mut().zip(&issues) {
        let Some(step) = order.steps.get(&issue.number) else { continue };
        let mut after = Vec::new();
        for number in &step.after {
            let state = s.known(*number)?.map(|i| tracker.state_name(&i.state).to_owned());
            after.push(json!({"name": tracker.name(*number), "state": state}));
        }
        row["step"] = json!(step.step);
        row["after"] = json!(after);
    }
    let name = |number: Option<u64>| number.map(|n| tracker.name(n));
    let out = json!({"start": name(order.start.map(|(n, _)| n)), "next": name(order.next), "issues": rows});
    Ok((format!("{out}\n"), evidence))
}

/// What an issue waits for. Somebody has to know about a prerequisite that is not in the list, if there is one.
pub fn after(s: &Session, tracker: &Tracker, order: &rules::Order, number: u64, listed: Option<&BTreeSet<u64>>) -> Result<String, Exit> {
    let mut names = Vec::new();
    for number in order.steps.get(&number).iter().flat_map(|step| &step.after) {
        let missing = listed.is_some_and(|listed| !listed.contains(number));
        let state = if missing { s.known(*number)?.map(|i| format!(" {}, not listed", tracker.state_name(&i.state))) } else { None };
        names.push(tracker.name(*number) + &state.unwrap_or_default());
    }
    Ok(if names.is_empty() { String::new() } else { format!(" (after {})", names.join(", ")) })
}

/// Prints the issues by step and says where to start.
pub(super) fn ordered(s: &Session, tracker: &Tracker, mut issues: Vec<Issue>, limit: usize) -> Result<String, Exit> {
    let (listed, order) = sorted(s, &mut issues)?;
    let last = usize::MAX;
    let step = |issue: &Issue| order.steps.get(&issue.number).and_then(|step| step.step).unwrap_or(last);
    let mut out = String::new();
    let mut shown = None;
    for issue in issues.iter().take(limit) {
        let now = step(issue);
        if shown != Some(now) {
            out += &if now == last { "wait for each other, see trk doctor\n".into() } else { format!("step {now}\n") };
            shown = Some(now);
        }
        out += &show::line(tracker, issue);
        out += &after(s, tracker, &order, issue.number, Some(&listed))?;
        out.push('\n');
    }
    if issues.len() > limit {
        writeln!(out, "({limit} of {}, all: add --limit {})", issues.len(), issues.len()).unwrap();
    }
    out += &loose(tracker, &order.loose);
    let Some((start, equal)) = order.start else {
        return Ok(out + "none of them can be claimed now\n");
    };
    let priority = issues.iter().find(|i| i.number == start).map(show::priority_name).filter(|p| !p.is_empty()).map_or("no priority".into(), str::to_lowercase);
    write!(out, "start with {}: {priority}, {} wait for it", tracker.name(start), order.steps[&start].behind).unwrap();
    if equal > 0 {
        write!(out, ", {equal} more are as good").unwrap();
    }
    if let Some(next) = order.next.filter(|next| *next != start) {
        write!(out, ". trk next would take {}", tracker.name(next)).unwrap();
    }
    out.push('\n');
    Ok(out)
}

/// Says which parts do not share the wait of their parent, with the command that makes them wait.
pub fn loose(tracker: &Tracker, found: &[rules::Loose]) -> String {
    let mut out = String::new();
    for one in found {
        let names = one.parts.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ");
        let ids = one.parts.iter().map(u64::to_string).collect::<Vec<_>>().join(" ");
        let (parts, verb) = if one.parts.len() == 1 { ("part", "does") } else { ("parts", "do") };
        let (parent, blocker) = (tracker.name(one.parent), tracker.name(one.blocker));
        writeln!(out, "{parent} waits for {blocker}, but its {parts} {names} {verb} not: trk set {ids} --blocked-by {}", one.blocker).unwrap();
    }
    out
}

/// Suggests what one session could do in one go. It changes nothing.
pub(super) fn together(s: &Session, tracker: &Tracker, issues: &[Issue]) -> Result<String, Exit> {
    const MOST: usize = 8;
    let mut free = Vec::new();
    for issue in issues.iter().filter(|i| i.is_open() && !i.batch && i.run().is_none()) {
        let in_batch = issue.parent.map(|p| s.known(p)).transpose()?.flatten().is_some_and(|p| p.batch);
        if !in_batch && !s.children(issue.number)?.iter().any(Issue::is_open) {
            free.push(issue);
        }
    }
    // What is rare shows only in all open issues. A narrow filter would make anything look rare.
    let open: Vec<_> = s.copy_all()?.into_iter().filter(Issue::is_open).collect();
    let mut found: BTreeMap<Vec<u64>, Vec<String>> = BTreeMap::new();
    for (numbers, names) in rules::together(&open.iter().collect::<Vec<_>>()) {
        let mut able: Vec<_> = free.iter().filter(|i| numbers.contains(&i.number)).collect();
        // Whoever waits for something outside would hold up the whole group.
        loop {
            let inside: BTreeSet<u64> = able.iter().map(|i| i.number).collect();
            able.retain(|i| i.blocked_by.iter().all(|b| inside.contains(b) || open.iter().all(|o| o.number != *b)));
            if able.len() == inside.len() {
                break;
            }
        }
        if able.len() > 1 {
            let inside: Vec<u64> = able.iter().map(|i| i.number).collect();
            let ends = |name: &str| name.strip_prefix(rules::WAITS).is_none_or(|ends| ends.split(' ').all(|n| n.parse().is_ok_and(|n| inside.contains(&n))));
            let known = found.entry(inside.clone()).or_default();
            for name in names.into_iter().filter(|name| ends(name)) {
                if !known.contains(&name) {
                    known.push(name);
                }
            }
        }
    }
    // Part of a longer row, with nothing else in common.
    let rows: Vec<Vec<u64>> = found.keys().cloned().collect();
    let part = |numbers: &Vec<u64>| rows.iter().any(|row| row.len() > numbers.len() && numbers.iter().all(|n| row.contains(n)));
    found.retain(|numbers, names| !(names.iter().all(|name| name.starts_with(rules::WAITS)) && part(numbers)));
    let mut groups: Vec<_> = found.into_iter().collect();
    groups.sort_by_key(|(numbers, names)| (Reverse(names.len()), numbers.len()));
    let mut out = String::new();
    for (numbers, names) in groups.iter().take(MOST) {
        let ids: Vec<_> = numbers.iter().map(u64::to_string).collect();
        let reason = |name: &String| {
            let by: Vec<_> =
                free.iter().filter(|i| numbers.contains(&i.number) && i.touched().any(|path| path == *name)).map(|i| tracker.name(i.number)).collect();
            if by.is_empty() { name.clone() } else { format!("{name} (changed by {})", by.join(" and ")) }
        };
        let (waits, names): (Vec<_>, Vec<_>) = names.iter().partition(|name| name.starts_with(rules::WAITS));
        let pair = |name: &String| {
            let mut ends = name[rules::WAITS.len()..].split(' ').map(|n| format!("{}-{n}", tracker.key));
            format!("{} waits for {}", ends.next().unwrap_or_default(), ends.next().unwrap_or_default())
        };
        let common = names.iter().take(4).map(|name| reason(name)).collect::<Vec<_>>().join(", ");
        let common = (!common.is_empty()).then(|| format!("all name {common}"));
        let why = common.into_iter().chain(waits.iter().take(4).map(|name| pair(name))).collect::<Vec<_>>().join(", ");
        writeln!(out, "{why}: trk batch \"title\" {}", ids.join(" ")).unwrap();
        for issue in free.iter().filter(|i| numbers.contains(&i.number)) {
            writeln!(out, "  {}", show::line(tracker, issue)).unwrap();
        }
    }
    if groups.len() > MOST {
        writeln!(out, "({} more suggestions. Filter to see them)", groups.len() - MOST).unwrap();
    }
    Ok(if out.is_empty() { "no two of these issues name the same rare file or reference, or wait for each other\n".into() } else { out })
}
