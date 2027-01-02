//! `trk next`: claiming one issue or several, and taking over from a session that ended.
use super::{
    handover::handover_request,
    listing::Selection,
    showing::{Reading, describe_issue, json_claim},
};
use crate::{
    cli::{Exit, commits, intent, session::Session, show},
    project,
    rules::{self, Actor, Claimed, Decision, Issue, Tracker, Which, state},
    tracker::{Failure, Held, Shown},
};
use clap::Args;
use std::collections::BTreeMap;

/// For a program that claims. It has chosen the ID of the run before, so that it can repeat the claim after any crash.
#[derive(Args)]
pub struct Chosen {
    #[arg(long, hide = true)]
    run: Option<String>,
    /// How long the run may take
    #[arg(long, hide = true, requires = "run")]
    hours: Option<u64>,
}

impl Chosen {
    pub fn given(&self) -> bool {
        self.run.is_some() || self.hours.is_some()
    }
}

/// Reject an impossible duration before taking any action, then recompute its absolute end in each publication snapshot.
pub(super) fn relative_deadline(
    start: rules::Time,
    amount: Option<u64>,
    seconds: u64,
    flag: &'static str,
) -> Result<impl Fn(rules::Time) -> crate::storage::Result<Option<rules::Time>>, Exit> {
    let at = move |now: rules::Time| {
        amount.map(|n| now.deadline(n, seconds).ok_or_else(|| format!("reduce {flag} so the deadline is in year 9999 or earlier"))).transpose()
    };
    at(start).map_err(Exit::usage)?;
    Ok(move |now| at(now).map_err(crate::storage::Error::Denied))
}

fn ended_claim(s: &mut Session, id: &str) -> Result<bool, Exit> {
    let check = |copy: &dyn rules::View, context: &rules::Context| rules::ended_claim(copy, context, id);
    let decision = s
        .copy
        .snapshot(crate::tracker::at_revision(&s.context, rules::Time::now, |copy: &crate::tracker::Copy, context: &rules::Context| check(copy, context)))?;
    match decision {
        Decision::Nothing(ended) => Ok(ended),
        Decision::Refuse(_) => Ok(false),
        Decision::Change(..) => Ok(s.change(check, |_| "expire interrupted claim".into())?),
    }
}

