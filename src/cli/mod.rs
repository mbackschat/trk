//! The command line, `docs/specs/cli.md`.

mod bulk;
mod changelog;
mod codex;
mod commits;
mod decisions;
mod doctor;
mod document;
mod drafts;
mod edit;
mod elsewhere;
mod export;
pub(crate) mod files;
mod folder;
mod foreign;
mod guide;
mod help;
mod instructions;
mod intent;
mod issues;
mod labels;
mod markdown;
mod markdown_files;
mod milestones;
mod mine;
mod moving;
mod nearby;
mod overview;
mod page;
mod points;
mod practice;
mod program;
mod projects;
mod questions;
mod reading;
mod relations;
mod repeats;
mod screen;
mod session;
mod settings;
mod setup;
mod show;
mod sprints;
mod states;
mod stats;
mod strip;
mod templates;
mod tip;
mod triage;
mod upgrade;
mod views;

use crate::{
    storage::{self, Error},
    tracker::{Attempt, Failure},
};
use clap::{Arg, ArgMatches, Args, Command, FromArgMatches, Parser, Subcommand, error::ErrorKind};
use serde_json::{Map, Value};
use std::{
    fs,
    io::{Read, Write},
    net::SocketAddr,
    os::{fd::AsFd, unix::fs::MetadataExt},
    path::PathBuf,
    process::ExitCode,
    sync::atomic::{AtomicBool, Ordering},
};

const HELP: &str = "\
trk: project task tracker for coding agents. More: trk --help, trk guide

People:
  tui                  one screen with what waits for you
Work on an issue:
  next [ID]            claim the next one or this one, and show it
  show ID...           read one in full, or several
  note ID \"text\"       save progress
  finish ID \"text\"     hand it over: --met 1,2 names the points you checked
  stuck ID \"reason\"    a decision or access is missing: say which, then stop
Record and find:
  new \"title\"          record work: --description \"why\" --criterion \"done when\"
  ls [text]            find issues: --ready, --waiting, --state, --label, --all
Decide and change:
  mine                 what waits for you
  answer ID \"text\"     answer, which returns a stopped issue to Todo
  set ID...            change fields: --state, --priority, --assignee
All commands: trk --help";

#[derive(Parser)]
#[command(name = "trk", bin_name = "trk", version, override_help = HELP, arg_required_else_help = true, disable_help_subcommand = true)]
struct Arguments {
    #[command(subcommand)]
    command: Do,
}

/// The options of `trk ls`, from words that a view has given.
fn parsed_list(words: &[String]) -> Result<issues::List, Exit> {
    let words = std::iter::once("trk").chain(words.iter().map(String::as_str));
    match Arguments::try_parse_from(words).map_err(|e| Exit::usage(misused(&e)))?.command {
        Do::Ls(list) => Ok(*list),
        _ => Err(Exit::usage("a view selects issues for trk ls")),
    }
}

