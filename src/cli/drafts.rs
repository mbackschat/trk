//! `trk draft` and `trk new --draft`, `docs/specs/drafts.md`.
use super::{Exit, bulk, count, document::Document, edit, issues, reading, session::Session, text};
use crate::{
    rules::Plan,
    tracker::{Draft, Drafts},
};
use clap::Args;
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, fs, path::PathBuf};

pub type Row = Map<String, Value>;

/// Below this, sending a refused text again costs less than speaking about it.
const LONG: usize = 300;
const PUBLISHED: &str = "published";

#[derive(Args)]
#[command(
    after_help = "Examples:\n  trk new \"Receipts\" --description - --draft\n  trk draft D1 --label api --publish\n  trk show 5 --as-plan --tree | trk draft --from -"
)]
pub struct Drafting {
    /// D1, D2 and so on. Without it, list all or make a new one
    id: Option<String>,
    /// Its new title
    #[arg(long)]
    title: Option<String>,
    #[command(flatten)]
    fields: issues::Fields,
    /// Take the content from a plan for trk create-many. - reads standard input
    #[arg(long, value_name = "FILE")]
    from: Option<String>,
    /// Open it as a text in $VISUAL or $EDITOR
    #[arg(long, conflicts_with_all = ["check", "publish", "comment_on", "discard"])]
    edit: bool,
    /// Open it in this program instead
    #[arg(long, value_name = "COMMAND", conflicts_with_all = ["check", "publish", "comment_on", "discard"])]
    editor: Option<String>,
    /// Say what stands in the way of publishing it. Stores nothing
    #[arg(long, conflicts_with_all = ["publish", "comment_on", "discard", "restore"])]
    check: bool,
    /// Create its issues. Only then others see them, and repeating it creates nothing twice
    #[arg(long, conflicts_with_all = ["comment_on", "discard", "restore"])]
    publish: bool,
    /// Keep the draft, to publish another copy later
    #[arg(long, requires = "publish")]
    keep: bool,
    /// Add its text to this issue as a comment instead
    #[arg(long, value_name = "ID", conflicts_with_all = ["discard", "restore"])]
    comment_on: Option<String>,
    /// Put it away. It can be restored for 30 days
    #[arg(long, conflicts_with = "restore")]
    discard: bool,
    /// Bring back one that was published or discarded
    #[arg(long)]
    restore: bool,
    /// List also those published or discarded in the last 30 days
    #[arg(long, conflicts_with = "id")]
    all: bool,
    /// As a plan that trk draft --from and trk create-many read
    #[arg(long)]
    json: bool,
}

fn store(s: &Session) -> Drafts {
    Drafts::at(&s.folder, &s.context.member)
}

fn fresh(s: &Session, issues: Vec<Row>) -> Draft {
    Draft { member: s.context.member.clone(), by: s.context.by(), changed: s.context.now, request: Draft::new_request(), issues, ..Draft::default() }
}

/// Saves a new one and says where it is.
pub fn save(s: &Session, row: Row) -> Result<String, Exit> {
    let mut draft = fresh(s, vec![row]);
    store(s).save(&mut draft)?;
    Ok(format!("{0} saved, only for you on this computer. Publish it with trk draft {0} --publish\n", draft.name()))
}

/// Keeps a long text that was refused, so that it need not be sent again. The hint for the reply, if there is one.
pub fn keep_refused(s: &Session, row: Row) -> Option<String> {
    let size: usize = [row.get("description"), row.get("criteria")].into_iter().flatten().map(|value| value.to_string().len()).sum();
    if size < LONG {
        return None;
    }
    let drafts = store(s);
    let mut draft = Draft { refused: true, ..fresh(s, vec![row]) };
    // The same text with another mistake replaces it.
    draft.number = refused(&drafts, &draft.issues[0]).first().copied().unwrap_or_default();
    let held = if draft.number == 0 { None } else { drafts.hold(draft.number).ok()? };
    // Looked at again now that nobody else can change it.
    if held.is_none() || !refused(&drafts, &draft.issues[0]).contains(&draft.number) {
        draft.number = 0;
    }
    drafts.save(&mut draft).ok()?;
    Some(format!("The text is kept as {0}. Correct it without sending it again, for example: trk draft {0} --label NAME --publish", draft.name()))
}

