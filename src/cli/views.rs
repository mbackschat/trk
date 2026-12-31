//! Named selections of a project, `[views]` in the configuration (CL-43), and the one that a repository works on (MR-01).
use super::{Exit, issues::Selection, session};
use crate::{
    project::{Entry, Project},
    rules::Queue,
};
use clap::Parser;

/// Stands for no view at all, where the project has one that applies without being named.
const NONE: &str = "none";

/// Puts the options of a view in place of its name, before anything else reads them. The result is therefore the same as with the options
/// written out, and one that does not fit the command is refused instead of being left out.
pub fn expand(words: Vec<String>) -> Result<Vec<String>, Exit> {
    let known = ["ls", "list", "next", "claim", "start"];
    let Some(command) = words.first().filter(|word| known.contains(&word.as_str())).cloned() else { return Ok(words) };
    // A claim always takes what is ready, and a view that is named replaces the queue of the repository.
    let claims = !matches!(command.as_str(), "ls" | "list");
    let mut out = Vec::new();
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        if word == "--" {
            out.push(word);
            out.extend(words);
            break;
        }
        let name = if word == "--view" { words.next().unwrap_or_default() } else { word.strip_prefix("--view=").unwrap_or_default().to_owned() };
        if word != "--view" && !word.starts_with("--view=") {
            out.push(word);
            continue;
        }
        let project = session::here()?;
        if claims {
            if !out.iter().any(|word| word == "--no-queue") {
                out.push("--no-queue".into());
            }
            if name == NONE {
                if project.list("views", NONE).is_some() {
                    return Err(Exit::usage("--view none means no view here. Give the view \"none\" in the configuration another name"));
                }
                continue;
            }
        }
        out.extend(options(&project, &name)?.into_iter().filter(|option| !(claims && option == "--ready")));
    }
    Ok(out)
}

/// The words of a line as a shell takes them, with quotes around what has a space in it.
pub fn split(line: &str) -> Result<Vec<String>, Exit> {
    let (mut words, mut word, mut quote) = (Vec::new(), None::<String>, None);
    for c in line.chars() {
        match quote {
            Some(end) if c == end => quote = None,
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => words.extend(word.take()),
            _ => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return Err(Exit::usage("a quotation mark has no end"));
    }
    words.extend(word);
    Ok(words)
}

fn options(project: &Project, name: &str) -> Result<Vec<String>, Exit> {
    let Some(view) = project.list("views", name) else {
        let mut known = project.settings("views");
        known.sort();
        known.dedup();
        let known = if known.is_empty() { "none. Add one under [views] in .trk/config.toml".into() } else { known.join(", ") };
        return Err(Exit::usage(format!("unknown view {name:?}. Valid: {known}")));
    };
    view.filter(|options| !options.is_empty() && !options.iter().any(|o| o.starts_with("--view")))
        .ok_or_else(|| Exit::usage(format!("view {name:?} in the configuration must be a list of options such as [\"--state\", \"todo\"]")))
}

/// What this repository works on in a shared tracker, if its configuration says so.
pub fn queue(project: &Project, entry: &Entry) -> Result<Option<Queue>, Exit> {
    #[derive(Parser)]
    struct Options {
        #[command(flatten)]
        labels: Selection,
    }
    let Some(name) = &entry.queue else { return Ok(None) };
    let wrong = |why: String| Exit::usage(format!("the queue of this repository: {why}"));
    let options = options(project, name).map_err(|exit| wrong(exit.reason))?;
    let words = std::iter::once("queue".to_owned()).chain(options.iter().filter(|option| *option != "--ready").cloned());
    let labels = Options::try_parse_from(words).map_err(|_| {
        wrong(format!(
            "view {name:?} may only have --label, --any-label, --unlabeled, --not label=NAME, --milestone and --project, because a claim selects by nothing else"
        ))
    })?;
    Ok(Some(Queue { name: name.clone(), scope: labels.labels.scope().map_err(|exit| wrong(exit.reason))? }))
}
