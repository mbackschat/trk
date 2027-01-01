//! Commands on issues. The rules decide; this module reads arguments and prints replies.

mod brief;
pub(super) mod checkpoint;
mod copying;
mod family;
mod filter;
pub mod planning;
pub mod steps;
pub use steps::loose;
mod window;

use super::{Exit, commits, drafts, export, intent, markdown, reading, session::Session, show, text};
use crate::{
    project,
    rules::{
        self, Actor, Category, Claimed, Decision, Description, Edit, Handover, Issue, Link, Mark, Move, New, NoteInput, Points, RunRef, Side, Tracker, Which,
        Within, state,
    },
    tracker::{Attempt, Failure, Held, Shown},
};
use clap::Args;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

/// How old the copy may be for reading, and for notes, which mainly need it to notice news.
pub(super) const READ: Duration = Duration::from_secs(30);
const NOTE: Duration = Duration::from_secs(60);
const LARGE_BATCH: usize = 8;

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
    pub(super) export: export::Exporting,
    /// Ask the server first
    #[arg(long)]
    fresh: bool,
}

#[derive(Args)]
pub struct Note {
    /// The issue, for example 17
    pub(super) id: String,
    /// What a successor needs to know. - reads standard input
    text: Option<String>,
    /// Read the text from a file
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// Set the checklist: one item per line or per option. - reads standard input
    #[arg(long, value_name = "ITEMS", allow_hyphen_values = true)]
    plan: Vec<String>,
    /// Items of the plan that are done
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    tick: Vec<usize>,
    /// "Done when" points that are met
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    met: Vec<Mark>,
    /// The next step, in one line
    #[arg(long, allow_hyphen_values = true)]
    next: Option<String>,
    /// Save locally and confirm this run’s pending notes at the backend
    #[arg(long)]
    pub(super) flush: bool,
}

#[derive(Args)]
pub struct Finish {
    /// Issues, then what changed and how it was checked. - reads standard input
    #[arg(required = true, value_name = "ID... SUMMARY")]
    words: Vec<String>,
    /// Read the summary from a file
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// "Done when" points that are met
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    pub(super) met: Vec<Mark>,
    /// The pull request
    #[arg(long, value_name = "URL")]
    pub(super) pr: Option<String>,
    /// Also claim the next issue
    #[arg(long)]
    next: bool,
    /// Evidence, also as NAME=PATH
    #[arg(long, value_name = "PATH")]
    pub(super) attach: Vec<String>,
}

#[derive(Args)]
pub struct About {
    /// The issue, for example 17
    pub(super) id: String,
    /// What you have to say. - reads standard input
    pub(super) text: Option<String>,
    /// Read the text from a file
    #[arg(long, value_name = "PATH")]
    pub(super) file: Option<PathBuf>,
}

#[derive(Args)]
#[command(
    override_usage = "trk comment <ID>[/Cn] [TEXT]",
    after_help = "Examples:\n  trk comment 17 \"30 s or 30 ms?\" --on \"after 30\" --open\n  trk comment 17/C3 \"Seconds, now in the text\" --resolve"
)]
pub struct Commented {
    #[command(flatten)]
    pub(super) about: About,
    /// It waits for somebody: list it with the issue until it is resolved. With Cn, open that discussion again
    #[arg(long, conflicts_with = "resolve")]
    open: bool,
    /// Settle the discussion of Cn. The text can be left out
    #[arg(long)]
    resolve: bool,
    /// The passage of the title, description or points that it is about
    #[arg(long, value_name = "PASSAGE")]
    on: Option<String>,
    /// Correct your comment Cn. The earlier text stays readable with trk show ID/Cn
    #[arg(long, conflicts_with_all = ["open", "resolve", "on", "attach"])]
    edit: bool,
    /// Agree without words: give an emoji to Cn or to the issue. It decides nothing
    #[arg(long, value_name = "EMOJI", conflicts_with_all = ["text", "file", "open", "resolve", "on", "edit", "attach", "unreact"])]
    react: Option<String>,
    /// Take your own reaction back
    #[arg(long, value_name = "EMOJI", conflicts_with_all = ["text", "file", "open", "resolve", "on", "edit", "attach"])]
    unreact: Option<String>,
    /// Attach a file, also as NAME=PATH. The text can refer to it: "[the error](attachment:error.png)". Can be repeated
    #[arg(long, value_name = "PATH")]
    pub(super) attach: Vec<String>,
}

/// Fields that a new and an existing issue have in common.
#[derive(Args, Clone)]
pub(super) struct Fields {
    /// Markdown. - reads standard input
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    description: Option<String>,
    /// Read the description from a file
    #[arg(long, value_name = "PATH")]
    description_file: Option<PathBuf>,
    /// Add a "done when" point. Can be repeated
    // The other names here are those of the fields of trk set-many, which people and agents carry over (CL-76).
    #[arg(long, aliases = ["add-criterion", "add-criteria"], value_name = "TEXT", allow_hyphen_values = true)]
    criterion: Vec<String>,
    /// todo, review or another one of trk state
    #[arg(long)]
    pub(super) state: Option<String>,
    /// urgent, high, medium, low or none
    #[arg(long)]
    priority: Option<String>,
    /// How much work it is, on the scale of trk settings, or none
    #[arg(long, value_name = "SIZE")]
    estimate: Option<String>,
    /// The last day, like 2026-12-31, or none
    #[arg(long, value_name = "DATE")]
    due: Option<String>,
    /// A member, me or none
    #[arg(long, value_name = "NAME")]
    assignee: Option<String>,
    /// Who answers for it, whoever works on it: a member, me or none
    #[arg(long, value_name = "NAME")]
    lead: Option<String>,
    /// Add labels
    #[arg(long, aliases = ["add-label", "add-labels"], value_name = "NAMES", value_delimiter = ',')]
    label: Vec<String>,
    /// M1, a title or none
    #[arg(long, value_name = "NAME")]
    milestone: Option<String>,
    /// The project of an issue that has no milestone, or none
    #[arg(long, value_name = "NAME")]
    project: Option<String>,
    /// The period it is planned for: current, next, S4 or none
    #[arg(long, value_name = "NAME")]
    sprint: Option<String>,
    /// The issue this one is part of, or none
    #[arg(long, value_name = "ID")]
    pub(super) parent: Option<String>,
    /// Put it directly before this issue in the order by hand, or before all others. See --within and trk ls --sort manual
    #[arg(long, value_name = "ID|all", conflicts_with = "after")]
    before: Option<String>,
    /// The same, directly after this issue or after all others
    #[arg(long, value_name = "ID|all")]
    after: Option<String>,
    /// Which order --before and --after mean: manual, priority for issues of the same priority or parent for its sub-issues [default: manual]
    #[arg(long, value_name = "ORDER")]
    within: Option<String>,
    /// Issues that must wait for this one
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    pub(super) blocks: Vec<String>,
    /// Issues this one must wait for
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    blocked_by: Vec<String>,
    /// Issues worth knowing about, or NAME=IDS for a relation of the project
    #[arg(long, alias = "related", value_name = "IDS")]
    pub(super) relates: Vec<String>,
    /// Add a reference or "[Title](reference)". Find it with trk ls --link
    #[arg(long, aliases = ["add-link", "add-links"], value_name = "REF")]
    link: Vec<String>,
    /// Attach a file, also as NAME=PATH. Texts can refer to it: "[the error](attachment:error.png)". Can be repeated
    #[arg(long, value_name = "PATH")]
    pub(super) attach: Vec<String>,
}

#[derive(Args, Clone)]
pub struct Create {
    /// What is to be done, in one line
    title: String,
    /// Existing issues that become its sub-issues
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    pub(super) children: Vec<String>,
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
    pub(super) draft: bool,
    /// Begin it at once: plan and claim it in the same push. Creates nothing if it cannot be claimed
    #[arg(long, conflicts_with_all = ["draft", "children"])]
    claim: bool,
    #[command(flatten)]
    pub(super) fields: Fields,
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

#[derive(Args)]
pub struct Set {
    /// One or more issues. Either all change or none
    #[arg(required = true, value_name = "ID")]
    pub(super) ids: Vec<String>,
    /// Its new title
    #[arg(long)]
    title: Option<String>,
    #[command(flatten)]
    pub(super) fields: Fields,
    /// Replace all "done when" points, one per line. - reads standard input
    #[arg(long, value_name = "LINES", allow_hyphen_values = true)]
    criteria: Option<String>,
    /// "Done when" points that are met
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    met: Vec<Mark>,
    /// Points that are not met after all
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    not_met: Vec<Mark>,
    /// Only a person: this common point does not apply here. Can be repeated
    #[arg(long, value_name = "P1=REASON")]
    exempt: Vec<String>,
    /// Points to remove
    #[arg(long, value_name = "NUMBERS", value_delimiter = ',')]
    not_criterion: Vec<usize>,
    /// Labels to remove
    #[arg(long, aliases = ["remove-label", "remove-labels"], value_name = "NAMES", value_delimiter = ',')]
    not_label: Vec<String>,
    /// Put off a decision for 12h, 7d or 4w, or until a date. A comment or another state ends it, and so does none
    #[arg(long, value_name = "TIME")]
    snooze: Option<String>,
    /// Say why, as a comment stored with the change
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    comment: Option<String>,
    /// Replace all labels, or give an empty string to clear them
    #[arg(long, value_name="NAMES", conflicts_with_all=["label","not_label"])]
    labels: Option<String>,
    /// Issues that need not wait for this one after all
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    pub(super) not_blocks: Vec<String>,
    /// Issues this one need not wait for after all
    #[arg(long, value_name = "IDS", value_delimiter = ',')]
    not_blocked_by: Vec<String>,
    /// Relations to remove, also NAME=IDS
    #[arg(long, alias = "not-related", value_name = "IDS")]
    not_relates: Vec<String>,
    /// Links to remove, by reference or title
    #[arg(long, aliases = ["remove-link", "remove-links"], value_name = "REF")]
    not_link: Vec<String>,
    /// A file you have changed
    #[arg(long, value_name = "PATH", value_delimiter = ',')]
    changed: Vec<String>,
    /// Close it as a duplicate of this issue, which takes over its references, relations and what waits for it. none undoes that
    #[arg(long, value_name = "ID")]
    duplicate_of: Option<String>,
    /// Whether one agent works through its sub-issues in one session
    #[arg(long, value_name = "BOOL")]
    batch: Option<bool>,
    /// Change nothing unless this is still so, for example priority=medium. Also title, state, milestone, assignee, lead, labels, estimate, due, revision. Can be repeated
    #[arg(long, value_name = "FIELD=VALUE")]
    was: Vec<String>,
    /// Accept work whose points are not all met, and say why. For people
    #[arg(long, value_name = "REASON", requires = "state")]
    despite: Option<String>,
    /// Address of a pull request
    #[arg(long, value_name = "URL")]
    pub(super) pr: Vec<String>,
}

#[derive(Args)]
pub struct Labels {
    /// All of these labels, also on parts of a batch
    #[arg(long, value_name = "NAMES", value_delimiter = ',', conflicts_with = "unlabeled")]
    label: Vec<String>,
    /// At least one of these
    #[arg(long, value_name = "NAMES", value_delimiter = ',', conflicts_with = "unlabeled")]
    any_label: Vec<String>,
    /// Require no labels
    #[arg(long)]
    unlabeled: bool,
}

impl Labels {
    /// `without` are the names of labels to exclude.
    fn scope(&self, without: &[String], milestone: Option<&str>, project: Option<&str>) -> Result<rules::LabelScope, Exit> {
        if self.unlabeled {
            return Ok(rules::LabelScope::Unlabeled);
        }
        rules::LabelScope::new(&self.label, &self.any_label, without, milestone, project).map_err(Exit::usage)
    }
}

/// Labels that are wanted and labels that are not.
#[derive(Args)]
pub struct Kind {
    #[command(flatten)]
    labels: Labels,
    /// Not this label or label group
    #[arg(long, value_name = "label=NAME", conflicts_with = "unlabeled")]
    not: Vec<String>,
}

impl Kind {
    pub fn scope(&self) -> Result<rules::LabelScope, Exit> {
        self.within(None, None)
    }

