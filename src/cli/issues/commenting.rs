//! Comments, their answers and what they quote.
use super::{About, READ, about, already_stored, changed};
use crate::{
    cli::{Exit, intent, session::Session, show},
    rules::{self, Description, Edit, Issue},
};
use clap::Args;

#[derive(Args)]
#[command(
    override_usage = "trk comment <ID>[/Cn] [TEXT]",
    after_help = "Examples:\n  trk comment 17 \"30 s or 30 ms?\" --on \"after 30\" --open\n  trk comment 17/C3 \"Seconds, now in the text\" --resolve"
)]
pub struct Commented {
    #[command(flatten)]
    pub about: About,
    /// It waits for somebody: list it with the issue until it is resolved. With Cn, open that discussion again
    #[arg(long, conflicts_with = "resolve")]
    open: bool,
    /// Settle the discussion of Cn. The text can be left out
    #[arg(long)]
    resolve: bool,
    /// The passage of the title, description or points that it is about
    #[arg(long, value_name = "PASSAGE")]
    on: Option<String>,
    /// Correct your comment Cn. The earlier text stays readable with trk show ID/Cn
    #[arg(long, conflicts_with_all = ["open", "resolve", "on", "attach"])]
    edit: bool,
    /// Agree without words: give an emoji to Cn or to the issue. It decides nothing
    #[arg(long, value_name = "EMOJI", conflicts_with_all = ["text", "file", "open", "resolve", "on", "edit", "attach", "unreact"])]
    react: Option<String>,
    /// Take your own reaction back
    #[arg(long, value_name = "EMOJI", conflicts_with_all = ["text", "file", "open", "resolve", "on", "edit", "attach"])]
    unreact: Option<String>,
    /// Attach a file, also as NAME=PATH. The text can refer to it: "[the error](attachment:error.png)". Can be repeated
    #[arg(long, value_name = "PATH")]
    pub attach: Vec<String>,
}

/// The names and texts of `--answer`.
pub(super) fn reply_to(text: &str) -> Result<(String, String), Exit> {
    let (name, text) = text.split_once('=').ok_or_else(|| Exit::usage(format!("write --answer \"NAME=TEXT\", not {text:?}")))?;
    Ok((name.trim().to_owned(), text.to_owned()))
}

/// Takes a comment over into a new issue, with its author and origin.
pub(super) fn quote(s: &mut Session, source: &str, edit: &mut Edit) -> Result<(u64, usize), Exit> {
    let (id, wanted) = source.split_once('/').map_or((source, None), |(id, n)| (id, Some(n)));
    let number = s.number(id)?;
    s.refresh(READ)?;
    let (name, issue) = (s.issue_name(number), s.known(number)?);
    let comments = issue.as_ref().map(Issue::said).unwrap_or_default();
    // The newest one could be another one by the time the command is repeated.
    let position = match wanted {
        Some(n) => n.trim_start_matches(['C', 'c']).parse::<usize>().ok(),
        None => (comments.len() == 1).then(|| comments[0].id),
    };
    let Some(said) = position.and_then(|n| comments.iter().find(|said| said.id == n)) else {
        return Err(Exit::usage(match comments.last() {
            None => format!("{name} has no comments"),
            Some(last) => format!("{name} has {} comments, oldest first. Name one: --from-comment {name}/C{}", comments.len(), last.id),
        }));
    };
    let quoted: Vec<_> = said.text.lines().map(|line| format!("> {line}").trim_end().to_owned()).collect();
    let origin = format!("{}\n\nFrom {name}/C{} by {}, {}", quoted.join("\n"), said.id, said.comment.by, &said.comment.at.to_string()[..10]);
    let text = edit.description.take().map_or_else(|| origin.clone(), |own| format!("{}\n\n{origin}", own.text));
    edit.description = Some(Description { text, read: String::new() });
    if edit.parent != Some(Some(number)) {
        edit.relates.push(number);
    }
    Ok((number, said.id))
}

/// The issue and the comment in `17/C3`.
pub fn comment_id(text: &str) -> Result<(&str, Option<usize>), Exit> {
    let Some((issue, comment)) = text.split_once('/') else { return Ok((text, None)) };
    let id = comment.strip_prefix(['C', 'c']).and_then(|n| n.parse().ok()).filter(|n| *n > 0);
    id.map(|id| (issue, Some(id))).ok_or_else(|| Exit::usage(format!("\"{text}\" is no comment. Use for example {issue}/C3, as trk show {issue} names them")))
}

