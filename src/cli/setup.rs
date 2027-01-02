//! Creating, choosing and cleaning up trackers, `docs/specs/trackers.md`.

use super::{
    Exit, Settings, count, foreign,
    session::{Session, here},
};
use crate::{
    project::{Project, Reach, check_key, check_name},
    rules::{self, Decision, Tracker},
    storage::{self, Backend, Change, Command, Error},
    tracker::{Copy, Near, Shared},
};
use clap::Args;
use serde_json::{Map, Value, json};

#[derive(Args)]
pub struct Init {
    /// Name of the tracker in this project
    #[arg(default_value = "main")]
    name: String,
    /// Prefix of the issue numbers, such as PAY
    #[arg(long, required_unless_present = "practice")]
    key: Option<String>,
    #[arg(long, help = storage::BACKENDS.join(", "), default_value = storage::BACKENDS[0])]
    backend: String,
    #[command(flatten)]
    settings: Settings,
    /// Only add the entry for a tracker that exists already
    #[arg(long)]
    existing: bool,
    /// Only for this clone and its worktrees. Nothing is to be committed, for a repository where that is not yours to do
    #[arg(long)]
    local: bool,
    /// Make this new folder with a tracker to practice in. Alone
    #[arg(long, value_name = "FOLDER", exclusive = true)]
    practice: Option<std::path::PathBuf>,
}

#[derive(Args)]
pub struct Import {
    /// JSON with "issues" and "milestones", in the fields of trk show --json. - reads standard input
    file: std::path::PathBuf,
    /// Only say what would happen
    #[arg(long)]
    check: bool,
    /// The file comes from there and not from trk: JSON of gh issue list or the REST API, the CSV of Linear, or any table with a header
    #[arg(long, value_name = "TRACKER")]
    from: Option<foreign::Source>,
    /// Names there and here as JSON, in a file or directly: {"states":{"QA":"review"},"people":{"octocat":"anna"}}. Also labels, priorities, columns, only and name
    #[arg(long, value_name = "JSON", requires = "from")]
    map: Option<String>,
    /// Give a new number to those whose number is taken. A link keeps the old one
    #[arg(long)]
    renumber: bool,
    /// Cancel the issues of this file again, except those that somebody has worked on
    #[arg(long, conflicts_with = "renumber")]
    withdraw: bool,
}

pub(super) fn command(summary: String) -> Command {
    Command { id: uuid::Uuid::new_v4().to_string(), summary }
}

/// Settings as the configuration keeps them, and as a backend needs them.
/// The settings of a tracker as in the configuration.
type Entry = Map<String, Value>;

/// Without the key, as they are stored, and with it. Refused before anything is created or closed: later every command would refuse the entry.
pub(super) fn settings(backend: &str, given: &Settings, key: &str) -> Result<(Entry, Entry), Exit> {
    let mut stored = given.0.clone();
    stored.insert("backend".into(), backend.into());
    let mut complete = stored.clone();
    complete.insert("key".into(), key.into());
    crate::project::known_settings(&format!("a tracker with --backend {backend}"), &complete, &[]).map_err(Exit::usage)?;
    Ok((stored, complete))
}

fn stored_key(backend: &dyn Backend) -> Result<String, Exit> {
    let mut copy = Copy::in_memory();
    copy.sync(backend)?;
    let record = rules::View::record(&copy, "tracker")?.unwrap_or_default();
    Ok(rules::settings(record)?.key)
}

