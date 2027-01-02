//! Commands of people, and creating issues.

use super::{
    Actor, Category, Context, Decision, End, Issue, Item, Link, Mark, Moved, Rule, Tracker, View, agent::in_selection, decide, records::state, refuse,
    work::Work,
};
use crate::storage::{Change, Result};
use std::collections::{BTreeMap, BTreeSet};

pub const PRIORITIES: [&str; 5] = ["", "Urgent", "High", "Medium", "Low"];

pub fn priority(text: &str) -> std::result::Result<u8, String> {
    let wanted = text.trim().to_lowercase();
    let named = PRIORITIES.iter().position(|p| !p.is_empty() && p.to_lowercase() == wanted);
    let number = if wanted == "none" { Some(0) } else { named.or_else(|| wanted.parse().ok()) };
    number.and_then(|n| u8::try_from(n).ok()).filter(|n| *n <= 4).ok_or_else(|| "priorities are urgent, high, medium, low and none".into())
}

#[derive(Clone, Debug, Default)]
pub struct New {
    /// Repeating a command with the same ID never creates a second issue.
    pub id: String,
    pub title: String,
    /// Existing issues that become its sub-issues.
    pub children: Vec<u64>,
    pub batch: bool,
    /// The issue and comment that it is made from. One comment makes one issue.
    pub from: Option<(u64, usize)>,
    /// How often it comes again.
    pub every: Option<String>,
    /// Everything else, as for a later change.
    pub edit: Edit,
}

/// Changes to fields. Whatever is empty stays as it is. States, labels and members are given by name, without regard to case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    pub title: Option<String>,
    pub description: Option<Description>,
    /// Replaces the list. Criteria with an unchanged text stay met.
    pub criteria: Option<Vec<String>>,
    pub add_criteria: Vec<String>,
    pub remove_criteria: Vec<String>,
    /// Whether criteria with these texts are met.
    pub marks: Vec<Item>,
    /// The same for criteria named by number, in the list the writer has seen.
    pub points: Points,
    pub state: Option<String>,
    pub priority: Option<u8>,
    /// To another place in an order by hand.
    pub place: Option<super::Move>,
    /// As a person writes them, or none.
    pub estimate: Option<String>,
    pub due: Option<String>,
    /// A length or a date as a person writes it, or none. Not the instant, so that a repeated command is recognized.
    pub snooze: Option<String>,
    /// The inner `None` removes the assignee.
    pub assignee: Option<Option<String>>,
    pub lead: Option<Option<String>>,
    pub add_labels: Vec<String>,
    pub remove_labels: Vec<String>,
    pub replace_labels: Option<Vec<String>>,
    /// By number or title. The inner `None` takes the issue out.
    pub milestone: Option<Option<String>>,
    /// By name, only for an issue without a milestone.
    pub project: Option<Option<String>>,
    /// `current`, `next` or by name.
    pub sprint: Option<Option<String>>,
    pub parent: Option<Option<u64>>,
    pub batch: Option<bool>,
    pub blocked_by: Vec<u64>,
    pub not_blocked_by: Vec<u64>,
    pub blocks: Vec<u64>,
    pub not_blocks: Vec<u64>,
    pub relates: Vec<u64>,
    pub not_relates: Vec<u64>,
    /// By a name of the project for either end, with the other issue.
    pub names: Vec<(String, u64)>,
    pub not_names: Vec<(String, u64)>,
    pub duplicate_of: Option<u64>,
    /// What the author has read: fields and their values. Otherwise nothing changes.
    pub was: Vec<(String, String)>,
    /// Why a person accepts work whose points are not all met.
    pub despite: Option<String>,
    /// Why, for whoever reads the change.
    pub comment: Option<String>,
    /// Common points.
    pub confirm: super::Confirm,
    /// Only for a new issue.
    pub template: Option<super::Form>,
    /// Back to where it was before it became a duplicate.
    pub not_duplicate: bool,
    pub links: Vec<Link>,
    /// By reference or title.
    pub not_links: Vec<String>,
    pub files: super::FileEdit,
    /// A part of the description that occurs once, and what to put there.
    pub passage: Option<(String, String)>,
    /// Number of the earlier description to bring back.
    pub restore: Option<usize>,
    /// The issue as the writer saw it. What somebody else has changed since is not replaced.
    pub base: Option<Box<Issue>>,
    /// The runs that the writer's own session holds. An agent moves no issue that another run holds.
    pub held: Vec<String>,
    /// See [`super::Edits::by_rule`].
    pub by_rule: bool,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct Points {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_met: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<usize>,
    #[serde(skip)]
    pub seen: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(transparent)]
pub struct Description {
    pub text: String,
    /// The text the writer saw. If it has changed since, their text would undo somebody's work.
    #[serde(skip)]
    pub read: String,
}

pub fn create(view: &dyn View, context: &Context, new: &New) -> Result<Decision<Issue>> {
    create_from_attempt(view, context, new, false)
}

/// A lost reply can only be retried if the first creation is known or none of the stored issues can conceal it.
pub fn create_from_attempt(view: &dyn View, context: &Context, new: &New, repeated: bool) -> Result<Decision<Issue>> {
    decide(view, context, |work| {
        let number = match known(work, new)? {
            Some(number) => number,
            None => add(work, view, context, new, repeated)?,
        };
        Ok(work.issue(number)?.clone())
    })
}