#[derive(Subcommand)]
enum Do {
    /// Claim the next issue or batch, or a certain one, and show it
    #[command(alias = "claim", alias = "start", after_help = "Also outside the queue of this repository: --view none")]
    Next {
        /// Without it, the next one
        #[arg(value_name = "ID", value_delimiter = ',')]
        id: Vec<String>,
        /// Continue issues whose session on this computer ended
        #[arg(long, requires = "id")]
        take_over: bool,
        /// Print these fields as JSON
        #[arg(long, value_name = "FIELDS")]
        json: Option<String>,
        #[command(flatten)]
        labels: issues::Selection,
        #[command(flatten)]
        chosen: issues::Chosen,
    },
    /// Show one full issue or several summaries in request order
    Show(issues::Show),
    /// Record progress on a claimed issue. It is kept on this machine and shared with the next command
    Note(issues::Note),
    /// Send notes that still wait on this computer to the tracker
    Flush,
    /// Hand over a claimed issue or batch, or single sub-issues of a claimed batch
    #[command(alias = "done")]
    Finish(issues::Finish),
    /// Give a claimed issue to a person. A sub-issue leaves its batch, and the rest goes on
    Stuck(issues::Stuck),
    /// Create an issue
    #[command(alias = "create")]
    New(issues::Create),
    /// Prepare issues that only you see. List, change, publish, share as a file or discard them
    Draft(drafts::Drafting),
    /// Create several issues that may refer to each other, all or none, from JSON
    CreateMany(bulk::Many),
    /// Change several issues, each in its own way, all or none, from JSON
    SetMany(bulk::Edits),
    /// Send incoming work where the rules of the project in .trk/triage.toml say
    Triage(triage::Triage),
    /// Hand over several claimed issues, each with its own summary, all or none, from JSON
    FinishMany(bulk::Handovers),
    /// List issues: by default everything open except Backlog
    #[command(alias = "list")]
    Ls(Box<issues::List>),
    /// Count all issues by state, milestone and availability for this member
    Status(overview::Status),
    /// Show what an issue waits for, what waits for it, and what could start once it is Done
    Impact {
        /// The issue, for example 17
        id: String,
        /// Ask the server first
        #[arg(long)]
        fresh: bool,
        /// As JSON
        #[arg(long)]
        json: bool,
        /// Maximum per list
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Change an issue
    // Boxed, because it has by far the most options.
    Set(Box<issues::Set>),
    /// Change a description: a passage of it, or the whole issue in your editor
    Edit(edit::Edit),
    /// Add a comment
    Comment(issues::Commented),
    /// Ask a question while the work goes on, or stop it until a person answers
    Ask(questions::Ask),
    /// List unanswered questions across issues, or include history with --all
    Questions(questions::Queue),
    /// Answer a question, or comment and return the issue to Todo
    Answer(questions::Answer),
    /// Create a batch from existing issues, which one agent then works through in one session
    Batch(issues::Batch),
    /// Take back your last change of each named issue. What others have changed since stays
    Undo {
        /// The issues, for example 17 18
        #[arg(required = true, value_name = "ID", value_delimiter = ',')]
        ids: Vec<String>,
    },
    /// End the claim of an issue and return it to Todo
    Release {
        /// The issue, for example 17
        id: String,
        /// Only if this run holds it
        #[arg(long, hide = true)]
        run: Option<String>,
    },
    /// Define labels and label groups, or list them with their selection rules
    Label(labels::Labels),
    /// Show the states of an issue. Add, rename, describe, order or archive one, or choose where new issues begin
    State(states::States),
    /// List or change the points that every issue has to meet, besides its own
    Points(points::Points),
    /// What concerns you, in order, and what is new in the issues you follow
    Mine(mine::Mine),
    /// Open a full screen for people: what waits for you, who works on what, the work and the milestones
    Tui(screen::Screen),
    /// Keep issues and views in your own list, which nobody else sees
    Follow(mine::Follow),
    /// List or define what this project calls relations between issues
    Relation(relations::Relation),
    /// List, show, define or remove templates for new issues
    Template(templates::Templates),
    /// Let an issue come again every week or month, list, change or end what repeats
    Repeat(repeats::Repeats),
    /// List the files attached to an issue, get, remove or restore them
    Files(files::Files),
    /// List milestones with their progress, create, show or change one
    Milestone(milestones::Milestones),
    /// List projects, which are goals of several milestones, create, show or change one
    Project(projects::Projects),
    /// Show how the current sprint stands, plan sprints, show or change one
    Sprint(sprints::Sprints),
    /// Show figures about finished work: how much, how long, and what came back
    Stats(stats::Figures),
    /// Release notes from the issues of a milestone or a range of commits
    Changelog(changelog::Changelog),
    /// Show the commits that name an issue, or the issues that commits name
    Commits(commits::Commits),
    /// Read the guides included with this version, even outside a checkout
    Guide(guide::Guide),
    /// Create a tracker
    #[command(after_help = "See trk guide trackers and trk guide cookbook --section docker")]
    Init(setup::Init),
    /// Choose the tracker for this working copy, or list them
    Use {
        /// Its name. Without it, lists them
        name: Option<String>,
    },
    /// Copy the whole tracker into a new one, also of another kind, and close the old one
    Move(moving::Move),
    /// Take over issues with their numbers from a JSON file: all of them or none
    #[command(after_help = "See trk guide cookbook --section github-issues, linear or backlog")]
    Import(setup::Import),
    /// Preview compatibility or apply a reviewed mapping with a private backup
    Upgrade(upgrade::Upgrade),
    /// Clean up the tracker's storage
    Compact,
    /// Check the tracker for data that somebody broke without trk, and repair it
    Doctor(doctor::Doctor),
    /// For a program that starts agents: add facts to a run
    #[command(hide = true)]
    Record(issues::Facts),
    /// For a program that sees the tokens of a session: what it has used since the last report. Stored on this computer only
    #[command(hide = true)]
    Spent {
        /// New input
        #[arg(long)]
        input: u64,
        /// Input from a cache
        #[arg(long)]
        cached: u64,
        #[arg(long)]
        output: u64,
    },
    /// For the add-on for Codex CLI, see integrations/codex
    #[command(hide = true, subcommand)]
    Codex(codex::Codex),
    /// For the add-ons for agents: what the session works on, as they draw it at the prompt
    #[command(hide = true)]
    Strip {
        /// Also the open issues of this view
        #[arg(long)]
        view: Option<String>,
    },
    /// Show or decide where finished work goes: review, or merging to skip it
    FinishState {
        /// review or merging. Without it, shows which one it is
        state: Option<String>,
    },
    /// Show or decide what holds for the whole tracker: closing parents and sub-issues, estimates, time zone
    Settings(issues::planning::Settings),
    /// Run a server that shares trackers with a team
    Serve {
        /// Folder that holds the trackers
        #[arg(long)]
        data: PathBuf,
        /// Where it can be reached
        #[arg(long, default_value = "127.0.0.1:7340")]
        listen: SocketAddr,
        /// Print a new token for this member and exit
        #[arg(long, value_name = "NAME")]
        add_member: Option<String>,
    },
}

/// How a command ends if it does not succeed.
#[derive(Debug, Default)]
pub struct Exit {
    code: u8,
    reason: String,
    notice: Option<session::Notice>,
}

impl Exit {
    fn usage(reason: impl Into<String>) -> Self {
        Self { code: 2, reason: reason.into(), ..Self::default() }
    }

