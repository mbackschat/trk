use super::{Actor, Category, Comment, Context, End, Event, Issue, Item, Rule, Tracker, View, damaged, records::state, refuse};
use crate::storage::{Change, Error};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

struct Entry {
    before: Option<Issue>,
    now: Issue,
}

/// The issues a command reads and changes. History and the time of the last change follow from comparing before and after.
pub(super) struct Work<'a> {
    pub view: &'a dyn View,
    pub context: &'a Context,
    pub tracker: Tracker,
    before: Tracker,
    entries: BTreeMap<u64, Entry>,
    all_open: bool,
    /// Goes into every event of this change, so that a repeated request is recognized from any clone (BE-03).
    pub receipt: Option<Receipt>,
    /// What was closed because another issue was closed (FA-01).
    pub causes: BTreeMap<u64, u64>,
    /// Which earlier change of an issue this one takes back (UN-01).
    pub undoes: BTreeMap<u64, super::undo::Moment>,
}

/// Short, because each event of the change carries it.
#[derive(Clone, Debug)]
pub(super) struct Receipt {
    pub request: String,
    pub digest: String,
}

impl Receipt {
    /// For an answer or a comment, which leave no event.
    pub fn command(&self) -> String {
        format!("{}:{}", self.request, self.digest)
    }
}

/// The tracker's settings, if this version can work with them.
pub fn settings(mut record: Value) -> std::result::Result<Tracker, String> {
    if of_another_version(&record) {
        return Err(ANOTHER_VERSION.into());
    }
    if let Some(reason) = duplicate_definition(&record) {
        return Err(reason);
    }
    // ST-15. An older client could have used this name for unrelated metadata.
    let legacy = if record["format"] == super::allocation::PREVIOUS { record.as_object_mut().and_then(|r| r.remove("policy")) } else { None };
    let mut tracker: Tracker = serde_json::from_value(record).ok().filter(Tracker::is_sound).ok_or_else(|| damaged("the tracker's settings"))?;
    if let Some(value) = legacy {
        tracker.other.insert("policy".into(), value);
    }
    Ok(tracker)
}

/// Check before repair chooses a replacement. A reference cannot tell us which of two definitions was intended (CL-29).
pub(super) fn duplicate_definition(settings: &Value) -> Option<String> {
    let mut keys = BTreeSet::new();
    if settings["states"].as_array().into_iter().flatten().filter_map(|s| s["key"].as_str()).any(|key| !keys.insert(key)) {
        return Some("duplicate state key in the tracker settings. Restore unique state keys before continuing".into());
    }
    let mut numbers = BTreeSet::new();
    if settings["milestones"].as_array().into_iter().flatten().filter_map(|m| m["number"].as_u64()).any(|n| !numbers.insert(n)) {
        return Some("duplicate milestone number in the tracker settings. Restore unique milestone numbers before continuing".into());
    }
    None
}

pub const ANOTHER_VERSION: &str = "this tracker needs another version of trk, usually a newer one. Keep this clone for pending work and update trk as you installed it, with brew upgrade trk or: curl -fsSL https://github.com/mbackschat/trk/releases/latest/download/install.sh | sh";

/// Asked before anything else: what looks broken may only be new.
pub fn of_another_version(settings: &Value) -> bool {
    use super::allocation::{FORMAT, PREVIOUS, Policy};
    match settings.get("format") {
        None => false,
        Some(f) if f == PREVIOUS => false,
        Some(f) if f == FORMAT => settings.get("policy").is_some_and(|value| <Policy as serde::Deserialize>::deserialize(value).is_err()),
        _ => true,
    }
}

/// For an issue number that was never given out.
pub fn missing(name: &str) -> String {
    format!("{name} does not exist. Find issues with trk ls \"text\"")
}

impl<'a> Work<'a> {
    pub fn new(view: &'a dyn View, context: &'a Context) -> Rule<Self> {
        let Some(record) = view.record("tracker")? else { return refuse("there is no tracker yet. Create one with trk init") };
        let tracker = settings(record)?;
        if let Some(target) = &tracker.moved_to {
            return refuse(format!(
                "this tracker has moved to \"{0}\" and is closed for changes. Get the current project configuration. If nobody has it, the move was interrupted: repeat trk move with \"{0}\"",
                target.name
            ));
        }
        Ok(Self {
            view,
            context,
            before: tracker.clone(),
            tracker,
            entries: BTreeMap::new(),
            all_open: false,
            receipt: None,
            causes: BTreeMap::new(),
            undoes: BTreeMap::new(),
        })
    }