pub fn init(args: &Init) -> Result<String, Exit> {
    if let Some(folder) = &args.practice {
        return super::practice::init(folder);
    }
    check_name(&args.name).map_err(Exit::usage)?;
    let key = args.key.as_deref().unwrap_or_default().trim().to_uppercase();
    check_key(&key).map_err(Exit::usage)?;
    let mut project = here()?;
    if project.trackers.contains_key(&args.name) {
        return Err(format!("there is already a tracker \"{}\" in this project", args.name).into());
    }
    if let Some((other, _)) = project.trackers.iter().find(|(_, e)| e.key == key) {
        return Err(format!("tracker \"{other}\" already has the key {key}").into());
    }
    if args.local && storage::common_folder(&project.root).is_none() {
        return Err(Exit::usage("--local needs a Git repository. Leave it out here"));
    }
    let (stored, complete) = settings(&args.backend, &args.settings, &key)?;
    // Its numbers must not be given again. An existing tracker has its own.
    if let Some(why) = storage::reserved(&project.root, &key).filter(|_| !args.existing) {
        return Err(why.into());
    }
    let backend = project.open(&args.name, &complete)?;
    if args.existing {
        backend.adopt()?;
        let found = stored_key(&*backend)?;
        if found != key {
            return Err(format!("that tracker has the key {found}, not {key}").into());
        }
    } else {
        let mut tracker = Tracker::new(&key);
        tracker.members.insert(super::session::context(&project)?.member);
        backend.create(&[Change::put("tracker", json!(tracker))], &command(format!("create {key}"))).map_err(|e| match e {
            Error::Denied(reason) => Exit::from(format!("{reason}. If that is the tracker you want, add --existing")),
            other => other.into(),
        })?;
    }
    let first = project.trackers.is_empty();
    let reach = match args.local {
        true => Reach::Clone,
        false if storage::is_local(&complete) => Reach::WorkingCopy,
        false => Reach::Everybody,
    };
    project.add(&args.name, &key, &stored, reach)?;
    let whose = match reach {
        Reach::Everybody => ". Commit it, so that everybody uses this tracker",
        Reach::Clone => ", for this clone and its worktrees. Nothing is to be committed",
        Reach::WorkingCopy => ", for this working copy only",
    };
    let mut out = format!("tracker \"{}\" with key {key} is ready. Its entry is in {}{whose}\n", args.name, reach.file());
    if let Some(notice) = backend.notice() {
        out += &notice;
    }
    if first && args.local {
        out += "\nAgents need the lines of trk guide agents. If you may not commit them here, put them into your own instructions.\n";
    } else if first {
        out += "\nAdd this to AGENTS.md. A CLAUDE.md or GEMINI.md needs only the line @./AGENTS.md (again: trk guide agents):\n\n";
        out += &super::instructions::text();
    }
    Ok(out)
}

pub fn choose(name: Option<&str>) -> Result<String, Exit> {
    let mut project = here()?;
    let active = project.active().map(str::to_owned);
    let Some(name) = name else {
        if project.trackers.is_empty() {
            return Err(super::nearby::no_tracker(&project).into());
        }
        let line = |(name, entry): (&String, &crate::project::Entry)| {
            let mark = if active.as_ref() == Ok(name) { "* " } else { "  " };
            let place = match entry.reach {
                Reach::Everybody => "",
                Reach::Clone => "  this clone only",
                Reach::WorkingCopy => "  this working copy only",
            };
            format!("{mark}{name} {}{place}\n", entry.key)
        };
        let list: String = project.trackers.iter().map(line).collect();
        let near = active.as_ref().ok().and_then(|name| project.trackers.get(name)).map(|entry| near(&project, entry)).unwrap_or_default();
        return Ok(list + &near + &active.err().unwrap_or_default());
    };
    project.choose(name)?;
    let mut out = format!("active: {name}");
    if std::env::var("TRK_TRACKER").is_ok_and(|v| !v.is_empty() && v != name) {
        out += ". TRK_TRACKER is set and still takes precedence";
    }
    if let Some(old) = active.ok().filter(|old| old != name) {
        // Only a reminder, so trouble with the tracker being left does not matter.
        let held = Session::of(here()?, &old).and_then(|s| claims(&s)).unwrap_or_default();
        if !held.is_empty() {
            out += &format!("\nstill claimed from here in \"{old}\": {}", held.join(", "));
        }
    }
    Ok(out)
}

/// The repositories of this computer that have this tracker too, each with its queue. Nothing if there are none.
fn near(project: &Project, entry: &crate::project::Entry) -> String {
    let others = Shared::near(&project.local_folder(&entry.key));
    if others.is_empty() {
        return String::new();
    }
    let with = |name: &str, queue: Option<&String>| queue.map_or_else(|| name.to_owned(), |queue| format!("{name} (queue {queue})"));
    let queue = |near: &Near| Project::find(&near.worktree).ok()?.trackers.into_values().find(|other| other.key == entry.key)?.queue;
    let sharing = others.iter().filter(|near| near.waits.is_none()).map(|near| with(&near.repository.name, queue(near).as_ref()));
    let all: Vec<_> = std::iter::once(with("here", entry.queue.as_ref())).chain(sharing).collect();
    let mut out = if all.len() > 1 { format!("claims and notes are shared by: {}\n", all.join(", ")) } else { String::new() };
    for (name, why) in others.iter().filter_map(|near| Some((&near.repository.name, near.waits.as_ref()?))) {
        out += &format!("{name} does not share its claims yet: {why}\n");
    }
    out
}

/// Issues claimed from this clone that are not finished, as far as known here.
fn claims(s: &Session) -> Result<Vec<String>, Exit> {
    let mut names = Vec::new();
    for held in s.pending.held()? {
        if s.known(held.issue)?.is_some_and(|i| i.run().is_some_and(|r| r.id == held.run)) {
            names.push(s.issue_name(held.issue));
        }
    }
    Ok(names)
}