    fn unreachable(reason: impl Into<String>) -> Self {
        Self { code: 3, reason: reason.into(), ..Self::default() }
    }
}

impl From<String> for Exit {
    fn from(reason: String) -> Self {
        Self { code: 1, reason, ..Self::default() }
    }
}

impl From<&str> for Exit {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

impl From<Error> for Exit {
    fn from(error: Error) -> Self {
        match error {
            Error::Unreachable(_) => Self::unreachable(error.to_string()),
            Error::Denied(_) => error.to_string().into(),
        }
    }
}

impl From<std::io::Error> for Exit {
    fn from(error: std::io::Error) -> Self {
        Self::unreachable(error.to_string())
    }
}

impl From<crate::rules::Refusal> for Exit {
    fn from(refusal: crate::rules::Refusal) -> Self {
        show::held_since(&refusal.reason).into()
    }
}

impl From<Failure> for Exit {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Refused(refusal) => refusal.into(),
            Failure::Denied(reason) => reason.into(),
            Failure::History => "the history no longer shows whether this was stored. Inspect the tracker before making another change".into(),
            Failure::Unreachable(reason) => Self::unreachable(format!("nothing was changed, tracker not reachable: {reason}")),
            Failure::Unknown(reason) => {
                Self::unreachable(format!("it is not known whether this was stored: {reason}. Run the same command again, that is safe"))
            }
        }
    }
}

