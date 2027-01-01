//! Issues in commit messages, `docs/specs/commits.md`. A commit is evidence. It neither claims an issue nor hands it over.
use super::{
    Exit,
    issues::{READ, current},
    session::Session,
};
use crate::{
    project,
    rules::{self, Issue, Overlap, Tracker, Unmerged, state},
    storage,
    tracker::{Repository, called},
};
use clap::Args;
use serde_json::{Value, json};
use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Args)]
#[command(
    after_help = "Examples:\n  trk commits 17              commits on local branches that name PAY-17\n  trk commits v1.2..HEAD      issues that these commits name"
)]
pub struct Commits {
    /// An issue, a commit or a range such as v1.2..HEAD
    #[arg(value_name = "ID|REV|RANGE")]
    of: String,
    /// As JSON
    #[arg(long)]
    json: bool,
}

/// A commit that names issues of this tracker.
pub struct Commit {
    pub hash: String,
    pub day: String,
    pub subject: String,
    /// Each named issue, and whether a word such as Fixes stands before it.
    pub issues: BTreeMap<u64, bool>,
    /// What it says after BREAKING CHANGE, or its subject if only the mark ! is there.
    pub breaking: Option<String>,
    pub reverted_by: Option<String>,
    /// The repository on this computer, if several have the same tracker.
    pub repository: Option<String>,
    /// Whether no remote has it, so that nobody can read it on another computer.
    pub unpushed: bool,
    /// The branch on which it was found, if several were searched.
    pub branch: String,
    /// Who has written it when. A rebase leaves that as it was.
    author: String,
    /// The files it has changed, if somebody asked for them. A merge has none.
    files: Vec<String>,
}

impl Commit {
    /// When it was written, in seconds.
    fn at(&self) -> u64 {
        self.author.split(' ').next().and_then(|at| at.parse().ok()).unwrap_or(0)
    }

    pub fn short(&self) -> &str {
        &self.hash[..self.hash.len().min(8)]
    }
}