/// With the same title and description. Another text under the same title is another one.
fn refused(drafts: &Drafts, row: &Row) -> Vec<u64> {
    let same = |draft: &Draft| ["title", "description"].iter().all(|field| draft.issues[0].get(*field) == row.get(*field));
    let all = drafts.list().unwrap_or_default();
    all.into_iter().filter(|draft| draft.refused && draft.ended.is_none() && draft.issues.len() == 1 && same(draft)).map(|draft| draft.number).collect()
}

/// The text has arrived after all.
pub fn forget_refused(s: &Session, row: &Row) {
    let drafts = store(s);
    for number in refused(&drafts, row) {
        // One that is open in an editor is somebody's text again.
        if let Ok(Some(_held)) = drafts.hold(number)
            && refused(&drafts, row).contains(&number)
        {
            drafts.remove(number);
        }
    }
}

/// What `trk mine` says about them.
pub fn hint(s: &Session) -> String {
    let open = store(s).list().unwrap_or_default().iter().filter(|draft| draft.ended.is_none()).count();
    if open == 0 { String::new() } else { format!("{} that only you see: trk draft\n", count(open, "draft")) }
}

impl Drafting {
    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let drafts = store(&s);
        drafts.tidy(s.context.now)?;
        let mut changes = self.fields.row(&s.context.member)?;
        changes.extend(self.title.map(|title| ("title".to_owned(), title.into())));
        let edits = self.edit || self.editor.is_some();
        let Some(id) = &self.id else {
            if self.check || self.publish || self.comment_on.is_some() || self.discard || self.restore {
                return Err(Exit::usage("name the draft, such as D1. See trk draft"));
            }
            if self.from.is_none() && changes.is_empty() && !edits {
                return list(&drafts, self.all, self.json);
            }
            let mut draft = fresh(&s, vec![Row::new()]);
            if let Some(file) = &self.from {
                replace(&mut draft, file)?;
            }
            merge(&mut draft, changes)?;
            if edits {
                return by_hand(&drafts, &mut draft, self.editor);
            }
            drafts.save(&mut draft)?;
            return Ok(line(&draft));
        };
        let mut draft = drafts.find(id)?;
        let fields = self.from.is_some() || !changes.is_empty();
        let changed = fields || edits;
        // Until the end of this command nobody else changes or publishes it, and nobody publishes what is half written.
        let held = drafts.hold(draft.number)?;
        if held.is_some() {
            draft = drafts.find(id)?;
        } else if changed || self.publish || self.check || self.discard || self.restore || self.comment_on.is_some() {
            return Err(format!("{} is open in an editor or being changed. Close it there first. Nothing was done", draft.name()).into());
        }
        if self.restore {
            if draft.ended.take().is_none() {
                return Err(format!("{} is still there", draft.name()).into());
            }
            // What was published stays. This is a further one.
            draft.request = Draft::new_request();
            drafts.save(&mut draft)?;
            return Ok(line(&draft));
        }
        // A publication whose reply was lost can be repeated, but nothing else is done with it any more.
        if let Some((_, became)) = draft.ended.clone().filter(|(_, became)| {
            let again = self.publish && !self.keep && became.starts_with(PUBLISHED);
            changed || self.discard || self.comment_on.is_some() || self.check || self.publish && !again
        }) {
            return Err(format!("{0} is {became}. trk draft {0} --restore makes a draft of it again", draft.name()).into());
        }
        // What was written in the editor counts, also if the editor went on after its command had ended. An editor that opens it again can
        // correct mistakes in it, but only as long as nothing else changes the draft underneath.
        if held.is_some() && draft.ended.is_none() && (fields || !edits) {
            take_over(&drafts, &mut draft)?;
        }
        if let Some(file) = &self.from {
            replace(&mut draft, file)?;
        }
        merge(&mut draft, changes)?;
        if changed {
            (draft.changed, draft.refused) = (s.context.now, false);
            drafts.save(&mut draft)?;
        }
        if edits {
            return by_hand(&drafts, &mut draft, self.editor);
        }
        if self.discard {
            draft.ended = Some((s.context.now, "discarded".into()));
            drafts.save(&mut draft)?;
            return Ok(format!("{} discarded\n", draft.name()));
        }
        if let Some(issue) = &self.comment_on {
            let said = issues::remark(issue, words(&draft)?)?;
            draft.ended = Some((s.context.now, format!("a comment on {}", s.issue_name(s.number(issue)?))));
            drafts.save(&mut draft)?;
            return Ok(said);
        }
        if self.check || self.publish {
            let (reply, names) = bulk::submit(&mut s, &Plan::read(&plan(&draft))?, self.check, true, None)
                .map_err(|exit| Exit { reason: format!("{}\n{} is unchanged and yours", exit.reason.trim_end(), draft.name()), ..exit })?;
            if self.publish {
                draft.changed = s.context.now;
                if self.keep {
                    draft.request = Draft::new_request();
                    draft.copy = Some(names.join(", "));
                } else {
                    draft.ended = Some((s.context.now, format!("{PUBLISHED} as {}", names.join(", "))));
                }
                drafts.save(&mut draft)?;
            }
            return Ok(reply);
        }
        if self.json {
            return Ok(plan(&draft) + "\n");
        }
        if let Some(reader) = reading::Reader::here().filter(|_| !changed && draft.issues.len() == 1) {
            return Ok(for_a_person(&reader, &draft));
        }
        Ok(if changed { line(&draft) } else { line(&draft) + &shown(&draft) })
    }
}

