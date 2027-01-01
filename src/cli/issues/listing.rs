//! `trk ls`: what is listed, in which words, and similar issues.
use super::{Kind, Labels, READ, brief, claiming::waits, current, family, filter, planning, steps, window};
use crate::{
    cli::{Exit, export, markdown, session::Session, show},
    rules::{self, Decision, Issue, Tracker, state},
    tracker::Shown,
};
use clap::Args;
use std::time::Duration;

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
    pub(super) fn queue(&self, s: &Session) -> Result<Option<rules::Queue>, Exit> {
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
    pub(super) filter: filter::Filter,
    /// What an agent could claim now, in that order
    #[arg(long, conflicts_with_all = ["waiting", "all", "state", "text"])]
    pub(super) ready: bool,
    /// What needs a person
    #[arg(long, conflicts_with_all = ["all", "state", "text"])]
    pub(super) waiting: bool,
    /// Also Backlog and closed issues
    #[arg(long)]
    pub(super) all: bool,
    /// Only in these states, for example todo,review, or all that are open or closed
    #[arg(long, value_name = "NAMES", value_delimiter = ',')]
    pub state: Vec<String>,
    /// Urgent, high, medium, low or none (1–4 or 0)
    #[arg(long, value_name = "NAMES", value_delimiter = ',', value_parser = show::priority)]
    pub(super) priority: Vec<u8>,
    /// A member, me or none
    #[arg(long, value_name = "NAME")]
    assignee: Option<String>,
    /// Who answers for it: a member, me or none
    #[arg(long, value_name = "NAME")]
    lead: Option<String>,
    #[command(flatten)]
    pub(super) labels: Labels,
    /// M1, a title or none
    #[arg(long, value_name = "NAME")]
    pub(super) milestone: Option<String>,
    /// Also through its milestones, or none
    #[arg(long, value_name = "NAME")]
    pub(super) project: Option<String>,
    /// current, next, previous, S4 or none
    #[arg(long, value_name = "NAME")]
    sprint: Option<String>,
    /// Match an exact reference or pull request URL
    #[arg(long, value_name = "REF")]
    pub(super) link: Option<String>,
    /// Sub-issues of this issue
    #[arg(long, value_name = "ID")]
    pub parent: Option<String>,
    /// Only issues that you follow
    #[arg(long)]
    pub followed: bool,
    /// What this agent session has claimed, also after its handover, with the parts of its batches
    #[arg(long, conflicts_with_all = ["ready", "waiting", "all"])]
    session: bool,
    /// Only from the copy in this clone, however old it is
    #[arg(long, conflicts_with_all = ["fresh", "export"])]
    offline: bool,
    /// Changed since then: 12h, 7d, 4w or a date such as 2026-12-01
    #[arg(long, value_name = "PERIOD")]
    pub(super) since: Option<String>,
    /// In their present state for at least 12h, 7d or 4w, longest first
    #[arg(long = "for", value_name = "PERIOD")]
    pub(super) unmoved: Option<String>,
    /// Open and due: overdue, within a period such as 7d or 2w, or up to a date. Earliest first
    #[arg(long, value_name = "WHEN")]
    pub(super) due: Option<String>,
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
    pub export: export::Exporting,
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

impl List {
    pub(super) fn most(&self) -> usize {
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
pub fn choosing(s: &Session, tracker: &Tracker) -> std::collections::BTreeMap<String, Option<Vec<String>>> {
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

#[derive(Default)]
pub struct Listed {
    pub numbers: Vec<u64>,
    /// Whether the words ask for an order.
    pub is_sorted: bool,
    /// What the text of an issue has to contain, in small letters.
    pub words: Vec<String>,
}

/// What `trk ls` with these words would list, for a screen that shows it in its own form. What fits in Backlog
/// belongs to it, because such a screen has it in sight and would hide it without a word.
pub fn listed(s: &Session, tracker: &Tracker, words: &str) -> Result<Listed, Exit> {
    let words = std::iter::once("ls".to_owned()).chain(crate::cli::views::split(words)?).collect();
    let args = crate::cli::parsed_list(&crate::cli::views::expand(words)?)?;
    let form = args.json.is_some() || args.brief || args.markdown || args.tree || args.steps || args.together || args.like.is_some();
    if form || args.export.export.is_some() || args.window.shapes() || args.limit.is_some() {
        return Err(Exit::usage("this takes words and options that choose issues, not the form of a list"));
    }
    let labels = args.labels.scope(&if args.ready { args.filter.without_labels() } else { Vec::new() }, None, None)?;
    let (issues, hidden) = select(s, tracker, &args, &labels)?;
    let conditions = Conditions::of(s, tracker, &args)?;
    let mut found: Vec<Issue> = issues.into_iter().chain(hidden).filter(|issue| conditions.fits(issue)).collect();
    args.window.sort(tracker, &mut found);
    let words = args.filter.text.iter().map(|text| text.to_lowercase()).collect();
    Ok(Listed { numbers: found.iter().map(|issue| issue.number).collect(), is_sorted: args.window.sorted(), words })
}

/// How many issues a view of the project has now, as `trk ls --view NAME --count` says it.
pub fn count_view(name: &str) -> Result<String, Exit> {
    let words = crate::cli::views::expand(vec!["ls".into(), "--view".into(), name.into(), "--count".into()])?;
    list(&crate::cli::parsed_list(&words)?)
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
            *out += &format!(" ({} for {})", tracker.state_name(&issue.state), crate::cli::stats::duration(now.0.saturating_sub(at.0)));
        }
        out.push('\n');
        out.extend(chosen.evidence(issue));
    }
}

/// What a list selects by, with every name resolved.
pub struct Conditions<'a> {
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
    pub fn searches(&self) -> bool {
        !self.filter.text.is_empty() || self.filter.not.iter().any(|not| not.trim_start().to_lowercase().starts_with("text"))
    }
}

impl<'a> Conditions<'a> {
    pub fn of(s: &Session, tracker: &'a Tracker, args: &'a List) -> Result<Self, Exit> {
        let member = |name: &Option<String>| name.as_ref().map(|name| filter::someone(s, tracker, name)).transpose();
        // The claim's own rule has selected by these already.
        let labels = if args.ready { rules::LabelScope::Unrestricted } else { args.labels.scope(&Vec::new(), None, None)? };
        Ok(Self {
            args,
            followed: args.followed.then(|| crate::cli::mine::followed(s)).transpose()?,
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

    pub fn fits(&self, i: &Issue) -> bool {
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
pub(super) fn similar(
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
