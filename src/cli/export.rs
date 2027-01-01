//! `trk ls … --export` and `trk show … --export`, `docs/specs/export.md`: what is selected as a file for somebody outside the tracker.
use super::{Exit, files, markdown, page, session::Session, show};
use crate::rules::{Attachment, Issue, Link, Sprint, Tracker, state};
use clap::{Args, ValueEnum};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// The version of the JSON.
const FORMAT: &str = "trk-export-1";
const MARK: &str = "<!-- trk-export-1 -->";
/// Together. An export is read into memory as a whole.
const MOST_BYTES: u64 = 200 << 20;
pub(super) const COLUMNS: [&str; 25] = [
    "ID",
    "Title",
    "State",
    "Category",
    "Priority",
    "Estimate",
    "Due",
    "Lead",
    "Assignee",
    "Labels",
    "Milestone",
    "Sprint",
    "Parent",
    "Blocked by",
    "Related",
    "Duplicate of",
    "Links",
    "Attachments",
    "Done when",
    "Created",
    "Updated",
    "Started",
    "Completed",
    "Canceled",
    "Description",
];
const FIELDS: &str = "name,title,description,criteria,common_points,state,priority,estimate,due,lead,assignee,contributors,labels,milestone,project,sprint,parent,\
                      blocked_by,related,duplicate_of,links,attachments,created,updated,started,completed,canceled";

