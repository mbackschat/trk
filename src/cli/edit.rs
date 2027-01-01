//! `trk edit`: changes the texts of an issue without sending all of them, `docs/specs/cli.md#editing-by-hand`.

use super::{Exit, document::Document, issues, session::Session, text};
use crate::{
    project,
    rules::{self, Description, Issue, Item, Time},
    tracker::{Attempt, DraftRecovery},
};
use clap::Args;
use serde_json::json;
use std::{
    fs::{self, File},
    io::{ErrorKind, IsTerminal},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

/// No person reads and closes a text in this time.
const AT_ONCE: Duration = Duration::from_secs(2);

#[derive(Args)]
pub struct Edit {
    /// The issue, for example 17
    pub(super) id: String,
    /// The passage of the description to replace. It must be unique
    #[arg(long, value_name = "TEXT", requires = "new", allow_hyphen_values = true)]
    old: Option<String>,
    /// What to put there. - reads standard input
    #[arg(long, value_name = "TEXT", requires = "old", allow_hyphen_values = true)]
    new: Option<String>,
    /// Bring back an earlier description, see trk show ID --versions
    #[arg(long, value_name = "NUMBER", conflicts_with = "old")]
    restore: Option<usize>,
    /// Open the issue in this program instead of $VISUAL or $EDITOR
    #[arg(long, value_name = "COMMAND", conflicts_with_all = ["old", "restore"])]
    editor: Option<String>,
    /// Forget a text that was kept because it could not be stored
    #[arg(long, conflicts_with_all = ["old", "restore"])]
    discard: bool,
}

impl Edit {}

impl Edit {
    /// The whole issue in the editor of the person.
    pub(super) fn by_hand(number: u64) -> Self {
        Self { id: number.to_string(), old: None, new: None, editor: None, discard: false, restore: None }
    }
}

pub fn edit(args: Edit) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let number = s.number(&args.id)?;
    if let Some(old) = args.old {
        if old.is_empty() {
            return Err(Exit::usage("the passage to replace is empty"));
        }
        let piped = args.new.as_deref() == Some("-");
        let mut new = text(args.new, None)?.unwrap_or_default();
        // Commands end their output with a line break that nobody means.
        if piped && !old.ends_with('\n') && new.ends_with('\n') {
            new.pop();
        }
        return store(&mut s, number, &rules::Edit { passage: Some((old, new)), ..rules::Edit::default() }, &["description"])
            .map(|(out, attempt)| super::reply(&out, attempt));
    }
    if args.restore.is_some() {
        return store(&mut s, number, &rules::Edit { restore: args.restore, ..rules::Edit::default() }, &["description"])
            .map(|(out, attempt)| super::reply(&out, attempt));
    }
    by_hand(&mut s, number, args.editor, args.discard)
}

fn store(s: &mut Session, number: u64, edit: &rules::Edit, what: &[&str]) -> Result<(String, Attempt), Exit> {
    let (name, told) = (s.issue_name(number), s.last_told(number)?.description);
    let known = s.known(number)?.map(|i| i.description);
    let words = super::intent::edit(number, edit, &s.context.by());
    let (issue, attempt) = s.once(number, &words, |copy, context| rules::edit(copy, context, number, edit), |_| format!("{name} changed"))?;
    let Some(issue) = issue else { return Ok((issues::stored_reply(s, &[number], &attempt)?, attempt)) };
    // Whoever knew the text before knows it now, unless somebody else has changed it too. That shows when both are compared.
    if told.is_some() && told == known {
        let expected = edit.passage.as_ref().zip(told).map(|((old, new), told)| told.replacen(old, new, 1));
        if edit.description.is_some() || expected.as_deref().map(str::trim_end) == Some(&issue.description) {
            s.has_read(number, &issue.description)?;
        }
    }
    Ok((format!("{name} changed: {}\n{}", what.join(", "), issues::new_line(s, &issue, edit.changes_labels())?), attempt))
}

