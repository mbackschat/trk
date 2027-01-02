//! Numbered requests, compact replies and the project queue (IS-14 to IS-16).
use super::{
    Exit, decisions, intent,
    issues::{self, About},
    reading,
    session::Session,
};
use crate::{
    rules::{self, Decision, Issue, Question, Reply, RunRef, View, Voice},
    tracker::{Attempt, Shown},
};
use clap::Args;
use serde_json::{Value, json};
use std::fmt::Write;

#[derive(Args)]
pub struct Ask {
    #[command(flatten)]
    pub(super) about: About,
    /// Stop this work in Needs Attention until a person answers
    #[arg(long)]
    pub(super) blocking: bool,
    /// What a person has already answered in the conversation. Stored with the question, and they can confirm it later
    #[arg(long, value_name = "ANSWER", conflicts_with = "blocking")]
    pub(super) told: Option<String>,
}

#[derive(Args)]
pub struct Answer {
    #[command(flatten)]
    pub(super) about: About,
    /// Answer only this question. Without it, comment and return the issue to Todo
    #[arg(long, value_name = "Qn", value_parser = question)]
    question: Option<usize>,
    /// Replace the answer only if it still has this version
    #[arg(long, value_name = "VERSION")]
    revise: Option<std::num::NonZeroUsize>,
    /// A person said this in the conversation, and you record it for them. They can confirm or correct it later
    #[arg(long)]
    told: bool,
    /// Yes, I said what an agent has recorded as this version. Only for the person
    #[arg(long, value_name = "VERSION", conflicts_with_all = ["told", "revise", "decision", "text", "file"])]
    confirm: Option<std::num::NonZeroUsize>,
    /// Propose the latest answer as a decision in this Markdown file, which is written if it does not exist
    #[arg(long, conflicts_with = "revise", value_name = "FILE")]
    pub(super) decision: Option<String>,
    /// Not the latest answer but this one
    #[arg(long, requires = "decision", value_name = "VERSION")]
    version: Option<usize>,
}

fn question(word: &str) -> Result<usize, String> {
    word.strip_prefix('Q').and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0 && word == format!("Q{n}")).ok_or_else(|| {
        match word.parse::<std::num::NonZeroUsize>() {
            Ok(number) => format!("use --question Q{number}"),
            Err(_) => "use --question Q1 or another positive question ID".into(),
        }
    })
}

#[derive(Args)]
pub struct Queue {
    /// Only the questions of this issue
    pub(super) id: Option<String>,
    /// Include answered questions and all previous answers
    #[arg(long)]
    pub(super) all: bool,
    /// What is undecided, by issue: open questions, and documents from answers that are only proposed, outdated, moved or gone
    #[arg(long)]
    pub(super) review: bool,
    /// Ask the server first
    #[arg(long)]
    pub(super) fresh: bool,
    /// As JSON
    #[arg(long)]
    pub(super) json: bool,
}

pub fn ask(args: Ask) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (number, result, run, attempt) = asked(&mut s, args)?;
    report(&mut s, number, result, run.as_ref(), attempt)
}

/// A question that stops nothing, for whoever works on the issue next.
pub(super) fn asking(id: &str, text: &str) -> Result<(String, Attempt), Exit> {
    let mut s = Session::open()?;
    let about = issues::About { id: id.to_owned(), text: Some(text.to_owned()), file: None };
    let (number, result, _, attempt) = asked(&mut s, Ask { about, blocking: false, told: None })?;
    Ok((said(&mut s, number, result, &attempt)?, attempt))
}