/// Where to look.
pub enum Where<'a> {
    /// All local branches, for one issue. A branch of the tracker itself names every issue and proves nothing.
    Everywhere,
    /// What somebody has written: a commit or a range.
    Given(&'a str),
    /// What no remote has, as far as this clone knows.
    Unpushed,
    /// What is in this checkout, and what is only on other branches, also on those that Git has fetched. Both with files. The branch of the
    /// tracker itself is left out by name, because it can have very many commits.
    Here,
    NotHere(&'a str),
}

/// One Git process, whatever is asked. Newest first, without copies that a rebase has left on another branch.
pub fn read(root: &Path, key: &str, place: &Where) -> Result<Vec<Commit>, Exit> {
    search(root, key, "[0-9]", place)
}

/// The same for an issue that can have commits in several repositories. One Git process for each of them, and a second one where a remote can
/// lack some. The second value names those that could not be read.
pub fn read_all(root: &Path, key: &str, others: &[Repository]) -> Result<(Vec<Commit>, Vec<String>), Exit> {
    if others.is_empty() {
        let mut found = read(root, key, &Where::Everywhere)?;
        mark(root, key, &mut found);
        return Ok((found, Vec::new()));
    }
    let (mut found, mut unread) = (Vec::new(), Vec::new());
    let own = own_name(root);
    match read(root, key, &Where::Everywhere) {
        Ok(commits) => found.extend(commits.into_iter().map(|commit| Commit { repository: Some(own.clone()), ..commit })),
        Err(_) => unread.push(own),
    }
    mark(root, key, &mut found);
    for other in others {
        match read(&other.root, key, &Where::Everywhere) {
            // Two clones of one project have the same commits.
            Ok(commits) => {
                let known: BTreeSet<String> = found.iter().map(|commit| commit.hash.clone()).collect();
                let more = commits.into_iter().filter(|commit| !known.contains(&commit.hash));
                let mut more: Vec<_> = more.map(|commit| Commit { repository: Some(other.name.clone()), ..commit }).collect();
                mark(&other.root, key, &mut more);
                found.extend(more);
            }
            Err(_) => unread.push(other.name.clone()),
        }
    }
    // Newest first, as in one repository.
    found.sort_by_key(|commit| std::cmp::Reverse(commit.at()));
    Ok((found, unread))
}

fn own_name(root: &Path) -> String {
    called(&storage::common_folder(root).and_then(|git| git.canonicalize().ok()).unwrap_or_else(|| root.to_owned()))
}

/// A repository without a remote keeps everything to itself, and a remark about each commit there would say nothing.
fn has_remote(root: &Path) -> bool {
    // The other repositories are known by this folder itself, because their checkouts can come and go.
    let git = storage::common_folder(root).unwrap_or_else(|| root.to_owned());
    std::fs::read_to_string(git.join("config")).is_ok_and(|text| text.contains("[remote \""))
}

fn mark(root: &Path, key: &str, commits: &mut [Commit]) {
    if commits.is_empty() || !has_remote(root) {
        return;
    }
    let local: BTreeSet<String> = read(root, key, &Where::Unpushed).unwrap_or_default().into_iter().map(|commit| commit.hash).collect();
    for commit in commits {
        commit.unpushed = local.contains(&commit.hash);
    }
}

/// Which work on these issues nobody can read on another computer. One Git process for each repository with a remote.
pub(super) fn unpushed(s: &Session, numbers: impl Iterator<Item = u64>) -> String {
    let list = numbers.map(|number| number.to_string()).collect::<Vec<_>>().join("|");
    let others = s.repositories();
    let places = std::iter::once((own_name(&s.project.root), s.project.root.clone())).chain(others.iter().map(|one| (one.name.clone(), one.root.clone())));
    let (mut known, mut found) = (BTreeSet::new(), Vec::new());
    for (name, root) in places.filter(|(_, root)| has_remote(root)) {
        let mut local = search(&root, &s.entry.key, &format!("({list})([^0-9]|$)"), &Where::Unpushed).unwrap_or_default();
        // Another clone can have pushed or hold the same commit.
        local.retain(|commit| commit.reverted_by.is_none() && known.insert(commit.hash.clone()));
        if let Some(newest) = local.first() {
            let commits = if local.len() == 1 { "1 commit".into() } else { format!("{} commits", local.len()) };
            let place = if others.is_empty() { String::new() } else { format!(" in {name}") };
            found.push(format!("{commits}{place} ({} on {})", newest.short(), newest.branch));
        }
    }
    if found.is_empty() { String::new() } else { format!("not pushed yet: {}\n", found.join(", ")) }
}

/// `numbers` is a regular expression for what follows the key. It only spares Git and this program work.
fn search(root: &Path, key: &str, numbers: &str, place: &Where) -> Result<Vec<Commit>, Exit> {
    let named = format!("--grep={key}-{numbers}");
    let mut git = Command::new(crate::project::git());
    let form = "--format=%x1e%H%x1f%at %an%x1f%cs%x1f%S%x1f%B%x1d";
    // Otherwise names with other than plain letters would be written in numbers.
    git.arg("-C").arg(root).args(["-c", "core.quotePath=false", "log", form, "-i", "-E", &named, "--grep=^This reverts commit"]);
    match place {
        Where::Here => git.args(["--name-only", "HEAD"]),
        Where::NotHere(own) => {
            git.arg("--name-only").arg(format!("--exclude={own}")).arg("--branches").arg(format!("--exclude=*/{own}")).args(["--remotes", "--not", "HEAD"])
        }
        Where::Everywhere => git.args(["--branches", "HEAD"]),
        Where::Unpushed => git.args(["--branches", "HEAD", "--not", "--remotes"]),
        Where::Given(range) if range.contains("..") => git.args(["--end-of-options", range]),
        Where::Given(one) => git.args(["--no-walk", "--end-of-options", one]),
    };
    let output = git.arg("--").env("LC_ALL", "C").output().map_err(|e| Exit::from(format!("cannot run git: {e}")))?;
    if !output.status.success() {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git log: {}", reason.lines().next().unwrap_or("failed").trim_start_matches("fatal: ")).into());
    }
    Ok(understand(&String::from_utf8_lossy(&output.stdout), key))
}

fn understand(log: &str, key: &str) -> Vec<Commit> {
    let mut reverts: BTreeMap<String, String> = BTreeMap::new();
    let (mut seen, mut found) = (BTreeSet::new(), Vec::new());
    for entry in log.split('\x1e') {
        let mut parts = entry.trim_start().splitn(5, '\x1f');
        let mut part = || parts.next();
        let (Some(hash), Some(author), Some(day), Some(branch), Some(rest)) = (part(), part(), part(), part(), part()) else { continue };
        let (message, files) = rest.split_once('\x1d').unwrap_or((rest, ""));
        if crate::storage::own_commit(message) {
            continue;
        }
        let subject = message.lines().next().unwrap_or_default();
        let reverted: Vec<_> = message
            .lines()
            .filter_map(|line| line.strip_prefix("This reverts commit "))
            .map(|rest| rest.chars().take_while(char::is_ascii_hexdigit).collect::<String>())
            .filter(|hash| hash.len() >= 7)
            .collect();
        // Newest first, so whether this revert has been taken back itself is known already.
        let undone = reverts.iter().find(|(gone, _)| hash.starts_with(gone.as_str())).map(|(_, by)| by.clone());
        if undone.is_none() {
            reverts.extend(reverted.iter().map(|gone| (gone.clone(), hash[..hash.len().min(8)].to_owned())));
        }
        // Its quoted subject names the issue of the other commit.
        let issues = if reverted.is_empty() { named(message, key) } else { BTreeMap::new() };
        if issues.is_empty() || !seen.insert((author.to_owned(), subject.to_owned())) {
            continue;
        }
        found.push(Commit {
            hash: hash.into(),
            day: day.into(),
            subject: subject.into(),
            issues,
            breaking: breaking(message),
            reverted_by: undone,
            repository: None,
            unpushed: false,
            branch: branch.trim_start_matches("refs/heads/").trim_start_matches("refs/remotes/").into(),
            author: author.into(),
            files: files.lines().filter(|line| !line.is_empty()).map(str::to_owned).collect(),
        });
    }
    found
}

/// Commits of a finished issue that are only on other branches of this clone.
pub struct Elsewhere {
    count: usize,
    /// The newest, shortened, and its branch.
    commit: String,
    branch: String,
}

impl Elsewhere {
    fn several(&self) -> String {
        if self.count == 1 { "its commit is".into() } else { format!("{} of its commits are", self.count) }
    }

    /// What stands behind "PAY-1 is Done, but", in a command as on a screen.
    pub fn words(&self) -> String {
        format!("{} not in this branch: {} on {}. Merge that first, or start from there", self.several(), self.commit, self.branch)
    }

    /// The same about another repository. Whether this work needs it there, only the agent knows.
    fn words_in(&self, repository: &str) -> String {
        format!("{} not in the branch checked out in {repository}: {} on {}", self.several(), self.commit, self.branch)
    }

    pub(super) fn json(&self, number: u64) -> Value {
        json!({"number": number, "commits": self.count, "newest": self.commit, "branch": self.branch})
    }
}

/// What this clone has of issues beside this checkout. Two Git processes at most, and none before somebody asks. Where there is no Git history,
/// nothing is said.
pub struct Beside {
    root: PathBuf,
    key: String,
    /// The branch of the tracker itself.
    tracker: String,
    /// Issues whose own commits in this checkout are of interest too.
    own: BTreeSet<u64>,
    outside: OnceCell<Vec<Commit>>,
    here: OnceCell<Vec<Commit>>,
}

impl Beside {
    pub fn of(root: &Path, entry: &project::Entry, own: BTreeSet<u64>) -> Self {
        let tracker = entry.settings.get("branch").and_then(Value::as_str).unwrap_or("trk").to_owned();
        Self { root: root.into(), key: entry.key.clone(), tracker, own, outside: OnceCell::new(), here: OnceCell::new() }
    }

    fn outside(&self) -> impl Iterator<Item = &Commit> {
        let all = self.outside.get_or_init(|| search(&self.root, &self.key, "[0-9]", &Where::NotHere(&self.tracker)).unwrap_or_default());
        all.iter().filter(|commit| commit.reverted_by.is_none())
    }

    /// The commits in this checkout that name the same issues.
    fn here(&self) -> &[Commit] {
        self.here.get_or_init(|| {
            let numbers: BTreeSet<u64> = self.outside().flat_map(|commit| commit.issues.keys()).chain(&self.own).copied().collect();
            let list = numbers.iter().map(u64::to_string).collect::<Vec<_>>().join("|");
            if list.is_empty() { Vec::new() } else { search(&self.root, &self.key, &format!("({list})([^0-9]|$)"), &Where::Here).unwrap_or_default() }
        })
    }

    /// Issues whose commits are all elsewhere, of these or of all. After a squash or a rebase the old commits stay there, so one commit in this
    /// checkout that names the issue is enough (FE-01).
    pub fn elsewhere(&self, wanted: Option<&BTreeSet<u64>>) -> BTreeMap<u64, Elsewhere> {
        let mut found: BTreeMap<u64, Elsewhere> = BTreeMap::new();
        if wanted.is_some_and(BTreeSet::is_empty) {
            return found;
        }
        for commit in self.outside() {
            for number in commit.issues.keys().filter(|number| wanted.is_none_or(|wanted| wanted.contains(number))) {
                // The newest comes first.
                let one = found.entry(*number).or_insert_with(|| Elsewhere { count: 0, commit: commit.short().into(), branch: commit.branch.clone() });
                one.count += 1;
            }
        }
        if !found.is_empty() {
            found.retain(|number, _| !self.here().iter().any(|commit| commit.issues.contains_key(number)));
        }
        found
    }

    /// The files that each issue has changed elsewhere. What came here by a rebase is not counted, and nothing that is older than the newest
    /// commit here for the same issue, because a squash leaves the old commits behind.
    pub fn unmerged(&self) -> BTreeMap<u64, Unmerged> {
        let mut found: BTreeMap<u64, Unmerged> = BTreeMap::new();
        if self.outside().all(|commit| commit.files.is_empty()) {
            return found;
        }
        let arrived: BTreeSet<_> = self.here().iter().map(|commit| (&commit.author, &commit.subject)).collect();
        let mut newest: BTreeMap<u64, u64> = BTreeMap::new();
        for commit in self.here() {
            for number in commit.issues.keys() {
                newest.entry(*number).and_modify(|at| *at = commit.at().max(*at)).or_insert_with(|| commit.at());
            }
        }
        for commit in self.outside().filter(|commit| !commit.files.is_empty() && !arrived.contains(&(&commit.author, &commit.subject))) {
            for number in commit.issues.keys().filter(|number| newest.get(number).is_none_or(|at| *at < commit.at())) {
                let one = found.entry(*number).or_insert_with(|| Unmerged { files: BTreeSet::new(), on: commit.branch.clone() });
                one.files.extend(commit.files.iter().cloned());
            }
        }
        found
    }

    /// Whose work has changed the same files as these issues, of what somebody has begun (SF-01).
    pub fn overlaps(&self, own: &[&Issue], open: &[&Issue]) -> Vec<Overlap> {
        let begun: Vec<&Issue> = rules::begun(open).into_iter().filter(|other| own.iter().all(|issue| issue.number != other.number)).collect();
        if begun.is_empty() {
            return Vec::new();
        }
        let mut unmerged = self.unmerged();
        unmerged.retain(|number, _| begun.iter().chain(own).any(|issue| issue.number == *number));
        if !begun.iter().any(|issue| unmerged.contains_key(&issue.number)) {
            return Vec::new();
        }
        let mine = self.here().iter().filter(|commit| commit.issues.keys().any(|number| own.iter().any(|issue| issue.number == *number)));
        let also = mine.flat_map(|commit| commit.files.iter().cloned()).collect();
        rules::overlaps(own, &also, &begun, &unmerged)
    }
}

pub(super) fn json(overlap: &Overlap) -> Value {
    json!({"number": overlap.number, "files": overlap.files, "branch": overlap.on})
}

/// What an agent should know when it begins these issues: finished work that this checkout does not have (FE-01), and the same files.
pub(super) fn before(s: &Session, issues: &[&Issue]) -> Result<String, Exit> {
    let beside = Beside::of(&s.project.root, &s.entry, issues.iter().map(|issue| issue.number).collect());
    let mut finished = BTreeSet::new();
    for number in issues.iter().flat_map(|issue| &issue.blocked_by) {
        if s.known(*number)?.is_some_and(|blocker| blocker.is_completed()) {
            finished.insert(*number);
        }
    }
    let tracker = s.tracker()?;
    let mut out = String::new();
    for (number, one) in &beside.elsewhere(Some(&finished)) {
        if let Some(issue) = s.known(*number)? {
            out += &format!("{} is {}, but {}\n", tracker.name(*number), tracker.state_name(&issue.state), one.words());
        }
    }
    let others = if finished.is_empty() { Vec::new() } else { s.repositories() };
    for other in &others {
        let found = Beside::of(&other.root, &s.entry, BTreeSet::new()).elsewhere(Some(&finished));
        // Another clone of this project says nothing that this one does not know better.
        let known = have(&s.project.root, found.values().map(|one| one.commit.as_str()));
        for ((number, one), _) in found.iter().zip(known).filter(|(_, known)| !known) {
            if let Some(issue) = s.known(*number)? {
                out += &format!("{} is {}, but {}\n", tracker.name(*number), tracker.state_name(&issue.state), one.words_in(&other.name));
            }
        }
    }
    Ok(out + &same(s, &tracker, &beside, issues)?)
}

/// What an agent should know when it hands these issues over. Nothing here can make that fail, because it is stored already.
pub(super) fn after(s: &Session, issues: &[&Issue]) -> String {
    let beside = Beside::of(&s.project.root, &s.entry, issues.iter().map(|issue| issue.number).collect());
    let same = s.tracker().and_then(|tracker| same(s, &tracker, &beside, issues)).unwrap_or_default();
    same + &unpushed(s, issues.iter().map(|issue| issue.number))
}

fn same(s: &Session, tracker: &Tracker, beside: &Beside, issues: &[&Issue]) -> Result<String, Exit> {
    const MOST: usize = 3;
    let open = s.open_issues()?;
    let found = beside.overlaps(issues, &open.iter().collect::<Vec<_>>());
    let line = |one: &Overlap| open.iter().find(|issue| issue.number == one.number).map(|issue| one.words(tracker, issue) + "\n");
    let mut out: String = found.iter().take(MOST).filter_map(line).collect();
    if found.len() > MOST {
        out += &format!(
            "({} more: trk show {} --json same_files)\n",
            found.len() - MOST,
            issues.first().map_or_else(String::new, |issue| tracker.name(issue.number))
        );
    }
    Ok(out)
}

/// The words after which Linear and Git hosts close an issue.
const CLOSING: [&str; 17] = [
    "close",
    "closes",
    "closed",
    "closing",
    "fix",
    "fixes",
    "fixed",
    "fixing",
    "resolve",
    "resolves",
    "resolved",
    "resolving",
    "complete",
    "completes",
    "completed",
    "completing",
    "implements",
];

/// The issues a message names, without quotations and code. Only this tracker's key counts, and PAY-17 is not in XPAY-17 or PAY-170.
fn named(message: &str, key: &str) -> BTreeMap<u64, bool> {
    let mut found = BTreeMap::new();
    let mut fenced = false;
    for line in message.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.trim_start().starts_with('>') {
            continue;
        }
        let mut closing = false;
        // Between backticks stands an example.
        let plain: String = line.split('`').enumerate().map(|(i, part)| if i % 2 == 0 { part } else { " , " }).collect();
        for word in plain.split(|c: char| c.is_whitespace() || ",;:()[]{}\"'".contains(c)).filter(|word| !word.is_empty()) {
            match number(word, key) {
                Some(number) => *found.entry(number).or_insert(false) |= closing,
                // A list goes on: Fixes PAY-1, PAY-2 and PAY-3.
                None if ["and", "&", "+"].contains(&word) => {}
                None => closing = CLOSING.contains(&word.to_lowercase().as_str()),
            }
        }
    }
    found
}