fn list(drafts: &Drafts, all: bool, json: bool) -> Result<String, Exit> {
    let found: Vec<_> = drafts.list()?.into_iter().filter(|draft| all || draft.ended.is_none()).collect();
    if json {
        let row = |draft: &Draft| json!({"draft": draft.name(), "title": draft.title(), "issues": draft.issues.len(), "changed": draft.changed, "ended": draft.ended.as_ref().map(|(_, became)| became)});
        return Ok(json!(found.iter().map(row).collect::<Vec<_>>()).to_string());
    }
    if found.is_empty() {
        return Ok("no drafts. trk new \"title\" --draft saves one that only you see\n".into());
    }
    Ok(found.iter().map(line).collect())
}

fn line(draft: &Draft) -> String {
    let mut out = format!("{} {}", draft.name(), &draft.changed.to_string()[..10]);
    out.extend(draft.ended.iter().map(|(_, became)| format!(" {became}")));
    out.extend(draft.copy.iter().filter(|_| draft.ended.is_none()).map(|names| format!(" last copy {names}")));
    out += &format!("  {}", if draft.title().is_empty() { "without a title" } else { draft.title() });
    if draft.issues.len() > 1 {
        out += &format!(" ({} issues)", draft.issues.len());
    }
    out + "\n"
}

/// What `trk create-many` gets. The name of the draft tells which issue came from it.
fn plan(draft: &Draft) -> String {
    let mut issues = draft.issues.clone();
    if let [only] = issues.as_mut_slice() {
        only.entry("ref").or_insert_with(|| draft.name().into());
    }
    serde_json::to_string_pretty(&json!({"request": draft.request, "issues": issues})).expect("only texts and numbers")
}