/// Creates an issue that its creator begins at once, or nothing. The run has the ID of the issue, so a repetition finds both (CL-82).
pub fn create_and_claim(view: &dyn View, context: &Context, new: &New, repeated: bool, queue: Option<&super::Queue>) -> Result<Decision<Issue>> {
    decide(view, context, |work| {
        if let Some(number) = known(work, new)? {
            return Ok(work.issue(number)?.clone());
        }
        let begins = work.tracker.first_state(context);
        let number = add(work, view, context, new, repeated)?;
        let state = work.issue(number)?.state.clone();
        // Whoever names another state does not get round the person who decides first.
        if let Some(queue) = [begins, state.clone()].iter().find(|state| work.tracker.is_queue(state)) {
            let name = work.tracker.state_name(queue);
            return refuse(format!("nothing was created. Your issues begin in {name}, where a person decides first. Create it without --claim"));
        }
        if new.edit.state.is_none() && state == state::BACKLOG {
            work.move_to(number, state::TODO)?;
        }
        let outside = match queue {
            Some(queue) if queue.scope.resolve(&work.tracker)?.outside(work, number)?.is_some() => Some(format!("outside the queue \"{}\"", queue.name)),
            _ => None,
        };
        let why = match outside {
            None => super::agent::obstacle(work, number)?.map(|found| found.of_new(&work.tracker)),
            outside => outside,
        };
        if let Some(why) = why {
            return refuse(format!("nothing was created. It would be {why}, so it cannot be claimed. Create it without --claim"));
        }
        super::agent::take(work, number, &new.id, None, &super::LabelScope::default())?;
        Ok(work.issue(number)?.clone())
    })
}

fn known(work: &mut Work, new: &New) -> Rule<Option<u64>> {
    if !super::new_id(&new.id) {
        return refuse("a new issue needs a canonical, non-nil UUID");
    }
    work.with_id(&new.id)
}

fn add(work: &mut Work, view: &dyn View, context: &Context, new: &New, repeated: bool) -> Rule<u64> {
    if repeated && !view.identities_complete(&work.tracker)? {
        let (cause, remedy) = super::uncertain_identity(view, &work.tracker)?;
        return refuse(format!("{cause} may be the result of this command. {remedy} before trying again"));
    }
    // Before the new issue exists: a wrong number may be the one it is going to get.
    let edit = &new.edit;
    for other in
        [&new.children, &edit.blocked_by, &edit.blocks, &edit.relates].into_iter().flatten().chain(edit.parent.iter().flatten()).chain(&edit.duplicate_of)
    {
        work.issue(*other)?;
    }
    for (_, other) in &edit.names {
        work.issue(*other)?;
    }
    let mut edit = edit.clone();
    let place = edit.place.take();
    let filled = super::templates::fill_one(work, &mut edit)?;
    let issue = Issue { id: new.id.clone(), title: title(&new.title)?, state: work.tracker.first_state(context), batch: new.batch, ..Issue::default() };
    let number = work.add(issue)?;
    if let Some(source) = new.from {
        super::discussion::became(work, source, number)?;
    }
    for child in &new.children {
        if new.batch && !work.issue(*child)?.is_open() {
            return refuse(format!("{} is closed, so it cannot join a batch. Leave it out", work.name(*child)));
        }
        if let Some(batch) = work.batch_of(*child)? {
            return refuse(format!("{0} is already in batch {1}. Take it out with trk set {0} --parent none", work.name(*child), work.name(batch)));
        }
        work.issue(*child)?.move_under(Some(number));
    }
    apply(work, number, &edit)?;
    if !new.children.is_empty() {
        work.check(number)?;
    }
    inherit(work, number, &edit)?;
    // Last, because the priority can come from the parent.
    if let Some(place) = &place {
        super::places::put(work, number, place)?;
    }
    if new.batch {
        gather(work, number, &edit, &new.children)?;
    }
    super::templates::complete(work, number, filled)?;
    super::states::arrive(work, number, None)?;
    if let Some(every) = &new.every {
        super::repeats::begin(work, number, every, None)?;
    }
    Ok(number)
}

pub(super) fn inherit(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    if let Some(parent) = work.issue(number)?.parent {
        let source = work.issue(parent)?.clone();
        let (priority, milestone) = (source.priority, source.milestone);
        if edit.priority.is_none() {
            if priority > 4 {
                return refuse(format!("{} has an invalid priority. Check it with trk doctor or specify --priority", work.name(parent)));
            }
            work.issue(number)?.priority = priority;
        }
        // Whoever names a project for a sub-issue does not mean the milestone of its parent.
        if edit.milestone.is_none() && edit.project.is_none() {
            let open = milestone.filter(|m| work.tracker.milestone(*m).is_some_and(|m| m.closed.is_none()));
            work.issue(number)?.milestone = open;
        }
        if edit.project.is_none() && work.issue(number)?.milestone.is_none() {
            let project = work.tracker.project_of(&source).filter(|project| project.closed.is_none()).map(|project| project.key.clone());
            work.issue(number)?.project = project;
        }
        if edit.sprint.is_none() {
            let sprint = super::sprints::shared(&work.tracker, &source, work.context.now);
            work.issue(number)?.sprint = sprint;
        }
    }
    Ok(())
}

/// A batch belongs where all its parts do. A claim that is limited to a milestone or a project would never find it otherwise.
fn gather(work: &mut Work, number: u64, edit: &Edit, parts: &[u64]) -> Rule<()> {
    if edit.sprint.is_none() {
        super::sprints::together(work, number)?;
    }
    if edit.milestone.is_some() || edit.project.is_some() || work.issue(number)?.parent.is_some() {
        return Ok(());
    }
    let mut places = BTreeSet::new();
    for part in parts {
        let part = work.issue(*part)?.clone();
        places.insert((part.milestone, work.tracker.project_of(&part).map(|project| project.key.clone())));
    }
    let projects: BTreeSet<_> = places.iter().map(|(_, project)| project.clone()).collect();
    let (milestone, project) = match (places.len(), projects.len()) {
        (1, _) => places.pop_first().unwrap_or_default(),
        (_, 1) => (None, projects.into_iter().next().flatten()),
        _ => (None, None),
    };
    let issue = work.issue(number)?;
    (issue.milestone, issue.project) = (milestone, project.filter(|_| milestone.is_none()));
    Ok(())
}

pub fn edit(view: &dyn View, context: &Context, number: u64, edit: &Edit) -> Result<Decision<Issue>> {
    decide(view, context, |work| {
        apply(work, number, edit)?;
        Ok(work.issue(number)?.clone())
    })
}

