//! The other projects of this computer, and the screen for one of them, `docs/specs/screen.md#another-project`.
use super::Exit;
use crate::{
    project::{self, Project},
    tracker::in_use_here,
    tui::Elsewhere,
};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::Path,
    process::{Command, Stdio},
};

/// A folder as a person writes it.
fn short(folder: &Path) -> String {
    let home = std::env::home_dir().and_then(|home| folder.strip_prefix(home).ok().map(Path::to_owned));
    match home {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => format!("~/{}", rest.display()),
        None => folder.display().to_string(),
    }
}

/// Every tracker that was used on this computer, by its key, once for each repository that is still there.
pub(super) fn all(project: &Project, key: &str) -> Vec<Elsewhere> {
    let here = project.clone_folder();
    let mut seen = BTreeSet::new();
    let uses = in_use_here(&project::data_folder()).into_iter().filter_map(|(root, folder, settings)| {
        let its = settings.get("key").and_then(Value::as_str)?.to_owned();
        seen.insert((root.clone(), its.clone())).then_some(())?;
        let known = Project::find(&folder).ok().and_then(|known| known.trackers.into_iter().find(|(_, entry)| entry.key == its));
        Some(Elsewhere {
            name: folder.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            around: folder.parent().map(short).unwrap_or_default(),
            tracker: known.map(|(name, _)| name),
            is_here: root == here && its == key,
            key: its,
            folder,
        })
    });
    let mut all: Vec<_> = uses.collect();
    all.sort_by(|a, b| (&a.key, &a.folder).cmp(&(&b.key, &b.folder)));
    all
}

fn screen(to: &Elsewhere) -> Result<Command, String> {
    let Some(tracker) = &to.tracker else {
        let why = Project::find(&to.folder).err().unwrap_or_else(|| format!("the configuration there names no tracker {} any more", to.key));
        return Err(format!("{}: {why}", short(&to.folder)));
    };
    let mut command = Command::new(std::env::current_exe().map_err(|why| why.to_string())?);
    command.arg("tui").current_dir(&to.folder).env("PWD", &to.folder).env("TRK_TRACKER", tracker);
    Ok(command)
}

/// Whether the screen can be opened there, as far as that can be known without a terminal.
pub(super) fn try_out(to: &Elsewhere) -> Result<(), String> {
    let output = screen(to)?.arg("--check").stdin(Stdio::null()).output().map_err(|why| why.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(said.trim().trim_start_matches("error: ").to_owned())
}

/// Becomes the screen of the other project. It returns only if that has failed.
pub(super) fn become_it(to: &Elsewhere, silent: bool, said: &str) -> Exit {
    use std::os::unix::process::CommandExt;
    let failed = match screen(to) {
        Ok(mut command) => command.args(silent.then_some("--silent")).arg(format!("--after={said}")).exec().to_string(),
        Err(why) => why,
    };
    Exit::from(format!("{} cannot be opened: {failed}", to.key))
}