#[derive(Args)]
pub struct Exporting {
    /// Write what is selected to a new file for others, .html, .md, .csv or .json. Only the ending prints it
    #[arg(long, value_name = "FILE")]
    pub(super) export: Option<String>,
    /// Export this too. files puts the attachments into a folder beside the file. Otherwise the reply counts what was left out
    #[arg(long, value_name = "WHAT", value_delimiter = ',', requires = "export")]
    with: Vec<With>,
    /// Write over an earlier export
    #[arg(long, requires = "export")]
    replace: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum With {
    Comments,
    Questions,
    Notes,
    History,
    Files,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Json,
    Csv,
    Markdown,
    Page,
}

impl Kind {
    fn named(name: &str) -> Option<Self> {
        [("json", Self::Json), ("csv", Self::Csv), ("md", Self::Markdown), ("html", Self::Page)]
            .into_iter()
            .find(|(known, _)| *known == name)
            .map(|(_, kind)| kind)
    }
}

/// What was asked for, without where it goes, so that the same selection gives the same file everywhere.
fn selection() -> String {
    let (mut out, mut skip) = (Vec::new(), false);
    for word in std::env::args().skip(1) {
        if std::mem::take(&mut skip) || word == "--replace" || word == "--fresh" || word.starts_with("--export=") || word.starts_with("--with=") {
            continue;
        }
        if word == "--export" || word == "--with" {
            skip = true;
            continue;
        }
        out.push(if word.contains(char::is_whitespace) { format!("{word:?}") } else { word });
    }
    format!("trk {}", out.join(" "))
}

/// What stayed out, by its name for `--with`.
#[derive(Default)]
struct LeftOut(BTreeMap<&'static str, usize>);

impl LeftOut {
    fn add(&mut self, what: &'static str, count: usize) {
        if count > 0 {
            *self.0.entry(what).or_default() += count;
        }
    }

    fn text(&self) -> String {
        let one = |(what, count): (&&'static str, &usize)| match *what {
            "history" => format!("{count} history {}", if *count == 1 { "entry" } else { "entries" }),
            what => super::count(*count, what.trim_end_matches('s')),
        };
        self.0.iter().map(one).collect::<Vec<_>>().join(", ")
    }
}

impl Exporting {
    fn has(&self, what: With) -> bool {
        self.with.contains(&what)
    }

    /// Writes the issues and says what is in the file and what is not. `remark` tells what the selection itself has left out.
    pub(super) fn write(&self, s: &Session, tracker: &Tracker, issues: &[Issue], remark: &str, sprint: Option<&Sprint>) -> Result<String, Exit> {
        let to = self.export.as_deref().unwrap_or_default();
        let direct = Kind::named(to);
        let path = Path::new(to);
        let Some(kind) = direct.or_else(|| Kind::named(path.extension()?.to_str()?)) else {
            return Err(Exit::usage(format!("name a file that ends in .html, .md, .csv or .json, or only html, md, csv or json to print it, not {to:?}")));
        };
        if kind == Kind::Csv && !self.with.is_empty() {
            return Err(Exit::usage("a CSV table has one row for each issue and no place for --with. Use .html, .md or .json"));
        }
        if direct.is_some() && (self.has(With::Files) || self.replace) {
            return Err(Exit::usage("--with files and --replace need the name of a file"));
        }
        if issues.is_empty() {
            return Err(format!("no issue matches, so nothing was exported{}", if remark.is_empty() { String::new() } else { format!("\n{remark}") }).into());
        }
        if direct.is_none() {
            self.check_place(path, &s.project.root)?;
        }
        let stem = path.file_stem().and_then(|name| name.to_str()).unwrap_or_default();
        let bundle = format!("{stem}-files");
        let bytes: u64 = issues.iter().flat_map(Issue::files).map(|file| file.size).sum();
        if self.has(With::Files) && bytes > MOST_BYTES {
            return Err(
                format!("the attachments have {}, and at most {} fit into one export. Narrow the filter", files::size(bytes), files::size(MOST_BYTES)).into()
            );
        }
        let mut left = LeftOut::default();
        let kept: Vec<_> = issues.iter().map(|issue| self.trimmed(issue, &mut left)).collect();
        let outside = outside(tracker, issues);
        let place =
            |issue: &Issue, file: &Attachment| self.has(With::Files).then(|| format!("{bundle}/{}/{}", tracker.name(issue.number), files::target(file)));
        let mut guarded = 0;
        let content = match kind {
            Kind::Json => self.json(tracker, &kept, &left, &outside, remark, place),
            Kind::Csv => csv(tracker, &kept, &mut guarded),
            Kind::Markdown => self.markdown(tracker, &kept, &left, &outside, remark, place),
            Kind::Page => {
                let mut remarks = vec![format!("Selected with {}", selection())];
                remarks.extend((!left.0.is_empty()).then(|| format!("Left out: {}.", left.text())));
                remarks.extend((!outside.is_empty()).then(|| format!("Not in this document: {}.", outside.join(", "))));
                remarks.extend((!remark.is_empty()).then(|| remark.to_owned()));
                let all = s.copy_all()?;
                page::Page { tracker, all: &all, issues: &kept, sprint, questions: self.has(With::Questions), history: self.has(With::History), remarks }
                    .write(place)
            }
        };
        if direct.is_some() {
            return Ok(content);
        }
        let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
        if !self.replace && path.exists() && !fs::read(path).is_ok_and(|there| there == content.as_bytes()) {
            return Err(format!("{to} exists already with another content. Choose another name, or replace an earlier export with --replace").into());
        }
        // First the attachments, so that no file refers to what could not be fetched.
        if self.has(With::Files) {
            let linked = |folder: &Path| fs::symlink_metadata(folder).is_ok_and(|known| !known.is_dir());
            let mut places = Vec::new();
            for issue in issues.iter().filter(|issue| issue.files().next().is_some()) {
                // A link would lead the contents out of the place that was checked.
                let place = folder.join(&bundle);
                if let Some(wrong) = [place.join(tracker.name(issue.number)), place].into_iter().find(|place| linked(place)) {
                    return Err(format!("{} is no folder, so nothing was exported", wrong.display()).into());
                }
                places.push((issue, folder.join(&bundle).join(tracker.name(issue.number))));
            }
            files::bundle(&*s.backend, &places)?;
        }
        if self.replace && path.exists() {
            let next = folder.join(format!(".{}.new", uuid::Uuid::new_v4().simple()));
            fs::write(&next, &content).and_then(|()| fs::rename(&next, path)).map_err(|why| {
                let _ = fs::remove_file(&next);
                format!("{to}: {why}")
            })?;
        } else {
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
            files::write(folder, name, content.as_bytes()).map_err(|why| format!("{why}. Choose another name, or replace an earlier export with --replace"))?;
        }
        let mut out = format!("{to}: {}, {}\n", super::count(issues.len(), "issue"), files::size(content.len() as u64));
        if self.has(With::Files) && bytes > 0 {
            out += &format!(
                "{}/: {}, {}\n",
                path.with_file_name(&bundle).display(),
                super::count(issues.iter().flat_map(Issue::files).count(), "file"),
                files::size(bytes)
            );
        }
        let mut old = Vec::new();
        strangers(&folder.join(&bundle), &mut old);
        if self.has(With::Files) {
            let own: BTreeSet<_> = issues
                .iter()
                .flat_map(|issue| issue.files().map(|file| folder.join(&bundle).join(tracker.name(issue.number)).join(files::target(file))))
                .collect();
            old.retain(|path| !own.contains(path));
        }
        if !old.is_empty() {
            old.sort();
            let names: Vec<_> = old.iter().take(10).map(|path| path.strip_prefix(".").unwrap_or(path).display().to_string()).collect();
            let more = if old.len() > names.len() { format!(" and {} more", old.len() - names.len()) } else { String::new() };
            out += &format!("not from this export, so delete them before you pass the folder on: {}{more}\n", names.join(", "));
        }
        if !left.0.is_empty() {
            let names: Vec<_> = left.0.keys().copied().collect();
            let how = if kind == Kind::Csv { "Only .html, .md and .json can take them".into() } else { format!("Add them with --with {}", names.join(",")) };
            out += &format!("left out: {}. {how}\n", left.text());
        }
        if !outside.is_empty() {
            const MOST: usize = 10;
            let more = if outside.len() > MOST { format!(" and {} more", outside.len() - MOST) } else { String::new() };
            out += &format!("refers to issues that are not in it: {}{more}\n", outside[..outside.len().min(MOST)].join(", "));
        }
        let links: usize = issues.iter().map(|issue| issue.links.len()).sum();
        if links > 0 {
            out += &format!("{}, whose targets are not in it\n", super::count(links, "link"));
        }
        if guarded > 0 {
            out += &format!("{} would start a formula in a spreadsheet and got a ' in front\n", super::count(guarded, "text"));
        }
        if !remark.is_empty() {
            out += &format!("{remark}\n");
        }
        Ok(out)
    }

    /// `trk` may run outside the sandbox of its agent. It must not write there what the agent could not.
    fn check_place(&self, path: &Path, root: &Path) -> Result<(), Exit> {
        if crate::project::agent().is_some() {
            let folder = path.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let folder = folder.canonicalize().map_err(|why| format!("{}: {why}", folder.display()))?;
            let root = root.canonicalize().map_err(|why| why.to_string())?;
            let inside = folder.strip_prefix(root).is_ok_and(|below| below.iter().all(|part| !part.as_encoded_bytes().starts_with(b".")));
            if !inside || path.file_name().is_some_and(|name| name.as_encoded_bytes().starts_with(b".")) {
                return Err(Exit::usage("an agent exports into the checkout, but not into hidden folders. Or print it: --export html, md, csv or json"));
            }
        }
        if self.replace && fs::symlink_metadata(path).is_ok() {
            let known = fs::read_to_string(path).is_ok_and(|text| {
                text.starts_with(MARK)
                    || text.starts_with(page::START)
                    || text.starts_with(&format!("{{\n  \"format\": \"{FORMAT}\""))
                    || text.starts_with(&COLUMNS.join(","))
            });
            if !known || path.is_symlink() {
                return Err(format!("{} is no earlier export, so it is not replaced", path.display()).into());
            }
        }
        Ok(())
    }

    fn trimmed(&self, issue: &Issue, left: &mut LeftOut) -> Issue {
        let mut issue = issue.clone();
        if !self.has(With::Comments) {
            left.add("comments", issue.said().len());
            issue.comments.clear();
        }
        if !self.has(With::Questions) {
            left.add("questions", issue.questions().len());
        }
        if !self.has(With::Notes) {
            let progress = &issue.progress;
            left.add("notes", progress.notes.len() + progress.plan.len() + usize::from(!progress.next.is_empty()));
            issue.progress = Default::default();
        }
        if !self.has(With::History) {
            left.add("history", issue.history.len());
        }
        if !self.has(With::Files) {
            left.add("files", issue.files().count());
        }
        issue
    }

    fn json(
        &self,
        tracker: &Tracker,
        issues: &[Issue],
        left: &LeftOut,
        outside: &[String],
        remark: &str,
        place: impl Fn(&Issue, &Attachment) -> Option<String>,
    ) -> String {
        let mut fields = FIELDS.to_owned();
        for (what, field) in [(With::Comments, "comments"), (With::Questions, "questions"), (With::Notes, "progress"), (With::History, "history")] {
            if self.has(what) {
                fields += &format!(",{field}");
            }
        }
        let empty = |value: &Value| value.is_null() || value == &json!([]) || value == &json!("") || value == &json!({});
        let row = |issue: &Issue| {
            let Value::Object(mut row) = show::json(tracker, issue, &fields) else { unreachable!("an issue is an object") };
            for field in ["parent", "duplicate_of"] {
                if let Some(number) = row[field].as_u64() {
                    row.insert(field.into(), tracker.name(number).into());
                }
            }
            for field in ["blocked_by", "related"] {
                let names: Vec<_> = row[field].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|n| tracker.name(n)).collect();
                row.insert(field.into(), names.into());
            }
            row.insert("priority".into(), show::priority_name(issue).into());
            row.insert("category".into(), json!(tracker.state(&issue.state).map(|state| state.category)));
            for (file, value) in issue.files().zip(row["attachments"].as_array_mut().into_iter().flatten()) {
                value["included"] = json!(self.has(With::Files));
                if let Some(place) = place(issue, file) {
                    value["path"] = place.into();
                }
            }
            row.retain(|_, value| !empty(value));
            Value::Object(row)
        };
        let milestones: Map<String, Value> = tracker
            .milestones
            .iter()
            .filter(|milestone| issues.iter().any(|issue| issue.milestone == Some(milestone.number)))
            .map(|milestone| (milestone.name(), milestone.title.clone().into()))
            .collect();
        // The order is written by hand, because `format` comes first.
        let parts = [
            ("format", json!(FORMAT)),
            ("tracker", json!(tracker.key)),
            ("selection", json!(selection())),
            ("count", json!(issues.len())),
            ("newest_change", json!(issues.iter().map(|issue| issue.updated).max())),
            ("left_out", json!(left.0)),
            ("not_selected", json!(remark)),
            ("outside", json!(outside)),
            ("milestones", Value::Object(milestones)),
            ("issues", issues.iter().map(row).collect()),
        ];
        let pretty = |value: &Value| serde_json::to_string_pretty(value).expect("only texts and numbers").replace('\n', "\n  ");
        let lines: Vec<_> = parts.iter().filter(|(_, value)| !empty(value)).map(|(name, value)| format!("  \"{name}\": {}", pretty(value))).collect();
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }

    fn markdown(
        &self,
        tracker: &Tracker,
        issues: &[Issue],
        left: &LeftOut,
        outside: &[String],
        remark: &str,
        place: impl Fn(&Issue, &Attachment) -> Option<String>,
    ) -> String {
        let newest = issues.iter().map(|issue| issue.updated).max().map(|at| show::Zone::Utc.moment(at)).unwrap_or_default();
        let mut out = format!("{MARK}\n\n");
        if issues.len() > 1 {
            out += &format!("# {} of {}\n\n{}\n", super::count(issues.len(), "issue"), markdown::inline(&tracker.key), markdown::list(tracker, issues));
        }
        for issue in issues {
            let mut shown = issue.clone();
            for file in shown.attachments.iter_mut().filter(|file| file.removed.is_none()) {
                file.name = match place(issue, file) {
                    Some(place) => format!("{} ({place})", file.name),
                    None => format!("{} (not included)", file.name),
                };
            }
            let children: Vec<_> = issues.iter().filter(|other| other.parent == Some(issue.number)).cloned().collect();
            let text = markdown::issue(tracker, &shown, &children, self.has(With::History), self.has(With::Questions), |n| {
                issues.iter().find(|other| other.number == n).cloned()
            });
            out += &format!("{text}\n");
        }
        out += &format!("---\n\nFrom {}, last changed {newest}. Times are UTC.\n", markdown::code(&selection()));
        if !left.0.is_empty() {
            out += &format!("\nLeft out: {}.\n", left.text());
        }
        if !outside.is_empty() {
            out += &format!("\nNot in this document: {}.\n", outside.join(", "));
        }
        if !remark.is_empty() {
            out += &format!("\n{}\n", markdown::inline(remark));
        }
        out
    }
}

/// Issues that the selected ones name. Only their names, because their content was not selected.
/// The files below a folder that an export has written, without following links.
fn strangers(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) { strangers(&entry.path(), found) } else { found.push(entry.path()) }
    }
}

