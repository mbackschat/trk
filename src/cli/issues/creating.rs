//! `trk new` and `trk create-many`.
use super::{
    Fields, LARGE_BATCH,
    claiming::{claim_reply, forget_ended},
    commenting::{quote, reply_to},
    in_order,
    showing::{common, resembles},
};
use crate::{
    cli::{Exit, drafts, intent, session::Session, show, text},
    project,
    rules::{self, Category, Claimed, Edit, Issue, New},
    tracker::{Attempt, Held, Shown},
};
use clap::Args;
use std::collections::BTreeMap;

#[derive(Args, Clone)]
pub struct Create {
    /// What is to be done, in one line
    title: String,
    /// Existing issues that become its sub-issues
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    pub children: Vec<String>,
    /// Quote a comment as the description, and relate the two unless it becomes a sub-issue. ID/2 is the second comment
    #[arg(long, value_name = "ID/N")]
    from_comment: Option<String>,
    /// Start from a template. What you give counts more, and --label none or --criterion none leave out its own. See trk template
    #[arg(long, value_name = "NAME")]
    template: Option<String>,
    /// Answer a question of the template. Can be repeated
    #[arg(long, value_name = "NAME=TEXT", requires = "template", allow_hyphen_values = true)]
    answer: Vec<String>,
    /// Let it come again after each due date: day, weekday, week, month, year or "2 weeks". Needs --due. See trk repeat
    #[arg(long, value_name = "INTERVAL")]
    every: Option<String>,
    /// Save it only for yourself, on this computer. See trk draft
    #[arg(long, conflicts_with_all = ["children", "from_comment", "every"])]
    pub draft: bool,
    /// Begin it at once: plan and claim it in the same push. Creates nothing if it cannot be claimed
    #[arg(long, conflicts_with_all = ["draft", "children"])]
    claim: bool,
    #[command(flatten)]
    pub fields: Fields,
}

#[derive(Args)]
pub struct Batch {
    /// What they have in common, in one line
    title: String,
    /// The issues it consists of
    #[arg(required = true)]
    ids: Vec<String>,
    #[command(flatten)]
    fields: Fields,
}

impl Create {
    /// What of it is worth keeping if it is refused, and a remark on what a draft cannot hold.
    fn spare(&self, member: &str) -> (&'static str, Option<drafts::Row>) {
        let mut plain = self.clone();
        (plain.fields.attach, plain.fields.blocks) = Default::default();
        (plain.fields.before, plain.fields.after, plain.fields.within) = Default::default();
        let placed = self.fields.before.is_some() || self.fields.after.is_some();
        let more = !(self.fields.attach.is_empty() && self.fields.blocks.is_empty() && self.children.is_empty())
            || self.from_comment.is_some()
            || self.every.is_some()
            || self.claim
            || placed;
        let without = if more { ". --attach, --blocks, --children, --from-comment, --every, --claim, --before and --after are not in it" } else { "" };
        (without, plain.row(member).ok())
    }

    /// The same as one row of a plan.
    fn row(&self, member: &str) -> Result<drafts::Row, Exit> {
        let mut row = self.fields.clone().row(member)?;
        row.insert("title".into(), self.title.clone().into());
        if let Some(name) = &self.template {
            row.insert("template".into(), name.clone().into());
            let answers: BTreeMap<_, _> = self.answer.iter().map(|text| reply_to(text)).collect::<Result<_, _>>()?;
            row.insert("answers".into(), serde_json::json!(answers));
        }
        Ok(row)
    }
}

pub fn create(mut args: Create) -> Result<String, Exit> {
    let mut s = Session::open()?;
    // Standard input can be read only once.
    args.fields.description = text(args.fields.description, args.fields.description_file.take())?;
    if args.draft {
        let row = args.row(&s.context.member)?;
        return drafts::save(&s, row);
    }
    // Only what a draft can hold. A person at the keyboard has the command in the shell's history, but not what came from a pipe.
    let (without, spare) = args.spare(&s.context.member);
    let refused = |s: &Session, exit: Exit| match spare.clone().filter(|_| exit.code == 1 || exit.code == 2).and_then(|row| drafts::keep_refused(s, row)) {
        Some(hint) => Exit { reason: format!("{}\n{hint}{without}", exit.reason.trim_end()), ..exit },
        None => exit,
    };
    match publish(&mut s, args) {
        Ok(reply) => {
            if let Some(row) = &spare {
                drafts::forget_refused(&s, row);
            }
            Ok(reply)
        }
        Err(exit) => Err(refused(&s, exit)),
    }
}