/// PAY-17, also at the beginning of a branch name such as PAY-17-round-cents or behind a user's name and a slash.
fn number(word: &str, key: &str) -> Option<u64> {
    let word = word.rsplit('/').next()?;
    let rest = word.get(..key.len()).filter(|start| start.eq_ignore_ascii_case(key)).and_then(|_| word[key.len()..].strip_prefix('-'))?;
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = rest[digits..].chars().next();
    if after.is_some_and(|c| c.is_alphanumeric() || c == '_') { None } else { rest[..digits].parse().ok().filter(|n| *n > 0) }
}

fn breaking(message: &str) -> Option<String> {
    let said = message.lines().find_map(|line| line.strip_prefix("BREAKING CHANGE:").or_else(|| line.strip_prefix("BREAKING-CHANGE:")));
    if let Some(said) = said.map(str::trim).filter(|said| !said.is_empty()) {
        return Some(said.into());
    }
    let (kind, rest) = message.lines().next()?.split_once(':')?;
    let marked = kind.ends_with('!') && kind.chars().next()?.is_ascii_lowercase() && !kind.contains(' ');
    marked.then(|| rest.trim().to_owned())
}

/// `17` or `PAY-17`. Everything else is for Git.
fn issue_of(text: &str, key: &str) -> Option<u64> {
    text.parse()
        .ok()
        .or_else(|| (text.len() > key.len() && !text.contains('/')).then(|| number(text, key)).flatten().filter(|n| text[key.len() + 1..] == n.to_string()))
}