/// The text being edited and the issue it began with. Both stay until the text is stored.
struct Draft {
    text: PathBuf,
    start: PathBuf,
    refresh: PathBuf,
    author: String,
    /// Held while the editor is open. The system releases it when its holder dies.
    _lock: File,
}

impl Draft {
    fn of(s: &Session, number: u64) -> Result<Self, Exit> {
        let folder = s.folder.join("drafts");
        fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        // Editors show the file name, so it says which issue this is.
        let name = s.issue_name(number);
        let (text, lock) = (folder.join(format!("{name}.md")), folder.join(format!("{name}.lock")));
        let lock = File::options().create(true).truncate(false).write(true).open(&lock).map_err(|e| format!("{}: {e}", lock.display()))?;
        if lock.try_lock().is_err() {
            return Err(format!("{name} is open in another trk edit in this clone. Close that editor first").into());
        }
        Ok(Self { text, start: folder.join(format!("{name}.json")), refresh: folder.join(format!("{name}.refresh")), author: s.context.by(), _lock: lock })
    }

    fn kept(&self, stored: &Issue) -> Result<Option<(String, Issue)>, Exit> {
        let invalid = || Exit::from(format!("incomplete or invalid draft at {}. Recover the text before using --discard", self.text.display()));
        // A refresh in progress owns the complete merged pair. The two editor files may still be from different revisions.
        let (text, author, start): (String, String, Issue) = if let Some(pair) = read(&self.refresh)? {
            serde_json::from_str(&pair).map_err(|_| invalid())?
        } else {
            match (read(&self.text)?, read(&self.start)?) {
                (None, None) => return Ok(None),
                (Some(text), Some(base)) => {
                    // The preceding editor saved only the original issue, without a member.
                    let (author, start) = if base.trim_start().starts_with('{') {
                        (self.author.clone(), serde_json::from_str(&base).map_err(|_| invalid())?)
                    } else {
                        serde_json::from_str(&base).map_err(|_| invalid())?
                    };
                    (text, author, start)
                }
                _ => return Err(invalid()),
            }
        };
        if author != self.author {
            return Err(format!("this draft belongs to {author}. Ask the original author to finish it in this clone").into());
        }
        if stored.id != start.id || stored.number != start.number {
            return Err(invalid());
        }
        Ok(Some((text, start)))
    }

    fn keep(&self, text: &str, start: &Issue) -> Result<(), Exit> {
        let write = |path: &Path, content: &str| fs::write(path, content).map_err(|e| Exit::from(format!("{}: {e}", path.display())));
        let temp = self.refresh.with_extension("next");
        write(&temp, &json!([text, self.author, start]).to_string())?;
        fs::rename(&temp, &self.refresh)?;
        write(&self.start, &json!([self.author, start]).to_string())?;
        write(&self.text, text)?;
        fs::remove_file(&self.refresh)?;
        Ok(())
    }

    fn forget(&self) -> Result<(), Exit> {
        for path in [&self.text, &self.start, &self.refresh, &self.refresh.with_extension("next")] {
            match fs::remove_file(path) {
                Ok(()) => (),
                Err(e) if e.kind() == ErrorKind::NotFound => (),
                Err(e) => return Err(format!("cannot retire draft {}: {e}", path.display()).into()),
            }
        }
        Ok(())
    }

    fn publish(&self, s: &mut Session, number: u64, edit: &rules::Edit, what: &[&str]) -> Result<String, Exit> {
        let (out, attempt) = store(s, number, edit, what)?;
        self.deliver(&out, attempt)
    }

    fn deliver(&self, out: &str, attempt: Attempt) -> Result<String, Exit> {
        // Losing the reply must leave both the old base and the command ID recoverable. Retire the draft before its marker.
        if super::write_reply(out, 0) == Some(true) {
            self.forget()?;
            attempt.done();
        }
        Ok(String::new())
    }
}

