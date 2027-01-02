//! Moving a whole tracker to another place, `docs/specs/trackers.md#creating-and-moving`.

use super::{
    Exit, Settings, count,
    session::{Session, here},
    setup::{command, settings},
    upgrade,
};
use crate::{
    project::{Project, Reach, check_name},
    rules::{self, Decision, Moved, View},
    storage::{self, Backend, Change, Error},
    tracker::{Copy, digest},
};
use clap::Args;
use serde_json::{Map, Value, json};
use std::{cell::Cell, collections::BTreeMap};

/// In the closed tracker, so that a repetition is recognized and cannot go to another place.
const APPROVAL: &str = "approval";
const PLACE: &str = "place";
const CONTENT: &str = "content";

#[derive(Args)]
pub struct Move {
    /// Name of the tracker to copy, see trk use
    from: String,
    /// Name of the new tracker
    to: String,
    #[arg(long, help = storage::BACKENDS.join(", "), default_value = storage::BACKENDS[0])]
    backend: String,
    #[command(flatten)]
    settings: Settings,
    /// Only say what would move, where to, and what is in the way
    #[arg(long, conflicts_with = "apply")]
    preview: bool,
    /// Do what the preview with this approval has shown, or complete it
    #[arg(long, value_name = "APPROVAL")]
    apply: Option<String>,
}

impl Move {
    fn words(&self) -> String {
        let mut words = format!("trk move {} {} --backend {}", rules::word(&self.from), rules::word(&self.to), self.backend);
        for (name, value) in &self.settings.0 {
            let name = name.replace('_', "-");
            words += &match value {
                Value::String(text) => format!(" --{name} {}", rules::word(text)),
                other => format!(" --{name}={other}"),
            };
        }
        words
    }

    /// The facts of a move that was interrupted after closing. It goes on with the same approval and to the same place only.
    fn begun(&self, begun: &Moved, wanted: &Moved, target: &dyn Backend) -> Result<Map<String, Value>, Exit> {
        if (&begun.name, &begun.settings) != (&wanted.name, &wanted.settings) {
            // The rule for closing says it.
            return Ok(Map::new());
        }
        let known = |name: &str| begun.other.get(name).and_then(Value::as_str);
        if self.preview {
            let how = known(APPROVAL).map_or(String::new(), |approval| format!(" --apply {approval}"));
            return Err(format!("this move has begun and the tracker is closed. Complete it: {}{how}", self.words()).into());
        }
        if known(APPROVAL) != self.apply.as_deref() {
            return Err("this move has begun with another approval. trk move with --preview names it".into());
        }
        if known(PLACE) != Some(digest(&target.place()?).as_str()) {
            return Err(format!("the approved move went to another place than {}. Restore its address. The tracker stays closed", target.place()?).into());
        }
        Ok(begun.other.clone())
    }
}

/// Everything that an approval stands for, and what is in the way.
struct Plan {
    facts: Map<String, Value>,
    text: String,
    blockers: Vec<String>,
}

impl Plan {
    fn of(source: &mut Session, args: &Move, moved: &Moved, target: &dyn Backend) -> Result<Self, Exit> {
        let (place, content) = (target.place()?, content_of(&source.copy)?);
        let tracker = source.tracker()?;
        let approval = digest(&(&content, digest(&source.backend.place()?), digest(&place), &moved.name, &moved.settings))[..12].to_owned();
        let mut blockers = source.backend.remark().map_or_else(Vec::new, |why| vec![why]);
        blockers.extend(source.backend.unsettled()?);
        blockers.extend(upgrade::local(&source.project, &source.entry.key)?);
        match rules::close(&source.copy, Some(moved))? {
            Decision::Refuse(why) => blockers.push(source.refusal(why).reason),
            Decision::Nothing(()) | Decision::Change(..) => {}
        }
        match Copy::in_memory().sync(target) {
            Ok(()) => blockers.push(format!("there is a tracker in {place} already")),
            Err(Error::Unreachable(why)) => blockers.push(format!("{place} cannot be reached: {why}")),
            Err(Error::Denied(_)) => {}
        }
        let issues = source.copy.all_issues()?;
        let closed = issues.iter().filter(|issue| !issue["completed"].is_null()).count();
        let files = rules::needed_files(&source.copy)?.len();
        let with = if files == 0 { String::new() } else { format!(", {}", count(files, "attachment")) };
        let next = issues.iter().filter_map(|issue| issue["number"].as_u64()).max().unwrap_or_default();
        let settings = moved.settings.iter().map(|(name, value)| format!("{name} {}", value.as_str().map_or_else(|| value.to_string(), str::to_owned)));
        let text = format!(
            "{} from \"{}\" to \"{}\": {} ({closed} closed), last number {}{with}\nto {place}\nthe project then uses: {}\n",
            tracker.key,
            args.from,
            args.to,
            count(issues.len(), "issue"),
            (tracker.next - 1).max(next),
            settings.collect::<Vec<_>>().join(", ")
        );
        let facts =
            [(APPROVAL, approval), (PLACE, digest(&place)), (CONTENT, content)].map(|(name, value)| (name.to_owned(), json!(value))).into_iter().collect();
        Ok(Self { facts, text, blockers })
    }

