//! `trk show`: one issue or several, for reading and as JSON.
use super::{commenting::comment_id, copying, current, family};
use crate::{
    cli::{Exit, export, markdown, reading, session::Session, show},
    project,
    rules::{self, Actor, Decision, Issue, RunRef, Tracker, state},
    tracker::{Attempt, Held, Shown},
};
use clap::Args;
use std::collections::BTreeMap;

#[derive(Args)]
pub struct Show {
    /// One issue in full or several in request order. Separate IDs with spaces or commas. 17/C3 shows one discussion
    #[arg(value_name = "ID", required = true, value_delimiter = ',')]
    ids: Vec<String>,
    /// All comments
    #[arg(long)]
    comments: bool,
    /// All notes
    #[arg(long)]
    notes: bool,
    /// Who changed what
    #[arg(long)]
    history: bool,
    /// Earlier descriptions
    #[arg(long, conflicts_with_all = ["json", "markdown"])]
    versions: bool,
    /// How long it was in each state
    #[arg(long, conflicts_with_all = ["json", "markdown", "versions"])]
    times: bool,
    /// Print these fields as JSON, separated by commas
    #[arg(long, value_name = "FIELDS")]
    json: Option<String>,
    /// For people to read. Much longer
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// Print them as a plan for trk create-many, to copy or to adapt
    #[arg(long, conflicts_with_all = ["json", "markdown", "comments", "notes", "history", "versions", "times"])]
    as_plan: bool,
    /// With all their sub-issues
    #[arg(long, requires = "as_plan")]
    tree: bool,
    #[command(flatten)]
    pub export: export::Exporting,
    /// Ask the server first
    #[arg(long)]
    fresh: bool,
}

pub(super) fn json_issue(s: &mut Session, issue: &Issue, fields: &str, attempt: Option<Attempt>) -> Result<String, Exit> {
    json_claim(s, issue, fields, attempt, Vec::new())
}

/// The same for a claim, with what the session holds beside it, if there is something.
pub(super) fn json_claim(s: &mut Session, issue: &Issue, fields: &str, attempt: Option<Attempt>, others: Vec<String>) -> Result<String, Exit> {
    let mut shown = Vec::new();
    let family = family::wanted(fields).then(|| family::Family::read(s)).transpose()?;
    let mut row = projected(&s.tracker()?, issue, fields, family.as_ref(), &mut shown);
    if !others.is_empty() {
        row["holds"] = others.into();
    }
    s.present(&row.to_string(), shown, attempt)
}

fn projected(tracker: &Tracker, issue: &Issue, fields: &str, family: Option<&family::Family>, evidence: &mut Vec<(u64, Shown)>) -> serde_json::Value {
    remember_projection(issue, fields, evidence);
    let mut row = show::json(tracker, issue, fields);
    for field in fields.split(',').map(str::trim).filter(|field| family::FIELDS.contains(field)) {
        row[field] = family.map_or(serde_json::Value::Null, |family| family.value(tracker, issue, field));
    }
    row
}

pub fn remember_projection(issue: &Issue, fields: &str, evidence: &mut Vec<(u64, Shown)>) {
    let selected = |name| fields.split(',').any(|f| f.trim() == name);
    let shown = Shown {
        description: selected("description").then(|| issue.description.clone()),
        criteria: selected("criteria").then(|| rules::texts(issue)),
        answers: if selected("questions") { issue.decisions() } else { Default::default() },
        run: issue.run().filter(|_| selected("runs")).map(|run| run.id.clone()),
        ..Shown::default()
    };
    if shown != Shown::default() {
        evidence.push((issue.number, shown));
    }
}

/// Requirements included in a full issue or batch part.
pub fn requirements(issue: &Issue) -> (u64, Shown) {
    (issue.number, Shown { description: Some(issue.description.clone()), criteria: Some(rules::texts(issue)), answers: issue.decisions(), ..Shown::default() })
}

