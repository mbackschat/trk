//! Read one linked plan and report its ordered mapping, including after a lost reply.
use super::{Exit, issues, session::Session, show, text};
use crate::{
    rules::{self, Decision, Plan, RunRef, Waiting},
    tracker::{Decisions, Failure, Sent, Shown, Standing},
    tui::Delivery,
};
use clap::Args;
use serde_json::json;
use std::{collections::BTreeSet, fmt::Write};

#[derive(Args)]
#[command(after_help = r#"Example:
  echo '{"request":"tax-1","issues":[{"ref":"a","title":"Tax"},{"ref":"b","title":"Print","parent":"@a"}]}' | trk create-many -

Keep the request key and input to retry. References can point in either direction.
Optional fields: description, criteria, state, priority, labels, milestone, assignee, template,
parent, blocked_by and related. The last two take arrays. Use @ref inside the plan
and an existing number or issue name outside it.
After a lost reply see trk guide plans --section retry."#)]
pub struct Many {
    /// JSON file with a request key and 1 to 50 issues. Use - for standard input
    pub file: String,
    /// Validate now without reserving numbers or the key
    #[arg(long)]
    pub check: bool,
    /// Show all causes for large plans (default 2 KiB)
    #[arg(long)]
    pub all_errors: bool,
    /// Return ref and these issue fields as JSON
    #[arg(long, value_name = "FIELDS", conflicts_with = "check")]
    pub json: Option<String>,
}

#[derive(Args)]
#[command(after_help = r#"Example:
  echo '{"request":"review-7","edits":[{"id":17,"add_criteria":["Empty exports keep headers"]},{"id":18,"priority":"high","was":{"priority":"low"}}]}' | trk set-many -

Fields: title, description, priority, milestone, assignee, add_criteria, add_labels, remove_labels, add_links,
remove_links, blocked_by, not_blocked_by, related, "answers":{"Q1":"EUR only"}. To send back: "state":"todo","comment":"why".
New ones go along as "issues":[{"ref":"a","title":"Tax"}], and edits name them "@a". To close: "met":[1,2],"state":"done","comment":"evidence".
Optional was: title, state, priority or milestone as you have read them. A later change refuses the request.
All edits are stored or none. Keep the request key and input to retry. For one shared edit use trk set 17 18."#)]
pub struct Edits {
    /// JSON file with a request key and 1 to 50 edits. Use - for standard input
    file: String,
    /// Validate now without storing anything
    #[arg(long)]
    check: bool,
    /// Show all causes (default 2 KiB)
    #[arg(long)]
    all_errors: bool,
}

#[derive(Args)]
#[command(after_help = r#"Example:
  echo '{"issues":[{"id":17,"summary":"Receipts show EUR, tested","met":[1,2]},{"id":18,"summary":"Export has headers, tested"}]}' | trk finish-many -

Claims of this session, or parts of its batch, also together with the batch. Optional: pr.
All are handed over or none. Repeat the same input to retry. For one shared text use trk finish 17 18 "summary"."#)]
pub struct Handovers {
    /// JSON file with 1 to 50 issues, each with its own summary. Use - for standard input
    file: String,
    /// Validate now without storing anything
    #[arg(long)]
    check: bool,
}

