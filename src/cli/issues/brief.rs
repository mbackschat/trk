//! Shared progress and local notices for deciding what to reopen.

use super::{Exit, Issue, Session, Shown, family, remember_projection, show};
use crate::rules::Tracker;
use serde_json::json;
use std::{collections::BTreeMap, fmt::Write};

const FIELDS: &[&str] = &[
    "met_count",
    "criterion_count",
    "open_questions",
    "blocking_questions",
    "unread_decisions",
    "pending_notes",
    "next_step",
    "stage",
    "copy_age",
    "milestone_progress",
];

pub(super) struct Projection<'a> {
    regular: String,
    derived: Vec<&'a str>,
}

impl<'a> Projection<'a> {
    pub(super) fn parse(fields: &'a str) -> Result<Self, Exit> {
        let mut regular = Vec::new();
        let mut derived = Vec::new();
        for field in fields.split(',').map(str::trim) {
            if FIELDS.contains(&field) || family::FIELDS.contains(&field) {
                derived.push(field);
            } else if show::FIELDS.contains(&field) {
                regular.push(field);
            } else {
                let valid = [show::FIELDS, FIELDS, family::FIELDS].concat().join(", ");
                return Err(Exit::usage(format!("unknown field \"{field}\". Valid: {valid}")));
            }
        }
        Ok(Self { regular: regular.join(","), derived })
    }

    pub(super) fn has_derived(&self) -> bool {
        !self.derived.is_empty()
    }

    pub(super) fn render(&self, s: &Session, tracker: &Tracker, issues: &[Issue]) -> Result<(String, Vec<(u64, Shown)>), Exit> {
        let pending = if self.derived.contains(&"pending_notes") && !issues.is_empty() { pending_counts(s)? } else { BTreeMap::new() };
        let family = self.derived.iter().any(|field| family::FIELDS.contains(field)).then(|| family::Family::read(s)).transpose()?;
        let all = if self.derived.contains(&"milestone_progress") { s.copy_all()? } else { Vec::new() };
        let mut evidence = Vec::new();
        let mut rows = Vec::with_capacity(issues.len());
        for issue in issues {
            let mut row = if self.regular.is_empty() {
                json!({})
            } else {
                remember_projection(issue, &self.regular, &mut evidence);
                show::json(tracker, issue, &self.regular)
            };
            for &field in &self.derived {
                row[field] = match field {
                    "met_count" => json!(met(issue)),
                    "criterion_count" => json!(issue.criteria.len()),
                    "open_questions" => json!(open_questions(issue).count()),
                    "blocking_questions" => json!(open_questions(issue).filter(|q| q.blocking).count()),
                    "unread_decisions" => json!(unread(s, issue)?),
                    "pending_notes" => json!(pending.get(&issue.number).copied().unwrap_or_default()),
                    "next_step" => json!(issue.progress.next),
                    "stage" => json!(crate::rules::stage(tracker, issue)),
                    "copy_age" => json!(s.copy_seconds()?),
                    "milestone_progress" => json!(issue.milestone.and_then(|number| tracker.milestone(number)).map(|milestone| {
                        let (done, issues) = crate::rules::milestone_progress(tracker, &all, milestone.number);
                        json!({"name": milestone.name(), "title": milestone.title, "done": done, "issues": issues})
                    })),
                    field => json!(family.as_ref().map(|family| family.value(tracker, issue, field))),
                };
            }
            rows.push(row.to_string());
        }
        Ok((format!("[{}]", rows.join(",\n")), evidence))
    }
}

pub(super) fn lines(s: &Session, tracker: &Tracker, issues: &[Issue], out: &mut String) -> Result<(), Exit> {
    if issues.is_empty() {
        return Ok(());
    }
    let pending = pending_counts(s)?;
    for issue in issues {
        let open = open_questions(issue).count();
        let _ = write!(out, "{} {} {}/{} {open} open {}", issue.number, issue.updated, met(issue), issue.criteria.len(), preview(&issue.title));
        if !issue.progress.next.trim().is_empty() {
            let _ = write!(out, " → {}", preview(&issue.progress.next));
        }
        count(out, open_questions(issue).filter(|q| q.blocking).count(), "blocking");
        let unread = unread(s, issue)?;
        count(out, unread, if unread == 1 { "unread decision" } else { "unread decisions" });
        count(out, pending.get(&issue.number).copied().unwrap_or_default(), "pending");
        if issue.batch {
            out.push_str(" (batch)");
        }
        if let Some(parent) = issue.parent {
            let _ = write!(out, " (part of {})", tracker.name(parent));
        }
        out.push('\n');
    }
    Ok(())
}

fn count(out: &mut String, number: usize, label: &str) {
    if number > 0 {
        let _ = write!(out, " ({number} {label})");
    }
}

fn met(issue: &Issue) -> usize {
    issue.criteria.iter().filter(|criterion| criterion.done).count()
}

fn open_questions(issue: &Issue) -> impl Iterator<Item = &crate::rules::Question> {
    issue.questions().iter().filter(|question| question.answers.is_empty())
}

fn unread(s: &Session, issue: &Issue) -> Result<usize, Exit> {
    let decisions = issue.decisions();
    if decisions.is_empty() {
        return Ok(0);
    }
    let seen = s.for_correction(issue.number)?.answers;
    Ok(decisions.iter().filter(|&(number, decision)| seen.get(number) != Some(decision)).count())
}

fn pending_counts(s: &Session) -> Result<BTreeMap<u64, usize>, Exit> {
    let mut counts = BTreeMap::new();
    for (_, waiting) in s.queued()? {
        for entry in waiting {
            *counts.entry(entry.note.issue).or_default() += 1;
        }
    }
    Ok(counts)
}

fn preview(text: &str) -> String {
    const LIMIT: usize = 96;
    const OMITTED: &str = "…";
    let mut line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let quote = line.contains('→') || line.contains(" (") || line.starts_with('"') || line.chars().any(char::is_control);
    let mut omitted = line.len() > LIMIT;
    if omitted {
        line.truncate(line.floor_char_boundary(LIMIT - OMITTED.len()));
    }
    loop {
        if omitted {
            line.push_str(OMITTED);
        }
        if !quote {
            return line;
        }
        // Clip the source, never the serialized escapes or the closing quote (BR-01).
        let preview = serde_json::to_string(&line).expect("a string");
        if preview.len() <= LIMIT {
            return preview;
        }
        if omitted {
            line.pop();
        }
        line.pop();
        omitted = true;
    }
}