pub(super) enum Reading<'a> {
    Claim(&'a [Issue]),
    Detail(Option<&'a Held>),
}

/// The wording is told once per session, as long as it stays the same.
pub(super) fn common(s: &Session, tracker: &Tracker, issue: &Issue, shown: &mut Vec<(u64, Shown)>) -> Result<String, Exit> {
    if tracker.common_points().next().is_none() {
        return Ok(String::new());
    }
    let part = issue.parent.and_then(|parent| s.known(parent).ok().flatten()).is_some_and(|parent| parent.batch);
    let place = crate::cli::milestones::place(0);
    let told = |shown: &Shown| shown.description.clone().unwrap_or_default();
    let mut known = shown.iter().rfind(|(number, _)| *number == place).map_or_else(|| s.last_told(place).map(|s| told(&s)), |(_, s)| Ok(told(s)))?;
    let line = |point: &rules::CommonPoint| format!("{} {}\n", point.name(), point.text);
    let points: Vec<_> = tracker.common_for(issue, part).map(line).collect();
    let all_known = points.iter().all(|point| known.contains(point.as_str()));
    if !all_known {
        for point in &points {
            if !known.contains(point.as_str()) {
                known += point;
            }
        }
        shown.push((place, Shown { description: Some(known), ..Shown::default() }));
    }
    Ok(show::common(tracker, issue, part, all_known))
}

pub(super) fn describe_issue(
    s: &Session,
    issue: &Issue,
    full: show::Full,
    reading: Reading<'_>,
    shown: &mut Vec<(u64, Shown)>,
) -> Result<(String, BTreeMap<u64, usize>), Exit> {
    let tracker = s.tracker()?;
    let unread = |n| match reading {
        Reading::Detail(Some(held)) => Some(held.seen.get(&n).copied().unwrap_or_default()),
        _ => None,
    };
    let incoming = family::incoming(s, &tracker, issue);
    let mut out = show::issue(&tracker, issue, full, unread(issue.number), incoming, |n| s.known(n).ok().flatten());
    out += &common(s, &tracker, issue, shown)?;
    // CL-35. Sharing another pending note can refresh the copy after the claim was made.
    let mut comments = BTreeMap::from([(issue.number, issue.comments.len())]);
    let children = s.children(issue.number)?;
    if !children.is_empty() {
        out += if issue.batch { "parts\n" } else { "sub-issues\n" };
    }
    let parts: BTreeMap<_, _> = match reading {
        Reading::Claim(parts) => parts.iter().map(|p| (p.number, p)).collect(),
        Reading::Detail(_) => BTreeMap::new(),
    };
    for current in &children {
        // CL-35. Only acknowledge the comments in the part snapshot delivered with the claim.
        let child = parts.get(&current.number).copied().unwrap_or(current);
        out += &show::line(&tracker, child);
        out.push('\n');
        // Whoever works through a batch needs the tasks. Those already done or not planned cost only their line.
        if issue.batch {
            comments.insert(child.number, 0);
        }
        if issue.batch && tracker.state(&child.state).is_some_and(|t| t.actor == Actor::Agent) {
            let seen = match reading {
                Reading::Claim(_) if !parts.contains_key(&child.number) => Some(0),
                _ => unread(child.number),
            };
            out += &show::part(&tracker, child, seen, |n| s.known(n).ok().flatten());
            comments.insert(child.number, child.comments.len());
            shown.push(requirements(child));
        } else if issue.batch && child.state == state::REVIEW {
            let mut news = String::new();
            let answers = child.show_decisions(&tracker.name(child.number), None, &mut news);
            if !answers.is_empty() {
                out += news.trim_start_matches('\n');
                out.push('\n');
                shown.push((child.number, Shown { answers, ..Shown::default() }));
            }
        }
    }
    shown.push(requirements(issue));
    if matches!(reading, Reading::Claim(_))
        && let Some(reader) = reading::Reader::here()
    {
        let others = |n| s.known(n).ok().flatten();
        let around =
            reading::Around { children: &children, part: reading::is_part(issue, others), others: family::waiting(s, &tracker, issue), holder: String::new() };
        out = reader.issue(&tracker, issue, &around, false, others);
    }
    Ok((out, comments))
}

fn with_notes(s: &Session, mut issue: Issue, held: Option<&Held>) -> Result<Issue, Exit> {
    // An older checkout may not know the claim that they belong to.
    if let Some(held) = held.filter(|_| s.backend.remark().is_none()) {
        // The agent must find its own notes, although they may still wait here.
        let (run, notes) = (RunRef { id: held.run.clone(), issue: held.issue }, s.waiting(&held.run)?);
        if !notes.is_empty() {
            match rules::share(&s.copy, &s.context, &run, &notes)? {
                Decision::Refuse(why) => return Err(s.refusal(why)),
                Decision::Nothing(()) => {}
                Decision::Change(changes, ()) => {
                    let path = format!("issues/{}", issue.number);
                    if let Some(record) = changes.into_iter().find(|c| c.path == path).and_then(|c| c.record) {
                        let confirmed = issue.comments.len();
                        issue = s.decoder()(record)?;
                        // Others can be faster, so its number is not known yet.
                        issue.comments.iter_mut().skip(confirmed).for_each(|c| _ = c.other.insert(rules::Comment::PREVIEW.into(), true.into()));
                    }
                }
            }
        }
    }
    Ok(issue)
}

/// Read all IDs at the same revision. A stale copy that lacks even one requested item must refresh before returning any of them.
fn show_selected(s: &mut Session, args: &Show, numbers: &[u64]) -> Result<String, Exit> {
    let mut unique = std::collections::BTreeSet::new();
    if let Some(number) = numbers.iter().find(|n| !unique.insert(**n)) {
        return Err(Exit::usage(format!("{} was named twice. Give each issue once", s.issue_name(*number))));
    }
    let age = s.refresh_for(numbers, args.fresh)?;
    if args.json.is_some() {
        current(&age)?;
    }
    let (text, shown) = s.pending.snapshot(|| {
        s.snapshot(|tracker| {
            let mut shown = Vec::new();
            let mut out = age;
            if args.json.is_some() {
                out.push('[');
            }
            let held = s.pending.held()?;
            let family = args.json.as_deref().is_some_and(family::wanted).then(|| family::Family::read(s)).transpose()?;
            for (index, &number) in numbers.iter().enumerate() {
                let issue = s.known(number)?.ok_or_else(|| rules::missing(&tracker.name(number)))?;
                let held = s.claims_on(&issue, &held)?.pop();
                let issue = with_notes(s, issue, held)?;
                if let Some(fields) = &args.json {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&projected(&tracker, &issue, fields, family.as_ref(), &mut shown).to_string());
                } else if args.versions {
                    out.push_str(show::versions(&tracker.name(number), &issue).trim_end());
                    out.push('\n');
                } else if args.markdown {
                    if !out.is_empty() {
                        out.push('\n');
                    }
                    out.push_str(&markdown::issue(&tracker, &issue, &[], args.history, true, |n| s.known(n).ok().flatten()));
                    shown.push(requirements(&issue));
                } else {
                    out += &show::selected(&tracker, &issue, show::Full { comments: args.comments, notes: args.notes, history: args.history });
                }
            }
            if args.json.is_some() {
                out.push(']');
            }
            Ok((out, shown))
        })
    })??;
    s.present(&text, shown, None)
}

