//! `trk changelog`: what a milestone or a range of commits has delivered, `docs/specs/commits.md#release-notes`.
use super::{
    Exit,
    commits::{self, Commit, Where},
    issues::{READ, current, milestone_filter},
    session::Session,
};
use crate::rules::{Issue, Link, Tracker};
use clap::Args;
use serde_json::json;
use std::collections::BTreeMap;

const SHORT: usize = 200;

#[derive(Args)]
#[command(after_help = "Examples:\n  trk changelog M5\n  trk changelog v1.2..HEAD")]
pub struct Changelog {
    /// A milestone, or a range of commits that name the issues
    #[arg(value_name = "MILESTONE|RANGE")]
    of: String,
    /// Whole summaries, not only their beginning
    #[arg(long)]
    full: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

impl Issue {
    /// What was said at the last handover of this issue.
    fn outcome(&self) -> Option<&str> {
        let handed = |at| self.runs.iter().any(|run| run.ended == Some(at) && run.end == Some(crate::rules::End::Finished));
        let last = self.comments.iter().rposition(|c| c.is_part_handover() || handed(c.at))?;
        // Whoever accepts it in the same second says something too, and that comes after the summary.
        let at = self.comments[last].at;
        let marked = |c: &&crate::rules::Comment| c.at == at && c.is_part_handover();
        let said = self.comments.iter().find(marked).or_else(|| self.comments.iter().find(|c| c.at == at && !c.is_progress()));
        said.or(self.comments.get(last)).map(|c| c.text.as_str())
    }
}

fn shortened(text: &str) -> String {
    let first = text.split("\n\n").next().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    if first.chars().count() <= SHORT { first } else { first.chars().take(SHORT).collect::<String>().trim_end().to_owned() + " …" }
}

impl Changelog {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let key = s.entry.key.clone();
        let age = s.refresh(READ)?;
        let (tracker, all) = (s.tracker()?, s.copy_all()?);
        let ranged = self.of.contains("..");
        // A project without Git can have milestones too.
        let commits = if ranged {
            commits::read(&s.project.root, &key, &Where::Given(&self.of))?
        } else {
            commits::read_all(&s.project.root, &key, &s.repositories()).map(|(found, _)| found).unwrap_or_default()
        };
        let mut naming: BTreeMap<u64, Vec<&Commit>> = BTreeMap::new();
        for commit in commits.iter().filter(|c| c.reverted_by.is_none()) {
            for number in commit.issues.keys() {
                naming.entry(*number).or_default().push(commit);
            }
        }
        let title;
        let issues: Vec<Issue> = if ranged {
            title = self.of.clone();
            all.into_iter().filter(|i| naming.contains_key(&i.number)).collect()
        } else {
            let number = milestone_filter(&tracker, &self.of)?.ok_or_else(|| Exit::usage("name a milestone, or a range such as v1.2..HEAD"))?;
            title = tracker.milestone(number).map_or_else(String::new, |m| format!("{} {}", m.name(), m.title));
            all.into_iter().filter(|i| i.milestone == Some(number)).collect()
        };
        let (mut done, rest): (Vec<_>, Vec<_>) = issues.into_iter().partition(|i| i.completed.is_some() && i.canceled.is_none());
        done.sort_by_key(|i| (i.completed, i.number));
        let entries: Vec<_> =
            done.iter().map(|issue| Entry::new(&tracker, issue, naming.get(&issue.number).map_or(&[][..], Vec::as_slice), self.full)).collect();
        if self.json {
            current(&age)?;
            let left: Vec<_> = rest.iter().map(|i| json!({"number": i.number, "state": tracker.state_name(&i.state)})).collect();
            return Ok(json!({"of": title, "completed": entries.iter().map(Entry::json).collect::<Vec<_>>(), "not_included": left}).to_string());
        }
        let mut out = format!("{age}# {title}\n\n");
        out += &entries.iter().map(Entry::markdown).collect::<String>();
        if entries.is_empty() {
            out += "Nothing is completed.\n";
        }
        let bare: Vec<_> = entries.iter().filter(|e| !e.proven).map(|e| e.name.clone()).collect();
        if !bare.is_empty() {
            out += &format!("\nWithout a summary, link or commit: {}\n", bare.join(", "));
        }
        if !rest.is_empty() {
            let states: Vec<_> = rest.iter().map(|i| format!("{} {}", tracker.name(i.number), tracker.state_name(&i.state))).collect();
            out += &format!("\nNot included: {}\n", states.join(", "));
        }
        Ok(out)
    }
}

struct Entry {
    name: String,
    number: u64,
    title: String,
    outcome: Option<String>,
    links: Vec<String>,
    commits: Vec<String>,
    breaking: Vec<String>,
    /// Whether anything but its state says that it was done.
    proven: bool,
}

impl Entry {
    fn new(tracker: &Tracker, issue: &Issue, commits: &[&Commit], full: bool) -> Self {
        let outcome = issue.outcome().map(|text| if full { text.to_owned() } else { shortened(text) });
        let links: Vec<_> = issue.links.iter().filter(|l| l.kind != Link::CHANGED).map(Link::text).collect();
        let mut breaking: Vec<String> = commits.iter().filter_map(|c| c.breaking.clone()).collect();
        // Said by the project's own label, for work without commits here.
        if breaking.is_empty() && issue.labels.iter().any(|l| tracker.label_name(l).to_lowercase().contains("breaking")) {
            breaking.push("yes".into());
        }
        Self {
            name: tracker.name(issue.number),
            number: issue.number,
            title: issue.title.clone(),
            proven: outcome.is_some() || !links.is_empty() || !commits.is_empty(),
            outcome,
            links,
            commits: commits.iter().map(|c| c.short().to_owned()).collect(),
            breaking,
        }
    }

    fn json(&self) -> serde_json::Value {
        json!({"number": self.number, "title": self.title, "outcome": self.outcome, "links": self.links, "commits": self.commits, "breaking": self.breaking,
            "evidence": self.proven})
    }

    fn markdown(&self) -> String {
        let mut out = format!("- **{}** ({})", self.title, self.name);
        if let Some(outcome) = &self.outcome {
            out += &format!(": {}", outcome.replace('\n', "\n  "));
        }
        out.push('\n');
        for text in &self.breaking {
            out += &if text == "yes" { "  - **Breaking change**\n".into() } else { format!("  - **Breaking change:** {text}\n") };
        }
        if !self.links.is_empty() {
            out += &format!("  - {}\n", self.links.join(", "));
        }
        out
    }
}