fn asked(s: &mut Session, args: Ask) -> Result<(u64, Option<rules::Receipt>, Option<RunRef>, Attempt), Exit> {
    let (number, text) = issues::about(s, "ask", args.about)?;
    let name = s.issue_name(number);
    let told = args.told.as_deref();
    let intent = intent::ask(number, &text, args.blocking, told, &s.context.by());
    let run = if args.blocking { s.active_run(number)? } else { None };
    let waiting = run.as_ref().map(|r| s.waiting(&r.id)).transpose()?.unwrap_or_default();
    let mut original = None;
    let ask = |copy: &dyn View, context: &rules::Context, attempt: &Attempt| {
        // A lost reply can outlive a claim. Never bind its retry to a successor on the same machine.
        if original.is_none() {
            original = Some(attempt.original(|| Ok(run.as_ref().map(|r| (r.issue, r.id.clone()))), |_| true)?);
        }
        let bound = original.as_ref().and_then(Option::as_ref).map(|(n, id)| RunRef { issue: *n, id: id.clone() });
        if bound != run {
            return Ok(Decision::Refuse(format!("the original claim on {name} changed. Check trk questions {name} --all").into()));
        }
        let request = rules::Asking { text: &text, told, blocking: args.blocking, command: &attempt.id, run: bound.as_ref(), waiting: &waiting };
        let decision = rules::ask(copy, context, number, &request)?;
        if let Decision::Nothing(receipt) = &decision {
            attempt.reference.set(Some(receipt.question));
        }
        Ok(decision)
    };
    let included = run.as_ref().map(|r| (r, waiting.as_slice()));
    let (result, attempt) = s.recorded(&format!("questions {name} --all"), &intent, included, ask, |r| format!("{name}/Q{} asked", r.question))?;
    // Repeated after a lost reply, the issue may have left the batch already. The first attempt has recorded whose feedback is due.
    let run = match run {
        None if args.blocking && attempt.repeated => {
            let bound: Option<(u64, String)> = attempt.original(|| Ok(None), |_| false)?;
            bound.map(|(issue, id)| RunRef { issue, id })
        }
        run => run,
    };
    Ok((number, result, run, attempt))
}

pub fn answer(args: Answer) -> Result<String, Exit> {
    let mut args = args;
    // `PAY-7/Q2` is how lists name a question.
    if let Some((id, q)) = args.about.id.clone().split_once('/') {
        let q = question(q).map_err(Exit::usage)?;
        if args.question.is_some_and(|other| other != q) {
            return Err(Exit::usage(format!("{} and --question Q{} are two questions", args.about.id, args.question.unwrap_or_default())));
        }
        (args.about.id, args.question) = (id.to_owned(), Some(q));
    }
    let Some(q) = args.question else {
        if args.told || args.confirm.is_some() || args.revise.is_some() || args.decision.is_some() {
            return Err(Exit::usage(
                "name the question too, as in trk answer 7/Q1 or with --question Q1. For one that is not stored yet: trk ask 7 \"question\" --told \"answer\"",
            ));
        }
        return issues::answer(args.about);
    };
    if let Some(file) = &args.decision {
        if args.about.text.is_some() || args.about.file.is_some() {
            return Err(Exit::usage("answer first, then propose the answer with --decision"));
        }
        return decisions::propose(&args.about.id, q, args.version, file);
    }
    let mut s = Session::open()?;
    let (number, reply) = match args.confirm {
        Some(version) => (s.number(&args.about.id)?, Reply { text: String::new(), revise: Some(version.get()), voice: Voice::Confirm }),
        None => {
            let (number, text) = issues::about(&s, "answer", args.about)?;
            (number, Reply { text, revise: args.revise.map(|i| i.get()), voice: if args.told { Voice::Told } else { Voice::Own } })
        }
    };
    let name = s.issue_name(number);
    let intent = intent::answer_question(number, q, &reply, &s.context.by());
    let (result, attempt) = s.once_with(
        &format!("questions {name} --all"),
        &intent,
        |copy, context, attempt| rules::answer_question(copy, context, number, q, &reply, &attempt.id),
        |_| format!("{name}/Q{q} answered"),
    )?;
    report(&mut s, number, result, None, attempt)
}

fn report(s: &mut Session, number: u64, result: Option<rules::Receipt>, run: Option<&RunRef>, attempt: Attempt) -> Result<String, Exit> {
    let out = said(s, number, result, &attempt)?;
    // A blocking question takes parts out of the batch like trk stuck, so their feedback has to arrive as well (CL-35).
    match run {
        Some(run) => s.with_news_once(run, out, attempt),
        // Whoever has recorded it knows it. Otherwise the handover would be refused to show them their own words (IS-16).
        None if s.context.agent.is_some() => {
            let answers = s.issue(number)?.decisions();
            s.present(&out, vec![(number, Shown { answers, ..Shown::default() })], Some(attempt))
        }
        None => Ok(super::reply(&out, attempt)),
    }
}