pub fn show(args: &Show) -> Result<String, Exit> {
    args.json.as_deref().map_or(Ok(()), family::check).map_err(Exit::usage)?;
    let mut s = Session::open()?;
    if let [id] = args.ids.as_slice()
        && let (issue, Some(comment)) = comment_id(id)?
    {
        if args.json.is_some() || args.comments || args.notes || args.history || args.versions || args.markdown || args.export.export.is_some() {
            return Err(Exit::usage(format!(
                "trk show {id} shows this discussion with all its texts and takes no other option. As data: trk show {issue} --json comments"
            )));
        }
        let number = s.number(issue)?;
        let age = s.refresh_for(&[number], args.fresh)?;
        let issue = s.known(number)?.ok_or_else(|| rules::missing(&s.issue_name(number)))?;
        let tracker = s.tracker()?;
        let short = show::discussion(&tracker, &issue, comment)?;
        let long = reading::Reader::here().map(|reader| reader.discussion(&tracker, &issue, comment));
        return Ok(age + &long.unwrap_or(short));
    }
    let numbers = s.numbers(&args.ids)?;
    if args.export.export.is_some() {
        if args.json.is_some() || args.markdown || args.as_plan || args.versions || args.times || args.comments || args.notes || args.history {
            return Err(Exit::usage("--export takes no other form. Add parts with --with, for example --with comments,history"));
        }
        let age = s.refresh_for(&numbers, args.fresh)?;
        current(&age)?;
        return s.snapshot(|tracker| {
            let found = |n: &u64| s.known(*n)?.ok_or_else(|| Exit::from(rules::missing(&s.issue_name(*n))));
            args.export.write(&s, &tracker, &numbers.iter().map(found).collect::<Result<Vec<_>, _>>()?, "", None)
        });
    }
    if args.as_plan {
        let age = s.refresh_for(&numbers, args.fresh)?;
        current(&age)?;
        return s.snapshot(|tracker| copying::plan(&s, &tracker, &numbers, args.tree));
    }
    if args.times {
        let age = s.refresh_for(&numbers, args.fresh)?;
        return s.snapshot(|tracker| {
            let mut out = age.clone();
            for number in &numbers {
                let issue = s.known(*number)?.ok_or_else(|| rules::missing(&s.issue_name(*number)))?;
                out += &show::times(&tracker, &issue, s.context.now);
            }
            Ok(out)
        });
    }
    let [number] = numbers.as_slice() else {
        return show_selected(&mut s, args, &numbers);
    };
    let number = *number;
    let age = s.refresh_for(&numbers, args.fresh)?;
    let issue = s.known(number)?.ok_or_else(|| rules::missing(&s.issue_name(number)))?;
    let claims = s.pending.held()?;
    let held = s.claims_on(&issue, &claims)?.pop();
    let confirmed_comments = issue.comments.len();
    let issue = with_notes(&s, issue, held)?;
    if let Some(fields) = &args.json {
        current(&age)?;
        return json_issue(&mut s, &issue, fields, None);
    }
    if args.versions {
        s.tracker()?;
        return Ok(age + &show::versions(&s.issue_name(number), &issue));
    }
    if !args.markdown
        && let Some(reader) = reading::Reader::here()
    {
        let (tracker, children) = (s.tracker()?, s.children(number)?);
        let others = |n| s.known(n).ok().flatten();
        let mut fields = vec![requirements(&issue)];
        let holder = holder(&s, &issue, held, &mut fields);
        let part = reading::is_part(&issue, others);
        let around = reading::Around { children: &children, part, others: family::waiting(&s, &tracker, &issue), holder: holder.trim_end().into() };
        let text = age + &reader.issue(&tracker, &issue, &around, args.history, others);
        return s.present(&text, fields, None);
    }
    if args.markdown {
        let children = s.children(number)?;
        let document = markdown::issue(&s.tracker()?, &issue, &children, args.history, true, |n| s.known(n).ok().flatten());
        let text = if age.is_empty() { document } else { format!("{age}\n{document}") };
        return s.present(&text, vec![requirements(&issue)], None);
    }
    let mut shown = Vec::new();
    let current = match held.filter(|h| h.session == project::session()) {
        Some(h) if h.issue == number => Some(h),
        Some(h) if issue.parent == Some(h.issue) && s.known(h.issue)?.is_some_and(|p| p.batch && p.run().is_some_and(|r| r.id == h.run)) => Some(h),
        _ => None,
    };
    let (out, mut comments) =
        describe_issue(&s, &issue, show::Full { comments: args.comments, notes: args.notes, history: args.history }, Reading::Detail(current), &mut shown)?;
    // A fallback preview has no position in the shared comment stream (CL-35).
    comments.insert(number, confirmed_comments);
    let out = out + &holder(&s, &issue, held, &mut shown);
    if s.deliver(&(age + &out), &shown)?
        && let Some(mut held) = current.cloned()
    {
        s.seen(&mut held, comments)?;
    }
    Ok(String::new())
}