pub fn finish(args: &Handovers) -> Result<String, Exit> {
    let request = rules::Handovers::read(&read(&args.file)?)?;
    let mut s = Session::open()?;
    let mut entries: Vec<(u64, RunRef, &rules::Finished)> = Vec::new();
    let mut problems = Vec::new();
    for issue in &request.issues {
        let found = s.number(&issue.id()).and_then(|number| Ok((number, s.run_of(number)?)));
        match found {
            Ok((number, _)) if issue.summary.trim().is_empty() => problems.push(format!("{} needs a summary", s.issue_name(number))),
            Ok((number, _)) if entries.iter().any(|(known, ..)| *known == number) => problems.push(format!("{} is given twice", s.issue_name(number))),
            Ok((number, run)) => entries.push((number, run, issue)),
            // A single one keeps what the refusal has shown, so that a take-over can follow directly.
            Err(exit) if request.issues.len() == 1 => return Err(exit),
            Err(exit) => problems.push(exit.reason),
        }
    }
    if !problems.is_empty() {
        return Err(format!("nothing handed over\n{}", problems.join("\n")).into());
    }
    // A batch ends its claim, so its parts come first.
    entries.sort_by_key(|(number, run, _)| *number == run.issue);
    let mut included: Vec<(RunRef, Vec<Waiting>)> = Vec::new();
    let mut known = Vec::new();
    for (number, run, _) in &entries {
        if included.iter().all(|(other, _)| other.id != run.id) {
            included.push((run.clone(), s.waiting(&run.id)?));
        }
        known.push(issues::Read::before(&s, &[*number], run)?);
    }
    let parts: Vec<_> = entries
        .iter()
        .zip(&known)
        .map(|((number, run, issue), read)| rules::Part {
            run,
            waiting: included.iter().find(|(other, _)| other.id == run.id).map_or(&[][..], |(_, notes)| notes),
            number: *number,
            handover: rules::Handover {
                files: &rules::NO_FILES,
                summary: &issue.summary,
                met: &issue.met,
                seen: &read.seen,
                descriptions: &read.descriptions,
                answers: &read.answers,
                checking: args.check,
                pr: issue.pr.as_deref(),
            },
        })
        .collect();
    let decide = |view: &dyn rules::View, context: &rules::Context| rules::finish_many(view, context, &parts);
    if args.check {
        s.refresh_to_change()?;
        return match s.copy.snapshot(|copy| decide(copy, &s.context))? {
            Decision::Refuse(reason) => Err(s.refusal(reason)),
            _ => Ok(format!("{} issues can be handed over. Nothing stored\n", parts.len())),
        };
    }
    let words: Vec<_> = entries.iter().map(|(_, run, issue)| (run, issue.summary.as_str())).collect();
    let concluded = s.conclude_all(&included, &words, decide).map_err(|error| s.failure(error))?;
    let all: Vec<_> = concluded.iter().flat_map(|(_, done)| &done.issues).collect();
    let out = concluded.iter().map(|(_, done)| issues::changed(&s, &done.issues)).collect::<Result<String, _>>()? + &super::commits::after(&s, &all);
    s.with_news_of(&concluded, out)
}

fn read(file: &str) -> Result<String, Exit> {
    if file == "-" { text(Some("-".into()), None) } else { text(None, Some(file.into())) }.map(Option::unwrap_or_default)
}

impl Many {
    pub fn read(&self) -> Result<String, Exit> {
        read(&self.file)
    }
}