    fn within(&self, milestone: Option<&str>, project: Option<&str>) -> Result<rules::LabelScope, Exit> {
        let name = |text: &String| match text.split_once('=') {
            Some((field, name)) if field.trim() == "label" => Ok(name.to_owned()),
            _ => Err(Exit::usage(format!("only labels can be left out here: --not label=NAME, not {text:?}"))),
        };
        self.labels.scope(&self.not.iter().map(name).collect::<Result<Vec<_>, _>>()?, milestone, project)
    }
}

/// Which work a claim may take.
#[derive(Args)]
pub struct Selection {
    #[command(flatten)]
    kind: Kind,
    /// By number or title
    #[arg(long, value_name = "NAME", conflicts_with = "unlabeled")]
    milestone: Option<String>,
    /// By name
    #[arg(long, value_name = "NAME", conflicts_with_all = ["unlabeled", "milestone"])]
    project: Option<String>,
    /// A view was named, `none` included, so the queue of the repository does not count.
    #[arg(long, hide = true)]
    pub no_queue: bool,
}

impl Selection {
    fn queue(&self, s: &Session) -> Result<Option<rules::Queue>, Exit> {
        s.queue(self.no_queue)
    }

    pub fn scope(&self) -> Result<rules::LabelScope, Exit> {
        self.kind.within(self.milestone.as_deref(), self.project.as_deref())
    }
}

#[derive(Args)]
#[command(after_help = r#"Examples:
  trk ls refund currency --all            both words, also in closed issues
  trk ls "half cent" --in comments,history
  trk ls --label api --not label=security --no assignee
  trk ls --view NAME                      options kept under [views] in .trk/config.toml"#)]
pub struct List {
    #[command(flatten)]
    filter: filter::Filter,
    /// What an agent could claim now, in that order
    #[arg(long, conflicts_with_all = ["waiting", "all", "state", "text"])]
    ready: bool,
    /// What needs a person
    #[arg(long, conflicts_with_all = ["all", "state", "text"])]
    waiting: bool,
    /// Also Backlog and closed issues
    #[arg(long)]
    all: bool,
    /// Only in these states, for example todo,review, or all that are open or closed
    #[arg(long, value_name = "NAMES", value_delimiter = ',')]
    state: Vec<String>,
    /// Urgent, high, medium, low or none (1–4 or 0)
    #[arg(long, value_name = "NAMES", value_delimiter = ',', value_parser = show::priority)]
    priority: Vec<u8>,
    /// A member, me or none
    #[arg(long, value_name = "NAME")]
    assignee: Option<String>,
    /// Who answers for it: a member, me or none
    #[arg(long, value_name = "NAME")]
    lead: Option<String>,
    #[command(flatten)]
    labels: Labels,
    /// M1, a title or none
    #[arg(long, value_name = "NAME")]
    milestone: Option<String>,
    /// Also through its milestones, or none
    #[arg(long, value_name = "NAME")]
    project: Option<String>,
    /// current, next, previous, S4 or none
    #[arg(long, value_name = "NAME")]
    sprint: Option<String>,
    /// Match an exact reference or pull request URL
    #[arg(long, value_name = "REF")]
    link: Option<String>,
    /// Sub-issues of this issue
    #[arg(long, value_name = "ID")]
    parent: Option<String>,
    /// Only issues that you follow
    #[arg(long)]
    pub(super) followed: bool,
    /// What this agent session has claimed, also after its handover, with the parts of its batches
    #[arg(long, conflicts_with_all = ["ready", "waiting", "all"])]
    session: bool,
    /// Only from the copy in this clone, however old it is
    #[arg(long, conflicts_with_all = ["fresh", "export"])]
    offline: bool,
    /// Changed since then: 12h, 7d, 4w or a date such as 2026-12-01
    #[arg(long, value_name = "PERIOD")]
    since: Option<String>,
    /// In their present state for at least 12h, 7d or 4w, longest first
    #[arg(long = "for", value_name = "PERIOD")]
    unmoved: Option<String>,
    /// Open and due: overdue, within a period such as 7d or 2w, or up to a date. Earliest first
    #[arg(long, value_name = "WHEN")]
    due: Option<String>,
    /// Sub-issues indented below their parents, as far as both match
    #[arg(long, conflicts_with_all = ["json", "brief", "markdown", "ready", "waiting", "after", "before", "count"])]
    tree: bool,
    /// In the order the dependencies allow, and where to start
    #[arg(long, conflicts_with_all = ["brief", "markdown", "waiting", "after", "before", "count", "tree", "all"])]
    steps: bool,
    /// Suggest issues for one session, because they name the same files or references
    #[arg(long, conflicts_with_all = ["json", "brief", "markdown", "waiting", "after", "before", "count", "tree", "all", "steps"])]
    together: bool,
    /// What may be about the same as this issue or these words, also in Backlog and closed, with the words they share
    #[arg(long, value_name = "ID|WORDS", conflicts_with_all = ["text", "ready", "waiting", "brief", "markdown", "after", "before", "count", "tree", "steps", "together"])]
    like: Option<String>,
    #[arg(long, value_name = "COUNT", help = "Print at most this many [default: 50, for --export all]")]
    limit: Option<usize>,
    #[command(flatten)]
    window: window::Window,
    #[command(flatten)]
    pub(super) export: export::Exporting,
    /// One row per issue with progress, questions and the next step
    #[arg(long, conflicts_with_all = ["json", "markdown"])]
    brief: bool,
    /// Print these fields as JSON, separated by commas
    #[arg(long, value_name = "FIELDS")]
    json: Option<String>,
    /// For people to read. Much longer
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// Ask the server first
    #[arg(long)]
    fresh: bool,
}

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
fn relative_deadline(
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
                return Err(format!("{name} is held by {} on {}, not from this clone. If that run is over: trk release {name}", run.member, run.machine).into());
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
                let reason = nothing(&s, queue.as_ref(), scope)?;
                return Ok(if json.is_some() { serde_json::json!({ "nothing_ready": reason.trim_end() }).to_string() } else { reason });
            }
        };
        let mut held = Held { run: attempt.id.clone(), issue: claimed.issue.number, session: project::session(), seen: BTreeMap::new() };
        s.pending.hold(&held)?;
        forget_ended(&mut s, &held.run)?;
        if let Some(fields) = json {
            // A selected field cannot stand for a full read of the claim, its parts or its comments.
            return json_issue(&mut s, &claimed.issue, fields, Some(attempt));
        }
        let mut shown = Vec::new();
        let (mut out, comments) = claim_reply(&s, &claimed, &mut shown)?;
        out += &commits::before(&s, &with_parts(&claimed))?;
        if let Some(started) = replaced {
            out += &format!("taken over from the session that claimed it at {}\n", show::moment(started));
        }
        if s.deliver(&out, &shown)? {
            s.seen(&mut held, comments)?;
            attempt.done();
        }
        return Ok(String::new());
    }
}

/// Creates what comes again and is due. Whatever fails is said beside the reply, which can be JSON, and holds up no claim.
fn again(s: &mut Session) -> Result<bool, Exit> {
    let (made, failed) = super::repeats::create(s)?;
    for problem in &failed {
        eprintln!("{problem}");
    }
    Ok(!made.is_empty())
}

fn with_parts(claimed: &Claimed) -> Vec<&Issue> {
    std::iter::once(&claimed.issue).chain(&claimed.children).collect()
}