pub fn next(id: Option<&str>, take_over: bool, chosen: &Chosen, json: Option<&str>, labels: &Selection) -> Result<String, Exit> {
    let scope = &labels.scope()?;
    json.map_or(Ok(()), show::check_fields).map_err(Exit::usage)?;
    // All runs without an ID would be the same one.
    if chosen.run.as_ref().is_some_and(String::is_empty) {
        return Err(Exit::usage("--run needs an ID"));
    }
    let mut s = Session::open()?;
    let deadline = relative_deadline(s.context.now, chosen.hours, 3600, "--hours")?;
    if id.is_none() {
        again(&mut s)?;
    }
    let mut looked = id.is_some();
    let queue = labels.queue(&s)?;
    let number = id.map(|id| s.number(id)).transpose()?;
    let mut which = number.map_or(Which::Next, Which::Number);
    let words = intent::next(number, take_over, &s.context.by(), project::session(), scope, labels.no_queue && s.entry.queue.is_some());
    let mut replaced = None;
    if let Which::Number(number) = which
        && take_over
    {
        // What the ended session noted belongs to its run, so it has to arrive first.
        s.share()?;
        s.copy.sync(&*s.backend)?;
        if let Some(run) = s.issue(number)?.run().cloned() {
            let (name, interrupted) = (s.issue_name(number), s.interrupted(&run.id, Some(&words)));
            let held = s.pending.held()?.into_iter().find(|h| h.run == run.id);
            if interrupted.is_none() && held.is_none() {
                return Err(format!(
                    "{name} is held by {} on {}, not from this clone{}. If that run is over: trk release {name}",
                    run.member,
                    run.machine,
                    s.alone()
                )
                .into());
            }
            // Otherwise this very command has been here before.
            if interrupted != Some(true) {
                let mut told = s.last_told(number)?.run;
                if told.is_none() && project::session().is_none() {
                    // A terminal used to share one receipt. Keep its takeover warning, never its other read evidence (IS-06).
                    told = s.pending.shown(number, "")?.run;
                }
                // A session that broke off and goes on takes over from itself, whatever it was told before it made the claim.
                let own = held.is_some_and(|h| h.session == project::session());
                if !own && told.is_some_and(|told| told != run.id) {
                    return Err(s.claim_notice(
                        number,
                        run.id,
                        format!(
                            "another session has claimed {name} since you looked, at {}. Leave it to that one. Only if it has ended too, repeat the command",
                            show::moment(run.started)
                        ),
                    ));
                }
                replaced = Some(run.started);
            }
            which = Which::TakeOver { number, from: run.id };
        }
    }
    loop {
        // Only the same session continues an interrupted claim, because its agent may have read the reply already.
        let mut attempt = s.attempt(&words)?;
        if let Some(run) = &chosen.run {
            attempt.id.clone_from(run);
        }
        let key = s.entry.key.clone();
        let describe = |claimed: &Option<Claimed>| claimed.as_ref().map_or("claim".into(), |c| format!("{key}-{} claimed", c.issue.number));
        let known = attempt.repeated || chosen.run.is_some();
        let repeated = attempt.repeated && chosen.run.is_none();
        let result = s.confirm(
            &uuid::Uuid::new_v4().to_string(),
            |copy, context| {
                let (deadline, queue) = (deadline(context.now)?, queue.as_ref());
                rules::claim_matching(copy, context, &rules::Selecting { which: which.clone(), run: &attempt.id, deadline, known, repeated, scope, queue })
            },
            describe,
        );
        // A supplied ID must be kept. Only a new interactive attempt may choose another.
        let ended = known && matches!(result, Err(Failure::Refused(_))) && s.tracker().is_ok() && ended_claim(&mut s, &attempt.id)?;
        let claimed = match result {
            Err(Failure::Refused(reason)) if ended && chosen.run.is_none() => {
                // If the file cannot be removed, the next round would find it again, and so on without end.
                if attempt.done() {
                    continue;
                }
                return Err(reason.into());
            }
            Ok(Some(claimed)) => claimed,
            result => {
                let (_, attempt) = attempt.settle(result).map_err(|error| s.failure(error))?;
                attempt.done();
                // Only now the copy is as new as the tracker, and somebody else may have closed what a repeat was waiting for.
                if !std::mem::replace(&mut looked, true) && again(&mut s)? {
                    continue;
                }
                let (reason, others) = (nothing(&s, queue.as_ref(), scope)?, if id.is_none() { others(&s, 0)? } else { Vec::new() });
                if json.is_none() {
                    return Ok(format!("{}{}", reason.trim_end(), still_held(&others).map(|line| format!("\n{line}")).unwrap_or_default()));
                }
                let mut reply = serde_json::json!({ "nothing_ready": reason.trim_end() });
                if !others.is_empty() {
                    reply["holds"] = others.into();
                }
                return Ok(reply.to_string());
            }
        };
        let mut held = Held { run: attempt.id.clone(), issue: claimed.issue.number, session: project::session(), seen: BTreeMap::new() };
        s.pending.hold(&held)?;
        forget_ended(&mut s, &held.run)?;
        let others = if id.is_none() { others(&s, claimed.issue.number)? } else { Vec::new() };
        if let Some(fields) = json {
            // A selected field cannot stand for a full read of the claim, its parts or its comments.
            return json_claim(&mut s, &claimed.issue, fields, Some(attempt), others);
        }
        let mut shown = Vec::new();
        let (mut out, comments) = claim_reply(&s, &claimed, &mut shown)?;
        out += &commits::before(&s, &with_parts(&claimed))?;
        if let Some(started) = replaced {
            out += &format!("taken over from the session that claimed it at {}\n", show::moment(started));
        }
        out += &still_held(&others).map(|line| line + "\n").unwrap_or_default();
        if s.deliver(&out, &shown)? {
            s.seen(&mut held, comments)?;
            attempt.done();
        }
        return Ok(String::new());
    }
}

/// What this agent session has claimed beside this issue and not handed over. Without a session it could be that of another agent.
fn others(s: &Session, number: u64) -> Result<Vec<String>, Exit> {
    let Some(session) = project::session() else { return Ok(Vec::new()) };
    Ok(s.holds(Some(&session))?.into_iter().filter(|held| held.issue != number).map(|held| s.issue_name(held.issue)).collect())
}