pub fn set(args: &Edits) -> Result<String, Exit> {
    let mut edits = rules::Edits::read(&read(&args.file)?)?;
    let mut s = Session::open()?;
    edits.held = s.own_runs()?;
    let reading: Vec<_> = edits.reading().collect();
    // An unknown issue is named by the rules, together with all other mistakes.
    for number in reading.iter().filter_map(|id| s.number(id).ok()) {
        let told = s.last_told(number)?;
        edits.seen.extend(told.criteria.map(|criteria| (number, criteria)));
        edits.read.extend(told.description.map(|text| (number, text)));
    }
    let apply = |view: &dyn rules::View, context: &rules::Context| rules::set_many(view, context, &edits, args.all_errors);
    let names = |changed: &rules::Changed, what: &str| {
        let names = changed.issues.iter().map(|i| changed.tracker.name(i.number)).collect::<Vec<_>>().join(", ");
        if names.is_empty() { String::new() } else { format!("{names} {what}\n") }
    };
    if args.check {
        s.refresh_to_change()?;
        return s.snapshot(|_| match apply(&s.copy, &s.context)? {
            Decision::Refuse(problem) => Err(s.refusal(problem)),
            Decision::Nothing(found) => Ok(names(&found, if found.replayed { "already changed" } else { "need no change" })),
            Decision::Change(_, found) => {
                // Their numbers are only known once they are stored.
                let new = match found.created.len() {
                    0 => String::new(),
                    1 => "1 issue can be created. ".into(),
                    n => format!("{n} issues can be created. "),
                };
                Ok(names(&found, "can be changed").trim_end().to_owned() + if found.issues.is_empty() { "" } else { ". " } + &new + "Nothing stored\n")
            }
        });
    }
    let (found, stored) = submit_edits(&mut s, &edits, args.all_errors).map_err(|why| match why {
        Failure::Unknown(_) | Failure::History => {
            Exit::unreachable(format!("outcome unknown for request {:?}. Repeat set-many with identical input", edits.request))
        }
        other => s.failure(other),
    })?;
    let what = match (found.replayed, stored) {
        (true, _) => "already changed",
        (_, true) => "changed",
        _ => "need no change",
    };
    let mut out = new_lines(&s, &found.tracker, &found.created, found.replayed)? + &names(&found, what);
    if found.issues.is_empty() && found.replayed {
        out += "already created\n";
    }
    let mut shown = Vec::new();
    if !found.replayed {
        out += &issues::left_open(&s, &found.issues)?;
        shown.extend(written(&found.created));
        let rewritten = found.issues.iter().filter(|issue| found.rewritten.contains(&issue.number));
        shown.extend(rewritten.map(|issue| (issue.number, Shown { description: Some(issue.description.clone()), ..Shown::default() })));
    }
    if !found.replayed {
        for (id, new) in edits.added() {
            let number = s.number(&id).ok();
            if let Some(issue) = found.issues.iter().find(|issue| Some(issue.number) == number && !shown.iter().any(|(other, _)| *other == issue.number)) {
                shown.extend(issues::added(&s, issue, &new)?);
            }
        }
    }
    s.present(&out, shown, None)
}

/// Stores all edits or none, and says whether anything had to be stored.
fn submit_edits(s: &mut Session, edits: &rules::Edits, all_errors: bool) -> Result<(rules::Changed, bool), Failure> {
    let mut stored = false;
    let found = s.confirm(
        &uuid::Uuid::new_v4().to_string(),
        |copy, context| {
            let decision = rules::set_many(copy, context, edits, all_errors)?;
            stored = matches!(decision, Decision::Change(..));
            Ok(decision)
        },
        |found| format!("{} issues edited", found.issues.len() + found.created.len()),
    )?;
    Ok((found, stored))
}

pub fn create(args: Many) -> Result<String, Exit> {
    // Every row has its ref, so naming it asks for nothing more.
    let fields = args.json.as_ref().map(|fields| fields.split(',').filter(|field| field.trim() != "ref").collect::<Vec<_>>().join(","));
    if let Some(fields) = fields.as_ref().filter(|fields| !fields.is_empty()) {
        show::check_fields(fields).map_err(Exit::usage)?;
    }
    let plan = Plan::read(&args.read()?)?;
    let mut s = Session::open()?;
    submit(&mut s, &plan, args.check, args.all_errors, fields.as_deref()).map(|(reply, _)| reply)
}

/// Sends what was collected on this screen, or with None on any, and first what an interrupted one has left. None if there is nothing to send,
/// or another screen is at it.
pub fn send(s: &mut Session, decisions: &Decisions, screen: Option<&str>) -> Result<Option<Delivery>, Exit> {
    let Some(sending) = decisions.begin(screen)? else { return Ok(None) };
    let going: Vec<_> = decisions.all()?.into_iter().filter(|one| one.standing == Standing::Sent).collect();
    let names: Vec<_> = going.iter().map(|one| (one.decision.issue.map_or_else(|| one.local(), |n| s.issue_name(n)), one.number)).collect();
    let named = |name: &str| names.iter().filter(|(known, _)| known == name).map(|(_, number)| *number).collect::<Vec<_>>();
    let mut edits = match rules::Edits::read(&sending.body) {
        Ok(edits) => edits,
        Err(why) => {
            let sent = Sent::Refused(why, Vec::new());
            sending.end(&sent)?;
            return Ok(Some(Delivery { sent, decisions: going }));
        }
    };
    edits.held = s.own_runs()?;
    let sent = match submit_edits(s, &edits, true) {
        Ok((found, _)) => {
            let created = found.created.iter().filter_map(|(local, issue)| Some((*named(local).first()?, issue.number)));
            Sent::Stored(created.collect())
        }
        Err(Failure::Refused(refusal)) => {
            let at_fault = refusal.entries.iter().flat_map(|(name, why)| named(name).into_iter().map(|number| (number, why.clone()))).collect();
            Sent::Refused(refusal.reason, at_fault)
        }
        Err(Failure::Unreachable(why) | Failure::Denied(why)) => Sent::NotSent(why),
        Err(Failure::Unknown(why)) => Sent::Unknown(why),
        Err(failure @ Failure::History) => Sent::Unknown(Exit::from(failure).reason),
    };
    sending.end(&sent)?;
    Ok(Some(Delivery { sent, decisions: going }))
}

