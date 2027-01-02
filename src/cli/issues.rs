//! Commands on issues. The rules decide; this module reads arguments and prints replies.

mod brief;
pub(super) mod checkpoint;
mod claiming;
mod commenting;
mod copying;
mod creating;
mod family;
mod filter;
mod handover;
mod listing;
pub mod planning;
mod showing;
pub mod steps;
pub use steps::loose;
mod window;

use super::{Exit, drafts, intent, session::Session, show, text};
use crate::{
    rules::{self, Decision, Description, Edit, Issue, Link, Mark, Move, Points, Side, Within},
    tracker::{Attempt, Shown},
};
pub use claiming::{Chosen, claim_several, next, take_over};
use clap::Args;
pub use commenting::{Commented, answer, comment, remark};
use creating::taken_over;
pub use creating::{Batch, Create, batch, create, new_line};
pub(super) use creating::{made, sub_issues};
pub use handover::{Facts, Finish, Note, Stuck, finish, finish_state, note, record, spent, stuck};
pub(super) use listing::{Conditions, Listed, choosing, count_view, listed};
pub use listing::{List, Selection, list, milestone_filter, project_filter, sprint_filter};
use showing::related;
pub use showing::{Show, show};
pub(super) use showing::{remember_projection, requirements};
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
pub struct About {
    /// The issue, for example 17
    pub(super) id: String,
    /// What you have to say. - reads standard input
    pub(super) text: Option<String>,
    /// Read the text from a file
    #[arg(long, value_name = "PATH")]
    pub(super) file: Option<PathBuf>,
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

/// `me` is whoever runs the command.
pub fn member(s: &Session, name: String) -> Option<String> {
    match name.to_lowercase().as_str() {
        "none" => None,
        "me" => Some(s.context.member.clone()),
        _ => Some(name),
    }
}

/// Whoever knew all points and adds some has seen these too (CL-24). Not if somebody else has changed them meanwhile.
pub(super) fn added(s: &Session, issue: &Issue, new: &[String]) -> Result<Option<(u64, Shown)>, Exit> {
    if new.is_empty() {
        return Ok(None);
    }
    let all = rules::texts(issue);
    let Some(known) = s.last_told(issue.number)?.criteria else { return Ok(None) };
    let is_own = all.strip_prefix(known.as_slice()).is_some_and(|rest| rest.iter().map(String::as_str).eq(new.iter().map(|text| text.trim())));
    Ok(is_own.then(|| (issue.number, Shown { criteria: Some(all), ..Shown::default() })))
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
        if let Some(own) = added(&s, issue, &edit.add_criteria)?.filter(|_| !(points || replaces || edit.description.is_some())) {
            shown.push(own);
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
    out += &left_open(&s, &issues)?;
    out.extend(remarks.iter().map(|text| format!("no effect: {text}\n")));
    let reply = s.present(&out, shown, Some(attempt))?;
    let advice =
        "3 changes one by one. Make the rest with one call and one push: trk set ID ID for the same, trk set-many - for different ones (trk guide plans)";
    s.advise("set", numbers.len(), advice);
    Ok(reply)
}

/// What stays open below an issue that was just accepted. An agent is refused, and a person may have overlooked it.
pub(super) fn left_open(s: &Session, issues: &[Issue]) -> Result<String, Exit> {
    let (tracker, mut out) = (s.tracker()?, String::new());
    for issue in issues.iter().filter(|issue| issue.completed.is_some_and(|at| at >= s.context.now)) {
        let open: Vec<Issue> = s.children(issue.number)?.into_iter().filter(Issue::is_open).collect();
        if !open.is_empty() {
            let parts: Vec<_> = open.iter().map(|part| format!("{} {}", tracker.name(part.number), tracker.state_name(&part.state))).collect();
            out += &format!("still open below {}: {}\n", tracker.name(issue.number), parts.join(", "));
        }
    }
    Ok(out)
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
        (Some(issue), attempt) => Ok((changed(&s, &[issue])? + &super::commits::unpushed(&s, std::iter::once(number)), attempt)),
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