    pub fn name(&self, number: u64) -> String {
        self.tracker.name(number)
    }

    pub fn names(&self, numbers: impl IntoIterator<Item = u64>) -> String {
        numbers.into_iter().map(|n| self.name(n)).collect::<Vec<_>>().join(", ")
    }

    pub fn state_name(&self, number: u64) -> &str {
        self.entries.get(&number).map_or("", |e| self.tracker.state_name(&e.now.state))
    }

    fn parse(&self, record: Value) -> Rule<Issue> {
        let name = record["number"].as_u64().map_or("an issue".into(), |number| self.name(number));
        let mut issue: Issue = serde_json::from_value(record).map_err(|_| Error::Denied(damaged(&name)))?;
        issue.read_questions::<String>(|| Ok(self.tracker.has_questions()))?;
        Ok(issue)
    }

    fn load(&mut self, record: Value) -> Rule<u64> {
        let issue = self.parse(record)?;
        let number = issue.number;
        self.entries.entry(number).or_insert_with(|| Entry { before: Some(issue.clone()), now: issue });
        Ok(number)
    }

    pub fn issue(&mut self, number: u64) -> Rule<&mut Issue> {
        if !self.entries.contains_key(&number) {
            match self.view.record(&format!("issues/{number}"))? {
                // Otherwise the content would be stored under the number it names, over another issue.
                Some(record) if record["number"].as_u64() != Some(number) => return Err(Error::Denied(damaged(&self.name(number))).into()),
                Some(record) => self.load(record)?,
                None => return refuse(missing(&self.name(number))),
            };
        }
        Ok(&mut self.entries.get_mut(&number).expect("just loaded").now)
    }

    pub fn with_id(&mut self, id: &str) -> Rule<Option<u64>> {
        let mut matches = match self.view.with_id(id) {
            Err(Error::Denied(reason)) => return refuse(reason),
            result => result?,
        };
        if matches.len() > 1 {
            return refuse("two issues have the same ID. Check the original records with trk doctor".to_owned());
        }
        matches.pop().map(|record| self.load(record)).transpose()
    }

    /// A legacy counter can be behind a surviving record. Newer trackers also remember lost numbers.
    pub fn allocation_floor(&self) -> Rule<u64> {
        if let Some(n) = self.view.missing_references()?.into_iter().find(|&n| !self.before.was_issued(n)) {
            return refuse(format!("a reference to missing {} conflicts with the issued numbers. Run trk doctor before creating issues", self.name(n)));
        }
        let first = if self.before.policy.is_some() {
            let first = self.before.last_issued() + 1;
            if first < self.before.next || !self.view.allocations_match(&self.before)? {
                return refuse("issued numbers disagree with the next number. Run trk doctor before creating issues");
            }
            first
        } else {
            self.before.next.max(self.view.highest_number()?.saturating_add(1))
        };
        Ok(first)
    }

    /// Check the original settings. An earlier row of this file may have raised the counter.
    pub fn check_import_number(&self, n: u64, first: u64) -> Rule<()> {
        if self.before.was_issued(n) || self.before.policy.is_none() && n < first {
            return refuse(format!("{} has no record and may have been used. Run trk doctor and reconcile the original number before importing", self.name(n)));
        }
        Ok(())
    }

    pub fn add(&mut self, issue: Issue) -> Rule<u64> {
        let number = if self.tracker.next == self.before.next { self.allocation_floor()? } else { self.tracker.next };
        if number >= super::HIGHEST - 1 {
            return refuse("no issue number available. Check the counter with trk doctor");
        }
        if self.view.record(&format!("issues/{number}"))?.is_some() {
            return refuse(format!("{} is already in use. Check the issued numbers with trk doctor", self.name(number)));
        }
        self.place(Issue { number, created: self.context.now, ..issue });
        Ok(number)
    }

    /// Whoever names themselves becomes a member, as with anything else they store. Everybody else has to be one, or a typing error would be a new one.
    pub fn member(&mut self, name: &str) -> Rule<String> {
        let own = &self.context.member;
        if !own.is_empty() && own.to_lowercase() == name.trim().to_lowercase() {
            self.tracker.members.insert(own.clone());
        }
        Ok(super::find("member", name, self.tracker.members.iter())?)
    }