fn publish(s: &mut Session, args: Create) -> Result<String, Exit> {
    let (mut edit, children) = (args.fields.read(s)?, s.numbers(&args.children)?);
    let within = edit.place.as_ref().map(|place| place.within);
    if let Some(name) = args.template {
        form(name, &args.answer, &mut edit)?;
    }
    let from = args.from_comment.as_ref().map(|source| quote(s, source, &mut edit)).transpose()?;
    let mut before = Vec::new();
    for child in &children {
        before.extend(s.known(*child)?.and_then(|issue| Some((*child, issue.parent?))));
    }
    // A template or a file brings texts that the agent has not seen.
    let unseen = edit.template.is_some() || !edit.files.add.is_empty();
    let new = New { title: args.title, edit, from, every: args.every, children: children.clone(), ..New::default() };
    let (issue, attempt) = store_new(s, new, args.claim)?;
    let mut shown = Vec::new();
    let claimed = issue.run().is_some_and(|run| args.claim && run.id == attempt.id);
    let mut held = claimed.then(|| Held { run: attempt.id.clone(), issue: issue.number, session: project::session(), seen: BTreeMap::new() });
    if let Some(held) = &held {
        s.pending.hold(held)?;
        forget_ended(s, &held.run)?;
    }
    let mut text = if claimed && unseen {
        claim_reply(s, &Claimed { issue: issue.clone(), children: Vec::new() }, &mut shown)?.0
    } else {
        created(s, &issue)? + &if claimed { common(s, &s.tracker()?, &issue, &mut shown)? } else { String::new() }
    };
    text += &within.map(|within| in_order(s, std::slice::from_ref(&issue), within)).transpose()?.unwrap_or_default();
    if !children.is_empty() {
        let names = |numbers: &[u64]| numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
        text += &format!("sub-issues {}\n", names(&children));
        // An issue has one parent, so the earlier one lost it.
        for (child, parent) in before.iter().filter(|(_, parent)| *parent != issue.number) {
            text += &format!("{} was part of {} until now\n", s.issue_name(*child), s.issue_name(*parent));
        }
    }
    let made = made(s, &issue)?;
    text += &sub_issues(s, &made);
    text += &resembles(s, &issue)?;
    // AI-02. Only an agent forgets it all the time, and only what is planned can be claimed before somebody has noticed.
    let planned = claimed || s.tracker()?.state(&issue.state).is_some_and(|state| state.category == Category::Unstarted);
    if planned && s.context.agent.is_some() && issue.criteria.is_empty() && children.is_empty() && made.is_empty() {
        let id = issue.number;
        text += &format!("No \"done when\" point yet. Say what can be checked, without this conversation: trk set {id} --criterion \"...\"\n");
    }
    // The issue exists by now, so a broken view is reported by the next claim and not here.
    if let Ok(Some(queue)) = s.queue(false)
        && queue.has(&s.tracker()?, &issue) == Ok(false)
    {
        text += &format!("not in the queue \"{}\"\n", queue.name);
    }
    let reply = match &mut held {
        None => s.present(&text, shown, Some(attempt))?,
        Some(held) => {
            if s.deliver(&text, &shown)? {
                s.seen(held, BTreeMap::from([(issue.number, issue.comments.len())]))?;
                attempt.done();
            }
            String::new()
        }
    };
    s.advise("new", 1, "3 issues one by one. Create the rest with one call and one push: trk create-many - (trk guide plans)");
    Ok(reply)
}

pub(super) fn form(name: String, answers: &[String], edit: &mut Edit) -> Result<(), Exit> {
    edit.template = Some(rules::Form { name, answers: answers.iter().map(|text| reply_to(text)).collect::<Result<_, _>>()? });
    let nothing = |list: &[String]| matches!(list, [only] if only.eq_ignore_ascii_case("none"));
    if nothing(&edit.add_labels) {
        (edit.add_labels, edit.replace_labels) = (Vec::new(), Some(Vec::new()));
    }
    if nothing(&edit.add_criteria) {
        (edit.add_criteria, edit.criteria) = (Vec::new(), Some(Vec::new()));
    }
    Ok(())
}

/// The sub-issues that came with the template of a new issue.
pub fn made(s: &Session, issue: &Issue) -> Result<Vec<Issue>, Exit> {
    if issue.template.is_some() { s.children(issue.number) } else { Ok(Vec::new()) }
}

pub fn sub_issues(s: &Session, made: &[Issue]) -> String {
    let names: Vec<_> = made.iter().map(|issue| s.issue_name(issue.number)).collect();
    if names.is_empty() { String::new() } else { format!("sub-issues {}\n", names.join(", ")) }
}