fn outside(tracker: &Tracker, issues: &[Issue]) -> Vec<String> {
    let named = |issue: &Issue| {
        let single = [issue.parent, issue.duplicate_of].into_iter().flatten();
        single.chain(issue.blocked_by.iter().copied()).chain(issue.related.iter().copied()).collect::<Vec<_>>()
    };
    let mut found: Vec<u64> = issues.iter().flat_map(named).filter(|n| !issues.iter().any(|issue| issue.number == *n)).collect();
    found.sort_unstable();
    found.dedup();
    found.into_iter().map(|n| tracker.name(n)).collect()
}

/// RFC 4180. A text that a spreadsheet would calculate gets an apostrophe, because anybody could have written it.
fn csv(tracker: &Tracker, issues: &[Issue], guarded: &mut usize) -> String {
    let mut cell = |text: String| {
        let risky = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
        *guarded += usize::from(risky);
        let text = if risky { format!("'{text}") } else { text };
        if text.contains([',', '"', '\n', '\r']) || text.trim() != text { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
    };
    let names = |numbers: &mut dyn Iterator<Item = u64>| numbers.map(|n| tracker.name(n)).collect::<Vec<_>>().join(", ");
    let time = |at: Option<crate::rules::Time>| at.map(|at| at.to_string()).unwrap_or_default();
    let mut out = COLUMNS.join(",") + "\r\n";
    for issue in issues {
        let point = |point: &crate::rules::Item| format!("[{}] {}", if point.done { 'x' } else { ' ' }, point.text.replace('\n', " "));
        let row = [
            tracker.name(issue.number),
            issue.title.clone(),
            tracker.state_name(&issue.state).to_owned(),
            tracker.state(&issue.state).map(|state| json!(state.category).as_str().unwrap_or_default().to_owned()).unwrap_or_default(),
            show::priority_name(issue).to_owned(),
            issue.estimate.map(|n| tracker.planning.show(n)).unwrap_or_default(),
            issue.due.clone().unwrap_or_default(),
            issue.lead.clone().unwrap_or_default(),
            issue.assignee.clone().unwrap_or_default(),
            tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", "),
            show::milestone(tracker, issue).unwrap_or_default(),
            show::sprint(tracker, issue).unwrap_or_default(),
            names(&mut issue.parent.into_iter()),
            names(&mut issue.blocked_by.iter().copied()),
            names(&mut issue.related.iter().copied()),
            names(&mut issue.duplicate_of.into_iter()),
            issue.links.iter().map(Link::text).collect::<Vec<_>>().join("\n"),
            issue.files().map(|file| format!("{} {}", file.id, file.name)).collect::<Vec<_>>().join("\n"),
            issue.criteria.iter().map(point).collect::<Vec<_>>().join("\n"),
            time(Some(issue.created)),
            time(Some(issue.updated)),
            time(issue.started),
            time(issue.completed),
            time(issue.canceled),
            issue.description.clone(),
        ];
        out += &(row.into_iter().map(&mut cell).collect::<Vec<_>>().join(",") + "\r\n");
    }
    out
}

/// The backlog that a list leaves out unless it is asked for.
pub(super) fn hidden(tracker: &Tracker, count: usize) -> String {
    if count == 0 { String::new() } else { format!("{count} more in {} were not selected: --state backlog", tracker.state_name(state::BACKLOG)) }
}
