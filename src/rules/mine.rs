//! What concerns one member now, and what is new in the issues they follow (CL-52).
use super::{Category, Context, Issue, Time, View, decide::first_line, overview::observe, planning};
use crate::storage::Result;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

pub struct Concern {
    pub issue: Issue,
    /// What puts it where it stands, such as `2 wait for it`.
    pub why: Vec<String>,
}

/// What a member said in a conversation, as an agent has recorded it.
pub struct Told {
    /// Such as `PAY-7/Q1`.
    pub name: String,
    pub version: usize,
    pub question: String,
    pub answer: String,
}

pub struct Mine {
    /// The latest first. Only this member knows whether they are right.
    pub told: Vec<Told>,
    /// Each issue once, in the first group that fits.
    pub groups: Vec<(&'static str, Vec<Concern>)>,
    /// Issues that this member has changed last, without those above.
    pub recent: Vec<Issue>,
    /// Open issues that wait for others.
    pub waiting: BTreeSet<u64>,
}

pub fn mine(view: &dyn View, context: &Context, today: &str) -> Result<Mine> {
    observe(view, context, |work| {
        let open: BTreeMap<u64, Issue> = work.open()?.into_iter().map(|(number, issue)| (number, issue.clone())).collect();
        let mut behind: BTreeMap<u64, usize> = BTreeMap::new();
        let mut waiting = BTreeSet::new();
        for (number, issue) in &open {
            for blocker in issue.blocked_by.iter().filter(|n| open.contains_key(n)) {
                *behind.entry(*blocker).or_default() += 1;
                waiting.insert(*number);
            }
        }
        let mut told = Vec::new();
        for (number, issue) in &open {
            for (index, question) in issue.questions().iter().enumerate() {
                let Some((version, answer)) = question.unconfirmed().filter(|(_, answer)| answer.told().is_some_and(|(member, _)| member == context.member))
                else {
                    continue;
                };
                let name = format!("{}/Q{}", work.name(*number), index + 1);
                told.push((Reverse(answer.at), Told { name, version, question: first_line(&question.text), answer: first_line(&answer.text) }));
            }
        }
        told.sort_by_key(|(at, _)| *at);
        let me = |name: &Option<String>| name.as_deref() == Some(context.member.as_str());
        let mut groups = [("working", Vec::new()), ("assigned", Vec::new()), ("lead", Vec::new()), ("created", Vec::new())];
        for (number, issue) in open {
            let place = if issue.run().is_some_and(|run| run.member == context.member) {
                0
            } else if me(&issue.assignee) {
                1
            } else if me(&issue.lead) {
                2
            } else if issue.history.first().is_some_and(|e| ["created", super::FILED].contains(&e.field.as_str()) && own(&e.by, context)) {
                3
            } else {
                continue;
            };
            let over = issue.due.as_deref().is_some_and(|due| due < today);
            let holds_up = behind.get(&number).copied().unwrap_or_default();
            let mut why: Vec<String> = planning::due(&issue, today).into_iter().collect();
            if work.waits_for_person(number) {
                why.push("needs a person".into());
            }
            if holds_up > 0 {
                why.push(format!("{holds_up} wait for it"));
            }
            if waiting.contains(&number) {
                why.push("blocked".into());
            }
            let started = work.category(&issue.state)? == Category::Started;
            let rank = (!over, issue.priority != 1, Reverse(holds_up), !started, issue.priority.wrapping_sub(1), issue.updated, number);
            groups[place].1.push((rank, Concern { issue, why }));
        }
        let groups: Vec<_> = groups
            .into_iter()
            .map(|(name, mut rows)| {
                rows.sort_by_key(|(rank, _)| *rank);
                (name, rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>())
            })
            .collect();
        let listed: BTreeSet<u64> = groups.iter().flat_map(|(_, rows)| rows.iter().map(|row| row.issue.number)).collect();
        let mut recent = Vec::new();
        for record in work.view.all_issues()? {
            let Ok(issue) = serde_json::from_value::<Issue>(record) else { continue };
            let last = issue.history.iter().rfind(|e| own(&e.by, context)).map(|e| e.at);
            if let Some(at) = last.filter(|_| !listed.contains(&issue.number)) {
                recent.push((Reverse(at), issue.number, issue));
            }
        }
        recent.sort_by_key(|(at, number, _)| (*at, *number));
        Ok(Mine { told: told.into_iter().map(|(_, one)| one).collect(), groups, recent: recent.into_iter().map(|(.., issue)| issue).collect(), waiting })
    })
}

/// Also what an agent has done for this member.
fn own(by: &str, context: &Context) -> bool {
    super::is_from(by, &context.member)
}

/// How far somebody has read. Positions and no time: a change can arrive long after it was made, and clocks differ.
#[derive(Clone, Copy, Debug)]
pub enum Read {
    Since(Time),
    /// The number of events and of comments.
    To(u32, u32),
}

/// What others have changed after that, by field, and how many comments they have written.
pub fn news(issue: &Issue, read: Read, context: &Context) -> Vec<String> {
    let new = |index: usize, at: Time, known: fn(u32, u32) -> u32| match read {
        Read::Since(since) => at > since,
        Read::To(events, comments) => index >= known(events, comments) as usize,
    };
    let mut news = Vec::new();
    for event in issue.history.iter().enumerate().filter(|(i, e)| new(*i, e.at, |events, _| events) && e.by != context.by()).map(|(_, e)| e) {
        let field = event.field.replace('_', " ");
        if !news.contains(&field) {
            news.push(field);
        }
    }
    match issue.comments.iter().enumerate().filter(|(i, c)| new(*i, c.at, |_, comments| comments) && c.by != context.by()).count() {
        0 => {}
        1 => news.push("1 comment".into()),
        n => news.push(format!("{n} comments")),
    }
    news
}