/// A plain comment.
pub fn remark(id: &str, text: String) -> Result<String, Exit> {
    comment(Commented {
        about: About { id: id.into(), text: Some(text), file: None },
        attach: Vec::new(),
        open: false,
        resolve: false,
        on: None,
        edit: false,
        react: None,
        unreact: None,
    })
}

fn react(s: &mut Session, issue: &str, comment: Option<usize>, sign: &str, give: bool) -> Result<String, Exit> {
    let number = s.number(issue)?;
    let name = s.issue_name(number) + &comment.map_or_else(String::new, |id| format!("/C{id}"));
    let words = intent::single(if give { "react" } else { "unreact" }, number, Some(&format!("{name} {sign}")), &s.context.by(), &name);
    let (issue, attempt) = s.once(number, &words, |copy, context| rules::react(copy, context, number, comment, sign, give), |_| format!("{name} reaction"))?;
    let issue = match issue {
        Some(issue) => Some(issue),
        None => s.known(number)?,
    };
    let given = issue.map(|issue| show::reactions(&issue, comment)).filter(|given| !given.is_empty());
    Ok(crate::cli::reply(&format!("{name} {}", given.unwrap_or_else(|| "has no reactions".into())), attempt))
}

pub fn comment(Commented { about: mut args, attach, open, resolve, on, edit, react: sign, unreact }: Commented) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (issue, to) = comment_id(&args.id)?;
    if let Some(given) = sign.as_ref().or(unreact.as_ref()) {
        return react(&mut s, issue, to, given, sign.is_some());
    }
    if to.is_none() && (resolve || edit) {
        return Err(Exit::usage(format!("name the comment, for example trk comment {issue}/C3 {}", if edit { "\"text\" --edit" } else { "--resolve" })));
    }
    args.id = issue.to_owned();
    if resolve && args.text.is_none() && args.file.is_none() {
        args.text = Some("resolved".into());
    }
    let (number, text) = about(&s, "comment", args)?;
    let name = s.issue_name(number);
    let read = s.known(number)?.map_or(0, |issue| issue.comments.len());
    let remark = rules::Remark { to, edit, open: (open || resolve).then_some(open), on, read };
    let files = crate::cli::files::attach(&s, &attach)?;
    let words = if files.add.is_empty() && remark.is_plain() {
        intent::single("comment", number, Some(&text), &s.context.by(), &name)
    } else {
        intent::comment_with(number, &text, &remark, &files, &s.context.by())
    };
    let write = |copy: &dyn rules::View, context: &rules::Context| rules::comment_with(copy, context, number, &text, &remark, &files);
    let (added, attempt) = s.once(number, &words, write, |_| format!("{name} comment"))?;
    let out = match added {
        Some(_) if edit => format!("{name}/C{} corrected", to.unwrap_or_default()),
        // It is the last one, because the list only grows.
        Some(issue) => {
            let settled = to.is_some() && remark.open.is_none() && issue.said().last().is_some_and(|said| !issue.open_threads().contains(&said.thread));
            let closed = if settled { ". The discussion is not open. --open lists it again" } else { "" };
            let settles = match (resolve, issue.said().last().map(|said| said.thread)) {
                // Named, so that whoever has read an older state notices it.
                (true, Some(thread)) => match issue.said().iter().filter(|c| c.thread == thread && c.id != thread).rev().nth(1) {
                    Some(before) => format!(". C{thread} is settled. The last reply was C{} by {}", before.id, before.comment.by),
                    None => String::new(),
                },
                _ => String::new(),
            };
            format!("{name}/C{} added{closed}{settles}", issue.comments.len())
        }
        None => format!("{name} has this comment already, from the same command before. If you mean it again, repeat it"),
    };
    Ok(crate::cli::reply(&out, attempt))
}

pub fn answer(args: About) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let (number, text) = about(&s, "answer", args)?;
    let name = s.issue_name(number);
    let words = intent::single("answer", number, Some(&text), &s.context.by(), &name);
    match s.once(number, &words, |copy, context| rules::answer(copy, context, number, &text), |_| format!("{name} answered"))? {
        (Some(issue), attempt) => Ok(crate::cli::reply(&changed(&s, &[issue])?, attempt)),
        (None, attempt) => already_stored(&mut s, &[number], attempt),
    }
}