impl Commits {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let key = s.entry.key.clone();
        let wanted = issue_of(&self.of, &key);
        // A range means this repository, and an issue can have commits in others too.
        let others = if self.of.contains("..") { Vec::new() } else { s.repositories() };
        let (mut commits, unread) = match wanted {
            Some(_) => read_all(&s.project.root, &key, &others)?,
            None => (given(&s.project.root, &key, &self.of, &others)?, Vec::new()),
        };
        let age = s.refresh(READ)?;
        let tracker = s.tracker()?;
        let family = wanted.map_or_else(|| Ok(Vec::new()), |number| family(&s, number))?;
        if wanted.is_some() {
            commits.retain(|commit| family.iter().any(|number| commit.issues.contains_key(number)));
        }
        let named: BTreeSet<u64> = commits.iter().flat_map(|commit| commit.issues.keys().copied()).collect();
        let numbers: Vec<u64> = match wanted {
            // The issue itself always, and of its parts those that have something to show.
            Some(wanted) => family.iter().copied().filter(|number| *number == wanted || named.contains(number)).collect(),
            None => named.into_iter().collect(),
        };
        let mut issues = BTreeMap::new();
        for number in &numbers {
            issues.insert(*number, s.known(*number)?);
        }
        if let Some(number) = wanted.filter(|n| issues[n].is_none()) {
            return Err(format!("there is no {}", tracker.name(number)).into());
        }
        if self.json {
            current(&age)?;
            let row = |c: &Commit| {
                let named: Vec<Value> = c.issues.iter().map(|(n, closes)| json!({"number": n, "closes": closes})).collect();
                let mut row =
                    json!({"commit": c.hash, "date": c.day, "subject": c.subject, "issues": named, "breaking": c.breaking, "reverted_by": c.reverted_by});
                if let Some(repository) = &c.repository {
                    row["repository"] = json!(repository);
                }
                if c.unpushed {
                    row["unpushed"] = json!(true);
                }
                row
            };
            return Ok(json!(commits.iter().map(row).collect::<Vec<_>>()).to_string());
        }
        let proposes = s.project.option("closing_words") != Some(Value::Bool(false));
        let mut out = age;
        for number in &numbers {
            out += &about(&tracker, *number, issues[number].as_ref(), &commits, proposes);
        }
        if commits.is_empty() {
            out += &match wanted {
                Some(number) => {
                    let place = if others.is_empty() { " in this repository" } else { "" };
                    let parts = if family.len() > 1 { " or a part of it" } else { "" };
                    format!("no commit{place} names {}{parts}\n", tracker.name(number))
                }
                None => format!("no commit names an issue of {key}\n"),
            };
        }
        if wanted.is_some() && !others.is_empty() {
            let searched: Vec<_> = others.iter().map(|other| other.name.as_str()).filter(|name| !unread.iter().any(|one| one == name)).collect();
            out += &format!("searched here and in {}\n", searched.join(", "));
        }
        if !unread.is_empty() {
            out += &format!("no Git history in {}\n", unread.join(", "));
        }
        Ok(out)
    }
}