/// The same change for several issues: all of them or none.
pub fn edit_all(view: &dyn View, context: &Context, numbers: &[u64], edit: &Edit, basis: Option<&super::LabelBasis>) -> Result<Decision<Vec<Issue>>> {
    decide(view, context, |work| {
        // LG-04. An identical repeat accepts all disputed choices. Never ask for that decision with only the first one visible.
        let mut conflicts = Vec::new();
        unchanged(work, numbers, edit)?;
        let mut unmet: Vec<super::Refusal> = Vec::new();
        for (i, number) in numbers.iter().enumerate() {
            let own = edit.place.as_ref().filter(|_| numbers.len() > 1).map(|place| Edit { place: Some(place.each(numbers, i)), ..edit.clone() });
            match apply_seen(work, *number, own.as_ref().unwrap_or(edit), basis) {
                // Whoever closes several issues hears of all open points at once.
                Err(super::Stop::Refused(r)) if edit.state.is_some() && matches!(r.shown.as_slice(), [super::Correction::Criteria(..)]) => unmet.push(r),
                Err(super::Stop::Refused(r)) if r.shown == [super::Correction::Labels] => conflicts.push(r.reason),
                result => result?,
            }
        }
        if !conflicts.is_empty() {
            return super::correct(format!("{}\nCheck these labels before repeating.", conflicts.join("\n")), [super::Correction::Labels]);
        }
        if !unmet.is_empty() {
            let reasons: Vec<_> = unmet.iter().map(|r| r.reason.clone()).collect();
            return super::correct(reasons.join("\n"), unmet.into_iter().flat_map(|r| r.shown));
        }
        super::families::settle(work, true)?;
        // Whoever closes one issue has to hear which others that has closed.
        let others: Vec<_> = work.causes.keys().copied().filter(|n| !numbers.contains(n)).collect();
        numbers.iter().chain(&others).map(|number| Ok(work.issue(*number)?.clone())).collect()
    })
}

/// Names everything that somebody has changed since the author looked, on all issues.
fn unchanged(work: &mut Work, numbers: &[u64], edit: &Edit) -> Rule<()> {
    let mut changed = Vec::new();
    for number in numbers.iter().filter(|_| !edit.was.is_empty()) {
        let issue = work.issue(*number)?.clone();
        for (field, wanted) in &edit.was {
            match super::guard::compare(&work.tracker, &issue, field, wanted, work.context.now) {
                None => return refuse(format!("unknown field {field:?} in --was. Valid: {}", super::guard::FIELDS.join(", "))),
                Some((false, now)) => changed.push(format!("{field} of {} is {now} now, not {wanted}", work.name(*number))),
                Some(_) => {}
            }
        }
    }
    if changed.is_empty() {
        Ok(())
    } else {
        refuse(format!("nothing changed. {}. Decide again, then repeat without --was or with the new value", changed.join("; ")))
    }
}

impl Edit {
    /// What this command says to be met.
    fn submitted(&self) -> impl Iterator<Item = Mark> {
        self.points.met.iter().map(|n| Mark::Own(*n)).chain(self.confirm.met.iter().map(|n| Mark::Common(*n)))
    }
}

/// The points that nobody has confirmed, of the issue and of the parts that are accepted with it.
pub(super) fn open_points(work: &mut Work, number: u64) -> Rule<super::OpenPoints> {
    let mut accepted = vec![number];
    if work.issue(number)?.batch {
        work.children(number)?;
        for child in work.open_children(number) {
            if work.issue(child)?.state == state::REVIEW {
                accepted.push(child);
            }
        }
    }
    let mut found = Vec::new();
    for one in accepted {
        let common = super::common::open(work, one)?;
        let own = work.issue(one)?.criteria.iter().enumerate().filter(|(_, c)| !c.done).map(|(i, c)| (Mark::Own(i + 1), c.text.clone()));
        let open: Vec<_> = own.chain(common).collect();
        if !open.is_empty() {
            found.push((one, open));
        }
    }
    Ok(found)
}

/// Accepting work says that its points are met. Whoever knows better has to give a reason, and the marks stay as they are (IS-19).
fn certified(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    let (mut reasons, mut shown) = (Vec::new(), Vec::new());
    for (one, open) in open_points(work, number)? {
        let name = work.name(one);
        let points = open.iter().map(|(mark, text)| format!("{mark} {text}")).collect::<Vec<_>>().join("; ");
        if let Some(reason) = &edit.despite {
            work.comment(one, &format!("Accepted although not confirmed: {points}. Reason: {reason}"))?;
            continue;
        }
        let mut marks: Vec<_> = open.iter().map(|(n, _)| *n).chain(edit.submitted().filter(|_| one == number)).collect();
        marks.sort_unstable();
        marks.dedup();
        let marks = marks.iter().map(Mark::to_string).collect::<Vec<_>>().join(",");
        let how = if one == number { format!("repeat with --met {marks}") } else { format!("first trk set {name} --met {marks}") };
        reasons.push(format!("{name} has points that nobody has confirmed: {points}. Once checked, {how}"));
        shown.push(super::Correction::Criteria(one, super::texts(work.issue(one)?)));
    }
    if reasons.is_empty() {
        return Ok(());
    }
    let person = if work.context.agent.is_none() && !work.tracker.families.strict { ". To accept it as it is, add --despite \"reason\"" } else { "" };
    super::correct(format!("{}{person}", reasons.join(". ")), shown)
}