fn said(s: &mut Session, number: u64, result: Option<rules::Receipt>, attempt: &Attempt) -> Result<String, Exit> {
    let name = s.issue_name(number);
    let out = if let Some(r) = result {
        let (state, issue) = (s.tracker()?.state_name(&r.state).to_owned(), s.issue(number)?);
        let known = issue.questions().get(r.question - 1).map_or(0, |q| q.answers.len());
        let action = match (r.version, known) {
            (0, 0) => "asked".into(),
            (0, known) => format!("already answered v{known}"),
            (version, _) => format!("answered v{version}"),
        };
        let told = issue.questions().get(r.question - 1).and_then(|q| q.unconfirmed()).filter(|(version, _)| *version == r.version);
        let told = told.and_then(|(_, answer)| answer.told()).map(|(member, _)| format!(" for {member} to confirm")).unwrap_or_default();
        let mut out = format!("{name}/Q{} {action}{told}. {state}", r.question);
        if !r.left.is_empty() {
            let parts = r.left.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
            out += &format!(". {parts} left the batch. Continue with the rest");
        }
        out
    } else {
        let issue = s.issue(number)?;
        let existing = attempt.reference.get().filter(|n| attempt.no_change && (1..=issue.questions().len()).contains(n));
        let q = issue.question_for(&attempt.id).or(existing).ok_or_else(|| format!("cannot identify the stored question. Check trk questions {name} --all"))?;
        format!("{name}/Q{q} already stored")
    };
    Ok(out + "\n")
}

fn json_question(q: &Question, n: usize) -> Value {
    let answers = q.answers.iter().enumerate().map(|(i, a)| json!({"version": i + 1, "by": a.by, "at": a.at, "text": a.text})).collect::<Vec<_>>();
    json!({"id": format!("Q{n}"), "blocking": q.blocking, "by": q.by, "at": q.at, "text": q.text, "answers": answers})
}

pub(super) fn projection(issue: &Issue) -> Value {
    Value::Array(issue.questions().iter().enumerate().map(|(i, q)| json_question(q, i + 1)).collect())
}

fn write_question(out: &mut String, name: &str, n: usize, q: &Question, history: bool) {
    let kind = if q.blocking { "blocking" } else { "advisory" };
    let _ = writeln!(out, "{name}/Q{n} {kind} ({}) {}", q.by, q.text);
    for (i, answer) in q.answers.iter().enumerate().filter(|(i, _)| history || i + 1 == q.answers.len()) {
        let _ = writeln!(out, "  v{} ({}) {}", i + 1, answer.by, answer.text);
    }
}

pub(super) fn latest(name: &str, issue: &Issue) -> String {
    let mut out = String::new();
    for (i, q) in issue.questions().iter().enumerate() {
        write_question(&mut out, name, i + 1, q, false);
    }
    out
}

pub fn list(args: Queue) -> Result<String, Exit> {
    if args.review {
        return decisions::review(&args);
    }
    let mut s = Session::open()?;
    let number = args.id.as_deref().map(|t| s.number(t)).transpose()?;
    let mut out = s.refresh_for(number.as_slice(), args.fresh)?;
    if args.json {
        issues::current(&out)?;
    }
    let reader = reading::Reader::here().filter(|_| !args.json);
    let mut rows = Vec::new();
    let mut shown = Vec::new();
    s.snapshot(|tracker| {
        let mut issues = match number {
            Some(n) => vec![s.known(n)?.ok_or_else(|| rules::missing(&tracker.name(n)))?],
            None if !tracker.has_questions() => Vec::new(),
            None => s.copy_all()?,
        };
        issues.sort_by_key(|i| i.number);
        for issue in issues {
            let name = tracker.name(issue.number);
            for (i, q) in issue.questions().iter().enumerate().filter(|(_, q)| args.all || q.answers.is_empty()) {
                if args.json {
                    let mut row = json_question(q, i + 1);
                    row["issue"] = json!(name);
                    rows.push(row);
                } else if let Some(reader) = &reader {
                    let kind = if q.blocking { "stops the work" } else { "the work goes on" };
                    out += &reader.question(&format!("{name}/Q{}  {}", i + 1, issue.title), &format!("Asked by {}, {kind}", q.by), q);
                } else {
                    write_question(&mut out, &name, i + 1, q, true);
                }
            }
            if args.all {
                let answers = issue.decisions();
                if !answers.is_empty() {
                    shown.push((issue.number, Shown { answers, ..Shown::default() }));
                }
            }
        }
        Ok(())
    })?;
    if args.json {
        out = Value::Array(rows).to_string();
    } else if out.is_empty() {
        out.push_str(if args.all { "No questions" } else { "No unanswered questions" });
    }
    s.present(&out, shown, None)
}