    fn preview(self, args: &Move) -> Result<String, Exit> {
        if !self.blockers.is_empty() {
            return Err(self.blocked());
        }
        let approval = self.facts[APPROVAL].as_str().unwrap_or_default();
        Ok(format!("{}nothing is in the way. The old place closes for good: {} --apply {approval}\n", self.text, args.words()))
    }

    fn approved(self, args: &Move, given: &str) -> Result<Map<String, Value>, Exit> {
        if !self.blockers.is_empty() {
            return Err(self.blocked());
        }
        if self.facts[APPROVAL] != given {
            return Err(format!("the issues, the place or the settings have changed since that preview. Look again: {} --preview", args.words()).into());
        }
        Ok(self.facts)
    }

    fn blocked(&self) -> Exit {
        format!("cannot move yet, nothing was changed\n- {}", self.blockers.join("\n- ")).into()
    }
}

/// Changes with every record, whatever the storage calls its state.
fn content_of(view: &dyn View) -> storage::Result<String> {
    Ok(digest(&(view.record("tracker")?, view.all_issues()?)))
}

/// The reply to an apply whose first reply was lost: the project names the new place already.
fn finished(project: &Project, args: &Move, approval: &str, key: &str) -> Result<Option<String>, Exit> {
    let Some(old) = storage::left_here(&project.root, key) else { return Ok(None) };
    let mut copy = Copy::in_memory();
    copy.sync(&*old)?;
    let moved = rules::settings(copy.record("tracker")?.unwrap_or_default())?.moved_to;
    let same = moved.is_some_and(|moved| moved.name == args.to && moved.other.get(APPROVAL).and_then(Value::as_str) == Some(approval));
    Ok(same.then(|| format!("{key} is in \"{}\" already. Nothing was changed\n", args.to)))
}

pub fn relocate(args: &Move) -> Result<String, Exit> {
    check_name(&args.to).map_err(Exit::usage)?;
    let project = here()?;
    if let (Some(approval), Some(there)) = (&args.apply, project.trackers.get(&args.to))
        && !project.trackers.contains_key(&args.from)
        && let Some(done) = finished(&project, args, approval, &there.key)?
    {
        return Ok(done);
    }
    if args.apply.is_some() && project.trackers.contains_key(&args.to) && !project.trackers.contains_key(&args.from) {
        return Err(format!("this project has \"{}\" in place of \"{}\" already. Nothing was changed. See trk ls", args.to, args.from).into());
    }
    if project.trackers.contains_key(&args.to) {
        return Err(format!("there is already a tracker \"{}\" in this project", args.to).into());
    }
    let mut source = Session::of(project, &args.from)?;
    let key = source.entry.key.clone();
    let (stored, complete) = settings(&args.backend, &args.settings, &key)?;
    let target = source.project.open(&args.to, &complete)?;
    let mut moved = Moved { name: args.to.clone(), settings: stored.clone(), other: Default::default() };
    source.copy.sync(&*source.backend)?;
    if source.backend.moves_with_checkout() && !args.preview && args.apply.is_none() {
        return Err(Exit::usage(format!("look at it first: {} --preview", args.words())));
    }
    let before = source.tracker()?.moved_to;
    if args.preview || args.apply.is_some() {
        moved.other = match &before {
            Some(begun) => args.begun(begun, &moved, &*target)?,
            None => {
                let plan = Plan::of(&mut source, args, &moved, &*target)?;
                let Some(given) = &args.apply else { return plan.preview(args) };
                plan.approved(args, given)?
            }
        };
    }
    if before.is_none() {
        source.share()?;
        // Looked at before anything is closed: a wrong address must not cost the source anything.
        match Copy::in_memory().sync(&*target) {
            Ok(()) => return Err(format!("there is a tracker in that place already. Nothing was moved, \"{}\" is still open", args.from).into()),
            Err(Error::Unreachable(reason)) => return Err(Error::Unreachable(reason).into()),
            Err(Error::Denied(_)) => {}
        }
    }
    // Closed first, so that nothing can be added between copying and closing. The last round counts: in an earlier one somebody else may have
    // been faster.
    let closed_here = Cell::new(false);
    source.change(
        |copy, _| {
            // What was approved is this content and no later one.
            if let Some(content) = moved.other.get(CONTENT)
                && before.is_none()
                && *content != json!(content_of(copy)?)
            {
                return Ok(Decision::Refuse("the issues have changed since the preview. Look at it again".into()));
            }
            rules::close(copy, Some(&moved)).inspect(|d| closed_here.set(matches!(d, Decision::Change(..))))
        },
        |()| format!("move to {}", args.to),
    )?;
    if let Err((problem, absent)) = copy_records(&mut source, &*target, &moved) {
        // Opened again only by the command that closed it, and only if nobody can be working in the new place.
        let reopened = absent && closed_here.get() && source.change(|copy, _| rules::close(copy, None), |()| "move given up".into()).is_ok();
        let end =
            if reopened { "Nothing was moved, the old tracker is open again" } else { "The old tracker stays closed. Run the same command again to continue" };
        return Err(Exit { reason: format!("{}. {end}", problem.reason), ..problem });
    }
    let mut project: Project = here()?;
    let reach = match project.trackers.get(&args.from).map(|entry| entry.reach) {
        Some(Reach::Clone) => Reach::Clone,
        _ if storage::is_local(&complete) => Reach::WorkingCopy,
        _ => Reach::Everybody,
    };
    project.replace(&args.from, &args.to, &key, &stored, reach)?;
    let mut out = format!("moved \"{}\" to \"{}\". ", args.from, args.to);
    out += match reach {
        Reach::WorkingCopy => "The entry is in .trk/local.toml, for this working copy only. Nobody else can use this tracker any more\n",
        Reach::Clone => "The entry is in .git/trk/config.toml, for this clone only. Everybody else has to change theirs\n",
        Reach::Everybody => "Commit .trk/config.toml, so that everybody uses the new one\n",
    };
    if let Some(notice) = target.notice() {
        out += &notice;
    }
    Ok(out)
}