/// What a change would remove although it is not there. No reason to refuse, because the command may be a repetition, but a reader has to know.
pub fn without_effect(view: &dyn View, context: &Context, number: u64, edit: &Edit) -> Result<Decision<Vec<String>>> {
    decide(view, context, |work| {
        let (name, issue) = (work.name(number), work.issue(number)?.clone());
        let mut out = Vec::new();
        for label in &edit.remove_labels {
            work.tracker.leaf(label)?;
            let label = work.tracker.label(label)?;
            if !issue.labels.contains(&label) && !edit.add_labels.iter().any(|l| work.tracker.label(l).is_ok_and(|l| l == label)) {
                out.push(format!("{name} had no label {}", work.tracker.label_name(&label)));
            }
        }
        out.extend(edit.not_blocked_by.iter().filter(|n| !issue.blocked_by.contains(n)).map(|n| format!("{name} was not blocked by {}", work.name(*n))));
        out.extend(edit.not_relates.iter().filter(|n| !issue.related.contains(n)).map(|n| format!("{name} was not related to {}", work.name(*n))));
        for (word, other) in &edit.not_names {
            if !issue.has_relation(&work.tracker.relation(word)?, Some(*other)) {
                out.push(format!("{name} had no relation {word} to {}", work.name(*other)));
            }
        }
        let known = |wanted: &String| issue.links.iter().any(|link| link.url == *wanted || link.title() == Some(wanted));
        out.extend(edit.not_links.iter().filter(|wanted| !known(wanted)).map(|wanted| format!("{name} had no link {wanted}")));
        for other in &edit.not_blocks {
            if !work.issue(*other)?.blocked_by.contains(&number) {
                out.push(format!("{name} did not block {}", work.name(*other)));
            }
        }
        Ok(out)
    })
}

/// A point is one line wherever people edit it, so spaces and line breaks make no difference.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text is the identity across reordering. Every reader, including an older writer's pending note, must have one matching item (IS-13).
pub(super) fn duplicate<'a>(texts: impl IntoIterator<Item = &'a str>) -> Option<(usize, usize)> {
    let mut positions = BTreeMap::new();
    for (i, text) in texts.into_iter().enumerate() {
        if let Some(first) = positions.insert(one_line(text), i + 1) {
            return Some((first, i + 1));
        }
    }
    None
}

pub(super) fn ambiguity(name: &str, items: &[Item]) -> Option<String> {
    let (a, b) = duplicate(items.iter().map(|c| c.text.as_str()))?;
    Some(format!(
        "{name} has the same criterion at {a} and {b}. Give each a distinct text with trk set {name} --criteria - (one per line). Recheck repeated points"
    ))
}

fn replace_criteria(name: &str, items: &mut Vec<Item>, texts: &[String]) -> Rule<()> {
    // Reordering preserves the whole item. An older duplicate has no single mark or extension that can be copied safely.
    let mut previous = BTreeMap::new();
    for item in std::mem::take(items) {
        previous.entry(one_line(&item.text)).and_modify(|old| *old = None).or_insert(Some(item));
    }
    for text in texts.iter().map(|s| one_line(s)).filter(|s| !s.is_empty()) {
        items.push(match previous.remove(&text).flatten() {
            Some(item) => Item { text, ..item },
            None => Item::new(text, false),
        });
    }
    if let Some(reason) = ambiguity(name, items) {
        return refuse(reason);
    }
    Ok(())
}

fn append_criteria(items: &mut Vec<Item>, texts: &[String]) {
    for text in texts.iter().map(|t| one_line(t)).filter(|t| !t.is_empty()) {
        if !items.iter().any(|c| one_line(&c.text) == text) {
            items.push(Item::new(text, false));
        }
    }
}

impl New {
    /// The numbered points submitted at creation, independent of later edits to the stored issue.
    pub fn submitted_criteria(&self) -> Vec<String> {
        let mut items = Vec::new();
        append_criteria(&mut items, &self.edit.add_criteria);
        items.into_iter().map(|item| item.text).collect()
    }
}

pub(super) fn title(text: &str) -> Rule<String> {
    match one_line(text) {
        text if text.is_empty() => refuse("the title is empty"),
        text => Ok(text),
    }
}

/// Finds a name without regard to case, or refuses and lists the valid ones.
pub fn find<'a>(kind: &str, wanted: &str, valid: impl Iterator<Item = &'a String> + Clone) -> std::result::Result<String, String> {
    match valid.clone().find(|name| name.to_lowercase() == wanted.trim().to_lowercase()) {
        Some(name) => Ok(name.clone()),
        None => {
            let names: Vec<_> = valid.map(String::as_str).collect();
            let add = match kind {
                "label" => format!(". Add it with trk label \"{}\"", wanted.trim()),
                "member" => format!(". A person adds a colleague with trk settings --add-member \"{}\"", wanted.trim()),
                _ => String::new(),
            };
            Err(format!("unknown {kind} \"{wanted}\". Valid: {}{add}", if names.is_empty() { "none yet".into() } else { names.join(", ") }))
        }
    }
}

/// The key of a state given by its name or key.
pub fn state_key(tracker: &Tracker, wanted: &str) -> std::result::Result<String, String> {
    match tracker.find_state(wanted) {
        Some(state) => Ok(state.key.clone()),
        None => find("state", wanted, tracker.usable_states().map(|s| &s.name)),
    }
}

/// The states that a name chooses in a list: one of them, or all that are `open` or `closed`. A state of the project with such a name wins.
pub fn states_named(tracker: &Tracker, wanted: &str) -> std::result::Result<BTreeSet<String>, String> {
    if let Some(state) = tracker.find_state(wanted) {
        return Ok(BTreeSet::from([state.key.clone()]));
    }
    // What `trk ls --all` means. It was guessed here, and a refusal costs a call.
    if wanted.trim().eq_ignore_ascii_case("all") {
        return Ok(tracker.states.iter().map(|state| state.key.clone()).collect());
    }
    let both = ["open".to_owned(), "closed".to_owned()];
    let word = find("state", wanted, tracker.usable_states().map(|state| &state.name).chain(&both))?;
    Ok(tracker.states.iter().filter(|state| state.category.closed() == (word == both[1])).map(|state| state.key.clone()).collect())
}