pub fn batch(args: Batch) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (edit, children) = (args.fields.read(&s)?, s.numbers(&args.ids)?);
    let (issue, attempt) = store_new(&mut s, New { title: args.title, edit, children, batch: true, ..New::default() }, false)?;
    let size = s.children(issue.number)?.iter().filter(|i| i.is_open()).count();
    let mut out = format!("{}batch of {size}", new_line(&s, &issue, !issue.labels.is_empty())?);
    if size > LARGE_BATCH {
        out += &format!(". More than {LARGE_BATCH} issues are often too much for one session");
    }
    Ok(crate::cli::reply(&out, attempt))
}

/// What the original has now because of its new duplicate.
pub(super) fn taken_over(s: &Session, original: u64, from: u64) -> Result<String, Exit> {
    let (tracker, original) = (s.tracker()?, s.known(original)?);
    let Some((name, taken)) = original.as_ref().and_then(|o| Some((tracker.name(o.number), o.taken.iter().find(|t| t.number == from)?))) else {
        return Ok(String::new());
    };
    let names = |word: &str, numbers: &std::collections::BTreeSet<u64>| {
        (!numbers.is_empty()).then(|| format!("{word} {}", numbers.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ")))
    };
    let links = (!taken.links.is_empty()).then(|| format!("links {}", taken.links.iter().map(|l| l.url.as_str()).collect::<Vec<_>>().join(", ")));
    let words = taken.named.iter().map(|n| format!("{} {}", tracker.relation_word(&n.relation, n.inverse), tracker.name(n.to)));
    let parts: Vec<_> = links.into_iter().chain(names("related to", &taken.related)).chain(names("blocks", &taken.blocks)).chain(words).collect();
    Ok(if parts.is_empty() { String::new() } else { format!("{name} takes over: {}\n", parts.join("; ")) })
}

/// The reply to a new issue. Confirms what its line does not show, so that nobody opens the issue to check it.
pub(super) fn created(s: &Session, issue: &Issue) -> Result<String, Exit> {
    let mut facts = show::relations(&s.tracker()?, issue, |n| s.known(n).ok().flatten());
    facts.extend(show::milestone(&s.tracker()?, issue).map(|m| format!("milestone {m}")));
    match issue.criteria.len() {
        0 => {}
        1 => facts.push("1 \"done when\" point".into()),
        n => facts.push(format!("{n} \"done when\" points")),
    }
    Ok(new_line(s, issue, !issue.labels.is_empty())? + &if facts.is_empty() { String::new() } else { facts.join("; ") + "\n" })
}

pub fn new_line(s: &Session, issue: &Issue, changed: bool) -> Result<String, Exit> {
    let tracker = s.tracker()?;
    Ok(show::line(&tracker, issue) + "\n" + &crate::cli::labels::confirmation(&tracker, issue, changed))
}

fn store_new(s: &mut Session, mut new: New, claim: bool) -> Result<(Issue, Attempt), Exit> {
    let by = s.context.by();
    let attempt = s.attempt(&if claim { intent::create_and_claim(&new, &by, project::session().as_deref()) } else { intent::create(&new, &by) })?;
    let queue = if claim { s.queue(false)? } else { None };
    new.id.clone_from(&attempt.id);
    let key = s.entry.key.clone();
    let result = s.confirm(
        &uuid::Uuid::new_v4().to_string(),
        |copy, context| {
            if claim {
                return rules::create_and_claim(copy, context, &new, attempt.repeated, queue.as_ref());
            }
            rules::create_from_attempt(copy, context, &new, attempt.repeated)
        },
        |i| format!("{key}-{} created", i.number),
    );
    let (issue, attempt) = attempt.settle(result)?;
    // The short reply gives a count, not the current text. On replay preserve anything actually seen since submission.
    let mut shown = if attempt.repeated { s.last_told(issue.number)? } else { Shown::default() };
    // Whoever used a template has not seen the texts that came from it. With attachments, their IDs are in the texts.
    if new.edit.template.is_some() || !new.edit.files.add.is_empty() {
        return Ok((issue, attempt));
    }
    if !shown.uncertain_description {
        shown.description.get_or_insert_with(|| new.edit.description.as_ref().map(|d| d.text.clone()).unwrap_or_default());
    }
    shown.criteria.get_or_insert_with(|| new.submitted_criteria());
    s.told(issue.number, &shown)?;
    Ok((issue, attempt))
}