/// An agent that has lost its memory takes the next issue and would leave the first one claimed until somebody notices (TRK-351).
fn still_held(others: &[String]) -> Option<String> {
    let first = others.first()?;
    let more = if others.len() > 1 { format!(" and {} more: trk ls --session", others.len() - 1) } else { format!(": trk show {first}") };
    Some(format!("you still hold {first}{more}"))
}

/// Creates what comes again and is due. Whatever fails is said beside the reply, which can be JSON, and holds up no claim.
pub(super) fn again(s: &mut Session) -> Result<bool, Exit> {
    let (made, failed) = crate::cli::repeats::create(s)?;
    for problem in &failed {
        eprintln!("{problem}");
    }
    Ok(!made.is_empty())
}

pub(super) fn with_parts(claimed: &Claimed) -> Vec<&Issue> {
    std::iter::once(&claimed.issue).chain(&claimed.children).collect()
}

/// The claimed issue as its agent needs it, a batch with the commands for its parts.
pub(super) fn claim_reply(s: &Session, claimed: &Claimed, shown: &mut Vec<(u64, Shown)>) -> Result<(String, BTreeMap<u64, usize>), Exit> {
    let (mut out, comments) = describe_issue(s, &claimed.issue, show::Full::default(), Reading::Claim(&claimed.children), shown)?;
    if let Some(first) = claimed.children.first() {
        // Said here with the commands: otherwise an agent opens three helps to learn it, and those without a batch need not read it.
        let (batch, part) = (s.issue_name(claimed.issue.number), s.issue_name(first.number));
        let met = if first.criteria.is_empty() { "" } else { " --met 1" };
        // From three parts on, one request saves more pushes than its shape costs to read.
        if claimed.children.len() > 2 {
            let tracker = s.tracker()?;
            let all = claimed.children.iter().map(|part| (part, true)).chain([(&claimed.issue, false)]);
            let request = handover_request(&tracker, all);
            // Their points are worth a complete request. Without any, one entry shows the shape, and the numbers stand above (BU-23).
            let (points, request) = if request.contains("\"met\"") {
                (", with the points you have checked", request)
            } else {
                ("", handover_request(&tracker, [(first, true)].into_iter()))
            };
            out += &format!("Hand over all parts and {batch} in one push{points}: {request}\n");
        } else {
            out += &format!("Finish each part with trk finish {part} \"summary\"{met}, and {batch} last.\n");
        }
        out += &format!("trk stuck {part} \"reason\" detaches it. Continue.\n");
    }
    Ok((out, comments))
}

pub(super) fn nothing(s: &Session, queue: Option<&rules::Queue>, scope: &rules::LabelScope) -> Result<String, Exit> {
    match queue {
        Some(queue) => nothing_queued(s, queue, scope),
        None if scope.restricted() => Ok("nothing is ready for this selection".into()),
        None => nothing_ready(s),
    }
}

/// Claims the named issues in one change and shows them all, because their work can overlap (CL-49).
pub fn claim_several(ids: &[String], no_queue: bool) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let queue = s.queue(no_queue)?;
    let mut numbers = Vec::new();
    for number in s.numbers(ids)? {
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    s.share()?;
    s.copy.sync(&*s.backend)?;
    let session = project::session();
    let known = s.pending.held()?;
    let (mut claims, mut new) = (Vec::new(), Vec::new());
    for &number in &numbers {
        let run = s.known(number)?.and_then(|issue| issue.run().map(|run| run.id.clone()));
        // What this session holds already, also after a reply that was lost.
        let held = known.iter().find(|held| Some(&held.run) == run.as_ref() && held.session == session).cloned();
        let held = held.unwrap_or_else(|| {
            let held = Held { run: uuid::Uuid::new_v4().to_string(), issue: number, session: session.clone(), seen: BTreeMap::new() };
            new.push(held.run.clone());
            held
        });
        claims.push(held);
    }
    // Recorded first, as when claims are taken over (CL-39).
    for held in claims.iter().filter(|held| new.contains(&held.run)) {
        s.pending.hold(held)?;
    }
    let wanted: Vec<_> = claims.iter().map(|held| (held.issue, held.run.clone())).collect();
    let result = s.confirm(&uuid::Uuid::new_v4().to_string(), |copy, context| rules::claim_all(copy, context, &wanted, queue.as_ref()), |_| "claims".into());
    let issues = match result {
        Ok(issues) => issues,
        Err(failure) => {
            if matches!(failure, Failure::Refused(_)) {
                for run in &new {
                    s.pending.let_go(run)?;
                }
            }
            return Err(s.failure(failure));
        }
    };
    let (mut out, mut shown, mut comments) = (String::new(), Vec::new(), Vec::new());
    for issue in &issues {
        let children = if issue.batch { s.children(issue.number)?.into_iter().filter(Issue::is_open).collect() } else { Vec::new() };
        let (text, seen) = describe_issue(&s, issue, show::Full::default(), Reading::Claim(&children), &mut shown)?;
        out += &format!("{}{text}", if out.is_empty() { "" } else { "\n" });
        comments.push(seen);
    }
    out += &commits::before(&s, &issues.iter().collect::<Vec<_>>())?;
    out += &format!(
        "\nHand them over in one push, with the points you have checked: {}\n",
        handover_request(&s.tracker()?, issues.iter().map(|issue| (issue, false)))
    );
    if s.deliver(&out, &shown)? {
        for (held, seen) in claims.iter_mut().zip(comments) {
            s.seen(held, seen)?;
        }
    }
    forget_ended(&mut s, "")?;
    Ok(String::new())
}