/// Checks individual replacements against the original draft. Grouped choices are checked by Edit::labels_for.
fn unchanged_since(work: &mut Work, number: u64, base: &Issue, edit: &Edit) -> Rule<()> {
    let name = work.name(number);
    let issue = work.issue(number)?;
    let texts = |issue: &Issue| issue.criteria.iter().map(|c| one_line(&c.text)).collect::<Vec<_>>();
    let changed: Vec<_> = [
        ("title", edit.title.is_some() && issue.title != base.title),
        ("state", edit.state.is_some() && issue.state != base.state),
        ("priority", edit.priority.is_some() && issue.priority != base.priority),
        ("assignee", edit.assignee.is_some() && issue.assignee != base.assignee),
        ("milestone", edit.milestone.is_some() && issue.milestone != base.milestone),
        ("project", edit.project.is_some() && issue.project != base.project),
        ("sprint", edit.sprint.is_some() && issue.sprint != base.sprint),
        ("part of", edit.parent.is_some() && issue.parent != base.parent),
        ("description", edit.description.is_some() && issue.description != base.description),
        ("done when", edit.criteria.is_some() && texts(issue) != texts(base)),
    ]
    .into_iter()
    .filter_map(|(field, conflict)| conflict.then_some(field))
    .collect();
    if changed.is_empty() { Ok(()) } else { refuse(format!("{name} was changed in the meantime: {}", changed.join(", "))) }
}

fn replace(number: u64, name: &str, text: &str, (old, new): &(String, String)) -> Rule<String> {
    match text.matches(old.as_str()).count() {
        1 => Ok(text.replacen(old, new, 1).trim_end().to_owned()),
        0 if text.is_empty() => refuse(format!("{name} has no description yet. Set one with trk set {name} --description")),
        0 => super::correct(
            format!("the description of {name} does not contain that passage. It is:\n{text}"),
            [super::Correction::Description(number, text.into())],
        ),
        count => refuse(format!("the passage is in the description of {name} {count} times. Give more of the text around it")),
    }
}

pub(super) fn apply(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    apply_seen(work, number, edit, None)
}

/// The same change with the IDs of attachments in its texts, if one of them refers to any.
fn resolved(work: &mut Work, number: u64, edit: &Edit, attached: &[String]) -> Rule<Option<Edit>> {
    let mut edit = edit.clone();
    let (name, files) = (work.name(number), edit.files.add.clone());
    let issue = work.issue(number)?;
    let mut changed = false;
    let texts = edit.description.iter_mut().map(|d| &mut d.text).chain(edit.passage.iter_mut().map(|(_, new)| new));
    for text in texts.chain(edit.criteria.iter_mut().flatten()).chain(&mut edit.add_criteria) {
        let new = super::files::resolve(issue, &name, text, &files, attached)?;
        changed |= new != *text;
        *text = new;
    }
    Ok(changed.then_some(edit))
}