    /// Adds an issue that has its number already. Nothing may be stored under it.
    pub fn place(&mut self, mut issue: Issue) {
        // BC-01. The first reply can include history and update time before changes are serialized.
        issue.updated = self.context.now;
        issue.history.push(Event {
            at: self.context.now,
            by: self.context.by(),
            field: "created".into(),
            from: Value::Null,
            to: Value::Null,
            other: Default::default(),
        });
        self.tracker.record_number(issue.number);
        self.entries.insert(issue.number, Entry { before: None, now: issue });
    }

    pub fn load_open(&mut self) -> Rule<()> {
        if !self.all_open {
            for record in self.view.open_issues()? {
                self.load(record)?;
            }
            self.all_open = true;
        }
        Ok(())
    }

    /// All open issues as the command has left them so far, by number.
    pub fn open(&mut self) -> Rule<BTreeMap<u64, &Issue>> {
        self.load_open()?;
        Ok(self.entries.iter().filter(|(_, e)| e.now.is_open()).map(|(n, e)| (*n, &e.now)).collect())
    }

    pub fn has(&self, number: u64) -> bool {
        self.entries.contains_key(&number)
    }

    /// What was read so far, as it is after the changes until now.
    pub fn known(&self) -> impl Iterator<Item = &Issue> {
        self.entries.values().map(|entry| &entry.now)
    }

    /// What this change adds or alters.
    pub fn touched(&self) -> impl Iterator<Item = &Issue> {
        self.entries.values().filter(|entry| entry.before.as_ref() != Some(&entry.now)).map(|entry| &entry.now)
    }

    /// Only meaningful after [`Self::load_open`], which makes every other issue a closed one.
    pub fn is_open(&self, number: u64) -> bool {
        self.entries.get(&number).is_some_and(|e| e.now.is_open())
    }

    /// Like [`Self::is_open`], for the sub-issues of an issue.
    pub fn open_children(&self, parent: u64) -> Vec<u64> {
        self.entries.iter().filter(|(_, e)| e.now.parent == Some(parent) && e.now.is_open()).map(|(n, _)| *n).collect()
    }

    /// Numbers of all sub-issues, closed ones included.
    pub fn children(&mut self, parent: u64) -> Rule<Vec<u64>> {
        for record in self.view.children(parent)? {
            self.load(record)?;
        }
        Ok(self.entries.iter().filter(|(_, e)| e.now.parent == Some(parent)).map(|(n, _)| *n).collect())
    }

    /// Sub-issues an agent still has to work on.
    pub fn unfinished_children(&mut self, parent: u64) -> Rule<Vec<u64>> {
        let mut children = self.children(parent)?;
        children.retain(|n| self.entries[n].now.is_open() && self.actor(*n) == Actor::Agent);
        children.sort_by_key(|n| super::placed(&self.entries[n].now, super::Within::Parent));
        Ok(children)
    }

    pub fn actor(&self, number: u64) -> Actor {
        self.entries.get(&number).and_then(|e| self.tracker.state(&e.now.state)).map_or(Actor::Nobody, |s| s.actor)
    }

    pub(super) fn category(&self, key: &str) -> Rule<Category> {
        match self.tracker.state(key) {
            Some(state) => Ok(state.category),
            None => refuse(format!("unknown state \"{key}\"")),
        }
    }

    /// The open batch an issue belongs to.
    pub fn batch_of(&mut self, number: u64) -> Rule<Option<u64>> {
        let Some(parent) = self.issue(number)?.parent else { return Ok(None) };
        let issue = self.issue(parent)?;
        Ok((issue.batch && issue.is_open()).then_some(parent))
    }

    /// How many issues it is below. Damaged data can hold a loop, which ends the count.
    pub fn depth(&mut self, number: u64) -> Rule<usize> {
        let (mut above, mut now) = (BTreeSet::new(), number);
        while let Some(parent) = self.issue(now)?.parent.filter(|p| *p != number && !above.contains(p)) {
            if !self.exists(parent)? {
                break;
            }
            above.insert(parent);
            now = parent;
        }
        Ok(above.len())
    }