/// The claimed issue as its agent needs it, a batch with the commands for its parts.
fn claim_reply(s: &Session, claimed: &Claimed, shown: &mut Vec<(u64, Shown)>) -> Result<(String, BTreeMap<u64, usize>), Exit> {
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

fn nothing(s: &Session, queue: Option<&rules::Queue>, scope: &rules::LabelScope) -> Result<String, Exit> {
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
            let holder = format!("{name} is held by {} on {}, not from this clone", run.member, run.machine);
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

fn forget_ended(s: &mut Session, current: &str) -> Result<(), Exit> {
    for held in s.pending.held()? {
        let ended = s.known(held.issue)?.is_none_or(|i| i.run().is_none_or(|r| r.id != held.run));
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

/// Which open issues hold this one up.
fn waits(s: &Session, tracker: &Tracker, issue: &Issue) -> Option<String> {
    let open = |n: &&u64| s.known(**n).ok().flatten().is_some_and(|other| other.is_open());
    let names: Vec<_> = issue.blocked_by.iter().filter(open).map(|n| tracker.name(*n)).collect();
    (issue.is_open() && !names.is_empty()).then(|| format!("waits for {}", names.join(", ")))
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
    let (blocked, working) = (those(&|i| i.state == state::TODO), those(&|i| i.run().is_some()));
    let (left, active) = (named(&blocked), named(&working));
    let reasons: Vec<_> = [
        (blocked, format!("in {todo} but blocked, assigned to others or only a parent{left}")),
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

fn json_issue(s: &mut Session, issue: &Issue, fields: &str, attempt: Option<Attempt>) -> Result<String, Exit> {
    let mut shown = Vec::new();
    let family = family::wanted(fields).then(|| family::Family::read(s)).transpose()?;
    let text = projected(&s.tracker()?, issue, fields, family.as_ref(), &mut shown);
    s.present(&text, shown, attempt)
}

fn projected(tracker: &Tracker, issue: &Issue, fields: &str, family: Option<&family::Family>, evidence: &mut Vec<(u64, Shown)>) -> String {
    remember_projection(issue, fields, evidence);
    let mut row = show::json(tracker, issue, fields);
    for field in fields.split(',').map(str::trim).filter(|field| family::FIELDS.contains(field)) {
        row[field] = family.map_or(serde_json::Value::Null, |family| family.value(tracker, issue, field));
    }
    row.to_string()
}

pub(super) fn remember_projection(issue: &Issue, fields: &str, evidence: &mut Vec<(u64, Shown)>) {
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
pub(super) fn requirements(issue: &Issue) -> (u64, Shown) {
    (issue.number, Shown { description: Some(issue.description.clone()), criteria: Some(rules::texts(issue)), answers: issue.decisions(), ..Shown::default() })
}

enum Reading<'a> {
    Claim(&'a [Issue]),
    Detail(Option<&'a Held>),
}

/// The wording is told once per session, as long as it stays the same.
fn common(s: &Session, tracker: &Tracker, issue: &Issue, shown: &mut Vec<(u64, Shown)>) -> Result<String, Exit> {
    if tracker.common_points().next().is_none() {
        return Ok(String::new());
    }
    let part = issue.parent.and_then(|parent| s.known(parent).ok().flatten()).is_some_and(|parent| parent.batch);
    let place = super::milestones::place(0);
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

fn describe_issue(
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
                    out.push_str(&projected(&tracker, &issue, fields, family.as_ref(), &mut shown));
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
fn holder(s: &Session, issue: &Issue, held: Option<&Held>, shown: &mut Vec<(u64, Shown)>) -> String {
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
    format!("claimed by another session in this clone. If it has ended: trk next {} --take-over\n", s.issue_name(issue.number))
}

pub fn note(args: Note) -> Result<String, Exit> {
    let flush = args.flush;
    let prepared = prepare(args);
    let (mut s, input) = if flush { prepared.map_err(checkpoint::unsaved)? } else { prepared? };
    if flush {
        return checkpoint::deliver(&mut s, Some(input));
    }
    let number = input.issue;
    let (held, note, issue) = validated(&mut s, input, true)?;
    let run = RunRef { id: held.run.clone(), issue: held.issue };
    s.pending.enqueue(&held, &serde_json::to_value(&note).map_err(|e| e.to_string())?)?;
    let mut parts = Vec::new();
    if note.plan.is_some() || !note.tick.is_empty() {
        parts.push(format!("plan {}", show::ratio(&issue.progress.plan)));
    }
    if !note.met.is_empty() {
        parts.push(format!("done when {}", show::ratio(&issue.criteria)));
    }
    if parts.is_empty() {
        parts.push("noted".into());
    }
    s.with_news(&run, None, format!("{} {}\n", s.issue_name(number), parts.join(", ")))
}

fn prepare(args: Note) -> Result<(Session, NoteInput), Exit> {
    let s = Session::open()?;
    let number = s.number(&args.id)?;
    let common = Mark::common(&args.met);
    if let Some(point) = common.first() {
        // A note can wait on this computer, and such a point counts for the work as it is when it is handed over.
        return Err(format!("P{point} holds for every issue and is confirmed with the handover: trk finish {} \"summary\" --met P{point}", args.id).into());
    }
    let mut plan = Vec::new();
    for item in args.plan {
        plan.extend(text(Some(item), None)?.unwrap_or_default().lines().map(str::to_owned));
    }
    let input = NoteInput {
        issue: number,
        plan: Some(plan).filter(|p| !p.is_empty()),
        tick: args.tick,
        seen: None,
        uncertain_description: false,
        met: Mark::own(&args.met),
        text: text(args.text, args.file)?,
        next: args.next,
    };
    Ok((s, input))
}

fn validated(s: &mut Session, mut input: NoteInput, incidental: bool) -> Result<(Held, rules::Note, Issue), Exit> {
    let number = input.issue;
    if !input.met.is_empty() {
        let shown = s.for_correction(number)?;
        input.seen = shown.criteria;
        input.uncertain_description = shown.uncertain_description;
    }
    s.refresh(NOTE)?;
    let run = s.run_of(number)?;
    let waiting = s.waiting(&run.id)?;
    let mut decision = rules::note(&s.copy, &s.context, &run, &waiting, &input)?;
    if matches!(decision, Decision::Refuse(_)) {
        // An old copy may be the reason.
        s.copy.sync(&*s.backend)?;
        decision = rules::note(&s.copy, &s.context, &run, &waiting, &input)?;
    }
    let (mut note, issue) = match decision {
        Decision::Nothing(result) | Decision::Change(_, result) => result,
        Decision::Refuse(reason) => {
            // The run may be over. What it noted before still reaches the others.
            if incidental {
                let _ = s.share();
            }
            return Err(s.refusal(reason));
        }
    };
    note.identify(uuid::Uuid::new_v4().to_string());
    let held = Held { run: run.id.clone(), issue: run.issue, session: project::session(), seen: BTreeMap::new() };
    Ok((held, note, issue))
}

impl Finish {
    pub(super) fn valid_targets(count: usize, met: &[Mark]) -> Result<(), Exit> {
        if count > 1 && !met.is_empty() {
            return Err(Exit::usage("--met counts the points of one issue. For several with points of their own: trk finish-many -"));
        }
        Ok(())
    }

    /// The issues and the summary. `read` turns a text that stands for standard input into its content.
    pub(super) fn read(&self, read: impl FnOnce(String) -> String) -> Result<(Vec<String>, String), String> {
        let mut ids = self.words.clone();
        if let Some(path) = &self.file {
            return std::fs::read_to_string(path).map(|summary| (ids, summary)).map_err(|e| format!("{}: {e}", path.display()));
        }
        let last = ids.pop().unwrap_or_default();
        // Two numbers without a text would otherwise finish one issue with the other's number as its summary.
        if ids.is_empty() || last.rsplit('-').next().is_some_and(|digits| digits.parse::<u64>().is_ok()) && !last.contains(' ') {
            return Err(format!("say what changed and how you checked it: trk finish {} \"summary\"", if last.is_empty() { "ID" } else { &last }));
        }
        Ok((ids, read(last)))
    }
}

impl Set {}

/// What this session has read of the work that it hands over (CL-27).
pub(super) struct Read {
    pub(super) descriptions: BTreeMap<u64, String>,
    pub(super) answers: BTreeMap<u64, rules::Decisions>,
    pub(super) seen: BTreeMap<u64, Vec<String>>,
}

impl Read {
    pub(super) fn before(s: &Session, numbers: &[u64], run: &rules::RunRef) -> Result<Self, Exit> {
        let mut descriptions = BTreeMap::new();
        let mut answers = BTreeMap::new();
        let mut seen = BTreeMap::new();
        for number in numbers.iter().chain([&run.issue]) {
            if let std::collections::btree_map::Entry::Vacant(slot) = descriptions.entry(*number) {
                let shown = s.for_correction(*number)?;
                answers.insert(*number, shown.answers);
                if !shown.uncertain_description {
                    slot.insert(shown.description.unwrap_or_default());
                }
                if let Some(criteria) = shown.criteria {
                    seen.insert(*number, criteria);
                }
            }
        }
        if numbers.contains(&run.issue) && s.known(run.issue)?.is_some_and(|i| i.batch) {
            for part in s.children(run.issue)? {
                if !part.questions().is_empty()
                    && let std::collections::btree_map::Entry::Vacant(slot) = answers.entry(part.number)
                {
                    slot.insert(s.for_correction(part.number)?.answers);
                }
            }
        }
        Ok(Self { descriptions, answers, seen })
    }
}

pub fn finish(args: Finish) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let mut input = Ok(None);
    let (words, summary) = args
        .read(|last| {
            input = text(Some(last), None);
            input.as_mut().ok().and_then(Option::take).unwrap_or_default()
        })
        .map_err(Exit::usage)?;
    input?;
    let (numbers, summary) = (s.numbers(&words)?, summary);
    let Some(first) = numbers.first() else { return Err(Exit::usage("name the issue to finish")) };
    Finish::valid_targets(numbers.len(), &args.met)?;
    let run = match s.run_of(*first) {
        Ok(run) => run,
        // The claim of another session in this clone has made it forget this one, so a repeated handover ends here.
        Err(error) if args.next && error.notice.is_none() => {
            let more = holds(&s)?.map(|holds| format!(". {holds}")).unwrap_or_default();
            return Err(Exit { reason: error.reason + &more, ..error });
        }
        Err(error) => return Err(error),
    };
    let waiting = s.waiting(&run.id)?;
    let names = numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    let Read { descriptions, answers, seen } = Read::before(&s, &numbers, &run)?;
    let files = super::files::attach(&s, &args.attach)?;
    let handover = Handover {
        summary: &summary,
        met: &args.met,
        seen: &seen,
        descriptions: &descriptions,
        answers: &answers,
        checking: false,
        pr: args.pr.as_deref(),
        files: &files,
    };
    let decide = |copy: &dyn rules::View, context: &rules::Context| rules::finish(copy, context, &run, &waiting, &numbers, handover);
    if args.next {
        return finish_and_claim(&mut s, &run, &waiting, (&numbers, &summary), decide);
    }
    let mut done = s.conclude(&run, &waiting, &summary, decide, || format!("{names} finished")).map_err(|error| s.failure(error))?;
    done.know_handovers(&run, &summary);
    let out = changed(&s, &done.issues)? + &commits::after(&s, &done.issues.iter().collect::<Vec<_>>());
    let reply = s.with_news(&run, Some(&done), out)?;
    s.advise(
        "finish",
        numbers.len(),
        "3 handovers one by one. Small issues take two calls together: trk next ID ID ID, a commit for each, trk finish-many - (trk guide plans)",
    );
    Ok(reply)
}

/// Two pushes for each issue of a queue become one (CL-61).
fn finish_and_claim(
    s: &mut Session,
    run: &rules::RunRef,
    waiting: &[rules::Waiting],
    (numbers, summary): (&[u64], &str),
    finish: impl Fn(&dyn rules::View, &rules::Context) -> crate::storage::Result<Decision<Vec<Issue>>>,
) -> Result<String, Exit> {
    let names = numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    if !numbers.contains(&run.issue) {
        let batch = s.issue_name(run.issue);
        return Err(Exit::usage(format!("{batch} is still yours. Go on with its parts, and add --next when you finish {batch}")));
    }
    again(s)?;
    let (queue, key) = (s.queue(false)?, s.entry.key.clone());
    let mut attempt = s.attempt(&intent::finish_and_claim(numbers, summary, &s.context.by(), project::session()))?;
    // Judged anew if somebody else was faster, so the last one counts. It is the one that was stored.
    let following = std::cell::RefCell::new(None);
    let decide = |copy: &dyn rules::View, context: &rules::Context| {
        let next = (attempt.id.as_str(), attempt.repeated);
        let decision = rules::finish_and_claim(copy, context, run, next, queue.as_ref(), |view| finish(view, context))?;
        Ok(decision.map(|(issues, found)| {
            following.replace(Some(found));
            issues
        }))
    };
    let describe = || match &*following.borrow() {
        Some(rules::Following::Claimed(claimed)) => format!("{names} finished, {key}-{} claimed", claimed.issue.number),
        _ => format!("{names} finished"),
    };
    let result = s.conclude(run, waiting, summary, decide, describe);
    let mut done;
    (done, attempt) = attempt.settle(result).map_err(|error| s.failure(error))?;
    done.know_handovers(run, summary);
    let out = changed(s, &done.issues)? + &commits::after(s, &done.issues.iter().collect::<Vec<_>>());
    let mut claim = None;
    let mut shown = Vec::new();
    let text = match following.into_inner().expect("judged before it was stored") {
        rules::Following::Claimed(claimed) => {
            let held = Held { run: attempt.id.clone(), issue: claimed.issue.number, session: project::session(), seen: BTreeMap::new() };
            s.pending.hold(&held)?;
            let (text, comments) = claim_reply(s, &claimed, &mut shown)?;
            claim = Some((held, comments));
            text + &commits::before(s, &with_parts(&claimed))?
        }
        rules::Following::Nothing(_) if again(s)? => "an issue has come again: trk next\n".into(),
        rules::Following::Nothing(scope) => nothing(s, queue.as_ref(), &scope)? + "\n",
        rules::Following::Kept(reason) => reason + "\n",
        rules::Following::Before => before(s, run)?,
    };
    if s.with_news_and_claim(run, &done, out, (text, shown))? {
        if let Some((mut held, comments)) = claim {
            s.seen(&mut held, comments)?;
        }
        attempt.done();
        // The finished one stays known for a repetition.
        forget_ended(s, &run.id)?;
    }
    Ok(String::new())
}

/// A client can lose a reply that has arrived here. The agent must neither claim another issue nor search for the one it holds (CL-80).
fn before(s: &Session, run: &rules::RunRef) -> Result<String, Exit> {
    if let Some(holds) = holds(s)? {
        return Ok(format!("handed over before. {holds}\n"));
    }
    let all = s.copy_all()?;
    let Some((issue, _)) = rules::claimed_with(&all, run) else {
        return Ok("handed over before, and this session holds no issue. trk next claims the next one\n".into());
    };
    let now = match issue.run() {
        Some(holder) => format!("{} holds it now", holder.member),
        None => format!("is now in {}", s.tracker()?.state_name(&issue.state)),
    };
    Ok(format!("handed over before. {} was claimed with it and {now}. trk next claims the next one\n", s.issue_name(issue.number)))
}

/// What this session has claimed from this clone and not given back, by what it has noted itself and not by who looks like it.
fn holds(s: &Session) -> Result<Option<String>, Exit> {
    let names: Vec<_> = s.holds(project::session().as_deref())?.iter().map(|held| s.issue_name(held.issue)).collect();
    Ok((!names.is_empty()).then(|| format!("This session holds {}: trk show {}", names.join(", "), names.join(" "))))
}

/// The request that hands over all of them. Each has the names of its points, also of those common to all issues, so that none is looked up or
/// forgotten. Those of a batch are met once, with the batch.
fn handover_request<'a>(tracker: &Tracker, issues: impl Iterator<Item = (&'a Issue, bool)>) -> String {
    let entry = |(issue, is_part): (&Issue, bool)| {
        let common = tracker.common_for(issue, is_part).map(|point| format!("\"{}\"", point.name()));
        let points = (1..=issue.criteria.len()).map(|n| n.to_string()).chain(common).collect::<Vec<_>>().join(",");
        let met = if points.is_empty() { points } else { format!(",\"met\":[{points}]") };
        format!("{{\"id\":{},\"summary\":\"...\"{met}}}", issue.number)
    };
    format!("echo '{{\"issues\":[{}]}}' | trk finish-many -", issues.map(entry).collect::<Vec<_>>().join(","))
}

pub fn stuck(args: About) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (number, reason) = about(&s, "stuck", args)?;
    let run = s.run_of(number)?;
    let waiting = s.waiting(&run.id)?;
    let name = s.issue_name(number);
    let stop = |copy: &dyn rules::View, context: &rules::Context| rules::stuck(copy, context, &run, &waiting, number, &reason);
    let mut result = s.conclude(&run, &waiting, &reason, stop, || format!("{name} stuck"))?;
    if let Some(i) = result.issues[0].departure(&run, &reason) {
        result.outgoing.insert(number, i);
    }
    let issues = &result.issues;
    let mut out = changed(&s, issues)?;
    if number != run.issue {
        let who = if issues.len() > 1 { "they" } else { "it" };
        out += &format!("{who} left the batch, go on with the rest of {}\n", s.issue_name(run.issue));
    }
    s.with_news(&run, Some(&result), out)
}

pub(super) fn about(s: &Session, command: &str, args: About) -> Result<(u64, String), Exit> {
    let number = s.number(&args.id)?;
    let text = text(args.text, args.file)?
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| Exit::usage(format!("the text is missing: trk {command} {} \"text\"", args.id)))?;
    Ok((number, text))
}

/// One line per issue with the state it has now.
pub(super) fn changed(s: &Session, issues: &[Issue]) -> Result<String, Exit> {
    let tracker = s.tracker()?;
    let line = |issue: &Issue| {
        let pr = issue.links.iter().rfind(|l| l.kind == "pr").map(|l| format!("  pr {}", l.url)).unwrap_or_default();
        format!("{} {}{pr}\n", tracker.name(issue.number), tracker.state_name(&issue.state))
    };
    Ok(issues.iter().map(line).collect())
}

/// The names and texts of `--answer`.
fn reply_to(text: &str) -> Result<(String, String), Exit> {
    let (name, text) = text.split_once('=').ok_or_else(|| Exit::usage(format!("write --answer \"NAME=TEXT\", not {text:?}")))?;
    Ok((name.trim().to_owned(), text.to_owned()))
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

impl Fields {
    /// As a plan writes them, without looking at the tracker. Only what is given.
    pub(super) fn row(self, member: &str) -> Result<drafts::Row, Exit> {
        if !(self.attach.is_empty() && self.blocks.is_empty()) {
            return Err(Exit::usage("a draft holds no files and makes no other issue wait. Add both with trk set after publishing it"));
        }
        if self.before.is_some() || self.after.is_some() {
            return Err(Exit::usage("a draft has no place among the issues. Give it one with trk set after publishing it"));
        }
        let who = |name: Option<String>| name.map(|name| if name.eq_ignore_ascii_case("me") { member.to_owned() } else { name });
        let related = self.relates.iter().flat_map(|given| {
            let (word, ids) = given.split_once('=').map_or((String::new(), given.as_str()), |(word, ids)| (format!("{}=", word.trim()), ids));
            ids.split(',').map(move |id| format!("{word}{}", id.trim())).collect::<Vec<_>>()
        });
        let texts = [
            ("description", text(self.description, self.description_file)?.map(|text| text.trim_end().to_owned())),
            ("state", self.state),
            ("priority", self.priority),
            ("estimate", self.estimate),
            ("due", self.due),
            ("assignee", who(self.assignee)),
            ("lead", who(self.lead)),
            ("milestone", self.milestone),
            ("project", self.project),
            ("sprint", self.sprint),
            ("parent", self.parent),
        ];
        let lists =
            [("criteria", self.criterion), ("labels", self.label), ("blocked_by", self.blocked_by), ("related", related.collect()), ("links", self.link)];
        let texts = texts.into_iter().filter_map(|(field, text)| Some((field.to_owned(), serde_json::json!(text?))));
        Ok(texts.chain(lists.into_iter().filter(|(_, list)| !list.is_empty()).map(|(field, list)| (field.to_owned(), serde_json::json!(list)))).collect())
    }

    fn read(self, s: &Session) -> Result<Edit, Exit> {
        let parent = match self.parent.as_deref() {
            Some("none") => Some(None),
            Some(id) => Some(Some(s.number(id)?)),
            None => None,
        };
        let (relates, names) = related_to(s, &self.relates)?;
        let place = match (&self.before, &self.after) {
            (None, None) if self.within.is_some() => return Err(Exit::usage("--within says which order --before or --after means. Add one of them")),
            (None, None) => None,
            (before, after) => Some(Move {
                side: if before.is_some() { Side::Before } else { Side::After },
                of: before.as_ref().or(after.as_ref()).filter(|id| !id.eq_ignore_ascii_case("all")).map(|id| s.number(id)).transpose()?,
                within: Within::read(self.within.as_deref()).map_err(Exit::usage)?,
                skip: Default::default(),
            }),
        };
        Ok(Edit {
            place,
            description: text(self.description, self.description_file)?.map(|text| Description { text: text.trim_end().into(), read: String::new() }),
            add_criteria: self.criterion,
            state: self.state,
            priority: self.priority.as_deref().map(show::priority).transpose().map_err(Exit::usage)?,
            estimate: self.estimate,
            due: self.due,
            assignee: self.assignee.map(|name| member(s, name)),
            lead: self.lead.map(|name| member(s, name)),
            add_labels: self.label,
            milestone: self.milestone.map(|name| Some(name).filter(|n| !n.eq_ignore_ascii_case("none"))),
            project: self.project.map(|name| Some(name).filter(|n| !n.eq_ignore_ascii_case("none"))),
            sprint: self.sprint.map(|name| Some(name).filter(|n| !n.eq_ignore_ascii_case("none"))),
            parent,
            blocks: s.numbers(&self.blocks)?,
            blocked_by: s.numbers(&self.blocked_by)?,
            relates,
            names,
            links: self.link.iter().map(|text| Link::named(text)).collect::<Result<_, _>>().map_err(Exit::usage)?,
            files: super::files::attach(s, &self.attach)?,
            ..Edit::default()
        })
    }
}

/// `4,9` are only related, `implements=4,9` is what the project calls it.
fn related_to(s: &Session, given: &[String]) -> Result<rules::Relates, Exit> {
    let (mut plain, mut named) = (Vec::new(), Vec::new());
    for text in given {
        let (word, ids) = text.split_once('=').map_or((None, text.as_str()), |(word, ids)| (Some(word.trim()), ids));
        for id in ids.split(',') {
            let number = s.number(id.trim())?;
            match word {
                Some(word) => named.push((word.to_owned(), number)),
                None => plain.push(number),
            }
        }
    }
    Ok((plain, named))
}

/// The milestone issues are limited to. `none` finds those without one.
pub fn milestone_filter(tracker: &Tracker, name: &str) -> Result<Option<u64>, Exit> {
    if name.eq_ignore_ascii_case("none") { Ok(None) } else { Ok(Some(rules::milestone_number(tracker, name)?)) }
}

/// The sprint issues are limited to. `none` finds those without one.
pub fn sprint_filter(tracker: &Tracker, name: &str, now: rules::Time) -> Result<Option<u64>, Exit> {
    if name.eq_ignore_ascii_case("none") { Ok(None) } else { Ok(Some(tracker.find_sprint(name, now)?.number)) }
}

/// The project issues are limited to, by its key. `none` finds those without one.
pub fn project_filter(tracker: &Tracker, name: &str) -> Result<Option<String>, Exit> {
    if name.eq_ignore_ascii_case("none") { Ok(None) } else { Ok(Some(tracker.find_project(name)?.key.clone())) }
}

/// `me` is whoever runs the command.
pub fn member(s: &Session, name: String) -> Option<String> {
    match name.to_lowercase().as_str() {
        "none" => None,
        "me" => Some(s.context.member.clone()),
        _ => Some(name),
    }
}

/// Takes a comment over into a new issue, with its author and origin.
fn quote(s: &mut Session, source: &str, edit: &mut Edit) -> Result<(u64, usize), Exit> {
    let (id, wanted) = source.split_once('/').map_or((source, None), |(id, n)| (id, Some(n)));
    let number = s.number(id)?;
    s.refresh(READ)?;
    let (name, issue) = (s.issue_name(number), s.known(number)?);
    let comments = issue.as_ref().map(Issue::said).unwrap_or_default();
    // The newest one could be another one by the time the command is repeated.
    let position = match wanted {
        Some(n) => n.trim_start_matches(['C', 'c']).parse::<usize>().ok(),
        None => (comments.len() == 1).then(|| comments[0].id),
    };
    let Some(said) = position.and_then(|n| comments.iter().find(|said| said.id == n)) else {
        return Err(Exit::usage(match comments.last() {
            None => format!("{name} has no comments"),
            Some(last) => format!("{name} has {} comments, oldest first. Name one: --from-comment {name}/C{}", comments.len(), last.id),
        }));
    };
    let quoted: Vec<_> = said.text.lines().map(|line| format!("> {line}").trim_end().to_owned()).collect();
    let origin = format!("{}\n\nFrom {name}/C{} by {}, {}", quoted.join("\n"), said.id, said.comment.by, &said.comment.at.to_string()[..10]);
    let text = edit.description.take().map_or_else(|| origin.clone(), |own| format!("{}\n\n{origin}", own.text));
    edit.description = Some(Description { text, read: String::new() });
    if edit.parent != Some(Some(number)) {
        edit.relates.push(number);
    }
    Ok((number, said.id))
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

fn form(name: String, answers: &[String], edit: &mut Edit) -> Result<(), Exit> {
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
pub(super) fn made(s: &Session, issue: &Issue) -> Result<Vec<Issue>, Exit> {
    if issue.template.is_some() { s.children(issue.number) } else { Ok(Vec::new()) }
}

pub(super) fn sub_issues(s: &Session, made: &[Issue]) -> String {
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
    Ok(super::reply(&out, attempt))
}

/// Confirms relations, so that nobody has to read the issue to check them.
fn related(s: &Session, issue: &Issue) -> Result<String, Exit> {
    let relations = show::relations(&s.tracker()?, issue, |n| s.known(n).ok().flatten());
    Ok(if relations.is_empty() { String::new() } else { relations.join("; ") + "\n" })
}

/// What the original has now because of its new duplicate.
fn taken_over(s: &Session, original: u64, from: u64) -> Result<String, Exit> {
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
fn created(s: &Session, issue: &Issue) -> Result<String, Exit> {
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
    Ok(show::line(&tracker, issue) + "\n" + &super::labels::confirmation(&tracker, issue, changed))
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

pub fn set(args: Set) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let mut numbers = Vec::new();
    for number in s.numbers(&args.ids)? {
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    let number = numbers[0];
    let mut edit = args.fields.read(&s)?;
    edit.title = args.title;
    edit.criteria = text(args.criteria, None)?.map(|t| t.lines().map(str::to_owned).collect());
    edit.remove_labels = args.not_label;
    edit.comment = text(args.comment, None)?;
    edit.snooze = args.snooze.map(|text| super::edit::typed_day(&text).map_or(text, |day| day.to_string()));
    edit.snooze.as_deref().map(|text| s.context.now.until(text)).transpose().map_err(Exit::usage)?;
    edit.replace_labels = args.labels.map(|raw| if raw.is_empty() { vec![] } else { raw.split(',').map(str::to_owned).collect() });
    edit.not_blocks = s.numbers(&args.not_blocks)?;
    edit.not_blocked_by = s.numbers(&args.not_blocked_by)?;
    (edit.not_relates, edit.not_names) = related_to(&s, &args.not_relates)?;
    edit.not_duplicate = args.duplicate_of.as_deref() == Some("none");
    edit.duplicate_of = args.duplicate_of.filter(|_| !edit.not_duplicate).map(|id| s.number(&id)).transpose()?;
    edit.batch = args.batch;
    for guard in &args.was {
        let (field, value) = guard.split_once('=').ok_or_else(|| Exit::usage(format!("write --was FIELD=VALUE, not {guard:?}")))?;
        if field.trim() == "revision" && numbers.len() > 1 {
            return Err(Exit::usage("a revision belongs to one issue. Use trk set-many with \"was\" for several"));
        }
        edit.was.push((field.trim().into(), value.trim().into()));
    }
    if args.despite.as_ref().is_some_and(|reason| reason.trim().is_empty()) {
        return Err(Exit::usage("give the reason with --despite"));
    }
    edit.despite = args.despite;
    edit.links.extend(args.pr.into_iter().map(|url| Link::new("pr", url)));
    for path in &args.changed {
        let plain = path.trim_start_matches("./");
        if plain.trim().is_empty() || Path::new(plain).is_absolute() || plain.split('/').any(|part| part == "..") {
            return Err(Exit::usage(format!("--changed takes paths in the project, not {path:?}")));
        }
        edit.links.push(Link::new(Link::CHANGED, plain.into()));
    }
    edit.not_links = args.not_link;
    let own = [
        ("--title", edit.title.is_some()),
        ("--description", edit.description.is_some()),
        ("--criteria", edit.criteria.is_some()),
        ("--met", !Mark::own(&args.met).is_empty()),
        ("--not-met", !Mark::own(&args.not_met).is_empty()),
        ("--not-criterion", !args.not_criterion.is_empty()),
    ];
    if let Some((option, _)) = own.iter().find(|(_, given)| *given && numbers.len() > 1) {
        return Err(Exit::usage(format!("{option} belongs to one issue. For different changes in one call: trk set-many -")));
    }
    let mut exempt = Vec::new();
    for text in &args.exempt {
        match text.split_once('=').and_then(|(point, reason)| Some((point.parse().ok()?, reason))) {
            Some((Mark::Common(point), reason)) => exempt.push((point, reason.to_owned())),
            _ => return Err(Exit::usage(format!("write --exempt P1=\"reason\", not {text:?}"))),
        }
    }
    edit.confirm = rules::Confirm { met: Mark::common(&args.met), not_met: Mark::common(&args.not_met), exempt };
    let (met, not_met) = (Mark::own(&args.met), Mark::own(&args.not_met));
    let points = !(met.is_empty() && not_met.is_empty() && args.not_criterion.is_empty());
    let replaces = edit.criteria.is_some();
    edit.points = Points { met, not_met, remove: args.not_criterion, seen: None };
    if edit == Edit::default() {
        return Err(Exit::usage("nothing to change. trk set --help lists the options"));
    }
    edit.held = s.runs()?;
    let words = intent::set(&numbers, &edit, &s.context.by());
    if let Some(description) = &mut edit.description {
        // Without having read it, only an empty description can be replaced. The refusal contains the text, so nothing has to be opened.
        description.read = s.replacement_base(number, || format!("trk show {} --json description", s.issue_name(number)))?;
    }
    if points {
        edit.points.seen = s.last_told(number)?.criteria;
    }
    let names = numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    let mut remarks = Vec::new();
    let mut basis = None;
    let rules = |copy: &dyn rules::View, context: &rules::Context, attempt: &Attempt| {
        let complete = |b: &rules::LabelBasis| b.covers(&numbers);
        if edit.changes_labels() && !basis.as_ref().is_some_and(complete) {
            basis = Some(attempt.original(|| rules::LabelBasis::read(copy, &numbers, attempt.repeated, basis.take()), complete)?);
        }
        remarks.clear();
        for number in &numbers {
            if let Decision::Nothing(found) = rules::without_effect(copy, context, *number, &edit)? {
                remarks.extend(found);
            }
        }
        rules::edit_all(copy, context, &numbers, &edit, basis.as_ref())
    };
    let (issues, attempt) = s.once_with(&format!("show {}", s.issue_name(number)), &words, rules, |_| format!("{names} changed"))?;
    let Some(issues) = issues else { return already_stored(&mut s, &numbers, attempt) };
    let relations = edit.parent.is_some()
        || edit.duplicate_of.is_some()
        || !(edit.blocked_by.is_empty() && edit.relates.is_empty() && edit.names.is_empty() && edit.not_names.is_empty());
    let mut out = String::new();
    let mut shown = Vec::new();
    for issue in &issues {
        // Closed because of the others.
        if !numbers.contains(&issue.number) {
            out += &new_line(&s, issue, false)?;
            continue;
        }
        if points || replaces || edit.description.is_some() {
            shown.push((
                issue.number,
                Shown {
                    description: edit.description.as_ref().map(|_| issue.description.clone()),
                    criteria: (points || replaces).then(|| rules::texts(issue)),
                    ..Shown::default()
                },
            ));
        }
        out += &new_line(&s, issue, edit.changes_labels())?;
        out += &if relations { related(&s, issue)? } else { String::new() };
        if let Some(original) = issue.duplicate_of.filter(|_| edit.duplicate_of.is_some()) {
            out += &taken_over(&s, original, issue.number)?;
        }
        if edit.milestone.is_some() {
            out += &show::milestone(&s.tracker()?, issue).map(|m| format!("milestone {m}\n")).unwrap_or_default();
        }
        if edit.project.is_some() && edit.milestone.is_none() {
            out += &show::project(&s.tracker()?, issue).map(|name| format!("{name}\n")).unwrap_or_default();
        }
        if points {
            out += &show::task(&Issue { description: String::new(), ..issue.clone() });
        }
    }
    if let Some(place) = &edit.place {
        let moved: Vec<Issue> = issues.iter().filter(|issue| numbers.contains(&issue.number)).cloned().collect();
        out += &in_order(&s, &moved, place.within)?;
    }
    out.extend(remarks.iter().map(|text| format!("no effect: {text}\n")));
    let reply = s.present(&out, shown, Some(attempt))?;
    let advice =
        "3 changes one by one. Make the rest with one call and one push: trk set ID ID for the same, trk set-many - for different ones (trk guide plans)";
    s.advise("set", numbers.len(), advice);
    Ok(reply)
}

/// Where moved issues stand now, with the open one before and after them, so that nobody has to look it up.
fn in_order(s: &Session, moved: &[Issue], within: Within) -> Result<String, Exit> {
    const MOST: usize = 12;
    let Some(first) = moved.first() else { return Ok(String::new()) };
    let tracker = s.tracker()?;
    let same = |issue: &Issue| match within {
        Within::Manual => true,
        Within::Priority => issue.priority == first.priority,
        Within::Parent => issue.parent == first.parent,
    };
    let is_moved = |issue: &Issue| moved.iter().any(|one| one.number == issue.number);
    let mut row: Vec<Issue> = s.open_issues()?.into_iter().filter(|issue| same(issue) && !is_moved(issue)).chain(moved.iter().cloned()).collect();
    row.sort_by_key(|issue| rules::placed(issue, within));
    let at: Vec<usize> = row.iter().enumerate().filter(|(_, issue)| is_moved(issue)).map(|(i, _)| i).collect();
    let (from, to) = (at.first().map_or(0, |i| i.saturating_sub(1)), at.last().map_or(0, |i| (i + 2).min(row.len())));
    let to = to.min(from + MOST);
    let names = row[from..to].iter().map(|issue| tracker.name(issue.number)).collect::<Vec<_>>().join(", ");
    let (before, after) = (if from > 0 { "… " } else { "" }, if to < row.len() { " …" } else { "" });
    let what = match within {
        Within::Manual => "manual order".to_owned(),
        Within::Priority => format!("order within {}", ["no priority", "urgent", "high", "medium", "low"][usize::from(first.priority.min(4))]),
        Within::Parent => format!("order within {}", first.parent.map(|parent| tracker.name(parent)).unwrap_or_default()),
    };
    let remark = match within {
        Within::Manual => " (trk next does not follow it)",
        Within::Priority if !tracker.planning.placed => " (trk next does not follow it: trk settings --priorities-in-order)",
        _ => "",
    };
    Ok(format!("{what}: {before}{names}{after}{remark}\n"))
}

/// The issue and the comment in `17/C3`.
pub(super) fn comment_id(text: &str) -> Result<(&str, Option<usize>), Exit> {
    let Some((issue, comment)) = text.split_once('/') else { return Ok((text, None)) };
    let id = comment.strip_prefix(['C', 'c']).and_then(|n| n.parse().ok()).filter(|n| *n > 0);
    id.map(|id| (issue, Some(id))).ok_or_else(|| Exit::usage(format!("\"{text}\" is no comment. Use for example {issue}/C3, as trk show {issue} names them")))
}

/// A plain comment.
pub fn remark(id: &str, text: String) -> Result<String, Exit> {
    comment(Commented {
        about: About { id: id.into(), text: Some(text), file: None },
        attach: Vec::new(),
        open: false,
        resolve: false,
        on: None,
        edit: false,
        react: None,
        unreact: None,
    })
}

fn react(s: &mut Session, issue: &str, comment: Option<usize>, sign: &str, give: bool) -> Result<String, Exit> {
    let number = s.number(issue)?;
    let name = s.issue_name(number) + &comment.map_or_else(String::new, |id| format!("/C{id}"));
    let words = intent::single(if give { "react" } else { "unreact" }, number, Some(&format!("{name} {sign}")), &s.context.by(), &name);
    let (issue, attempt) = s.once(number, &words, |copy, context| rules::react(copy, context, number, comment, sign, give), |_| format!("{name} reaction"))?;
    let issue = match issue {
        Some(issue) => Some(issue),
        None => s.known(number)?,
    };
    let given = issue.map(|issue| show::reactions(&issue, comment)).filter(|given| !given.is_empty());
    Ok(super::reply(&format!("{name} {}", given.unwrap_or_else(|| "has no reactions".into())), attempt))
}

pub fn comment(Commented { about: mut args, attach, open, resolve, on, edit, react: sign, unreact }: Commented) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (issue, to) = comment_id(&args.id)?;
    if let Some(given) = sign.as_ref().or(unreact.as_ref()) {
        return react(&mut s, issue, to, given, sign.is_some());
    }
    if to.is_none() && (resolve || edit) {
        return Err(Exit::usage(format!("name the comment, for example trk comment {issue}/C3 {}", if edit { "\"text\" --edit" } else { "--resolve" })));
    }
    args.id = issue.to_owned();
    if resolve && args.text.is_none() && args.file.is_none() {
        args.text = Some("resolved".into());
    }
    let (number, text) = about(&s, "comment", args)?;
    let name = s.issue_name(number);
    let read = s.known(number)?.map_or(0, |issue| issue.comments.len());
    let remark = rules::Remark { to, edit, open: (open || resolve).then_some(open), on, read };
    let files = super::files::attach(&s, &attach)?;
    let words = if files.add.is_empty() && remark.is_plain() {
        intent::single("comment", number, Some(&text), &s.context.by(), &name)
    } else {
        intent::comment_with(number, &text, &remark, &files, &s.context.by())
    };
    let write = |copy: &dyn rules::View, context: &rules::Context| rules::comment_with(copy, context, number, &text, &remark, &files);
    let (added, attempt) = s.once(number, &words, write, |_| format!("{name} comment"))?;
    let out = match added {
        Some(_) if edit => format!("{name}/C{} corrected", to.unwrap_or_default()),
        // It is the last one, because the list only grows.
        Some(issue) => {
            let settled = to.is_some() && remark.open.is_none() && issue.said().last().is_some_and(|said| !issue.open_threads().contains(&said.thread));
            let closed = if settled { ". The discussion is not open. --open lists it again" } else { "" };
            let settles = match (resolve, issue.said().last().map(|said| said.thread)) {
                // Named, so that whoever has read an older state notices it.
                (true, Some(thread)) => match issue.said().iter().filter(|c| c.thread == thread && c.id != thread).rev().nth(1) {
                    Some(before) => format!(". C{thread} is settled. The last reply was C{} by {}", before.id, before.comment.by),
                    None => String::new(),
                },
                _ => String::new(),
            };
            format!("{name}/C{} added{closed}{settles}", issue.comments.len())
        }
        None => format!("{name} has this comment already, from the same command before. If you mean it again, repeat it"),
    };
    Ok(super::reply(&out, attempt))
}

pub fn answer(args: About) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (number, text) = about(&s, "answer", args)?;
    let name = s.issue_name(number);
    let words = intent::single("answer", number, Some(&text), &s.context.by(), &name);
    match s.once(number, &words, |copy, context| rules::answer(copy, context, number, &text), |_| format!("{name} answered"))? {
        (Some(issue), attempt) => Ok(super::reply(&changed(&s, &[issue])?, attempt)),
        (None, attempt) => already_stored(&mut s, &[number], attempt),
    }
}

pub fn release(id: &str, run: Option<&str>) -> Result<String, Exit> {
    released(id, run).map(|(out, attempt)| super::reply(&out, attempt))
}

/// The reply, and the attempt that is over once somebody has read it.
pub(super) fn released(id: &str, run: Option<&str>) -> Result<(String, Attempt), Exit> {
    if run.is_some_and(str::is_empty) {
        return Err(Exit::usage("--run needs an ID"));
    }
    let mut s = Session::open()?;
    let number = s.number(id)?;
    let name = s.issue_name(number);
    match s.once(
        number,
        &intent::single("release", number, run, &s.context.by(), &name),
        |copy, context| rules::release(copy, context, number, run),
        |_| format!("{name} released"),
    )? {
        (Some(issue), attempt) => Ok((changed(&s, &[issue])?, attempt)),
        (None, attempt) => Ok((stored_reply(&mut s, &[number], &attempt)?, attempt)),
    }
}

pub fn undo(ids: &[String]) -> Result<String, Exit> {
    undone(ids, &[]).map(|(out, attempt)| super::reply(&out, attempt))
}

/// The reply, and the attempt that is over once somebody has read it.
pub(super) fn undone(ids: &[String], only: &[rules::Moment]) -> Result<(String, Attempt), Exit> {
    let mut s = Session::open()?;
    let numbers = s.numbers(ids)?;
    let [number, ..] = numbers.as_slice() else { return Err(Exit::usage("name the issues")) };
    let names = numbers.iter().map(|n| s.issue_name(*n)).collect::<Vec<_>>().join(", ");
    let words = intent::undo(&numbers, only, &s.context.by());
    let held = s.runs()?;
    let command = format!("show {}", s.issue_name(*number));
    let (undone, attempt) =
        s.once_with(&command, &words, |copy, context, _| rules::undo(copy, context, &numbers, &held, only), |_| format!("{names} taken back"))?;
    let Some(undone) = undone else { return Ok((stored_reply(&mut s, &numbers, &attempt)?, attempt)) };
    let mut out = String::new();
    for done in &undone {
        out += &new_line(&s, &done.issue, false)?;
        out += &format!("  taken back: {} of {}\n", done.fields.join(", "), show::moment(done.change.0));
    }
    Ok((out, attempt))
}

pub fn already_stored(s: &mut Session, numbers: &[u64], attempt: Attempt) -> Result<String, Exit> {
    let out = stored_reply(s, numbers, &attempt)?;
    Ok(super::reply(&out, attempt))
}

pub(super) fn stored_reply(s: &mut Session, numbers: &[u64], attempt: &Attempt) -> Result<String, Exit> {
    let issues = numbers.iter().map(|n| s.issue(*n)).collect::<Result<Vec<_>, _>>()?;
    let receipt = if attempt.no_change { "needed no change" } else { "was already stored" };
    Ok(changed(s, &issues)? + &format!("this command {receipt} before it was interrupted. This is the state now"))
}

/// JSON has no place for a remark about its age, so old data is refused.
pub fn current(age: &str) -> Result<(), Exit> {
    let reason = age.trim().trim_matches(['(', ')']);
    match reason {
        "" => Ok(()),
        // Trying again later helps only if the tracker could not be reached.
        _ if reason.starts_with("data is") => Err(Exit::unreachable(reason)),
        _ => Err(reason.into()),
    }
}

impl List {
    fn most(&self) -> usize {
        self.limit.unwrap_or(50)
    }
}

pub fn list(args: &List) -> Result<String, Exit> {
    let shapes = args.json.is_some() || args.brief || args.markdown || args.tree || args.steps || args.together || args.like.is_some();
    if args.export.export.is_some() && (shapes || args.window.shapes()) {
        return Err(Exit::usage("--export writes the issues that the filters select. It takes no other form, such as --json, --count or --tree"));
    }
    if args.link.as_deref().is_some_and(|s| s.trim().is_empty()) {
        return Err(Exit::usage("give --link a nonempty reference or URL"));
    }
    let json = args.json.as_deref().map(brief::Projection::parse).transpose()?;
    let mut s = Session::open()?;
    let age = match args.offline {
        // A caller that wants the age in JSON asks for the field copy_age.
        true => s.offline().map(|age| if json.is_some() { String::new() } else { age })?,
        false => s.refresh(if args.fresh { Duration::ZERO } else { READ })?,
    };
    let (out, evidence) = if args.brief || json.as_ref().is_some_and(brief::Projection::has_derived) {
        // Pin the queue before the shared copy, so concurrent delivery cannot hide a note from both reads.
        s.pending.snapshot(|| s.snapshot(|tracker| list_reply(&s, &tracker, args, age, json.as_ref())))??
    } else {
        list_reply(&s, &s.tracker()?, args, age, json.as_ref())?
    };
    // An offline read is for displays. What a display shows, the agent has not read.
    if json.is_some() && !args.offline { s.present(&out, evidence, None) } else { Ok(out) }
}

/// They give a list another form or read it from elsewhere, so they do not choose issues.
const FORMS: [&str; 16] =
    ["json", "brief", "markdown", "tree", "steps", "together", "like", "export", "with", "replace", "count", "after", "before", "limit", "offline", "fresh"];

/// The options of `trk ls` that choose issues, with their values as far as they are known, to complete what a person types.
pub(super) fn choosing(s: &Session, tracker: &Tracker) -> std::collections::BTreeMap<String, Option<Vec<String>>> {
    let names = |more: &[&str], found: &mut dyn Iterator<Item = String>| more.iter().map(|word| (*word).to_owned()).chain(found).collect::<Vec<_>>();
    let members = || names(&["me", "none"], &mut tracker.members.iter().cloned());
    let command = <List as Args>::augment_args(clap::Command::new("ls"));
    let options = command.get_arguments().filter_map(|arg| Some((arg.get_long().filter(|name| !FORMS.contains(name))?, arg)));
    let mut known: std::collections::BTreeMap<_, _> = options
        .map(|(name, arg)| {
            let listed = arg.get_possible_values().iter().map(|value| value.get_name().to_owned()).collect();
            let values = match name {
                "state" => names(&["open", "closed"], &mut tracker.states.iter().map(|state| state.name.clone())),
                "priority" => names(&["urgent", "high", "medium", "low", "none"], &mut std::iter::empty()),
                "assignee" | "lead" => members(),
                "label" | "any-label" => tracker.label_names(&tracker.labels).into_iter().map(str::to_owned).collect(),
                "milestone" => names(&["none"], &mut tracker.milestones.iter().filter(|one| one.is_listed()).map(rules::Milestone::name)),
                "project" => names(&["none"], &mut tracker.projects().map(|project| project.name.clone())),
                "sprint" => names(&["current", "next", "previous", "none"], &mut tracker.sprints().iter().map(rules::Sprint::name)),
                "sort" => crate::tui::SORTS.iter().map(|(by, _)| (*by).to_owned()).collect(),
                "has" | "no" => filter::HAS.iter().map(|what| (*what).to_owned()).collect(),
                _ => listed,
            };
            (format!("--{name}"), arg.get_action().takes_values().then_some(values))
        })
        .collect();
    known.insert("--view".into(), Some(s.project.settings("views")));
    known
}

/// What `trk ls` with these words would list, for a screen that shows it in its own form, and whether they ask for an order. What fits in Backlog
/// belongs to it, because such a screen has it in sight and would hide it without a word.
pub(super) fn listed(s: &Session, tracker: &Tracker, words: &str) -> Result<(Vec<u64>, bool), Exit> {
    let words = std::iter::once("ls".to_owned()).chain(super::views::split(words)?).collect();
    let args = super::parsed_list(&super::views::expand(words)?)?;
    let form = args.json.is_some() || args.brief || args.markdown || args.tree || args.steps || args.together || args.like.is_some();
    if form || args.export.export.is_some() || args.window.shapes() || args.limit.is_some() {
        return Err(Exit::usage("this takes words and options that choose issues, not the form of a list"));
    }
    let labels = args.labels.scope(&if args.ready { args.filter.without_labels() } else { Vec::new() }, None, None)?;
    let (issues, hidden) = select(s, tracker, &args, &labels)?;
    let conditions = Conditions::of(s, tracker, &args)?;
    let mut found: Vec<Issue> = issues.into_iter().chain(hidden).filter(|issue| conditions.fits(issue)).collect();
    args.window.sort(tracker, &mut found);
    Ok((found.iter().map(|issue| issue.number).collect(), args.window.sorted()))
}

/// How many issues a view of the project has now, as `trk ls --view NAME --count` says it.
pub(super) fn count_view(name: &str) -> Result<String, Exit> {
    let words = super::views::expand(vec!["ls".into(), "--view".into(), name.into(), "--count".into()])?;
    list(&super::parsed_list(&words)?)
}

/// What a list was asked to say about time.
struct Clock {
    state: Option<rules::Time>,
    today: Option<String>,
}

fn lines(s: &Session, tracker: &Tracker, issues: &[Issue], chosen: &filter::Chosen, depths: &[usize], clock: &Clock, out: &mut String) {
    for (index, issue) in issues.iter().enumerate() {
        let depth = depths.get(index).copied().unwrap_or_default();
        out.push_str(&"  ".repeat(depth));
        *out += &show::line(tracker, issue);
        if let Some(parent) = issue.parent.filter(|_| depth == 0) {
            *out += &format!(" (part of {})", tracker.name(parent));
        }
        if let Some(reason) = waits(s, tracker, issue) {
            *out += &format!(" ({reason})");
        }
        if let Some(due) = clock.today.as_ref().and_then(|today| rules::due(issue, today)) {
            *out += &format!(" ({due})");
        }
        if let (Some(now), Some(at)) = (clock.state, rules::entered(issue)) {
            *out += &format!(" ({} for {})", tracker.state_name(&issue.state), super::stats::duration(now.0.saturating_sub(at.0)));
        }
        out.push('\n');
        out.extend(chosen.evidence(issue));
    }
}

/// What a list selects by, with every name resolved.
pub(super) struct Conditions<'a> {
    args: &'a List,
    followed: Option<Vec<u64>>,
    session: Option<std::collections::BTreeSet<u64>>,
    assignee: Option<Option<String>>,
    lead: Option<Option<String>>,
    milestone: Option<Option<u64>>,
    project: Option<Option<String>>,
    sprint: Option<(Option<u64>, rules::Time)>,
    label: rules::ResolvedLabels,
    parent: Option<u64>,
    chosen: filter::Chosen<'a>,
    since: Option<rules::Time>,
    unmoved: Option<rules::Time>,
    until: Option<(String, String)>,
}

impl List {
    /// Whether it looks at the words of a text.
    pub(super) fn searches(&self) -> bool {
        !self.filter.text.is_empty() || self.filter.not.iter().any(|not| not.trim_start().to_lowercase().starts_with("text"))
    }
}

impl<'a> Conditions<'a> {
    pub(super) fn of(s: &Session, tracker: &'a Tracker, args: &'a List) -> Result<Self, Exit> {
        let member = |name: &Option<String>| name.as_ref().map(|name| filter::someone(s, tracker, name)).transpose();
        // The claim's own rule has selected by these already.
        let labels = if args.ready { rules::LabelScope::Unrestricted } else { args.labels.scope(&Vec::new(), None, None)? };
        Ok(Self {
            args,
            followed: args.followed.then(|| super::mine::followed(s)).transpose()?,
            session: args.session.then(|| s.session_issues(tracker)).transpose()?,
            assignee: member(&args.assignee)?,
            lead: member(&args.lead)?,
            milestone: args.milestone.as_ref().map(|name| milestone_filter(tracker, name)).transpose()?,
            project: args.project.as_ref().map(|name| project_filter(tracker, name)).transpose()?,
            sprint: args.sprint.as_ref().map(|name| Ok::<_, Exit>((sprint_filter(tracker, name, s.context.now)?, s.context.now))).transpose()?,
            label: labels.resolve(tracker)?,
            parent: args.parent.as_ref().map(|id| s.number(id)).transpose()?,
            chosen: args.filter.resolve(s, tracker)?,
            since: args.since.as_ref().map(|text| s.since(text)).transpose()?,
            unmoved: args.unmoved.as_ref().map(|text| s.since(text)).transpose()?,
            until: args.due.as_ref().map(|when| planning::until(s, tracker, when)).transpose()?,
        })
    }

    pub(super) fn fits(&self, i: &Issue) -> bool {
        self.followed.as_ref().is_none_or(|numbers| numbers.contains(&i.number))
            && self.session.as_ref().is_none_or(|numbers| numbers.contains(&i.number))
            && (self.args.priority.is_empty() || self.args.priority.contains(&i.priority))
            && self.assignee.as_ref().is_none_or(|a| filter::same(a.as_ref(), i.assignee.as_ref()))
            && self.lead.as_ref().is_none_or(|a| filter::same(a.as_ref(), i.lead.as_ref()))
            && self.milestone.is_none_or(|m| i.milestone == m)
            && self.project.as_ref().is_none_or(|key| self.chosen.project(i) == key.as_deref())
            && self.sprint.is_none_or(|(number, now)| self.chosen.sprint(i, now) == number)
            && self.label.matches(i)
            && self.parent.is_none_or(|p| i.parent == Some(p))
            && self.args.link.as_ref().is_none_or(|url| i.links.iter().any(|link| &link.url == url))
            && self.since.is_none_or(|at| i.updated >= at)
            && self.until.as_ref().is_none_or(|(_, last)| i.is_open() && i.due.as_ref().is_some_and(|due| due <= last))
            && self.unmoved.is_none_or(|at| rules::entered(i).is_some_and(|entered| entered <= at))
            && self.chosen.fits(i)
    }
}

fn list_reply(s: &Session, tracker: &Tracker, args: &List, age: String, json: Option<&brief::Projection<'_>>) -> Result<(String, Vec<(u64, Shown)>), Exit> {
    let labels = args.labels.scope(&if args.ready { args.filter.without_labels() } else { Vec::new() }, None, None)?;
    let (issues, hidden) = select(s, tracker, args, &labels)?;
    let conditions = Conditions::of(s, tracker, args)?;
    let Conditions { chosen, assignee, lead, until, unmoved, .. } = &conditions;
    let clock = Clock { state: unmoved.map(|_| s.context.now), today: until.as_ref().map(|(today, _)| today.clone()) };
    let fits = |i: &Issue| conditions.fits(i);
    let mut found: Vec<_> = issues.into_iter().filter(fits).collect();
    if let Some(about) = &args.like {
        return similar(s, tracker, args, about, found, age, json);
    }
    args.window.sort(tracker, &mut found);
    if !args.window.sorted() {
        if until.is_some() {
            found.sort_by(|a, b| a.due.cmp(&b.due));
        }
        if unmoved.is_some() {
            found.sort_by_key(rules::entered);
        }
        // The one that was named comes before those that only mention it.
        found.sort_by_key(|i| !chosen.exact(i));
    }
    let hidden = hidden.into_iter().filter(fits).count();
    let backlog = tracker.state_name(state::BACKLOG);
    if args.window.count {
        return Ok((age + &window::count(tracker, &found, hidden), Vec::new()));
    }
    if args.export.export.is_some() {
        current(&age)?;
        let all = found.len();
        found.truncate(args.limit.unwrap_or(all));
        let mut remark = export::hidden(tracker, hidden);
        if found.len() < all {
            remark = format!("--limit left out {} of {all}{}{remark}", all - found.len(), if remark.is_empty() { "" } else { ". " });
        }
        let sprint = conditions.sprint.and_then(|(number, _)| tracker.sprints().iter().find(|sprint| Some(sprint.number) == number));
        return Ok((args.export.write(s, tracker, &found, &remark, sprint)?, Vec::new()));
    }
    let page = args.window.page(tracker, args, [assignee, lead], &found)?;
    if let Some(page) = &page {
        let issues = &found[page.range.clone()];
        if let Some(projection) = json {
            current(&age)?;
            let (rows, evidence) = projection.render(s, tracker, issues)?;
            return Ok((page.json(&rows), evidence));
        }
        let mut out = age;
        if args.brief {
            brief::lines(s, tracker, issues, &mut out)?;
        } else {
            lines(s, tracker, issues, chosen, &[], &clock, &mut out);
        }
        out += &page.line();
        if page.is_last() && hidden > 0 {
            out += &format!("({hidden} more in {backlog}: --state backlog)\n");
        }
        return Ok((out, Vec::new()));
    }
    if let (true, Some(projection)) = (args.steps, &json) {
        current(&age)?;
        return steps::json(s, tracker, found, args.most(), projection);
    }
    if !found.is_empty() && (args.steps || args.together) {
        let text = if args.steps { steps::ordered(s, tracker, found, args.most())? } else { steps::together(s, tracker, &found)? };
        return Ok((age + &text, Vec::new()));
    }
    let depths = if args.tree {
        let (nested, depths) = family::nest(found);
        found = nested;
        depths
    } else {
        Vec::new()
    };
    let shown = found.len().min(args.most());
    if let Some(projection) = json {
        current(&age)?;
        // A list cannot carry a remark, so a shortened one is refused instead of looking complete.
        if shown < found.len() {
            return Err(Exit::usage(format!("{} issues match. Set --limit {} or filter, or read pages with --after start", found.len(), found.len())));
        }
        return projection.render(s, tracker, &found);
    }
    let mut out = age;
    if args.brief {
        brief::lines(s, tracker, &found[..shown], &mut out)?;
    } else if args.markdown && shown > 0 {
        out += &if out.is_empty() { String::new() } else { "\n".into() };
        out += &markdown::list(tracker, &found[..shown]);
        out += if shown < found.len() || hidden > 0 { "\n" } else { "" };
    } else {
        lines(s, tracker, &found[..shown], chosen, &depths, &clock, &mut out);
    }
    if shown < found.len() {
        out += &format!("({shown} of {}, all: add --limit {})\n", found.len(), found.len());
    }
    match (found.is_empty(), hidden) {
        (true, 0) => {
            out += "no issue matches";
            // Otherwise finished work is filed a second time.
            if chosen.searches() && !args.all && args.state.is_empty() {
                let closed = s.copy_all()?.into_iter().filter(|i| !i.is_open() && fits(i)).count();
                if closed > 0 {
                    out += &format!(". {closed} closed: --all");
                }
            }
        }
        (true, _) => out += &format!("no issue matches. Not searched: {hidden} in {backlog} (--state backlog), and closed ones (--all)"),
        (false, 0) => {}
        (false, _) => out += &format!("({hidden} more in {backlog}: --state backlog)\n"),
    }
    Ok((out, Vec::new()))
}

/// Answers `--like`. How rare a word is follows from all issues, whatever the filters leave.
fn similar(
    s: &Session,
    tracker: &Tracker,
    args: &List,
    about: &str,
    found: Vec<Issue>,
    age: String,
    json: Option<&brief::Projection<'_>>,
) -> Result<(String, Vec<(u64, Shown)>), Exit> {
    const MOST: usize = 5;
    let named = about.trim().rsplit('-').next().is_some_and(|n| n.parse::<u64>().is_ok()) && !about.trim().contains(' ');
    let number = named.then(|| s.number(about)).transpose()?;
    let every = s.copy_all()?;
    let title = match number {
        None => about,
        Some(n) => &every.iter().find(|i| i.number == n).ok_or_else(|| format!("there is no {}", s.issue_name(n)))?.title,
    };
    let alike = rules::alike(&every, title, number);
    let mut rows: Vec<_> = alike.iter().filter_map(|a| Some((a, found.iter().find(|i| i.number == a.number)?))).collect();
    let all = rows.len();
    rows.truncate(args.most().min(MOST));
    if let Some(projection) = json {
        current(&age)?;
        return projection.render(s, tracker, &rows.into_iter().map(|(_, issue)| issue.clone()).collect::<Vec<_>>());
    }
    let mut out = age;
    for (alike, issue) in &rows {
        out += &format!("{}  ({})\n", show::line(tracker, issue), alike.words.iter().take(4).cloned().collect::<Vec<_>>().join(", "));
    }
    match all - rows.len() {
        0 if all == 0 => out += "no issue shares its rare words\n",
        0 => {}
        more => out += &format!("({more} less similar)\n"),
    }
    Ok((out, Vec::new()))
}

/// Says that a new issue may exist already, when nobody has asked. It stays as it is.
fn resembles(s: &Session, issue: &Issue) -> Result<String, Exit> {
    // The issue is stored already, so damage elsewhere only costs the hint.
    let all = s.copy_all().unwrap_or_default();
    let Some(alike) = rules::alike(&all, &issue.title, Some(issue.number)).into_iter().find(rules::Alike::is_striking) else {
        return Ok(String::new());
    };
    let (tracker, other) = (s.tracker()?, all.iter().find(|i| i.number == alike.number).expect("just compared"));
    Ok(format!("similar: {}. If it is the same: trk set {} --duplicate-of {}\n", show::line(&tracker, other), issue.number, other.number))
}

/// The issues to choose from in their order, and those in Backlog that were left out.
fn select(s: &Session, tracker: &Tracker, args: &List, scope: &rules::LabelScope) -> Result<(Vec<Issue>, Vec<Issue>), Exit> {
    let decided = |decision| match decision {
        Decision::Nothing(issues) | Decision::Change(_, issues) => Ok(issues),
        Decision::Refuse(reason) => Err(Exit::from(reason)),
    };
    if args.ready {
        return Ok((decided(rules::ready_matching(&s.copy, &s.context, scope)?)?, Vec::new()));
    }
    if args.waiting {
        return Ok((decided(rules::waiting(&s.copy, &s.context)?)?, Vec::new()));
    }
    let wanted = args
        .state
        .iter()
        .map(|name| rules::states_named(tracker, name))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect::<std::collections::BTreeSet<_>>();
    let closed = |key: &String| tracker.state(key).is_some_and(|state| state.category.closed());
    let mut issues = if args.all || args.session || args.like.is_some() || wanted.iter().any(closed) { s.copy_all()? } else { s.copy_open()? };
    let mut hidden = Vec::new();
    if !wanted.is_empty() {
        issues.retain(|i| wanted.contains(&i.state));
    } else if !args.all && !args.session && args.like.is_none() && args.filter.text.is_empty() {
        (hidden, issues) = issues.into_iter().partition(|i| i.state == state::BACKLOG);
    }
    rules::by_state(tracker, &mut issues);
    Ok((issues, hidden))
}

impl Session {
    pub(super) fn copy_open(&self) -> Result<Vec<Issue>, Exit> {
        rules::View::open_issues(&self.copy)?.into_iter().map(self.decoder()).collect()
    }

    pub fn open_issues(&self) -> Result<Vec<Issue>, Exit> {
        rules::View::open_issues(&self.copy)?.into_iter().map(self.decoder()).collect()
    }

    pub fn copy_all(&self) -> Result<Vec<Issue>, Exit> {
        let records = self.copy.records()?.into_iter().filter(|(path, _)| path.starts_with("issues/"));
        records.map(|(_, record)| record).map(self.decoder()).collect()
    }
}

#[derive(Args)]
pub struct Facts {
    id: String,
    #[arg(long)]
    run: String,
    /// JSON with model, effort, sessions, messages or tokens
    #[arg(long, default_value = "{}")]
    facts: String,
    /// The new deadline, from now
    #[arg(long)]
    minutes_left: Option<u64>,
}

/// Adds to a run what only the program knows that has started its agent.
/// Without a session nobody could say which claims it belongs to.
pub fn spent(tokens: [u64; 3]) -> Result<String, Exit> {
    let session = project::session().ok_or_else(|| Exit::usage("trk spent needs the ID of the session in TRK_SESSION"))?;
    let mut s = Session::open()?;
    let live: Vec<_> = s.holds(Some(&session))?.into_iter().map(|held| held.run).collect();
    s.pending.spend(&session, &live, tokens)?;
    Ok(String::new())
}

pub fn record(args: &Facts) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (number, name) = (s.number(&args.id)?, args.id.clone());
    let facts = serde_json::from_str(&args.facts).map_err(|e| Exit::usage(format!("--facts: {e}")))?;
    let deadline = relative_deadline(s.context.now, args.minutes_left, 60, "--minutes-left")?;
    s.change(|copy, context| rules::record(copy, context, number, &args.run, &facts, deadline(context.now)?), |()| format!("{name} run recorded"))?;
    Ok(format!("{name} run recorded"))
}

/// Shows or decides where finished work goes.
pub fn finish_state(wanted: Option<&str>) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let mut age = String::new();
    let tracker = match wanted {
        Some(wanted) => s.change(|copy, context| rules::set_finish_state(copy, context, wanted), |_| "finish state".into())?,
        None => {
            age = s.refresh(READ)?;
            s.tracker()?
        }
    };
    Ok(format!("{age}finished work goes to {}", tracker.state_name(&tracker.finish_state)))
}