fn replace(draft: &mut Draft, file: &str) -> Result<(), Exit> {
    let content = if file == "-" { text(Some("-".into()), None)? } else { text(None, Some(file.into()))? }.unwrap_or_default();
    // It has to be a plan, but may still have mistakes in it.
    let plan = Plan::read(&content)?;
    let mut value: Value = serde_json::from_str(&content).map_err(|why| why.to_string())?;
    if !plan.request.trim().is_empty() {
        draft.request = plan.request;
    }
    draft.issues = serde_json::from_value(value["issues"].take()).map_err(|why| why.to_string())?;
    Ok(())
}

/// Points are added, because each is a text of its own. Everything else is replaced, so that one option corrects what was refused.
fn merge(draft: &mut Draft, changes: Row) -> Result<(), Exit> {
    if changes.is_empty() {
        return Ok(());
    }
    let several = draft.issues.len();
    let [row] = draft.issues.as_mut_slice() else {
        return Err(Exit::usage(format!("{} has {several} issues. Change it as a plan: trk draft {0} --json, then --from FILE", draft.name())));
    };
    for (field, value) in changes {
        match (row.get_mut(&field).and_then(Value::as_array_mut), value) {
            (_, Value::Array(new)) if matches!(new.as_slice(), [only] if only == "none") => drop(row.remove(&field)),
            (Some(known), Value::Array(new)) if field == "criteria" => {
                for item in new {
                    if !known.contains(&item) {
                        known.push(item);
                    }
                }
            }
            (_, value) => drop(row.insert(field, value)),
        }
    }
    Ok(())
}

/// The fields of the text for the editor, with the names they have in a plan.
const NAMES: [(&str, &str); 11] = [
    ("title", "title"),
    ("state", "state"),
    ("priority", "priority"),
    ("estimate", "estimate"),
    ("due", "due"),
    ("assignee", "assignee"),
    ("labels", "labels"),
    ("milestone", "milestone"),
    ("part of", "parent"),
    ("blocked by", "blocked_by"),
    ("related to", "related"),
];

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(list) => list.iter().map(plain).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

fn document(row: &Row) -> Document {
    let fields: BTreeMap<_, _> = NAMES.iter().map(|(name, field)| (*name, row.get(*field).map(plain).unwrap_or_default())).collect();
    let known = |field: &str| NAMES.iter().any(|(_, name)| *name == field) || ["ref", "description", "criteria"].contains(&field);
    let others = row.iter().filter(|(field, _)| !known(field)).map(|(field, value)| format!("also {field}: {}", plain(value)));
    let points = row.get("criteria").and_then(Value::as_array).into_iter().flatten().map(plain).collect();
    Document::draft(fields, row.get("description").map(plain).unwrap_or_default(), points, others.collect())
}

fn from_document(row: &mut Row, document: &Document) {
    for (name, field) in NAMES {
        let Some(value) = document.field(name) else { continue };
        let list = ["labels", "blocked_by", "related"].contains(&field);
        let items: Vec<Value> = value.split(',').map(str::trim).filter(|item| !item.is_empty()).map(Value::from).collect();
        match (value.is_empty(), list) {
            (true, _) => drop(row.remove(field)),
            (false, true) => drop(row.insert(field.into(), items.into())),
            (false, false) => drop(row.insert(field.into(), value.into())),
        }
    }
    let (description, points) = document.texts();
    row.insert("description".into(), description.into());
    row.insert("criteria".into(), points.into());
    row.retain(|field, value| !["description", "criteria"].contains(&field.as_str()) || *value != json!("") && *value != json!([]));
}

fn shown(draft: &Draft) -> String {
    let [only] = draft.issues.as_slice() else { return plan(draft) + "\n" };
    let text = document(only).render();
    // Only an editor needs the empty fields and the instructions.
    let head = text.split_inclusive('\n').skip(1).take_while(|line| *line != "---\n");
    let head: String = head.filter(|line| !line.ends_with(":\n") && !line.starts_with("# Save ")).collect();
    let body = text.splitn(3, "---\n").nth(2).unwrap_or_default();
    format!("{}{body}", head.replace("\n# ", "\n"))
}