fn apply_seen(work: &mut Work, number: u64, edit: &Edit, basis: Option<&super::LabelBasis>) -> Rule<()> {
    if let Some(base) = &edit.base {
        unchanged_since(work, number, base, edit)?;
    }
    let attached = super::files::apply(work, number, &edit.files)?;
    let resolved = resolved(work, number, edit, &attached)?;
    let edit = resolved.as_ref().unwrap_or(edit);
    super::naming::take_away(work, number, edit)?;
    let mut names = super::naming::resolve(&work.tracker, edit)?;
    let with_edges = names.as_mut().map(|names| std::mem::take(&mut names.edit));
    let edit = with_edges.as_ref().unwrap_or(edit);
    let labels = edit.labels_for(work, number, basis)?;
    let assignee = match &edit.assignee {
        Some(Some(name)) => Some(Some(work.member(name)?)),
        Some(None) => Some(None),
        None => None,
    };
    let lead = match &edit.lead {
        Some(Some(name)) => Some(Some(work.member(name)?)),
        Some(None) => Some(None),
        None => None,
    };
    let issue = work.issue(number)?.clone();
    let in_turn = |lead: &String| edit.by_rule && work.tracker.state_info(&issue.state).is_some_and(|info| info.deciders.contains(lead));
    let known = issue.lead.clone().filter(|lead| !in_turn(lead));
    if let Some(known) = known.filter(|known| lead.as_ref().is_some_and(|wanted| wanted.as_ref() != Some(known)))
        && work.context.agent.is_some()
    {
        return refuse(format!("{known} answers for {}. Only a person gives that to somebody else. Ask with trk ask", work.name(number)));
    }
    if edit.priority.is_some_and(|p| p > 4) {
        return refuse("priorities are 0 none, 1 urgent, 2 high, 3 medium and 4 low");
    }
    let estimate = edit.estimate.as_deref().map(|text| work.tracker.planning.estimate(text)).transpose()?;
    let due = edit.due.as_deref().map(super::planning::date).transpose()?;
    let name = work.name(number);
    let (batch, whole) = (work.batch_of(number)?, work.issue(number)?.batch);
    let leaves = edit.parent.is_some_and(|parent| parent != batch).then_some(batch).flatten().or((edit.batch == Some(false) && whole).then_some(number));
    if let Some(batch) = leaves {
        not_out_of_held_batch(work, number, batch)?;
    }
    let removes = edit.criteria.is_some() || !(edit.remove_criteria.is_empty() && edit.points.remove.is_empty());
    let worked_on = work.issue(number)?.run().is_some() || batch.is_some_and(|b| work.issue(b).is_ok_and(|b| b.run().is_some()));
    if removes && worked_on && work.context.agent.is_some() {
        return refuse(format!(
            "somebody works on {name}, and until that is over only a person changes what it is measured by. If a point is wrong: trk stuck {name} \"reason\""
        ));
    }
    let points = !(edit.marks.is_empty() && edit.points.met.is_empty() && edit.points.not_met.is_empty() && edit.confirm == super::Confirm::default());
    if edit.state.is_some() || edit.duplicate_of.is_some() || edit.assignee.is_some() || points {
        not_held_by_another(work, number, &edit.held)?;
    }
    let by = work.context.by();
    let issue = work.issue(number)?;
    if let Some(text) = &edit.title {
        issue.title = title(text)?;
    }
    if let Some(Description { text, read }) = &edit.description {
        if issue.description != *read && issue.description != *text {
            return super::correct(
                format!("the description of {name} is not the one you have read. Take this into account and repeat the command:\n{}", issue.description),
                [super::Correction::Description(number, issue.description.clone())],
            );
        }
        issue.description.clone_from(text);
    }
    if let Some(wanted) = edit.restore {
        let versions = issue.versions();
        let Some((_, text)) = versions.get(wanted.wrapping_sub(1)) else {
            return refuse(match versions.len() {
                0 => format!("{name} has no earlier descriptions"),
                1 => format!("{name} has one earlier description, number 1"),
                count => format!("the earlier descriptions of {name} are 1 to {count}, see trk show {name} --versions"),
            });
        };
        issue.description = (*text).to_owned();
    }
    if let Some(passage) = &edit.passage {
        issue.description = replace(number, &name, &issue.description, passage)?;
    }
    // First, because the numbers mean the list as it was before this change.
    let texts = |numbers: &[usize]| super::points(issue, &name, numbers, edit.points.seen.as_deref());
    let (met, not_met, removed) = (texts(&edit.points.met)?, texts(&edit.points.not_met)?, texts(&edit.points.remove)?);
    if (!edit.marks.is_empty() || !edit.remove_criteria.is_empty() || edit.base.is_some() && edit.criteria.is_some())
        && let Some(reason) = ambiguity(&name, &issue.criteria)
    {
        return refuse(reason);
    }
    if let Some(texts) = &edit.criteria {
        replace_criteria(&name, &mut issue.criteria, texts)?;
    }
    append_criteria(&mut issue.criteria, &edit.add_criteria);
    issue.criteria.retain(|c| !edit.remove_criteria.contains(&c.text) && !removed.contains(&c.text));
    let marks = |texts: Vec<String>, done: bool| texts.into_iter().map(move |text| Item::new(text, done));
    for mark in edit.marks.iter().cloned().chain(marks(met, true)).chain(marks(not_met, false)) {
        match issue.criteria.iter_mut().find(|c| one_line(&c.text) == one_line(&mark.text)) {
            Some(criterion) => criterion.done = mark.done,
            None if edit.criteria.is_some() => {
                return refuse(format!("{name} not changed: --met counts the points before --criteria replaces them. Mark the new ones in a second call"));
            }
            None => return refuse(format!("{name} has no \"done when\" point \"{}\" any more", mark.text)),
        }
    }
    if edit.confirm != super::Confirm::default() {
        super::common::confirm(work, number, &edit.confirm)?;
    }
    let issue = work.issue(number)?;
    if let Some(priority) = edit.priority {
        issue.prioritize(priority);
    }
    if let Some(assignee) = assignee {
        issue.assignee = assignee;
    }
    if let Some(lead) = lead {
        issue.lead = lead;
    }
    if let Some(estimate) = estimate {
        issue.estimate = estimate;
    }
    if let Some(due) = due {
        issue.due = due;
    }
    if let Some(labels) = labels {
        issue.labels = labels;
    }
    if let Some(parent) = edit.parent {
        issue.move_under(parent);
    }
    if let Some(batch) = edit.batch {
        issue.batch = batch;
    }
    issue.blocked_by.extend(&edit.blocked_by);
    issue.related.extend(&edit.relates);
    issue.links.retain(|link| !edit.not_links.iter().any(|gone| link.url == *gone || link.title() == Some(gone)));
    for link in &edit.links {
        match issue.links.iter_mut().find(|known| known.matches(&link.kind, &link.url)) {
            // Whoever gives it again without a title does not mean to take the title away.
            Some(known) => known.other.extend(link.other.clone()),
            None => {
                let mut link = link.clone();
                if link.kind == Link::CHANGED {
                    link.other.insert("by".into(), by.clone().into());
                }
                issue.links.push(link);
            }
        }
    }
    for other in edit.blocked_by.iter().chain(&edit.duplicate_of) {
        work.issue(*other)?;
    }
    for other in &edit.blocks {
        work.issue(*other)?.blocked_by.insert(number);
    }
    for other in &edit.relates {
        work.issue(*other)?.related.insert(number);
    }
    if let Some(names) = names {
        names.store(work, number)?;
    }
    if let Some(milestone) = &edit.milestone {
        super::milestones::assign(work, number, milestone.as_deref())?;
    }
    if let Some(project) = &edit.project {
        super::projects::assign(work, number, project.as_deref())?;
    }
    super::merges::own(work, number, edit)?;
    if let Some(text) = &edit.comment {
        work.comment(number, text)?;
    }
    set_state(work, number, edit)?;
    // Afterwards, because finished work can be put into a sprint that has ended.
    if let Some(sprint) = &edit.sprint {
        super::sprints::assign(work, number, sprint.as_deref())?;
    } else if edit.batch == Some(true) {
        super::sprints::together(work, number)?;
    } else if edit.parent.flatten().is_some()
        && let Some(whole) = work.batch_of(number)?
    {
        super::sprints::together(work, whole)?;
    }
    if let Some(text) = &edit.snooze {
        snooze(work, number, text)?;
    }
    if let Some(place) = &edit.place {
        super::places::put(work, number, place)?;
    }
    // Other changes cannot break the structure, and must stay possible if somebody else has broken it without trk.
    let builds = edit.parent.flatten().is_some() || edit.batch == Some(true) || edit.state.is_some() || edit.duplicate_of.is_some() || edit.not_duplicate;
    if builds || !(edit.blocked_by.is_empty() && edit.blocks.is_empty() && edit.relates.is_empty()) {
        turned_round(work, number, edit)?;
        for changed in std::iter::once(&number).chain(&edit.blocks) {
            work.check(*changed)?;
        }
    }
    Ok(())
}