fn read(path: &Path) -> Result<Option<String>, Exit> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}. To forget that text: trk edit with --discard", path.display()).into()),
    }
}

/// `--editor` runs any program. An agent may be allowed to run trk outside its sandbox, and must not get out with everything else.
pub fn is_person(editor: Option<&String>) -> bool {
    project::agent().is_none() && (editor.is_some() || std::io::stdin().is_terminal() && std::io::stdout().is_terminal())
}

/// A day that a person types begins at their midnight, as they read all times. For an agent or a pipe it is a day in UTC, which the rules know.
pub fn typed_day(text: &str) -> Option<Time> {
    is_person(None).then(|| Time::local_day(text)).flatten()
}

/// Opens the text and waits. Editors come with options, so a shell takes the command apart, as git does it.
pub fn launch(editor: &str, path: &Path) -> Result<(), String> {
    match Command::new("sh").arg("-c").arg(format!("{editor} \"$@\"")).arg(editor).arg(path).status() {
        Ok(status) if status.success() => Ok(()),
        failed => Err(format!("the editor \"{editor}\" failed: {}", failed.map_or_else(|e| e.to_string(), |status| status.to_string()))),
    }
}

fn by_hand(s: &mut Session, number: u64, editor: Option<String>, discard: bool) -> Result<String, Exit> {
    let name = s.issue_name(number);
    if !is_person(editor.as_ref()) {
        return Err(Exit::usage(format!(
            "an editor needs a person at a terminal. Use trk edit {name} --old \"passage\" --new \"replacement\" for the description, and trk set {name} for everything else"
        )));
    }
    let age = s.refresh(Duration::ZERO)?;
    let (tracker, stored) = (s.tracker()?, s.issue(number)?);
    let draft = Draft::of(s, number)?;
    if discard {
        draft.forget()?;
    }
    let kept = draft.kept(&stored)?;
    if kept.is_some() && !age.is_empty() {
        return Err(Exit::unreachable(format!("cannot verify this draft. Retry the same command when connected. {}", age.trim())));
    }
    let mut pending = false;
    if let Some((text, start)) = &kept
        && let Ok(mine) = Document::parse(text)
        && let Ok((edit, what)) = changes(s, &mine, &Document::of(&tracker, start), start, false)
        && !what.is_empty()
    {
        let key = super::intent::edit(number, &edit, &s.context.by());
        match key.recover_draft(&s.folder, &s.name, &*s.backend, &mut s.copy)? {
            DraftRecovery::Stored(attempt) => return draft.deliver(&issues::stored_reply(s, &[number], &attempt)?, attempt),
            DraftRecovery::Pending => pending = true,
            DraftRecovery::Unsent => (),
        }
    }
    let (opened, start) = match &kept {
        // Preserve the submitted input and key through reopening. The original can land while the editor is open.
        Some(pair) if pending => pair.clone(),
        // What was changed before is repeated on the state of now. A text with mistakes stays as it is until they are corrected.
        Some((text, start)) => match Document::parse(text) {
            Ok(mine) => (mine.onto(&tracker, &Document::of(&tracker, start), Document::of(&tracker, &stored)).render(), stored),
            Err(_) => (text.clone(), start.clone()),
        },
        None => (Document::of(&tracker, &stored).render(), stored),
    };
    draft.keep(&opened, &start)?;
    let editor = editor.unwrap_or_else(project::editor);
    let begun = Instant::now();
    let ended = launch(&editor, &draft.text);
    let text = read(&draft.text)?.unwrap_or_default();
    let keep = |exit: Exit| Exit {
        reason: format!("{}\nYour text is kept: trk edit {name} opens it again, with --discard it is forgotten", exit.reason.trim_end()),
        ..exit
    };
    if let Err(why) = ended {
        let problem = Exit::from(format!("nothing was changed, because {why}"));
        if kept.is_none() && text == opened {
            draft.forget()?;
            return Err(problem);
        }
        return Err(keep(problem));
    }
    let mine = Document::parse(&text).map_err(|e| keep(Exit::usage(e)))?;
    let before = Document::of(&tracker, &start);
    let (edit, what) = changes(s, &mine, &before, &start, true).map_err(&keep)?;
    if what.is_empty() && begun.elapsed() < AT_ONCE {
        // The window may still be open. Whatever is saved there is found by the next try.
        return Ok(format!(
            "{name} not changed. The editor ended at once. If its window is still open, save there and run trk edit {name} again. To avoid that, give it an option to wait, such as --editor \"code --wait\""
        ));
    }
    if what.is_empty() {
        draft.forget()?;
        return Ok(format!("{name} not changed"));
    }
    draft.publish(s, number, &edit, &what).map_err(keep)
}