pub fn compact() -> Result<String, Exit> {
    let mut s = Session::open()?;
    let key = s.entry.key.clone();
    let attached = std::cell::Cell::new(false);
    let check = |record: Value| {
        let settings = rules::settings(record).map_err(Error::Denied)?;
        if let Some(why) = super::session::wrong_key(&key, &json!(settings.key)) {
            return Err(Error::Denied(why));
        }
        attached.set(settings.has_attachments());
        Ok(())
    };
    let done = s.backend.compact_checked(&check)?;
    // Without any attachment ever there is nothing to ask the storage for.
    let files = if attached.get() { delete_unneeded(&mut s) } else { Ok(None) };
    match (done, files) {
        (None, Ok(None)) => Ok("nothing to clean up for this tracker".into()),
        (done, Ok(files)) => Ok(done.into_iter().chain(files).collect::<Vec<_>>().join(". ")),
        (Some(done), Err(mut problem)) => {
            problem.reason = format!("{done}. The attachments are not cleaned up yet: {}", problem.reason);
            Err(problem)
        }
        (None, Err(problem)) => Err(problem),
    }
}

fn delete_unneeded(s: &mut Session) -> Result<Option<String>, Exit> {
    let mut files = None;
    // Whoever names or removes a file in this moment has to be counted.
    for _ in 0..20 {
        s.copy.sync(&*s.backend)?;
        let base = s.copy.revision()?.expect("synchronized above");
        let needed = rules::needed_files(&s.copy)?;
        files = s.backend.keep_files(&base, &needed)?;
        if files.is_some() {
            break;
        }
    }
    match files {
        Some(0) => Ok(None),
        Some(n) => Ok(Some(format!("{n} removed attachments deleted. Clones that have fetched one keep their copy"))),
        None => Err(Exit::unreachable("others kept changing the tracker. Try again later")),
    }
}

pub fn import(args: &Import) -> Result<String, Exit> {
    let input = args.file.to_str().filter(|name| *name == "-").map(str::to_owned);
    let path = input.is_none().then(|| args.file.clone());
    let content = super::text(input, path)?.unwrap_or_default();
    let mut s = Session::open()?;
    let mut out = String::new();
    let mut file = match args.from {
        None => rules::read_import(&content).map_err(|e| {
            let how = if content.trim_start().starts_with('{') { "" } else { ". Another tracker: add --from" };
            Exit::from(format!("{} is no file for an import: {e}{how}", args.file.display()))
        })?,
        Some(source) => {
            let mapping = foreign::Mapping::read(args.map.as_deref())?;
            // States, members and milestones here decide what the names there become.
            out = s.refresh(std::time::Duration::ZERO)?;
            super::issues::current(&out)?;
            let (file, said) = foreign::convert(source, &content, &mapping, &s.tracker()?, &s.copy, args.renumber || args.withdraw)?;
            out += &said;
            file
        }
    };
    file.renumber = args.renumber;
    if args.withdraw {
        let done = if args.check {
            match rules::withdraw(&s.copy, &s.context, &file)? {
                Decision::Change(_, done) | Decision::Nothing(done) => done,
                Decision::Refuse(reason) => return Err(reason.into()),
            }
        } else {
            s.change(|copy, context| rules::withdraw(copy, context, &file), |done| format!("withdraw import of {}", count(done.issues.len(), "issue")))?
        };
        return Ok(foreign::withdrawn(&s.tracker()?, &done, args.check));
    }
    let done = if args.check {
        if args.from.is_none() {
            out = s.refresh(std::time::Duration::ZERO)?;
        }
        s.tracker()?;
        match rules::import(&s.copy, &s.context, &file)? {
            Decision::Change(_, done) | Decision::Nothing(done) => done,
            Decision::Refuse(reason) => return Err(reason.into()),
        }
    } else {
        s.change(|copy, context| rules::import(copy, context, &file), |done| format!("import {}", count(done.issues.len(), "issue")))?
    };
    out += &format!(
        "{} and {} {}",
        count(done.issues.len(), "issue"),
        count(done.milestones, "milestone"),
        if args.check { "can be imported" } else { "imported" }
    );
    if done.known + done.known_milestones > 0 {
        out += &format!(", {} and {} were here already and stay as they are", count(done.known, "issue"), count(done.known_milestones, "milestone"));
    }
    if done.renumbered > 0 {
        out += &format!("\n{} got a new number. trk ls --link SOURCE finds one by where it came from", count(done.renumbered, "issue"));
    }
    for (kind, names) in [("labels", &done.labels), ("members", &done.members)] {
        if !names.is_empty() {
            out += &format!("\nnew {kind}: {}", names.join(", "));
        }
    }
    Ok(out)
}
