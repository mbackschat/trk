//! Comments that answer, correct or settle others, `docs/specs/discussions.md`.
//!
//! The list only grows. What a comment refers to is the position of an earlier one, so nothing that others write at the same time moves it or gets lost.

use super::{Comment, Context, Decision, FileEdit, Issue, Rule, View, decide, files, refuse};
use crate::time::Time;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

const THREAD: &str = "thread";
const OPEN: &str = "open";
const EDITS: &str = "edits";
const ON: &str = "on";

/// By what they are about, then by sign, then by who gave them.
pub type Reactions = BTreeMap<String, BTreeMap<String, BTreeMap<String, Time>>>;

/// What a reaction is about, if it is no comment.
const WHOLE: &str = "issue";

/// Different signs on one comment. More would be a discussion without words.
const SIGNS: usize = 12;

/// What a new comment is about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Remark {
    /// The comment that it answers or corrects.
    pub to: Option<usize>,
    /// It takes the place of that comment's text.
    pub edit: bool,
    /// Whether the discussion waits for somebody from now on.
    pub open: Option<bool>,
    /// The passage of the issue that it is about.
    pub on: Option<String>,
    /// How many comments the writer can have read. Settling a discussion must not hide a later one.
    pub read: usize,
}

impl Remark {
    pub fn is_plain(&self) -> bool {
        self.to.is_none() && self.open.is_none() && self.on.is_none()
    }
}

/// A comment as readers see it, with its latest text.
pub struct Said<'a> {
    /// Counts from 1 and never changes.
    pub id: usize,
    /// The comment that began the discussion, which can be this one.
    pub thread: usize,
    pub comment: &'a Comment,
    pub text: &'a str,
    /// The comment with the latest text, if the first one was corrected.
    pub edited: Option<&'a Comment>,
    /// The position of the latest change, for whoever has read up to some point.
    pub last: usize,
}

impl Said<'_> {
    pub fn on(&self) -> Option<&str> {
        self.comment.other.get(ON)?.as_str()
    }

    /// Whether it opened (`true`) or settled the discussion.
    pub fn open(&self) -> Option<bool> {
        self.comment.other.get(OPEN)?.as_bool()
    }
}

impl Comment {
    /// The position in `key`, if it names an earlier comment. Anything else is damage and only costs the connection.
    fn earlier(&self, key: &str, own: usize) -> Option<usize> {
        self.other.get(key)?.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| (1..own).contains(n))
    }

    fn remark(&self) -> [Option<&Value>; 4] {
        [THREAD, OPEN, EDITS, ON].map(|key| self.other.get(key))
    }

    /// Whether both say the same about the same.
    pub(super) fn repeats(&self, other: &Self) -> bool {
        self.by == other.by && self.text == other.text && self.remark() == other.remark()
    }
}

impl Issue {
    /// The comments in their order. Corrections are in the text of what they correct.
    pub fn said(&self) -> Vec<Said<'_>> {
        let mut out: Vec<Said> = Vec::new();
        for (index, comment) in self.comments.iter().enumerate() {
            let id = index + 1;
            if let Some(first) = comment.earlier(EDITS, id).and_then(|n| out.iter_mut().find(|said| said.id == n)) {
                (first.text, first.edited, first.last) = (&comment.text, Some(comment), id);
                continue;
            }
            let thread = comment.earlier(THREAD, id).and_then(|n| out.iter().find(|said| said.id == n)).map_or(id, |said| said.thread);
            out.push(Said { id, thread, comment, text: &comment.text, edited: None, last: id });
        }
        out
    }

    /// The settled discussions and the comment that settled each.
    pub fn settled_threads(&self) -> std::collections::BTreeMap<usize, usize> {
        let mut settled = std::collections::BTreeMap::new();
        for said in self.said() {
            match said.open() {
                Some(true) => drop(settled.remove(&said.thread)),
                Some(false) => drop(settled.insert(said.thread, said.id)),
                None => {}
            }
        }
        settled
    }

    /// The first comments of the discussions that wait for somebody.
    pub fn open_threads(&self) -> Vec<usize> {
        let mut open = Vec::new();
        for said in self.said() {
            match said.open() {
                Some(true) if !open.contains(&said.thread) => open.push(said.thread),
                Some(false) => open.retain(|thread| *thread != said.thread),
                _ => {}
            }
        }
        open
    }

    /// The signs given to a comment or to the issue itself, with who gave them in the order of their names.
    pub fn reactions_to(&self, comment: Option<usize>) -> impl Iterator<Item = (&str, Vec<&str>)> {
        let given = self.reactions.get(&place(comment)).into_iter().flatten();
        given.map(|(sign, by)| (sign.as_str(), by.keys().map(String::as_str).collect()))
    }

    /// The first text of a comment and its corrections, oldest first.
    pub fn texts_of(&self, id: usize) -> Vec<&Comment> {
        let edits = self.comments.iter().enumerate().filter(|(index, comment)| comment.earlier(EDITS, index + 1) == Some(id)).map(|(_, comment)| comment);
        id.checked_sub(1).and_then(|index| self.comments.get(index)).into_iter().chain(edits).collect()
    }

    /// What was said at a handover, a departure or from a note is evidence of it.
    fn is_evidence(&self, comment: &Comment) -> bool {
        comment.is_part_handover()
            || [Comment::DEPARTURE, Comment::PROGRESS].iter().any(|key| comment.other.contains_key(*key))
            || self.runs.iter().filter(|run| super::is_from(&comment.by, &run.member)).any(|run| {
                // The last words before the end count too: a summary that repeats them is not stored a second time.
                let last = run.ended.and_then(|ended| self.comments.iter().rfind(|c| c.at <= ended));
                run.ended == Some(comment.at) || last.is_some_and(|last| std::ptr::eq(last, comment))
            })
    }
}