/// The one loop with an obvious way out: the same two open issues, the other way round.
fn turned_round(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    let asked = edit.blocked_by.iter().map(|n| (*n, true)).chain(edit.blocks.iter().map(|n| (*n, false)));
    for (other, waits) in asked.filter(|(other, _)| *other != number) {
        let both = work.issue(number)?.blocked_by.contains(&other) && work.issue(other)?.blocked_by.contains(&number);
        // Whoever asks for both directions at once has not said which one they want.
        if !both || edit.blocked_by.contains(&other) && edit.blocks.contains(&other) || !work.issue(number)?.is_open() || !work.issue(other)?.is_open() {
            continue;
        }
        let (name, other) = (work.name(number), work.name(other));
        let options = if waits { ("--blocked-by", "--not-blocks") } else { ("--blocks", "--not-blocked-by") };
        return refuse(format!(
            "these would wait for each other: {name} → {other} → {name}. To turn it round: trk set {name} {} {other} {} {other}",
            options.0, options.1
        ));
    }
    Ok(())
}

fn set_state(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    let target = match (&edit.state, edit.duplicate_of) {
        (Some(_), Some(_)) => return refuse("a duplicate gets its state by itself"),
        (None, Some(_)) => state::DUPLICATE.to_owned(),
        (Some(wanted), None) => state_key(&work.tracker, wanted)?,
        (None, None) if edit.not_duplicate => match work.issue(number)?.duplicate_of {
            Some(_) => earlier(work, number)?,
            None => return Ok(()),
        },
        (None, None) => return Ok(()),
    };
    if edit.duplicate_of.is_none() && work.category(&target)? == Category::Duplicate {
        return refuse(format!("say which issue it duplicates: trk set {} --duplicate-of <number>", work.name(number)));
    }
    let old = work.issue(number)?.state.clone();
    if work.category(&target)? == Category::Canceled && work.tracker.is_queue(&old) && edit.comment.is_none() {
        return refuse(format!("say why, for whoever has reported it: trk set {} --state canceled --comment \"reason\"", work.name(number)));
    }
    if edit.despite.is_some() && work.context.agent.is_some() {
        return refuse("only a person accepts work whose points are not met");
    }
    if edit.despite.is_some() && work.tracker.families.strict {
        return refuse("this project accepts no work with open points (trk settings --exceptions). Meet them, or change the points");
    }
    let accepts = target == state::MERGING || work.category(&target)? == Category::Completed;
    // From Merging it has been accepted already.
    if accepts && work.issue(number)?.is_open() && work.issue(number)?.state != state::MERGING {
        certified(work, number, edit)?;
    }
    if target != state::IN_PROGRESS {
        work.end_run(number, End::Released)?;
    }
    work.move_to(number, &target)?;
    if let Some(original) = edit.duplicate_of {
        super::merges::merge(work, number, original)?;
    }
    if old != target && edit.lead.is_none() {
        super::states::arrive(work, number, Some(&old))?;
    }
    Ok(())
}

/// Puts off a decision, or work that nobody has begun. Whoever works on it gives it back with `trk stuck --until`.
fn snooze(work: &mut Work, number: u64, text: &str) -> Rule<()> {
    let until = match work.context.now.until(text) {
        Ok(until) => until,
        Err(problem) => return refuse(problem),
    };
    let (name, state) = (work.name(number), work.issue(number)?.state.clone());
    if let Some(until) = until {
        let holder = work.batch_of(number)?;
        let issue = work.issue(number)?.clone();
        let planned = work.tracker.planned(&issue.state) && issue.run().is_none();
        if let Some(batch) = holder.filter(|_| planned) {
            return refuse(format!("{name} is done with its batch {}, so only that can wait", work.name(batch)));
        }
        if issue.run().is_some() {
            return refuse(format!("somebody works on {name}. They give it back with trk stuck {name} \"why\" --until {text}"));
        }
        if !planned && work.actor(number) != Actor::Person || !issue.is_open() {
            return refuse(format!("{name} is in {} and waits for no decision, so there is nothing to put off", work.tracker.state_name(&state)));
        }
        if until <= work.context.now {
            return refuse("that time is over already");
        }
    }
    work.issue(number)?.snoozed = until;
    Ok(())
}

/// The state before the merge, except that nobody works on it now and that an approval was for something else.
fn earlier(work: &mut Work, number: u64) -> Rule<String> {
    let history = &work.issue(number)?.history;
    let known = history.iter().rfind(|e| e.field == "state" && e.to == state::DUPLICATE).and_then(|e| e.from.as_str().map(str::to_owned));
    Ok(match known.as_deref() {
        Some(state::IN_PROGRESS) => state::TODO.into(),
        Some(state::MERGING) => state::REVIEW.into(),
        Some(key) if work.tracker.state(key).is_some_and(|s| s.category != Category::Duplicate) => key.into(),
        _ => state::BACKLOG.into(),
    })
}

/// Closes a tracker for changes because everything goes to `target`, or opens it again. Refused while somebody works on an issue.
pub fn close(view: &dyn View, target: Option<&Moved>) -> Result<Decision<()>> {
    let Some(record) = view.record("tracker")? else { return Ok(Decision::Refuse("there is no tracker yet".into())) };
    let damaged = |_| crate::storage::Error::Denied(super::damaged("a record"));
    let mut tracker = match super::settings(record) {
        Ok(t) => t,
        Err(reason) => return Ok(Decision::Refuse(reason.into())),
    };
    if tracker.moved_to.as_ref() == target {
        return Ok(Decision::Nothing(()));
    }
    if let (Some(other), Some(_)) = (&tracker.moved_to, target) {
        return Ok(Decision::Refuse(
            format!("this tracker has moved to \"{}\" already, with other settings. Get the current project configuration", other.name).into(),
        ));
    }
    let mut busy = Vec::new();
    let issues = if target.is_some() { view.all_issues()? } else { Vec::new() };
    if target.is_some()
        && let Some(n) = tracker.move_gap(issues.iter())
    {
        return Ok(Decision::Refuse(format!("{} conflicts with the issue records. Run trk doctor before moving", tracker.name(n)).into()));
    }
    if let Err(reason) = tracker.check_originals(issues.iter()) {
        return Ok(Decision::Refuse(reason.into()));
    }
    for issue in issues {
        let issue: Issue = serde_json::from_value(issue).map_err(damaged)?;
        busy.extend(issue.runs.iter().filter(|r| r.ended.is_none()).map(|r| format!("{} by {}", tracker.name(issue.number), r.member)));
    }
    if !busy.is_empty() {
        return Ok(Decision::Refuse(format!("still being worked on: {}. Finish or release them first", busy.join(", ")).into()));
    }
    tracker.moved_to = target.cloned();
    Ok(Decision::Change(vec![Change::put("tracker", serde_json::json!(tracker))], ()))
}