    /// Whether this text is stored, so that the command that brings it is a repetition.
    pub fn has_comment(&mut self, number: u64, text: &str) -> Rule<bool> {
        let by = self.context.by();
        Ok(self.issue(number)?.comments.iter().any(|c| c.by == by && c.text == text.trim()))
    }

    pub fn comment(&mut self, number: u64, text: &str) -> Rule<()> {
        self.remark(number, text, Map::new())
    }

    /// A comment with what it refers to.
    pub(super) fn remark(&mut self, number: u64, text: &str, other: Map<String, Value>) -> Rule<()> {
        self.say(number, text, None, None, other)
    }

    pub fn handover_comment(&mut self, number: u64, text: &str, run: &super::RunRef) -> Rule<()> {
        self.say(number, text, (number != run.issue).then_some(run.id.as_str()), None, Map::new())
    }

    pub fn departure_comment(&mut self, number: u64, text: &str, receipt: Value) -> Rule<()> {
        self.say(number, text, None, Some(receipt), Map::new())
    }

    fn say(&mut self, number: u64, text: &str, handover: Option<&str>, departure: Option<Value>, other: Map<String, Value>) -> Rule<()> {
        let mut comment = Comment { at: self.context.now, by: self.context.by(), text: text.trim().into(), other };
        if comment.text.is_empty() {
            return refuse("the text is empty");
        }
        if let Some(receipt) = &self.receipt {
            comment.other.insert(Comment::REQUEST.into(), json!(receipt.command()));
        }
        let for_person = self.actor(number) == Actor::Person;
        let issue = self.issue(number)?;
        // IS-09. Part handovers are deduplicated by run in finish. An ordinary comment with the same words is distinct.
        if departure.is_none() && handover.is_none() && issue.comments.last().is_some_and(|last| last.repeats(&comment)) {
            return Ok(());
        }
        // A standalone issue may become a batch part later. Absence is reserved for older clients (IS-09).
        comment.other.insert(Comment::HANDOVER.into(), json!(handover));
        if let Some(receipt) = departure {
            comment.other.insert(Comment::DEPARTURE.into(), receipt);
        }
        issue.comments.push(comment);
        // Whoever has put off a decision has to see what is new. Work that waits for a time still waits for it.
        if for_person {
            issue.snoozed = None;
        }
        Ok(())
    }

    /// Whether somebody has to decide about it now.
    pub fn waits_for_person(&mut self, number: u64) -> bool {
        let now = self.context.now;
        self.actor(number) == Actor::Person && self.entries.get(&number).is_none_or(|e| e.now.snoozed.is_none_or(|until| until <= now))
    }

    pub fn end_run(&mut self, number: u64, end: End) -> Rule<()> {
        let (now, used) = (self.context.now, self.context.used.clone());
        if let Some(run) = self.issue(number)?.runs.last_mut().filter(|run| run.ended.is_none()) {
            run.ended = Some(now);
            run.end = Some(end);
            if let Some(used) = used.get(&run.id) {
                run.other.entry("tokens").or_insert_with(|| serde_json::json!(used));
            }
        }
        Ok(())
    }