/// The same as [`shown`] with a heading for each part.
fn for_a_person(reader: &reading::Reader, draft: &Draft) -> String {
    let Some(row) = draft.issues.first() else { return line(draft) };
    let apart = ["ref", "title", "description", "criteria"];
    let mut facts: Vec<_> = row.iter().filter(|(name, _)| !apart.contains(&name.as_str())).map(|(name, value)| (name.as_str(), plain(value))).collect();
    let saved = draft.changed.to_string()[..10].to_owned();
    facts.push(("Saved", draft.ended.as_ref().map_or(saved.clone(), |(_, became)| format!("{saved}, {became}"))));
    let points = row.get("criteria").and_then(Value::as_array).into_iter().flatten().map(|point| (String::new(), plain(point))).collect();
    let title = format!("{}  {}", draft.name(), if draft.title().is_empty() { "without a title" } else { draft.title() });
    reader.plan(&title, &facts, ("Description", &row.get("description").map(plain).unwrap_or_default()), &[("Done when", points)])
}

fn words(draft: &Draft) -> Result<String, Exit> {
    let [row] = draft.issues.as_slice() else { return Err(Exit::usage("a comment can take the text of one issue, and this draft has several")) };
    let points: String = row.get("criteria").and_then(Value::as_array).into_iter().flatten().map(|point| format!("- {}\n", plain(point))).collect();
    let parts = [plain(row.get("title").unwrap_or(&json!(""))), row.get("description").map(plain).unwrap_or_default(), points];
    Ok(parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n"))
}

/// The text stays beside the draft until it could be read, also if the editor or the computer stops.
fn by_hand(drafts: &Drafts, draft: &mut Draft, editor: Option<String>) -> Result<String, Exit> {
    if !edit::is_person(editor.as_ref()) {
        return Err(Exit::usage(
            "an editor needs a person at a terminal. Change single fields with options such as --title, or everything with --json and --from",
        ));
    }
    if draft.issues.len() > 1 {
        return Err(Exit::usage(format!("{} has several issues. Change it as a plan: trk draft {0} --json, then --from FILE", draft.name())));
    }
    let mut _held = None;
    if draft.number == 0 {
        drafts.save(draft)?;
        _held = drafts.hold(draft.number)?;
    }
    let path: PathBuf = drafts.text(draft.number);
    let before = document(&draft.issues[0]).render();
    // An earlier text that could not be read goes on.
    if !path.exists() {
        drafts.write_text(draft.number, &before)?;
    }
    let again = |why: String| Exit::usage(format!("{why}\nYour text is kept: trk draft {} --edit opens it again", draft.name()));
    edit::launch(&editor.unwrap_or_else(crate::project::editor), &path).map_err(&again)?;
    if fs::read_to_string(&path).is_ok_and(|now| now == before) {
        // The window may still be open. Whatever is saved there later is a new file, which the next command finds.
        let _ = fs::remove_file(&path);
        return Ok(format!("{} not changed. If the editor is still open, save there and go on with trk draft {0}\n", draft.name()));
    }
    take_over(drafts, draft)?;
    if draft.issues[0].is_empty() {
        drafts.remove(draft.number);
        return Ok("nothing was written, so there is no draft\n".into());
    }
    Ok(line(draft))
}

fn take_over(drafts: &Drafts, draft: &mut Draft) -> Result<(), Exit> {
    let path = drafts.text(draft.number);
    let Ok(text) = fs::read_to_string(&path) else { return Ok(()) };
    let again = |why: String| Exit::usage(format!("{why}\nYour text is kept: trk draft {} --edit opens it again", draft.name()));
    let document = Document::parse(&text).map_err(again)?;
    from_document(&mut draft.issues[0], &document);
    draft.refused = false;
    drafts.save(draft)?;
    let _ = fs::remove_file(&path);
    Ok(())
}