/// Says so if somebody else works on the issue. `held` is the claim on it that was made from this clone.
pub(super) fn holder(s: &Session, issue: &Issue, held: Option<&Held>, shown: &mut Vec<(u64, Shown)>) -> String {
    let Some(run) = issue.run() else { return String::new() };
    let own = project::session();
    let here = match held.filter(|h| h.run == run.id) {
        Some(held) if held.session.is_none() || own.is_none() || held.session == own => return String::new(),
        Some(_) => true,
        None => s.interrupted(&run.id, None).is_some(),
    };
    shown.push((issue.number, Shown { run: Some(run.id.clone()), ..Shown::default() }));
    if !here {
        return format!("claimed by {} on {}\n", run.member, run.machine);
    }
    format!("claimed by another session on this computer. If it has ended: trk next {} --take-over\n", s.issue_name(issue.number))
}

/// Confirms relations, so that nobody has to read the issue to check them.
pub(super) fn related(s: &Session, issue: &Issue) -> Result<String, Exit> {
    let relations = show::relations(&s.tracker()?, issue, |n| s.known(n).ok().flatten());
    Ok(if relations.is_empty() { String::new() } else { relations.join("; ") + "\n" })
}

/// Says that a new issue may exist already, when nobody has asked. It stays as it is.
pub(super) fn resembles(s: &Session, issue: &Issue) -> Result<String, Exit> {
    // The issue is stored already, so damage elsewhere only costs the hint.
    let all = s.copy_all().unwrap_or_default();
    let Some(alike) = rules::alike(&all, &issue.title, Some(issue.number)).into_iter().find(rules::Alike::is_striking) else {
        return Ok(String::new());
    };
    let (tracker, other) = (s.tracker()?, all.iter().find(|i| i.number == alike.number).expect("just compared"));
    Ok(format!("similar: {}. If it is the same: trk set {} --duplicate-of {}\n", show::line(&tracker, other), issue.number, other.number))
}