pub fn main() -> ExitCode {
    // The parser would print the same text for both. Agents open the long one.
    if std::env::args().skip(1).eq(["--help"]) {
        let _ = write_reply(include_str!("help.txt"), 0);
        return ExitCode::SUCCESS;
    }
    let words = std::env::args_os().skip(1).map(std::ffi::OsString::into_string).collect::<Result<Vec<_>, _>>();
    let words = words.map_err(|_| Exit::usage("arguments must be UTF-8")).and_then(views::expand);
    let (words, refused) = words.map_or_else(|exit| (Vec::new(), Some(exit)), |words| (words, None));
    let parsed = Arguments::try_parse_from(std::iter::once("trk").chain(words.iter().map(String::as_str)));
    let offline = parsed.is_err() || matches!(&parsed, Ok(Arguments { command: Do::Guide(_) }));
    let preview = matches!(&parsed, Ok(Arguments { command: Do::Upgrade(_) }));
    let (text, code, notice) = match parsed {
        _ if refused.is_some() => refused.map_or_else(|| (String::new(), 0, None), |exit| (format!("error: {}", exit.reason), exit.code, exit.notice)),
        Ok(arguments) => match run(arguments.command) {
            Ok(text) => (text, 0, None),
            Err(Exit { code, reason, notice }) => (format!("error: {reason}{}", sandbox(&reason)), code, notice),
        },
        Err(error) if error.kind() == ErrorKind::DisplayHelp && edit::is_person(None) => {
            let again = help::in_sections().try_get_matches_from(std::iter::once("trk").chain(words.iter().map(String::as_str)));
            (help::fitted(&again.err().unwrap_or(error).to_string(), reading::width()), 0, None)
        }
        Err(error) => (misused(&error), u8::try_from(error.exit_code()).unwrap_or(2), None),
    };
    // A closed pipe does not undo a change, but cannot acknowledge its result.
    let write = || write_reply(&text, code);
    match notice {
        Some(notice) => {
            if let Err(error) = notice.deliver(write) {
                let reason = format!("error: {}", error.reason);
                let _ = write_reply(&reason, error.code);
                return ExitCode::from(error.code);
            }
        }
        None => {
            let _ = write();
        }
    }
    // Last, because whoever waits for the reply does not need them.
    if !offline && !preview {
        folder::follow();
    }
    ExitCode::from(code)
}

/// What to do if the agent's sandbox is the likely reason. Both agents block by default what `trk` needs, and an agent that reads only
/// "Operation not permitted" tries other commands or gives up.
fn sandbox(reason: &str) -> String {
    // Our own files, and what git says about its files. A host that refuses a key also says "Permission denied", but that is no sandbox.
    let blocked = ["(os error 1)", "(os error 13)", "(os error 30)", "Operation not permitted", "Read-only file system"].iter().any(|t| reason.contains(t));
    let offline = std::env::var("CODEX_SANDBOX_NETWORK_DISABLED").is_ok_and(|v| v == "1");
    let allow = match crate::project::agent().as_deref() {
        Some("codex") if blocked || offline && reason.contains("not reachable") => format!("adds these lines to ~/.codex/rules/trk.rules:\n{}", codex_rule()),
        Some("claude") if blocked => "adds \"trk *\" to sandbox.excludedCommands in ~/.claude/settings.json".into(),
        _ => return String::new(),
    };
    format!(
        "\nYour sandbox seems to block trk. Run trk alone, without a pipe or redirect, because only then can it leave the sandbox, and ask to run it outside. To allow it for good, a person {allow}"
    )
}

/// Without the path, Codex would let every program called trk out of the sandbox, also one that the agent has just written. The commands in
/// the last line open a port or decide where data goes, so a person is asked.
fn codex_rule() -> String {
    let program = std::env::current_exe().map_or_else(|_| "/path/to/trk".into(), |path| path.display().to_string());
    format!(
        "host_executable(name = \"trk\", paths = [{program:?}])\nprefix_rule(pattern = [\"trk\"], decision = \"allow\")\n\
         prefix_rule(pattern = [\"trk\", [\"serve\", \"init\", \"move\", \"compact\"]], decision = \"prompt\")"
    )
}

/// What the parser says, without the lines that would only send an agent to the help.
fn misused(error: &clap::Error) -> String {
    if matches!(error.kind(), ErrorKind::InvalidValue | ErrorKind::ValueValidation)
        && error.get(clap::error::ContextKind::InvalidArg).is_some_and(|arg| arg.to_string().starts_with("--revise "))
    {
        return "error: use --revise N. See trk show ID --fresh --json questions".into();
    }
    let text = error.to_string();
    if !text.starts_with("error: ") {
        return text;
    }
    let tip = tip::tip(error);
    let useless = |line: &&str| {
        !matches!(tip, tip::Tip::Theirs) && (line.trim_start().starts_with("tip:") || line.starts_with("Usage:"))
            || line.trim().is_empty()
            || line.starts_with("For more information")
            || line.ends_with("<COMMAND>")
    };
    let mut out = text.lines().filter(|l| !useless(l)).collect::<Vec<_>>().join("\n");
    if let tip::Tip::Ours(tip) = &tip {
        out = format!("{out}\n{tip}");
    }
    if error.kind() == ErrorKind::InvalidSubcommand && !out.contains("tip:") {
        // CL-09 bounds the fallback independently of the command catalog and the mistyped word.
        const COMMON: &str = "\nTry: next, show, note, finish, stuck, new, create-many, ls, set, edit, comment, answer, batch, status, impact";
        if out.len() + COMMON.len() + 1 >= 200 {
            out = "error: unknown command".into();
        }
        out.push_str(COMMON);
    }
    out
}