/// Resumes several issues in one call. The caller knows them already, so none is printed (BU-45).
pub fn take_over(ids: &[String]) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let mut numbers = Vec::new();
    for id in ids {
        let number = s.number(id)?;
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    s.share()?;
    s.copy.sync(&*s.backend)?;
    let session = project::session();
    let held = s.pending.held()?;
    let (mut claims, mut new, mut told, mut sessions) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for &number in &numbers {
        let name = s.issue_name(number);
        let Some(run) = s.issue(number)?.run().cloned() else {
            return Err(format!("{}. Nothing was changed", s.unclaimed(number)?).into());
        };
        let holder = held.iter().find(|h| h.run == run.id);
        if holder.is_none() && s.interrupted(&run.id, None).is_none() {
            let holder = format!("{name} is held by {} on {}, not from this clone{}", run.member, run.machine, s.alone());
            return Err(format!("{holder}. If that run is over: trk release {name}. Nothing was changed").into());
        }
        if holder.is_some_and(|h| h.session == session) {
            claims.push((number, run.id.clone(), run.id));
            continue;
        }
        let ended = holder.and_then(|h| h.session.clone());
        if !sessions.contains(&ended) {
            sessions.push(ended);
        }
        let known = s.last_told(number)?.run;
        told.push((known.as_ref().is_none_or(|known| *known == run.id), known.is_some(), number, run.clone()));
        let next = Held { run: uuid::Uuid::new_v4().to_string(), issue: number, session: session.clone(), seen: BTreeMap::new() };
        claims.push((number, run.id, next.run.clone()));
        new.push(next);
    }
    // One ended session can leave many claims. More than one, or a newer claim, may mean that somebody is still at work (CL-39).
    let unknown = told.iter().filter(|(current, known, ..)| !current || sessions.len() > 1 && !known);
    let unknown: Vec<_> = unknown.map(|(_, _, number, run)| (*number, run)).collect();
    if !unknown.is_empty() {
        let list = unknown.iter().map(|(n, run)| format!("{} at {}", s.issue_name(*n), show::moment(run.started))).collect::<Vec<_>>().join(", ");
        let reason = format!("claimed by other sessions of this clone: {list}. If they have all ended, repeat the command");
        return Err(s.claim_notices(unknown.iter().map(|(n, run)| (*n, run.id.clone())).collect(), reason));
    }
    // Recorded first, so that a repetition after any interruption finds its own claims instead of making new ones.
    for held in &new {
        s.pending.hold(held)?;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let result = s.confirm(&id, |copy, context| rules::take_over(copy, context, &claims), |_| "claims taken over".into());
    let expired = match result {
        Ok(expired) => expired,
        Err(failure) => {
            if matches!(failure, Failure::Refused(_)) {
                for held in &new {
                    s.pending.let_go(&held.run)?;
                }
            }
            return Err(s.failure(failure));
        }
    };
    let names = |numbers: &[u64]| numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    if !expired.is_empty() {
        let reason = format!("{} passed its deadline and now waits for a person. No other claim was changed", names(&expired));
        for held in &new {
            s.pending.let_go(&held.run)?;
        }
        return Err(reason.into());
    }
    let reply = names(&numbers) + " taken over\n";
    forget_ended(&mut s, "")?;
    Ok(reply)
}

pub(super) fn forget_ended(s: &mut Session, current: &str) -> Result<(), Exit> {
    for held in s.pending.held()? {
        // A copy that does not know the run may only be behind, for example after a claim in another repository.
        let ended = s.known(held.issue)?.is_some_and(|i| i.runs.iter().any(|run| run.id == held.run && run.ended.is_some()));
        if held.run != current && ended && s.pending.of(&held.run)?.is_empty() {
            s.pending.let_go(&held.run)?;
        }
    }
    Ok(())
}

/// What is ready beside the queue of this repository, so that nothing waits unseen (MR-02).
fn nothing_queued(s: &Session, queue: &rules::Queue, scope: &rules::LabelScope) -> Result<String, Exit> {
    if scope.restricted() {
        return Ok(format!("nothing is ready for this selection in the queue \"{}\"", queue.name));
    }
    let ready = match rules::ready(&s.copy, &s.context)? {
        rules::Decision::Change(_, ready) | rules::Decision::Nothing(ready) => ready,
        rules::Decision::Refuse(refusal) => return Err(refusal.into()),
    };
    if ready.is_empty() {
        return nothing_ready(s);
    }
    let left = queue.left(&s.tracker()?, &ready).filter(|left| !left.free.is_empty());
    let free = left.map_or_else(String::new, |left| format!(", {} of them without a label of {}", left.free.len(), left.groups));
    Ok(format!("nothing is ready for \"{}\". {} ready outside it{free}: trk ls --ready", queue.name, ready.len()))
}

/// Which open issues hold this one up, or until when it waits.
pub(super) fn waits(s: &Session, tracker: &Tracker, issue: &Issue) -> Option<String> {
    let open = |n: &&u64| s.known(**n).ok().flatten().is_some_and(|other| other.is_open());
    let names: Vec<_> = issue.blocked_by.iter().filter(open).map(|n| tracker.name(*n)).collect();
    if issue.is_open() && !names.is_empty() {
        return Some(format!("waits for {}", names.join(", ")));
    }
    let (time, why) = issue.put_off(s.context.now).filter(|_| tracker.planned(&issue.state))?;
    Some(format!("waits until {}{}", show::moment(time), why.map(|why| format!(": {why}")).unwrap_or_default()))
}

fn nothing_ready(s: &Session) -> Result<String, Exit> {
    let tracker = s.tracker()?;
    let open: Vec<Issue> = s.copy_open()?;
    let those = |test: &dyn Fn(&Issue) -> bool| open.iter().filter(|i| test(i)).collect::<Vec<_>>();
    // Named, because otherwise an agent lists the issues again to rule out that one of them is its own (CL-60).
    let named = |found: &[&Issue]| {
        let name = |i: &&Issue| {
            let reason = waits(s, &tracker, i).or_else(|| i.assignee.clone()).map(|reason| format!(" {reason}"));
            tracker.name(i.number) + &reason.unwrap_or_default()
        };
        let more = if found.len() > 3 { ", …" } else { "" };
        format!(" ({}{more})", found.iter().take(3).map(name).collect::<Vec<_>>().join(", "))
    };
    let person = |i: &Issue| i.snoozed.is_none_or(|until| until <= s.context.now) && tracker.state(&i.state).is_some_and(|t| t.actor == Actor::Person);
    let todo = tracker.state_name(state::TODO);
    let waits_for_time = |i: &Issue| i.state == state::TODO && i.put_off(s.context.now).is_some();
    let (blocked, resting) = (those(&|i| i.state == state::TODO && !waits_for_time(i)), those(&waits_for_time));
    let working = those(&|i| i.run().is_some());
    let (left, rest, active) = (named(&blocked), named(&resting), named(&working));
    let reasons: Vec<_> = [
        (blocked, format!("in {todo} but blocked, assigned to others or only a parent{left}")),
        (resting, format!("for later{rest}")),
        (working, format!("being worked on{active}")),
        (those(&person), "waiting for a person (trk ls --waiting)".into()),
        (those(&|i| i.state == state::BACKLOG), format!("in {} (trk ls --state backlog)", tracker.state_name(state::BACKLOG))),
    ]
    .into_iter()
    .filter(|(found, _)| !found.is_empty())
    .map(|(found, what)| format!("{} {what}", found.len()))
    .collect();
    Ok(format!("nothing is ready: {}", if reasons.is_empty() { "there are no open issues".into() } else { reasons.join(", ") }))
}