    /// Changes the state with everything that follows from it.
    pub fn move_to(&mut self, number: u64, key: &str) -> Rule<()> {
        let now = self.context.now;
        let old = self.issue(number)?.state.clone();
        if old == key {
            return Ok(());
        }
        if let Some(question) = self.issue(number)?.blocking_question() {
            return refuse(super::Obstacle::Question(question).text(&self.tracker, number, usize::MAX));
        }
        if let Some(reason) = self.tracker.closed_state(key) {
            return refuse(reason);
        }
        let (from, to) = (self.category(&old).unwrap_or(Category::Backlog), self.category(key)?);
        let issue = self.issue(number)?;
        issue.state = key.into();
        issue.snoozed = None;
        match to {
            Category::Backlog | Category::Unstarted => issue.started = None,
            Category::Started if from != Category::Started => issue.started = Some(now),
            _ => {}
        }
        if from != to {
            issue.completed = (to == Category::Completed).then_some(now);
            issue.canceled = matches!(to, Category::Canceled | Category::Duplicate).then_some(now);
        }
        let original = issue.duplicate_of.filter(|_| to != Category::Duplicate);
        if let Some(original) = original {
            issue.duplicate_of = None;
            super::merges::split(self, number, original)?;
        }
        let issue = self.issue(number)?;
        // An open issue in a closed milestone would be left out wherever people look for what is to be done.
        let milestone = issue.milestone.filter(|_| issue.completed.is_none() && issue.canceled.is_none());
        let (name, context) = (self.name(number), self.context);
        if let Some(closed) = self.tracker.milestones.iter_mut().find(|m| Some(m.number) == milestone && m.removed.is_none() && m.closed.is_some()) {
            (closed.closed, closed.archived) = (None, None);
            closed.tell(context, "reopened", &format!("{name} is open again"));
        }
        let issue = self.issue(number)?;
        if !issue.batch {
            return Ok(());
        }
        let closed = to.closed();
        for child in self.children(number)? {
            let state = self.issue(child)?.state.clone();
            match state.as_str() {
                state::REVIEW if to == Category::Completed => self.move_to(child, state::DONE)?,
                // Without the batch, an agent would start them one by one, and nobody has decided that.
                state::TODO | state::IN_PROGRESS if closed => self.move_to(child, state::BACKLOG)?,
                // Planning a batch plans what is in it.
                other if from != Category::Started && to == Category::Unstarted && self.tracker.is_unplanned(other) => self.move_to(child, state::TODO)?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Issues that were there before and that this change has touched.
    pub fn edited(&self) -> Vec<u64> {
        self.entries.iter().filter(|(_, e)| e.before.as_ref().is_some_and(|before| *before != e.now)).map(|(n, _)| *n).collect()
    }

    /// An issue as it was, if it has been loaded.
    pub fn before(&self, number: u64) -> Option<&Issue> {
        self.entries.get(&number)?.before.as_ref()
    }

    /// Issues that were open before this change.
    pub fn just_closed(&self) -> Vec<u64> {
        self.entries.iter().filter(|(_, e)| e.before.as_ref().is_some_and(Issue::is_open) && !e.now.is_open()).map(|(n, _)| *n).collect()
    }

    pub fn exists(&mut self, number: u64) -> Rule<bool> {
        Ok(self.entries.contains_key(&number) || self.view.record(&format!("issues/{number}"))?.is_some())
    }

    /// Closes an issue because another one was closed. The history names that one.
    pub fn close_after(&mut self, number: u64, done: bool, cause: u64) -> Rule<()> {
        self.move_to(number, if done { state::DONE } else { state::CANCELED })?;
        self.causes.insert(number, cause);
        Ok(())
    }

    /// Refuses hierarchies and blockers that make no sense or can never be worked off. `number` is the issue that was changed.
    pub fn check(&mut self, number: u64) -> Rule<()> {
        let mut above = vec![number];
        while let Some(parent) = self.issue(*above.last().expect("starts with one"))?.parent {
            let loops = above.contains(&parent);
            above.push(parent);
            if loops {
                return refuse(format!("the parents would form a loop: {}", self.names(above)));
            }
        }
        for batch in above.iter().copied().take(3) {
            // What is in a closed batch is an ordinary issue. Opening the batch again checks this for the batch itself.
            if !self.issue(batch)?.batch || !self.issue(batch)?.is_open() {
                continue;
            }
            if let Some(parent) = self.batch_of(batch)? {
                return refuse(format!("{} is in batch {}, and a batch cannot contain another", self.name(batch), self.name(parent)));
            }
            for child in self.children(batch)? {
                if let Some(question) = self.issue(child)?.blocking_question() {
                    return refuse(super::Obstacle::Question(question).text(&self.tracker, child, usize::MAX));
                }
                if self.issue(child)?.batch {
                    return refuse(format!("{} is a batch, and batch {} cannot contain another", self.name(child), self.name(batch)));
                }
                if self.issue(child)?.run().is_some() {
                    return refuse(format!("{} is being worked on. It can join batch {} later", self.name(child), self.name(batch)));
                }
                if !self.children(child)?.is_empty() {
                    return refuse(format!("{} has sub-issues of its own, so it cannot be in batch {}", self.name(child), self.name(batch)));
                }
            }
        }
        let issue = self.issue(number)?.clone();
        if issue.blocked_by.contains(&number) || issue.related.contains(&number) || issue.duplicate_of == Some(number) {
            return refuse("an issue cannot refer to itself");
        }
        if issue.duplicate_of.is_some() || self.category(&issue.state)? == Category::Duplicate {
            self.check_originals([number])?;
        }
        if !issue.is_open() {
            return Ok(());
        }
        for other in self.children(number)?.into_iter().chain(issue.parent) {
            if issue.blocked_by.contains(&other) || self.issue(other)?.blocked_by.contains(&number) {
                return refuse(format!("{} and {} are parent and sub-issue, so they cannot block each other", self.name(number), self.name(other)));
            }
        }
        match self.waits()?.back_to(number) {
            Some(path) => refuse(format!("these would wait for each other: {}", path.iter().map(|n| self.name(*n)).collect::<Vec<_>>().join(" → "))),
            None => Ok(()),
        }
    }

    /// Who cannot start before whom, among all open issues.
    pub fn waits(&mut self) -> Rule<Waits> {
        let issues = self.open()?;
        // An agent works through a batch as a whole, so what one of its sub-issues waits for holds up all of them.
        let whole = |n: u64| issues[&n].parent.filter(|p| issues.get(p).is_some_and(|p| p.batch)).unwrap_or(n);
        let mut waits = Waits { whole: issues.keys().map(|n| (*n, whole(*n))).collect(), ..Waits::default() };
        for (n, issue) in &issues {
            for blocker in issue.blocked_by.iter().filter(|b| issues.contains_key(b)) {
                waits.blockers.push((*n, *blocker));
                if whole(*n) == whole(*blocker) {
                    waits.inside.entry(*n).or_default().insert(*blocker);
                } else {
                    waits.edges.entry(whole(*n)).or_default().insert(whole(*blocker));
                }
            }
            // An ordinary parent is claimed only after its sub-issues are closed.
            if let Some(parent) = issue.parent.filter(|p| issues.get(p).is_some_and(|p| !p.batch)) {
                waits.edges.entry(whole(parent)).or_default().insert(whole(*n));
            }
        }
        Ok(waits)
    }

    // RP-15. An ordinary edit must not erase the only evidence of a lost issue or run.
    fn keep_missing_links(view: &dyn View, tracker: &Tracker, before: &Issue, after: &Issue) -> Rule<()> {
        let removed = before
            .blocked_by
            .difference(&after.blocked_by)
            .chain(before.related.difference(&after.related))
            .copied()
            .chain(before.parent.filter(|n| Some(*n) != after.parent))
            .chain(before.duplicate_of.filter(|n| Some(*n) != after.duplicate_of));
        for n in removed {
            if (1..super::HIGHEST - 1).contains(&n) && view.record(&format!("issues/{n}"))?.is_none() {
                return refuse(format!(
                    "{} refers to missing {}. Run trk doctor and restore the record before unlinking it",
                    tracker.name(before.number),
                    tracker.name(n)
                ));
            }
        }
        Ok(())
    }

    /// Of issues that have names for edges, so that all others cost no look.
    fn lost_edges(&self) -> Vec<(super::Edge, u64, u64)> {
        let mut lost = Vec::new();
        for (number, entry) in self.entries.iter().filter(|(_, entry)| !entry.now.named.is_empty()) {
            let Some(before) = &entry.before else { continue };
            lost.extend(before.related.difference(&entry.now.related).map(|to| (super::Edge::Related, *number, *to)));
            lost.extend(before.blocked_by.difference(&entry.now.blocked_by).map(|to| (super::Edge::Waits, *number, *to)));
        }
        lost
    }

    /// What has to be stored.
    pub fn changes(mut self) -> Rule<Vec<Change>> {
        let lost = self.lost_edges();
        super::naming::drop_loose(&mut self, &lost)?;
        let mut changes = Vec::new();
        let (now, by) = (self.context.now, self.context.by());
        for (number, Entry { before, now: mut issue }) in self.entries {
            if before.as_ref() == Some(&issue) {
                continue;
            }
            if let Some(before) = &before {
                Self::keep_missing_links(self.view, &self.tracker, before, &issue)?;
                let cause = self.causes.get(&number).map(|cause| ("because".to_owned(), json!(cause)));
                let marks = super::undo::marks(&issue.history, now, self.undoes.get(&number));
                // Only then the name alone would look like that of an agent.
                let person = (self.context.agent.is_none() && by.ends_with(')')).then(|| ("person".to_owned(), json!(true)));
                issue.history.extend(differences(before, &issue).into_iter().map(|(field, from, to)| {
                    Event {
                        at: now,
                        by: by.clone(),
                        field: field.into(),
                        from,
                        to,
                        other: self
                            .receipt
                            .iter()
                            .flat_map(|r| [("request".to_owned(), json!(r.request)), ("edits".to_owned(), json!(r.digest))])
                            .chain(person.clone())
                            .chain(marks.clone())
                            .chain(cause.clone().filter(|_| field == "state"))
                            .collect(),
                    }
                }));
                issue.updated = now;
            }
            changes.push(Change::put(format!("issues/{number}"), json!(issue)));
        }
        // Whoever has written something can be named by the others from then on (RS-04).
        let stores = !changes.is_empty() || self.tracker != self.before;
        if stores && !self.context.member.is_empty() && !self.tracker.members.contains(&self.context.member) {
            self.tracker.members.insert(self.context.member.clone());
        }
        if self.tracker != self.before {
            changes.push(Change::put("tracker", json!(self.tracker)));
        }
        Ok(changes)
    }
}

#[derive(Default)]
pub(super) struct Waits {
    /// The batch an issue is part of, or the issue itself.
    whole: BTreeMap<u64, u64>,
    /// Between parts of one batch.
    inside: BTreeMap<u64, BTreeSet<u64>>,
    /// Between everything else.
    edges: BTreeMap<u64, BTreeSet<u64>>,
    /// The relations these follow from, as an issue and what blocks it.
    blockers: Vec<(u64, u64)>,
}

impl Waits {
    /// What has to be closed before this one can start.
    pub fn before(&self, number: u64) -> BTreeSet<u64> {
        let whole = self.whole.get(&number).copied().unwrap_or(number);
        [self.inside.get(&number), self.edges.get(&whole)].into_iter().flatten().flatten().copied().collect()
    }

    /// A way from an issue back to itself along "cannot start before".
    pub fn back_to(&self, start: u64) -> Option<Vec<u64>> {
        path_back(&self.inside, start).or_else(|| path_back(&self.edges, self.whole.get(&start).copied().unwrap_or(start)))
    }

    /// A relation without which this loop would be open.
    pub fn cause(&self, path: &[u64]) -> Option<(u64, u64)> {
        let step = |from: u64, to: u64| self.blockers.iter().find(|(n, b)| (*n, *b) == (from, to) || (self.whole[n], self.whole[b]) == (from, to));
        path.windows(2).find_map(|pair| step(pair[0], pair[1])).copied()
    }
}

fn path_back(edges: &BTreeMap<u64, BTreeSet<u64>>, start: u64) -> Option<Vec<u64>> {
    path_between(edges, start, start)
}

/// Find a nonempty walk. Never revisit the starting vertex as an intermediate step (IS-05, BC-09).
pub(super) fn path_between(edges: &BTreeMap<u64, BTreeSet<u64>>, start: u64, goal: u64) -> Option<Vec<u64>> {
    let mut came_from = BTreeMap::new();
    let mut waiting = vec![start];
    while let Some(n) = waiting.pop() {
        for next in edges.get(&n).into_iter().flatten() {
            if *next == goal {
                let mut path = vec![goal, n];
                while path[path.len() - 1] != start {
                    debug_assert!(path.len() <= came_from.len() + 1, "the predecessor chain must lead back to the start");
                    path.push(came_from[&path[path.len() - 1]]);
                }
                path.reverse();
                return Some(path);
            }
            // Replacing an earlier predecessor can trap path reconstruction in a second cycle (IS-05).
            if *next != start
                && let std::collections::btree_map::Entry::Vacant(slot) = came_from.entry(*next)
            {
                slot.insert(n);
                waiting.push(*next);
            }
        }
    }
    None
}

/// Progress, questions, comments and runs keep their own times and are left out.
pub(super) fn differences(before: &Issue, after: &Issue) -> Vec<(&'static str, Value, Value)> {
    fn compare<T: PartialEq + Serialize>(found: &mut Vec<(&'static str, Value, Value)>, field: &'static str, from: &T, to: &T) {
        if from != to {
            found.push((field, json!(from), json!(to)));
        }
    }
    let mut found = Vec::new();
    compare(&mut found, "title", &before.title, &after.title);
    compare(&mut found, "state", &before.state, &after.state);
    compare(&mut found, "priority", &before.priority, &after.priority);
    compare(&mut found, "estimate", &before.estimate, &after.estimate);
    compare(&mut found, "due", &before.due, &after.due);
    compare(&mut found, "snoozed", &before.snoozed, &after.snoozed);
    compare(&mut found, "lead", &before.lead, &after.lead);
    compare(&mut found, "assignee", &before.assignee, &after.assignee);
    compare(&mut found, "labels", &before.labels, &after.labels);
    compare(&mut found, "milestone", &before.milestone, &after.milestone);
    compare(&mut found, "sprint", &before.sprint, &after.sprint);
    compare(&mut found, "project", &before.project, &after.project);
    compare(&mut found, "parent", &before.parent, &after.parent);
    compare(&mut found, "batch", &before.batch, &after.batch);
    compare(&mut found, "repeat", &before.repeat, &after.repeat);
    compare(&mut found, "blocked_by", &before.blocked_by, &after.blocked_by);
    compare(&mut found, "related", &before.related, &after.related);
    compare(&mut found, "named", &before.named, &after.named);
    compare(&mut found, "duplicate_of", &before.duplicate_of, &after.duplicate_of);
    compare(&mut found, "links", &before.links, &after.links);
    compare(&mut found, "attachments", &before.file_ids(), &after.file_ids());
    if before.description != after.description {
        // The old text has no other place. The new one is in the issue, or in the next change.
        let old = if before.description.is_empty() { Value::Null } else { json!(before.description) };
        found.push(("description", old, Value::Null));
    }
    compare(&mut found, "confirmed", &before.confirmed, &after.confirmed);
    // After priority and parent, which take a place away. An undo brings it back in this order.
    compare(&mut found, "places", &before.places, &after.places);
    let signs = |issue: &Issue| -> BTreeSet<String> {
        let all = issue.reactions.iter().flat_map(|(place, given)| given.iter().map(move |(sign, by)| (place, sign, by)));
        all.flat_map(|(place, sign, by)| by.keys().map(move |by| format!("{sign} {place} {by}"))).collect()
    };
    let (old, new) = (signs(before), signs(after));
    for (gone, added) in [(old.difference(&new).next(), None), (None, new.difference(&old).next())] {
        if gone.is_some() || added.is_some() {
            found.push(("reaction", json!(gone), json!(added)));
        }
    }
    if !before.criteria.iter().map(|c| (&c.text, c.done)).eq(after.criteria.iter().map(|c| (&c.text, c.done))) {
        found.push(("criteria", Value::Null, points_changed(&before.criteria, &after.criteria)));
    }
    found
}

/// Only what differs, because a whole checklist in every event would grow with each point that is checked. A new order alone is null (HI-01).
/// Who has confirmed a point last, and when, by the history.
pub fn confirmed(issue: &Issue, point: &Item) -> Option<(String, super::Time)> {
    let marks = |event: &&super::records::Event| {
        let marked = event.to.get("marked").filter(|_| event.field == "criteria").and_then(Value::as_array);
        marked.is_some_and(|points| points.iter().any(|one| one["text"] == point.text.as_str() && one["done"] == true))
    };
    issue.history.iter().rev().find(marks).map(|event| (event.by.clone(), event.at))
}

fn points_changed(before: &[Item], after: &[Item]) -> Value {
    let mut removed: Vec<&Item> = before.iter().collect();
    let mut take = |matches: &dyn Fn(&Item) -> bool| removed.iter().position(|old| matches(old)).map(|i| removed.remove(i)).is_some();
    let rest: Vec<_> = after.iter().filter(|new| !take(&|old| old.text == new.text && old.done == new.done)).collect();
    let (marked, added): (Vec<_>, Vec<_>) = rest.into_iter().partition(|new| take(&|old| old.text == new.text));
    let mut changed = serde_json::Map::new();
    for (kind, points) in [("removed", removed), ("added", added), ("marked", marked)] {
        if !points.is_empty() {
            changed.insert(kind.into(), points.iter().map(|p| json!({ "text": p.text, "done": p.done })).collect());
        }
    }
    if changed.is_empty() { Value::Null } else { changed.into() }
}