/// An error goes to standard output, because agents often drop standard error. If that leads elsewhere, as in `trk ls | grep`, it also goes to
/// standard error: nobody may take a failure for an empty result. A program that waits for JSON must not get it at all.
fn complain(text: &str) -> bool {
    let json = std::env::args().any(|a| a == "--json" || a.starts_with("--json="));
    let out = !json && print(text).is_ok();
    let err = (json || !same_target()) && writeln!(std::io::stderr(), "{}", text.trim_end()).is_ok();
    out || err
}

/// Whether standard output and standard error end up in the same place, so that a reader of one sees both.
fn same_target() -> bool {
    let place = |stream: std::os::fd::BorrowedFd| {
        let file = fs::File::from(stream.try_clone_to_owned().ok()?).metadata().ok()?;
        Some((file.dev(), file.ino()))
    };
    let (out, error) = (place(std::io::stdout().as_fd()), place(std::io::stderr().as_fd()));
    out.is_some() && out == error
}

/// An ordinary writer knows if output succeeded. A relay may lose contact before hearing the outcome.
fn write_reply(text: &str, code: u8) -> Option<bool> {
    Some(if code == 0 { print(text).is_ok() } else { complain(text) })
}

fn print(text: &str) -> std::io::Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let mut out = std::io::stdout();
    writeln!(out, "{}", text.trim_end()).and_then(|()| out.flush())
}