/// An issue, its parts and their parts.
fn family(s: &Session, number: u64) -> Result<Vec<u64>, Exit> {
    let (mut found, mut at) = (vec![number], 0);
    while let Some(parent) = found.get(at).copied() {
        for part in s.children(parent)? {
            if !found.contains(&part.number) {
                found.push(part.number);
            }
        }
        at += 1;
    }
    Ok(found)
}

/// What somebody has written. A hash can belong to any of the repositories, and a name such as HEAD is meant here.
fn given(root: &Path, key: &str, words: &str, others: &[Repository]) -> Result<Vec<Commit>, Exit> {
    let here = read(root, key, &Where::Given(words));
    if here.is_ok() || words.len() < 7 || !words.chars().all(|c| c.is_ascii_hexdigit()) {
        return here;
    }
    for other in others {
        if let Ok(commits) = read(&other.root, key, &Where::Given(words)) {
            return Ok(commits.into_iter().map(|commit| Commit { repository: Some(other.name.clone()), ..commit }).collect());
        }
    }
    here
}

/// The issue and the commits that name it, and what is left to do if one of them closes it.
fn about(tracker: &Tracker, number: u64, issue: Option<&Issue>, commits: &[Commit], proposes: bool) -> String {
    let name = tracker.name(number);
    let mut out = match issue {
        Some(issue) => super::show::line(tracker, issue) + "\n",
        None => format!("{name} does not exist here\n"),
    };
    let mut closed_by = None;
    for commit in commits.iter().filter(|c| c.issues.contains_key(&number)) {
        let word = match &commit.reverted_by {
            Some(by) => format!("reverted by {by}:"),
            None if commit.issues[&number] => {
                closed_by.get_or_insert(commit.short());
                "closes".into()
            }
            None => "names".into(),
        };
        let place = commit.repository.as_ref().map(|name| format!("{name} ")).unwrap_or_default();
        let local = if commit.unpushed { " (not pushed)" } else { "" };
        out += &format!("  {} {} {place}{word} {}{local}\n", commit.short(), commit.day, commit.subject);
    }
    if let (Some(issue), Some(commit), true) = (issue.filter(|i| i.is_open()), closed_by, proposes) {
        out += &match issue.state.as_str() {
            state::IN_PROGRESS => format!("  {commit} closes it. Whoever holds it: trk finish {name} \"summary\"\n"),
            state::REVIEW => format!("  {commit} closes it. It waits for its review\n"),
            _ => format!("  {commit} closes it, and nobody has claimed it. A person can accept it: trk set {name} --state done\n"),
        };
    }
    out
}

