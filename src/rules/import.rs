//! Taking over issues from elsewhere with their numbers, `docs/specs/trackers.md#import`.

use super::{
    Category, Comment, Context, Decision, Issue, Item, Link, Milestone, Progress, Time, View, decide, milestones::worded, people, records::state, refuse,
    state_key,
};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Numbers up to here can be imported. A mistyped huge one would leave none for new issues.
const LARGEST: u64 = 999_999_999;

/// What a file for an import contains, see [`read`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Import {
    pub milestones: Vec<Milestone>,
    #[serde(deserialize_with = "super::input::objects")]
    pub issues: Vec<Foreign>,
    /// Whether an issue whose number is taken gets a new one, instead of refusing the file.
    #[serde(skip)]
    pub renumber: bool,
}

/// An issue as its author knows it. ID, history and runs come from `trk`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Foreign {
    pub number: u64,
    /// Which issue it is elsewhere, such as the address of a GitHub issue. It becomes a link, and by it a repeated import knows the issue again.
    pub source: Option<String>,
    /// Who has filed it there.
    pub author: Option<String>,
    /// Its number is only a name within the file.
    #[serde(skip)]
    pub unnumbered: bool,
    pub title: String,
    pub description: String,
    pub criteria: Vec<Item>,
    pub state: String,
    pub priority: u8,
    pub estimate: Option<u32>,
    pub due: Option<String>,
    pub lead: Option<String>,
    pub assignee: Option<String>,
    pub labels: Vec<String>,
    pub milestone: Option<u64>,
    pub parent: Option<u64>,
    pub batch: bool,
    pub blocked_by: BTreeSet<u64>,
    pub related: BTreeSet<u64>,
    /// By a name that the project has defined, for example `{"implements": [9]}`.
    pub relations: BTreeMap<String, BTreeSet<u64>>,
    pub duplicate_of: Option<u64>,
    pub links: Vec<Link>,
    pub progress: Progress,
    pub comments: Vec<Comment>,
    pub reactions: super::Reactions,
    pub created: Option<Time>,
    pub completed: Option<Time>,
    pub canceled: Option<Time>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Withdrawn {
    pub issues: Vec<u64>,
    /// Changed here since.
    pub kept: Vec<u64>,
    /// Those that were canceled by an earlier try.
    pub before: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imported {
    pub issues: Vec<u64>,
    /// Those that an earlier import of the same file has brought.
    pub known: usize,
    pub milestones: usize,
    pub known_milestones: usize,
    pub labels: Vec<String>,
    pub members: Vec<String>,
    /// How many got another number than in the file.
    pub renumbered: usize,
}

/// Reads such a file. A field nobody knows is refused, because its content would be lost without a word.
pub fn read(text: &str) -> std::result::Result<Import, String> {
    let mut file = serde_json::from_str::<super::input::Object<Import>>(text).map_err(|e| e.to_string())?.0;
    for (n, issue) in file.issues.iter_mut().enumerate() {
        super::discussion::given(&mut issue.comments).map_err(|(i, field)| format!("issues[{n}].comments[{i}].{field} does not fit"))?;
    }
    if file.issues.is_empty() && file.milestones.is_empty() {
        return Err("it holds no issues and no milestones".into());
    }
    // TR-07. The same records retain extensions during ordinary edits, but import must acknowledge every supplied field.
    let known = |place: String, other: &serde_json::Map<String, serde_json::Value>| match other.keys().next() {
        Some(field) => Err(format!("unknown field {place}.{field}")),
        None => Ok(()),
    };
    for (n, milestone) in file.milestones.iter().enumerate() {
        known(format!("milestones[{n}]"), &milestone.other)?;
        if !milestone.history.is_empty() {
            return Err(format!("milestones[{n}].history says who ended it, and that is only recorded where it happens. Leave it out"));
        }
        if !milestone.is_listed() {
            return Err(format!("milestones[{n}] cannot be archived or removed here. Do that after the import"));
        }
    }
    for (n, issue) in file.issues.iter().enumerate() {
        known(format!("issues[{n}].progress"), &issue.progress.other)?;
        for (i, item) in issue.criteria.iter().enumerate() {
            known(format!("issues[{n}].criteria[{i}]"), &item.other)?;
        }
        for (i, item) in issue.progress.plan.iter().enumerate() {
            known(format!("issues[{n}].progress.plan[{i}]"), &item.other)?;
        }
        for (i, link) in issue.links.iter().enumerate() {
            let mut other = link.other.clone();
            // As trk show --json gives them, also where an issue came from and which answer a document belongs to.
            let answer = |name: &str| link.kind == Link::DECISION && name.strip_prefix('Q').is_some_and(|n| n.parse::<usize>().is_ok());
            other.retain(|name, value| {
                !(["title", "by"].contains(&name.as_str()) && value.is_string() || name == SOURCE && value.is_boolean() || answer(name) && value.is_u64())
            });
            known(format!("issues[{n}].links[{i}]"), &other)?;
        }
        for (i, comment) in issue.comments.iter().enumerate() {
            known(format!("issues[{n}].comments[{i}]"), &comment.unknown())?;
        }
    }
    Ok(file)
}

/// The name as the tracker has it, which it gets if it is new.
fn name_in(names: &mut BTreeSet<String>, wanted: &str, new: &mut Vec<String>) -> String {
    let wanted = wanted.trim();
    if let Some(known) = names.iter().find(|n| n.to_lowercase() == wanted.to_lowercase()) {
        return known.clone();
    }
    names.insert(wanted.to_owned());
    new.push(wanted.to_owned());
    wanted.to_owned()
}

impl Foreign {
    /// The converter for Backlog.md writes only a link.
    fn source(&self) -> Option<&str> {
        self.source.as_deref().or_else(|| backlog(&self.links))
    }
}

fn backlog(links: &[Link]) -> Option<&str> {
    links.iter().map(|link| link.url.as_str()).find(|url| url.starts_with("backlog:"))
}

/// Marks the one link that says where an issue came from. Anybody can add other links to the same address.
const SOURCE: &str = "source";

/// An issue that is here already, in the references of a file, whose own numbers mean the issues of the file.
pub const HERE: u64 = 1 << 40;

fn arrived(view: &dyn View, file: &Import) -> Result<BTreeMap<String, u64>> {
    Ok(arrivals(view, &file.issues.iter().filter_map(Foreign::source).collect())?.into_iter().map(|(source, (number, _))| (source, number)).collect())
}

/// The issues here that came from one of these sources, with their titles.
pub fn arrivals(view: &dyn View, wanted: &BTreeSet<&str>) -> Result<BTreeMap<String, (u64, String)>> {
    if wanted.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut found = BTreeMap::new();
    for record in view.all_issues()? {
        let links = record["links"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|link| link[SOURCE] == true || link["url"].as_str().is_some_and(|url| url.starts_with("backlog:")));
        let imported = record["id"].as_str().is_some_and(|id| id.starts_with("imported-"));
        if let Some(number) = record["number"].as_u64().filter(|_| imported) {
            for url in links.filter_map(|link| link["url"].as_str()).filter(|url| wanted.contains(url)) {
                found.entry(url.to_owned()).or_insert_with(|| (number, record["title"].as_str().unwrap_or_default().to_owned()));
            }
        }
    }
    Ok(found)
}

/// The file with the numbers that its issues have here, and which of them are here already.
fn numbered(work: &super::work::Work, view: &dyn View, file: &Import, first: u64) -> super::Rule<(Vec<Foreign>, BTreeSet<u64>, usize)> {
    let arrived = arrived(view, file)?;
    let mut sources = BTreeSet::new();
    let mut numbers = BTreeMap::new();
    let mut known = BTreeSet::new();
    let mut taken = Vec::new();
    for new in &file.issues {
        if let Some(source) = new.source().filter(|source| !sources.insert(*source)) {
            return refuse(format!("{source} is in the file twice"));
        }
        if !new.unnumbered && !(1..=LARGEST).contains(&new.number) {
            return refuse(format!("{}: every issue needs a number from 1 to {LARGEST} and a title", work.name(new.number)));
        }
        let here = new.source().and_then(|source| arrived.get(source)).copied();
        if numbers.insert(new.number, here.unwrap_or(new.number)).is_some() {
            return refuse(format!("{} is in the file twice", work.name(new.number)));
        }
        if let Some(number) = here {
            known.insert(number);
        } else if new.unnumbered || new.source().is_some() && view.record(&format!("issues/{}", new.number))?.is_some() {
            taken.push(new);
        }
    }
    if let Some(new) = taken.iter().find(|new| !new.unnumbered && !file.renumber) {
        let there = view.record(&format!("issues/{}", new.number))?.unwrap_or_default();
        let links: Vec<Link> = serde_json::from_value(there["links"].clone()).unwrap_or_default();
        let source = new.source().unwrap_or_default();
        let from =
            backlog(&links).map(|old| format!("came from {old}")).unwrap_or_else(|| format!("is \"{}\" here", there["title"].as_str().unwrap_or_default()));
        let count = taken.len();
        return refuse(format!(
            "{} {from}, but {source} has this number in the file. --renumber gives new numbers to the {count} that are taken",
            work.name(new.number)
        ));
    }
    let highest = numbers.iter().filter(|(number, _)| !taken.iter().any(|new| new.number == **number)).map(|(_, number)| *number).max();
    for (next, new) in (first.max(highest.unwrap_or_default() + 1)..).zip(&taken) {
        numbers.insert(new.number, next);
    }
    let here = |number: &u64| number.checked_sub(HERE).unwrap_or_else(|| numbers.get(number).copied().unwrap_or(*number));
    let all = |found: &BTreeSet<u64>| found.iter().map(here).collect();
    let issues = file.issues.iter().map(|new| {
        let mut links = new.links.clone();
        if let Some(source) = new.source() {
            let place = links.iter().position(|link| link.url == source).unwrap_or_else(|| {
                links.insert(0, Link { kind: "other".into(), url: source.to_owned(), other: Default::default() });
                0
            });
            links[place].other.insert(SOURCE.into(), true.into());
        }
        Foreign {
            number: here(&new.number),
            parent: new.parent.as_ref().map(here),
            duplicate_of: new.duplicate_of.as_ref().map(here),
            blocked_by: all(&new.blocked_by),
            related: all(&new.related),
            relations: new.relations.iter().map(|(word, others)| (word.clone(), all(others))).collect(),
            links,
            ..new.clone()
        }
    });
    Ok((issues.collect(), known, taken.len()))
}

/// Cancels what an import has brought, except what somebody has worked on since. A number that was issued cannot vanish.
pub fn withdraw(view: &dyn View, context: &Context, file: &Import) -> Result<Decision<Withdrawn>> {
    decide(view, context, |work| {
        let mut done = Withdrawn::default();
        if let Some(new) = file.issues.iter().find(|new| new.source().is_none()) {
            return refuse(format!("{} names no source, so nobody can tell whether it came from this file", work.name(new.number)));
        }
        let arrived = arrived(view, file)?;
        let mut wanted = BTreeSet::new();
        for new in &file.issues {
            let Some(number) = new.source().and_then(|source| arrived.get(source)).copied() else { continue };
            let issue = work.issue(number)?;
            if issue.canceled.is_some() {
                done.before += 1;
                continue;
            }
            let created = issue.history.iter().position(|event| event.field == "created").map_or(0, |at| at + 1);
            // Relations with a name are stored by the import itself, in the same moment.
            let own = |event: &super::Event| event.at == issue.history[created - 1].at && ["related", "blocked_by"].contains(&event.field.as_str());
            // Every comment that was written here says whether it belongs to a handover. The file may have more or fewer by now.
            let said = issue.comments.iter().any(|comment| comment.other.contains_key(Comment::HANDOVER));
            let touched = created == 0
                || !issue.history[created..].iter().all(own)
                || said
                || !issue.questions().is_empty()
                || !issue.attachments.is_empty()
                || issue.progress != new.progress
                || !issue.runs.is_empty();
            if touched {
                done.kept.push(number);
            } else {
                wanted.insert(number);
            }
        }
        // Without its blocker or its parent, other work would become ready although nobody has done anything for it.
        let open: Vec<_> = work.open()?.into_iter().map(|(number, issue)| (number, issue.blocked_by.clone(), issue.parent)).collect();
        // Neither would the work of somebody's own issue that was closed as a duplicate of one of these.
        let ours: BTreeSet<u64> = arrived.values().copied().collect();
        for record in view.all_issues()? {
            let (number, original) = (record["number"].as_u64().unwrap_or_default(), record["duplicate_of"].as_u64().unwrap_or_default());
            if !ours.contains(&number) && wanted.remove(&original) {
                done.kept.push(original);
            }
        }
        while let Some(needed) = open
            .iter()
            .filter(|(number, ..)| !wanted.contains(number))
            .find_map(|(_, blockers, parent)| blockers.iter().chain(parent).find(|number| wanted.contains(number)).copied())
        {
            wanted.remove(&needed);
            done.kept.push(needed);
        }
        done.kept.sort_unstable();
        for number in wanted {
            let edit = super::Edit { state: Some(state::CANCELED.into()), comment: Some("The import was withdrawn".into()), ..super::Edit::default() };
            super::people::apply(work, number, &edit)?;
            done.issues.push(number);
        }
        Ok(done)
    })
}

/// Adds everything or nothing. Repeating it changes nothing.
pub fn import(view: &dyn View, context: &Context, file: &Import) -> Result<Decision<Imported>> {
    decide(view, context, |work| {
        let mut done = Imported::default();
        let ordered = work.tracker.milestones.is_sorted_by_key(|m| m.number);
        for new in &file.milestones {
            let title = people::title(&new.title)?;
            worded(&title)?;
            let due = match new.due.as_deref().map(super::planning::date).transpose() {
                Ok(due) => due.flatten(),
                Err(super::Stop::Refused(why)) => return refuse(format!("milestone M{}: due: {}", new.number, why.reason)),
                Err(other) => return Err(other),
            };
            let project = match new.project.as_deref().map(|name| work.tracker.find_project(name).map(|project| project.key.clone())).transpose() {
                Ok(project) => project,
                Err(why) => return refuse(format!("milestone M{}: {why}", new.number)),
            };
            let same = |m: &&Milestone| m.number == new.number || m.title.to_lowercase() == title.to_lowercase();
            match work.tracker.milestones.iter().find(same) {
                Some(known) if known.number == new.number && known.title == title => {
                    done.known_milestones += 1;
                    continue;
                }
                Some(known) => return refuse(format!("milestone M{} \"{title}\" does not go with {} \"{}\"", new.number, known.name(), known.title)),
                None if !(1..=LARGEST).contains(&new.number) => return refuse(format!("milestone \"{title}\" needs a number from 1 to {LARGEST}")),
                None => work.tracker.milestones.push(Milestone { title, due, project, ..new.clone() }),
            }
            done.milestones += 1;
        }
        // Otherwise somebody has chosen the order.
        if ordered {
            work.tracker.milestones.sort_by_key(|m| m.number);
        }
        let first = work.allocation_floor()?;
        let (issues, here, renumbered) = numbered(work, view, file, first)?;
        done.renumbered = renumbered;
        for new in &issues {
            let name = work.name(new.number);
            // It stays as it is here, whatever the file says now.
            if here.contains(&new.number) {
                done.known += 1;
                continue;
            }
            let Ok(title) = people::title(&new.title) else {
                return refuse(format!("{name}: every issue needs a number from 1 to {LARGEST} and a title"));
            };
            if let Some(reason) = people::ambiguity(&name, &new.criteria) {
                return refuse(reason);
            }
            let id = format!("imported-{}", new.number);
            if view.record(&format!("issues/{}", new.number))?.is_some() {
                let known = work.issue(new.number)?;
                if known.id != id || known.title != title {
                    return refuse(format!("{name} exists already: {}", known.title));
                }
                done.known += 1;
                continue;
            }
            work.check_import_number(new.number, first)?;
            let state = state_key(&work.tracker, &new.state).map_err(|reason| format!("{name}: {reason}"))?;
            if let Some(why) = work.tracker.closed_state(&state) {
                return refuse(format!("{name}: {why}"));
            }
            let category = work.tracker.state(&state).map_or(Category::Backlog, |s| s.category);
            let (completed, canceled) = (category == Category::Completed, matches!(category, Category::Canceled | Category::Duplicate));
            if state == state::IN_PROGRESS {
                return refuse(format!("{name}: nobody has claimed it here, so it cannot be In Progress. Use Todo"));
            }
            if new.completed.is_some() && !completed || new.canceled.is_some() && !canceled || new.duplicate_of.is_some() != (category == Category::Duplicate) {
                return refuse(format!("{name}: completed, canceled and duplicate_of have to go with the state {}", new.state));
            }
            if new.priority > 4 {
                return refuse(format!("{name}: priorities are 0 none, 1 urgent, 2 high, 3 medium and 4 low"));
            }
            // An estimate that does not fit the scale stays, as after a change of the scale (PL-03).
            let due = match new.due.as_deref().map(super::planning::date).transpose() {
                Ok(due) => due.flatten(),
                Err(super::Stop::Refused(why)) => return refuse(format!("{name}: due: {}", why.reason)),
                Err(other) => return Err(other),
            };
            if let Some(label) = new.labels.iter().find(|l| l.trim().is_empty() || l.contains([',', '\n', '\r'])) {
                return refuse(format!("{name}: the label \"{label}\" has to be a name without commas"));
            }
            if [&new.assignee, &new.lead].into_iter().flatten().any(|a| a.trim().is_empty()) {
                return refuse(format!("{name}: the assignee or lead has no name"));
            }
            match new.milestone.map(|m| (m, work.tracker.milestone(m))) {
                Some((wanted, None)) => return refuse(format!("{name}: there is no milestone M{wanted}")),
                Some((_, Some(m))) if m.closed.is_some() && !(completed || canceled) => {
                    return refuse(format!("{name} is open, but its milestone {} is closed", m.name()));
                }
                _ => {}
            }
            for label in &new.labels {
                work.tracker.leaf(label).map_err(|why| format!("{name}: {why}"))?;
            }
            let mut labels = BTreeSet::new();
            for label in &new.labels {
                if let Some(why) = work.tracker.retired(label) {
                    return refuse(format!("{name}: {why}"));
                }
                match work.tracker.label(label) {
                    Ok(key) => {
                        work.tracker.assignable(&key).map_err(|why| format!("{name}: {why}"))?;
                        labels.insert(key);
                    }
                    Err(_) => {
                        labels.insert(name_in(&mut work.tracker.labels, label, &mut done.labels));
                    }
                }
            }
            work.tracker.validate_choices(&labels).map_err(|why| format!("{name}: {why}"))?;
            let [assignee, lead] = [&new.assignee, &new.lead].map(|a| a.as_ref().map(|a| name_in(&mut work.tracker.members, a, &mut done.members)));
            let now = context.now;
            let created = new.created.or(new.completed).or(new.canceled).unwrap_or(now);
            let filed = new.author.as_ref().filter(|author| !author.trim().is_empty()).map(|author| super::Event {
                at: created,
                by: author.trim().into(),
                field: super::FILED.into(),
                from: Default::default(),
                to: Default::default(),
                other: Default::default(),
            });
            work.place(Issue {
                history: filed.into_iter().collect(),
                id,
                number: new.number,
                title,
                description: new.description.trim_end().into(),
                criteria: new.criteria.clone(),
                state,
                priority: new.priority,
                estimate: new.estimate,
                due,
                lead,
                assignee,
                labels,
                milestone: new.milestone,
                parent: new.parent,
                batch: new.batch,
                blocked_by: new.blocked_by.clone(),
                related: new.related.clone(),
                duplicate_of: new.duplicate_of,
                links: new.links.clone(),
                attachments: Vec::new(),
                progress: new.progress.clone(),
                comments: new.comments.clone(),
                reactions: new.reactions.clone(),
                created,
                started: (category == Category::Started).then_some(now),
                completed: completed.then_some(new.completed.unwrap_or(now)),
                canceled: canceled.then_some(new.canceled.unwrap_or(now)),
                ..Issue::default()
            });
            done.issues.push(new.number);
        }
        // Only now, because an issue may refer to a later one.
        for number in &done.issues {
            let issue = work.issue(*number)?.clone();
            for other in issue.blocked_by.iter().chain(&issue.related).chain(&issue.parent).chain(&issue.duplicate_of) {
                if work.issue(*other).is_err() {
                    return refuse(format!("{} refers to {}, which is neither here nor in the file", work.name(*number), work.name(*other)));
                }
            }
            for other in &issue.related {
                work.issue(*other)?.related.insert(*number);
            }
        }
        for new in issues.iter().filter(|new| done.issues.contains(&new.number)) {
            let names: Vec<_> = new.relations.iter().flat_map(|(word, others)| others.iter().map(|other| (word.clone(), *other))).collect();
            if !names.is_empty() {
                super::people::apply(work, new.number, &super::Edit { names, ..super::Edit::default() })?;
            }
        }
        for number in &done.issues {
            work.check(*number)?;
        }
        Ok(done)
    })
}