/// Fills the new tracker, unless an interrupted or simultaneous move has done that. The source is closed, so a copy of it stays complete, and
/// the new tracker may be in use already. An error says whether the new place certainly holds no copy.
fn copy_records(source: &mut Session, target: &dyn Backend, moved: &Moved) -> Result<(), (Exit, bool)> {
    let known = |e: Error| (Exit::from(e), false);
    source.copy.sync(&*source.backend).map_err(known)?;
    let mut records = source.copy.records().map_err(known)?;
    let name = &moved.name;
    let settings = rules::settings(records.get("tracker").cloned().unwrap_or_default()).map_err(|why| (Exit::from(why), false))?;
    if settings.key != source.entry.key || settings.moved_to.as_ref() != Some(moved) {
        return Err(("the source changed during the move. Check both trackers before retrying".into(), false));
    }
    if let Some(name) = settings.copy_problem(&records) {
        return Err((format!("{name} is inconsistent at the source. Restore the original copy").into(), false));
    }
    settings.check_copy_originals(&records).map_err(|why| (Exit::from(why), false))?;
    if let Some(tracker) = records.get_mut("tracker").and_then(Value::as_object_mut) {
        tracker.remove("moved_to");
    }
    let changes: Vec<_> = records.iter().map(|(path, record)| Change::put(path, record.clone())).collect();
    let needed = rules::needed_files(&source.copy).map_err(known)?;
    let created = target.create(&changes, &command(format!("move {} to {name}", source.entry.key)));
    let mut copy = Copy::in_memory();
    let found = copy.sync(target).and_then(|()| copy.records());
    let complete = |found: &BTreeMap<String, Value>| {
        let same = |path: &String, record: &Value| found.get(path).is_some_and(|other| other["id"] == record["id"] && other["key"] == record["key"]);
        records.iter().all(|(path, record)| same(path, record))
    };
    match (found, created) {
        (Ok(found), _) if complete(&found) => {
            let destination = rules::settings(found.get("tracker").cloned().unwrap_or_default()).map_err(|why| (Exit::from(why), false))?;
            if destination.format < settings.format {
                return Err(("the destination uses an older format. Restore the original copy".into(), false));
            }
            if let Some(issue) = settings.missing_allocation(&destination).map(|n| settings.name(n)).or_else(|| destination.copy_problem(&found)) {
                return Err((format!("{issue} is inconsistent at the destination. Restore the original copy").into(), false));
            }
            destination.check_copy_originals(&found).map_err(|why| (Exit::from(why), false))?;
            // Only now, because the new place has to exist. Nobody is told of it before all have arrived, and a repeated move brings the rest.
            carry_files(&*source.backend, target, &needed).map_err(known)
        }
        (Ok(_), Err(error)) => Err((error.into(), true)),
        (Ok(_), Ok(_)) => Err(("the new tracker does not contain the same data".into(), true)),
        // Denied when creating and when reading: there is nothing we could have written.
        (Err(Error::Denied(_)), Err(error @ Error::Denied(_))) => Err((error.into(), true)),
        (Err(error), _) => Err((error.into(), false)),
    }
}

/// Copies the contents that the target does not have, in portions that fit into memory and into one push.
fn carry_files(source: &dyn Backend, target: &dyn Backend, needed: &std::collections::BTreeSet<String>) -> storage::Result<()> {
    const PORTION: usize = 3;
    if needed.is_empty() {
        return Ok(());
    }
    let missing: Vec<String> = target.missing_files(needed)?.into_iter().collect();
    for names in missing.chunks(PORTION) {
        let contents = source.get_files(names)?;
        // One that is lost at the source stays lost, and trk doctor says so in both places. It must not hold up the move.
        let files: Vec<_> = names.iter().cloned().zip(contents).filter_map(|(name, content)| Some((name, content?))).collect();
        target.put_files(&files, true)?;
    }
    Ok(())
}