/// What the text changes, and the names of the changed fields.
fn changes(s: &Session, mine: &Document, before: &Document, start: &Issue, validate: bool) -> Result<(rules::Edit, Vec<&'static str>), Exit> {
    let mut edit = rules::Edit { base: Some(Box::new(start.clone())), ..rules::Edit::default() };
    let mut what = Vec::new();
    let list = |text: &str| text.split(',').map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let numbers = |before: &str, now: &str| -> Result<(Vec<u64>, Vec<u64>), Exit> {
        let (before, now) = (s.numbers(&list(before))?, s.numbers(&list(now))?);
        Ok(difference(&before, &now, |a, b| a == b))
    };
    for (name, old, new) in mine.fields(before) {
        what.push(name);
        let filled = Some(new).filter(|new| !new.is_empty());
        match name {
            "title" => edit.title = Some(new.into()),
            "state" => edit.state = Some(new.into()),
            "priority" => edit.priority = Some(filled.map_or(Ok(0), super::show::priority).map_err(Exit::usage)?),
            "estimate" => edit.estimate = Some(filled.unwrap_or("none").into()),
            "due" => edit.due = Some(filled.unwrap_or("none").into()),
            "assignee" => edit.assignee = Some(filled.and_then(|name| issues::member(s, name.into()))),
            "milestone" => edit.milestone = Some(filled.map(str::to_owned)),
            "part of" => edit.parent = Some(filled.map(|id| s.number(id)).transpose()?),
            "labels" => {
                let labels = list(new);
                // A later mode change cannot invalidate an earlier receipt (CL-20).
                if validate {
                    s.tracker()?.check_labels(&labels)?;
                }
                (edit.add_labels, edit.remove_labels) = difference(&list(old), &labels, |a, b| a.to_lowercase() == b.to_lowercase());
            }
            "blocked by" => (edit.blocked_by, edit.not_blocked_by) = numbers(old, new)?,
            _ => (edit.relates, edit.not_relates) = numbers(old, new)?,
        }
    }
    if let Some(text) = mine.description(before) {
        what.push("description");
        edit.description = Some(Description { text: text.into(), read: start.description.clone() });
    }
    if let Some((old, new)) = mine.criteria(before) {
        what.push("done when");
        if !old.iter().map(|c| &c.text).eq(new.iter().map(|c| &c.text)) {
            edit.criteria = Some(new.iter().map(|c| c.text.clone()).collect());
        }
        // Points that nobody touched keep the mark they have by then.
        let marked = |item: &&Item| old.iter().find(|o| o.text == item.text).map_or(item.done, |o| o.done != item.done);
        edit.marks = new.iter().filter(marked).cloned().collect();
    }
    Ok((edit, what))
}

/// What `now` has and `before` had not, and the other way round.
fn difference<T: Clone>(before: &[T], now: &[T], same: impl Fn(&T, &T) -> bool) -> (Vec<T>, Vec<T>) {
    let only = |these: &[T], those: &[T]| these.iter().filter(|a| !those.iter().any(|b| same(a, b))).cloned().collect();
    (only(now, before), only(before, now))
}