impl Comment {
    /// The fields that no comment has.
    pub(super) fn unknown(&self) -> Map<String, Value> {
        self.other.iter().filter(|(name, _)| ![THREAD, OPEN, ON].contains(&name.as_str())).map(|(name, value)| (name.clone(), value.clone())).collect()
    }
}

/// Turns the comments of `trk show --json comments` into what is stored. Fails with the comment and the field that has no meaning.
pub(super) fn given(comments: &mut [Comment]) -> Result<(), (usize, &'static str)> {
    let mut ids = std::collections::BTreeMap::new();
    for (index, comment) in comments.iter_mut().enumerate() {
        let other = &mut comment.other;
        // The latest text is there, and when it was corrected says nothing without the earlier one.
        other.remove("corrected");
        if let Some(id) = other.remove("id") {
            ids.insert(id.as_str().ok_or((index, "id"))?.to_owned(), index + 1);
        }
        if let Some(thread) = other.remove(THREAD) {
            let place = thread.as_str().and_then(|id| ids.get(id)).filter(|place| **place <= index).ok_or((index, THREAD))?;
            other.insert(THREAD.into(), json!(place));
        }
        if other.get(ON).is_some_and(|on| !on.is_string()) {
            return Err((index, ON));
        }
        let state = (other.remove(OPEN), other.remove("resolved"));
        match state {
            (None, None) => {}
            (Some(Value::Bool(true)), None) => _ = other.insert(OPEN.into(), json!(true)),
            (None, Some(Value::Bool(true))) => _ = other.insert(OPEN.into(), json!(false)),
            _ => return Err((index, OPEN)),
        }
    }
    Ok(())
}

/// Checks the remark against the issue as it is now, and returns what to store with the text.
fn settle(issue: &Issue, name: &str, context: &Context, remark: &Remark, text: &str) -> Rule<Map<String, Value>> {
    let mut other = Map::new();
    if let Some(passage) = &remark.on {
        let mut places = std::iter::once(&issue.description).chain(issue.criteria.iter().map(|c| &c.text)).chain([&issue.title]);
        if passage.trim().is_empty() || !places.any(|place| place.contains(passage.as_str())) {
            return refuse(format!("\"{passage}\" is not in the title, description or points of {name}. Copy the passage exactly"));
        }
        other.insert(ON.into(), json!(passage));
    }
    let Some(id) = remark.to else {
        other.extend(remark.open.map(|open| (OPEN.to_owned(), json!(open))));
        return Ok(other);
    };
    let said = issue.said();
    let Some(target) = said.iter().find(|said| said.id == id) else {
        let last = said.last().map_or_else(|| "It has no comments".into(), |said| format!("The last one is C{}", said.id));
        return refuse(match issue.comments.get(id.wrapping_sub(1)).and_then(|c| c.earlier(EDITS, id)) {
            Some(first) => format!("C{id} is a correction of C{first}. Use {name}/C{first}"),
            None => format!("{name} has no comment C{id}. {last}"),
        });
    };
    if remark.edit {
        if target.comment.by != context.by() {
            return refuse(format!("C{id} is by {}. Only its author can correct it. Reply with trk comment {name}/C{id} \"text\"", target.comment.by));
        }
        if issue.is_evidence(target.comment) {
            return refuse(format!("C{id} belongs to a handover or a stop and stays as it was said. Reply with trk comment {name}/C{id} \"text\""));
        }
        // Two corrections from the same earlier text must not silently replace each other.
        if target.last > remark.read.max(id) && target.text != text.trim() {
            return refuse(format!("C{id} was corrected meanwhile: {}. Repeat it if yours still holds", target.text));
        }
        other.insert(EDITS.into(), json!(id));
        return Ok(other);
    }
    let open = issue.open_threads().contains(&target.thread);
    if remark.open == Some(false) {
        let missed: Vec<_> = said.iter().filter(|s| s.thread == target.thread && s.last > remark.read).collect();
        if !missed.is_empty() {
            let missed: Vec<_> = missed.iter().map(|s| format!("C{} {}: {}", s.id, s.comment.by, s.text)).collect();
            return refuse(format!("the discussion went on meanwhile. Repeat it if it is settled all the same.\n{}", missed.join("\n")));
        }
        if !open {
            return refuse(format!("C{} is not open. Leave out --resolve to add a comment", target.thread));
        }
    }
    other.insert(THREAD.into(), json!(target.thread));
    // Saying "open" to an open discussion is only a further reply.
    other.extend(remark.open.filter(|wanted| *wanted != open).map(|open| (OPEN.to_owned(), json!(open))));
    Ok(other)
}