/// Whether this clone has each of these objects, written as `revision:path`. One process answers for all, and nothing is fetched. Without an answer nothing is claimed.
pub(super) fn have<'a>(root: &Path, objects: impl Iterator<Item = &'a str>) -> Vec<bool> {
    use std::io::Write;
    let objects: Vec<&str> = objects.collect();
    if objects.is_empty() {
        return Vec::new();
    }
    let ask = || {
        let mut command = std::process::Command::new(crate::project::git());
        command
            .arg("-C")
            .arg(root)
            .args(["cat-file", "--batch-check"])
            .env("GIT_NO_LAZY_FETCH", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
        let mut child = command.stderr(std::process::Stdio::null()).spawn().ok()?;
        // A reader that waits for the end of the questions cannot block on its answers, which are short.
        let questions = objects.join("\n") + "\n";
        let mut input = child.stdin.take()?;
        let writer = std::thread::spawn(move || input.write_all(questions.as_bytes()));
        let output = child.wait_with_output().ok()?;
        writer.join().ok()?.ok()?;
        let answers: Vec<_> = String::from_utf8_lossy(&output.stdout).lines().map(|line| !line.ends_with(" missing")).collect();
        (output.status.success() && answers.len() == objects.len()).then_some(answers)
    };
    ask().unwrap_or_else(|| vec![true; objects.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gc_01_only_plain_references_with_the_own_key_count() {
        let list = |text: &str| named(text, "PAY").into_iter().collect::<Vec<_>>();
        assert_eq!(list("fix: round (PAY-3)\n\nFixes PAY-1, pay-2 and PAY-4.\nRefs PAY-5"), [(1, true), (2, true), (3, false), (4, true), (5, false)]);
        assert_eq!(list("Merge branch 'anna/pay-17-round-cents'"), [(17, false)]);
        assert_eq!(list("Closes: PAY-9"), [(9, true)]);
        assert_eq!(list("XPAY-1 PAY-1a PAY-0 PAYS-3 PAY-\n> Fixes PAY-2\n`PAY-3`\n```\nFixes PAY-4\n```\nOPS-5"), []);
        assert_eq!(
            (issue_of("17", "PAY"), issue_of("pay-17", "PAY"), issue_of("PAY-17-x", "PAY"), issue_of("v1..HEAD", "PAY")),
            (Some(17), Some(17), None, None)
        );
        assert_eq!(breaking("feat(cli)!: drop --old\n\nPAY-1"), Some("drop --old".into()));
        assert_eq!(breaking("fix: x\n\nBREAKING CHANGE: use --new"), Some("use --new".into()));
        assert_eq!(breaking("Wow! look: here"), None);
    }
}
