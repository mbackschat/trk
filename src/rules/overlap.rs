//! Work of others that has changed the same files and is not merged, `docs/specs/commits.md#the-same-files`.
use super::{Issue, Tracker, records::state, steps::references};
use std::collections::{BTreeMap, BTreeSet};

/// Files that the commits of an issue have changed and that this checkout does not have so.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unmerged {
    pub files: BTreeSet<String>,
    /// Where the newest of these commits is.
    pub on: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub number: u64,
    /// First those that the fewest issues have changed. They say the most.
    pub files: Vec<String>,
    pub on: String,
}

/// Open issues that somebody has begun. Only they can have work that is still to be merged.
pub fn begun<'a>(open: &[&'a Issue]) -> Vec<&'a Issue> {
    let own = |issue: &Issue| !issue.runs.is_empty() || matches!(issue.state.as_str(), state::IN_PROGRESS | state::REVIEW | state::NEEDS_ATTENTION);
    let batches: BTreeSet<u64> = open.iter().filter(|issue| issue.batch && own(issue)).map(|issue| issue.number).collect();
    open.iter().filter(|issue| issue.is_open() && (own(issue) || issue.parent.is_some_and(|parent| batches.contains(&parent)))).copied().collect()
}

/// Which of the begun issues have changed what `own` is about: the files in `also`, those that its texts name and those that its runs have changed.
pub fn overlaps(own: &[&Issue], also: &BTreeSet<String>, begun: &[&Issue], unmerged: &BTreeMap<u64, Unmerged>) -> Vec<Overlap> {
    let texts = own.iter().flat_map(|issue| std::iter::once(&issue.description).chain(issue.criteria.iter().map(|point| &point.text)));
    let mut mine: BTreeSet<String> = texts.flat_map(|text| references(text)).map(|name| name.split('#').next().unwrap_or_default().to_owned()).collect();
    mine.extend(own.iter().flat_map(|issue| issue.touched()));
    mine.extend(also.iter().cloned());
    mine.extend(own.iter().filter_map(|issue| unmerged.get(&issue.number)).flat_map(|one| one.files.iter().cloned()));
    // The project can be a folder of the repository, and a text names files as they are called there.
    let meant = |file: &&String| mine.contains(*file) || file.match_indices('/').any(|(at, _)| mine.contains(&file[at + 1..]) && file[at + 1..].contains('/'));
    let common = |file: &String| unmerged.values().filter(|one| one.files.contains(file)).count();
    let others = begun.iter().filter(|other| own.iter().all(|issue| issue.number != other.number));
    let found = others.filter_map(|other| {
        let one = unmerged.get(&other.number)?;
        let mut files: Vec<String> = one.files.iter().filter(meant).cloned().collect();
        files.sort_by_key(|file| common(file));
        (!files.is_empty()).then(|| Overlap { number: other.number, files, on: one.on.clone() })
    });
    found.collect()
}

impl Overlap {
    pub fn words(&self, tracker: &Tracker, issue: &Issue) -> String {
        const MOST: usize = 3;
        let who = issue.run().map(|run| &run.member).or(issue.assignee.as_ref()).map(|name| format!("{name}, ")).unwrap_or_default();
        let more = if self.files.len() > MOST { format!(" and {} more", self.files.len() - MOST) } else { String::new() };
        let files = self.files[..self.files.len().min(MOST)].join(", ");
        format!(
            "{} ({who}{}) has changed the same files, not merged yet: {files}{more} on {}",
            tracker.name(self.number),
            tracker.state_name(&issue.state),
            self.on
        )
    }
}