/// One line for each new issue, and what is probably not meant.
fn new_lines(s: &Session, tracker: &rules::Tracker, created: &[(String, rules::Issue)], replayed: bool) -> Result<String, Exit> {
    let mut out = String::new();
    for (local, issue) in created {
        writeln!(out, "{} {} {local}", tracker.name(issue.number), tracker.state_name(&issue.state)).unwrap();
        out += &issues::sub_issues(s, &issues::made(s, issue)?);
    }
    // An order between parents looks like one between their parts, and a plan is where that is still cheap to correct.
    let waiting = created.iter().map(|(_, i)| i).filter(|i| !replayed && !i.blocked_by.is_empty()).map(|i| i.number).collect();
    if !BTreeSet::is_empty(&waiting) {
        out += &issues::loose(tracker, &rules::loose(&s.copy, &s.context, &waiting)?);
    }
    Ok(out)
}

/// The caller has written these texts, so they count as read. What a template has added does not.
fn written(created: &[(String, rules::Issue)]) -> impl Iterator<Item = (u64, Shown)> {
    created.iter().filter(|(_, issue)| issue.template.is_none()).map(|(_, issue)| issues::requirements(issue))
}

/// Creates what is planned, or only checks it. Also returns the names of the issues.
pub fn submit(s: &mut Session, plan: &Plan, check: bool, all_errors: bool, json: Option<&str>) -> Result<(String, Vec<String>), Exit> {
    let apply = |view: &crate::tracker::Copy, context: &rules::Context| rules::create_many(view, context, plan, all_errors);
    if check || plan.missing_request() {
        s.refresh_to_change()?;
        return s.snapshot(|_| match apply(&s.copy, &s.context)? {
            Decision::Refuse(problem) => Err(problem.into()),
            Decision::Nothing(outcome) => Ok((format!("{} issues already created. No changes", outcome.issues.len()), Vec::new())),
            Decision::Change(_, outcome) => Ok((format!("{} valid issues. No changes", outcome.issues.len()), Vec::new())),
        });
    }
    let outcome = s.publish_plan(apply).map_err(|why| match why {
        Failure::Unknown(_) | Failure::History => {
            Exit::unreachable(format!("outcome unknown for request {:?}. Repeat create-many with identical input", plan.request))
        }
        other => other.into(),
    })?;
    let tracker = &outcome.tracker;
    let mut shown = Vec::new();
    if !outcome.replayed {
        shown.extend(written(&outcome.issues));
    }
    let mut reply = String::new();
    if let Some(fields) = json {
        let mut rows = Vec::new();
        for (local, issue) in &outcome.issues {
            let mut row = show::json(tracker, issue, fields);
            row["ref"] = json!(local);
            rows.push(row);
            if outcome.replayed {
                issues::remember_projection(issue, fields, &mut shown);
            }
        }
        reply = json!({"issues":rows,"replayed":outcome.replayed}).to_string();
    } else {
        if outcome.replayed {
            reply.push_str("already created\n");
        }
        reply += &new_lines(s, tracker, &outcome.issues, outcome.replayed)?;
    }
    let names = outcome.issues.iter().map(|(_, i)| tracker.name(i.number)).collect();
    let reply = s.present(&reply, shown, None)?;
    Ok((reply, names))
}