fn place(comment: Option<usize>) -> String {
    comment.map_or_else(|| WHOLE.to_owned(), |id| format!("C{id}"))
}

/// Gives or takes back the writer's own reaction. It says nothing about the work: no state, no claim and no approval depends on it.
pub fn react(view: &dyn View, context: &Context, number: u64, comment: Option<usize>, sign: &str, give: bool) -> crate::storage::Result<Decision<Issue>> {
    decide(view, context, |work| {
        // The same sign can come with and without the mark that asks for its coloured form.
        let sign = sign.trim().replace('\u{fe0f}', "");
        let name = work.name(number);
        if sign.is_empty() || sign.chars().count() > 10 || sign.is_ascii() || sign.contains(|c: char| c.is_alphabetic() || c.is_whitespace() || c.is_control())
        {
            return refuse(format!("{sign:?} is no reaction. Give one emoji, for example trk comment {name} --react 👍"));
        }
        let (by, now) = (work.context.by(), work.context.now);
        let issue = work.issue(number)?;
        if let Some(id) = comment
            && !issue.said().iter().any(|said| said.id == id)
        {
            return refuse(format!("{name} has no comment C{id}. All: trk show {name} --comments"));
        }
        let place = place(comment);
        let given = issue.reactions.entry(place.clone()).or_default();
        if give {
            if given.len() >= SIGNS && !given.contains_key(&sign) {
                return refuse(format!(
                    "there are {SIGNS} different reactions already. Use one of them: {}",
                    given.keys().cloned().collect::<Vec<_>>().join(" ")
                ));
            }
            given.entry(sign).or_default().entry(by).or_insert(now);
        } else if let Some(people) = given.get_mut(&sign) {
            people.remove(&by);
            given.retain(|_, people| !people.is_empty());
        }
        issue.reactions.retain(|_, given| !given.is_empty());
        Ok(work.issue(number)?.clone())
    })
}

/// Remembers on the comment which issue came from it, in the same change that creates the issue.
pub(super) fn became(work: &mut super::work::Work, (source, comment): (u64, usize), new: u64) -> Rule<()> {
    let id = place(Some(comment));
    if let Some(earlier) = work.issue(source)?.became.get(&id).copied() {
        let state = work.issue(earlier).map(|issue| (issue.canceled.is_some() && issue.duplicate_of.is_none(), issue.state.clone()));
        if let Ok((false, state)) = state {
            let (earlier, state) = (work.name(earlier), work.tracker.state_name(&state).to_owned());
            let source = work.name(source);
            return refuse(format!(
                "{earlier} ({state}) was already made from {source}/{id}. For another one leave out --from-comment and add --relates {source}"
            ));
        }
    }
    work.issue(source)?.became.insert(id, new);
    Ok(())
}

/// Attaches files and comments on them in one change.
pub fn comment_with(view: &dyn View, context: &Context, number: u64, text: &str, remark: &Remark, new: &FileEdit) -> crate::storage::Result<Decision<Issue>> {
    decide(view, context, |work| {
        let ids = files::apply(work, number, new)?;
        let name = work.name(number);
        let text = files::resolve(work.issue(number)?, &name, text, &new.add, &ids)?;
        let other = settle(work.issue(number)?, &name, context, remark, &text)?;
        work.remark(number, &text, other)?;
        Ok(work.issue(number)?.clone())
    })
}