/// Prints the reply to a change and only then forgets the attempt: whoever kills the command in between, or cannot read the reply, will
/// repeat it.
fn reply(text: &str, attempt: Attempt) -> String {
    if write_reply(text, 0) == Some(true) {
        attempt.done();
    }
    String::new()
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

fn run(command: Do) -> Result<String, Exit> {
    match command {
        Do::Next { id, take_over, json, chosen, labels } if id.len() > 1 => {
            if let Some(fields) = json.as_ref().filter(|_| !take_over) {
                // Selected fields are no full read of a claim, so the text form claims and this only reads.
                return Err(Exit::usage(format!(
                    "trk next with several IDs has no --json. Claim them without it, and then: trk show {} --json {}",
                    id.join(" "),
                    fields
                )));
            }
            if json.is_some() || chosen.given() || labels.scope()?.restricted() {
                return Err(Exit::usage("trk next takes several IDs only with --take-over or without an option"));
            }
            if take_over { issues::take_over(&id) } else { issues::claim_several(&id, labels.no_queue) }
        }
        Do::Next { id, take_over, json, chosen, labels } => issues::next(id.first().map(String::as_str), take_over, &chosen, json.as_deref(), &labels),
        Do::Show(show) => issues::show(&show),
        Do::Status(status) => overview::status(&status),
        Do::Impact { id, fresh, json, limit } => overview::impact(&id, fresh, json, limit),
        Do::Note(note) => issues::note(note),
        Do::Flush => issues::checkpoint::flush(),
        Do::Finish(finish) => issues::finish(finish),
        Do::Stuck(about) => issues::stuck(about),
        Do::New(new) => issues::create(new),
        Do::Draft(draft) => draft.run(),
        Do::CreateMany(plan) => bulk::create(plan),
        Do::SetMany(edits) => bulk::set(&edits),
        Do::Triage(args) => triage::route(&args),
        Do::FinishMany(handovers) => bulk::finish(&handovers),
        Do::Ls(list) => issues::list(&list),
        Do::Set(set) => issues::set(*set),
        Do::Edit(edit) => edit::edit(edit),
        Do::Comment(about) => issues::comment(about),
        Do::Ask(args) => questions::ask(args),
        Do::Questions(args) => questions::list(args),
        Do::Answer(args) => questions::answer(args),
        Do::Batch(batch) => issues::batch(batch),
        Do::Undo { ids } => issues::undo(&ids),
        Do::Release { id, run } => issues::release(&id, run.as_deref()),
        Do::Label(labels) => labels.run(),
        Do::State(states) => states.run(),
        Do::Points(points) => points.run(),
        Do::Relation(relation) => relation.run(),
        Do::Mine(mine) => mine.run(),
        Do::Tui(screen) => screen::run(screen),
        Do::Follow(follow) => follow.run(),
        Do::Template(templates) => templates.run(),
        Do::Repeat(repeats) => repeats.run(),
        Do::Files(files) => files.run(),
        Do::Milestone(milestones) => milestones::milestones(milestones),
        Do::Project(projects) => projects::projects(projects),
        Do::Sprint(sprints) => sprints.run(),
        Do::Stats(figures) => stats::stats(&figures),
        Do::Changelog(notes) => notes.run(),
        Do::Commits(commits) => commits.run(),
        Do::Guide(guide) => guide.read(),
        Do::Init(init) => setup::init(&init),
        Do::Use { name } => setup::choose(name.as_deref()),
        Do::Move(target) => moving::relocate(&target),
        Do::Import(import) => setup::import(&import),
        Do::Upgrade(command) => command.run(),
        Do::Compact => setup::compact(),
        Do::Doctor(doctor) => doctor::doctor(&doctor),
        Do::Record(facts) => issues::record(&facts),
        Do::Spent { input, cached, output } => issues::spent(crate::project::session(), [input, cached, output]),
        Do::Codex(call) => call.run(),
        Do::Strip { view } => strip::strip(view.as_deref()),
        Do::FinishState { state } => issues::finish_state(state.as_deref()),
        Do::Settings(settings) => issues::planning::settings(settings),
        Do::Serve { data, listen, add_member } => match add_member {
            Some(name) => Ok(storage::serve::add_member(&data, &name).map(|token| format!("Token for {name}, shown only once: {token}"))?),
            None => Ok(storage::serve::serve(&data, listen).map(|()| String::new())?),
        },
    }
}

/// The text of an argument: as given, from standard input for `-`, or from a file.
fn text(given: Option<String>, file: Option<PathBuf>) -> Result<Option<String>, Exit> {
    match (given, file) {
        (Some(_), Some(_)) => Err(Exit::usage("give either a text or a file, not both")),
        (Some(dash), None) if dash == "-" => {
            static READ: AtomicBool = AtomicBool::new(false);
            if READ.swap(true, Ordering::Relaxed) {
                return Err(Exit::usage("standard input can be used for one text only. Take a file for the other"));
            }
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text).map_err(|e| Exit::usage(format!("standard input: {e}")))?;
            Ok(Some(text))
        }
        (given, None) => Ok(given),
        (None, Some(path)) => fs::read_to_string(&path).map(Some).map_err(|e| Exit::usage(format!("{}: {e}", path.display()))),
    }
}

/// The options of all storage backends. The backends name them, so this module need not know them.
#[derive(Clone, Debug, Default)]
struct Settings(Map<String, Value>);

impl Args for Settings {
    fn augment_args(command: Command) -> Command {
        storage::settings().into_iter().fold(command, |command, setting| {
            let argument = Arg::new(setting.name).long(setting.name).help(setting.help).value_name("VALUE");
            command.arg(if setting.example.is_boolean() { argument.num_args(0..=1).default_missing_value("true").require_equals(true) } else { argument })
        })
    }

    fn augment_args_for_update(command: Command) -> Command {
        Self::augment_args(command)
    }
}

impl FromArgMatches for Settings {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let mut settings = Map::new();
        for setting in storage::settings() {
            let Some(text) = matches.get_one::<String>(setting.name) else { continue };
            let value = if setting.example.is_string() { Some(text.as_str().into()) } else { serde_json::from_str(text).ok() };
            match value.filter(|v: &Value| std::mem::discriminant(v) == std::mem::discriminant(&setting.example)) {
                Some(value) => settings.insert(setting.name.replace('-', "_"), value),
                None => return Err(clap::Error::raw(ErrorKind::InvalidValue, format!("{} is not valid for {}\n", text, setting.name))),
            };
        }
        Ok(Self(settings))
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        self.0.extend(Self::from_arg_matches(matches)?.0);
        Ok(())
    }
}