pub fn comment(view: &dyn View, context: &Context, number: u64, text: &str) -> Result<Decision<Issue>> {
    decide(view, context, |work| {
        work.comment(number, text)?;
        Ok(work.issue(number)?.clone())
    })
}

/// Comments and returns the issue to the agents. It stays assigned, because the unfinished work lies on that member's machine.
pub fn answer(view: &dyn View, context: &Context, number: u64, text: &str) -> Result<Decision<Issue>> {
    decide(view, context, |work| {
        let name = work.name(number);
        let issue = work.issue(number)?;
        if issue.run().is_some() {
            return refuse(format!("{name} is being worked on. Use trk comment, or trk release to stop the work"));
        }
        if !issue.is_open() {
            return refuse(format!("{name} is closed. Reopen it with trk set {name} --state todo"));
        }
        work.comment(number, text)?;
        work.move_to(number, state::TODO)?;
        Ok(work.issue(number)?.clone())
    })
}

/// Takes an issue away from its run, so that anybody can claim it again. With `run`, only from this one.
pub fn release(view: &dyn View, context: &Context, number: u64, run: Option<&str>) -> Result<Decision<Issue>> {
    decide(view, context, |work| {
        let name = work.name(number);
        if run.is_some_and(|run| work.issue(number).is_ok_and(|issue| issue.run().is_none_or(|r| r.id != run))) {
            return refuse(format!("this run no longer holds {name}"));
        }
        if let Some(batch) = work.batch_of(number)? {
            return refuse(format!("{name} is part of batch {0}. Release {0}", work.name(batch)));
        }
        if work.issue(number)?.run().is_some() {
            work.end_run(number, End::Released)?;
            work.move_to(number, state::TODO)?;
        } else if work.issue(number)?.state != state::TODO {
            return refuse(format!("nobody works on {name}. It is in {}", work.state_name(number)));
        }
        work.issue(number)?.assignee = None;
        Ok(work.issue(number)?.clone())
    })
}

/// What this member's agents could claim now, in that order.
pub fn ready(view: &dyn View, context: &Context) -> Result<Decision<Vec<Issue>>> {
    ready_matching(view, context, &super::LabelScope::Unrestricted)
}

/// Use the same ordered set as a claim, without taking it.
pub fn ready_matching(view: &dyn View, context: &Context, scope: &super::LabelScope) -> Result<Decision<Vec<Issue>>> {
    decide(view, context, |work| {
        let labels = scope.resolve(&work.tracker)?;
        in_selection(work, &[Some(&labels)])?.into_iter().map(|n| work.issue(n).cloned()).collect()
    })
}

/// What waits for a person, the most urgent first.
pub fn waiting(view: &dyn View, context: &Context) -> Result<Decision<Vec<Issue>>> {
    decide(view, context, |work| {
        let mut numbers: Vec<_> = work.open()?.values().map(|i| (i.priority.wrapping_sub(1), i.created, i.number)).collect();
        numbers.sort_unstable();
        let numbers: Vec<_> = numbers.into_iter().map(|(_, _, n)| n).filter(|n| work.waits_for_person(*n)).collect();
        numbers.into_iter().map(|n| work.issue(n).cloned()).collect()
    })
}

/// Decides whether a person reviews finished work. An agent must not decide that about itself.
pub fn set_finish_state(view: &dyn View, context: &Context, wanted: &str) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let choices = [state::REVIEW, state::MERGING];
        let found = choices.into_iter().find(|key| key.eq_ignore_ascii_case(wanted) || work.tracker.state_name(key).eq_ignore_ascii_case(wanted));
        let Some(found) = found else { return refuse(format!("finished work can go to {}", choices.map(|key| work.tracker.state_name(key)).join(" or "))) };
        if work.context.agent.is_some() && work.tracker.finish_state != found {
            return refuse("only a person decides whether finished work is reviewed");
        }
        work.tracker.finish_state = found.into();
        Ok(work.tracker.clone())
    })
}

/// Its agent would go on with a part that somebody else can claim at once. This holds for people too.
pub(super) fn not_out_of_held_batch(work: &mut Work, number: u64, batch: u64) -> Rule<()> {
    let Some(run) = work.issue(batch)?.run().cloned() else { return Ok(()) };
    let (name, batch) = (work.name(number), work.name(batch));
    refuse(format!("{} is working on batch {batch} as a whole. Use trk release {batch} first, or cancel {name}", run.member))
}

/// IS-21. An agent moves no issue that another run holds, alone or as part of its batch. `held` names the runs of whoever asks.
pub(super) fn not_held_by_another(work: &mut Work, number: u64, held: &[String]) -> Rule<()> {
    if work.context.agent.is_none() {
        return Ok(());
    }
    let batch = work.batch_of(number)?;
    for holder in [Some(number), batch].into_iter().flatten() {
        let Some(run) = work.issue(holder)?.run().filter(|run| !held.contains(&run.id)).cloned() else { continue };
        let (name, whole) = (work.name(number), work.name(holder));
        let part = if holder == number { String::new() } else { format!(" as part of {whole}") };
        return refuse(format!(
            "{} works on {name}{part}, and only that run or a person changes its state, assignee or marks. If its session has ended: trk next {whole} --take-over. To take it away: trk release {whole}",
            run.member
        ));
    }
    Ok(())
}
