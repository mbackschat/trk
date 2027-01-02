//! `trk init --practice FOLDER`: a tracker to try things in, `docs/specs/trackers.md#a-tracker-to-practice-in`.
use super::Exit;
use crate::{project::Project, storage::ONE_FILE};
use std::{fs, path::Path, process::Command};

const KEY: &str = "PAY";

/// The commands that a reader could type as well, so that the practice shows nothing that only this file can make.
const PERSON: &[&[&str]] = &[
    &["milestone", "Refunds work"],
    &["new", "Round half cents", "--state", "todo", "--milestone", "M1", "--criterion", "0.005 becomes 0.01"],
    &["new", "Show the currency", "--state", "todo", "--milestone", "M1", "--criterion", "Receipts show EUR and USD"],
    &["new", "Export refunds as CSV", "--state", "todo", "--milestone", "M1", "--criterion", "Every refund has a row"],
    &["new", "Send a receipt by mail", "--state", "todo", "--blocked-by", "2"],
    &["new", "Refund several orders at once", "--state", "todo"],
    &["draft", "--title", "Ask for the reason of a refund", "--criterion", "The report counts each reason"],
];
const AGENT: &[&[&str]] = &[
    &["next", "1"],
    &["stuck", "1", "Up or down? I advise to round up, as the tax office does."],
    &["next", "2"],
    &["finish", "2", "Receipts show EUR and USD, tested with both", "--met", "1"],
    &["next", "3"],
    &["note", "3", "The header is written", "--next", "Write the rows"],
];

pub fn init(folder: &Path) -> Result<String, Exit> {
    let parent = folder.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let parent = parent.canonicalize().map_err(|e| Exit::usage(format!("{}: {e}", parent.display())))?;
    let name = folder.file_name().ok_or_else(|| Exit::usage("give the name of a new folder"))?;
    // A script of ours for the same purpose ran in a project and changed its Git name (2026-12-31).
    if let Some(project) = parent.ancestors().find(|place| place.join(".git").exists() || place.join(".trk").is_dir()) {
        return Err(format!("{} is a project. Choose a folder outside of it, such as ~/trk-practice", project.display()).into());
    }
    let folder = parent.join(name);
    // Fails if anything is there, so that nothing of anybody is changed or named for removal.
    fs::create_dir(&folder).map_err(|e| format!("{}: {e}. Nothing was changed", folder.display()))?;
    let data = Project::find(&folder)?.local_folder(KEY);
    let remove = format!("rm -r {} {}", quoted(&folder), quoted(&data));
    let file = folder.join("tracker.db").display().to_string();
    let create: &[&[&str]] = &[&["init", "practice", "--key", KEY, "--backend", ONE_FILE, "--path", &file]];
    for (agent, commands) in [("", create), ("", PERSON), ("claude", AGENT)] {
        for arguments in commands {
            run(&folder, agent, arguments).map_err(|reason| format!("{reason}\nThe practice is not complete. Remove it: {remove}"))?;
        }
    }
    Ok(format!(
        "practice tracker in {}: 5 issues, a milestone, a question, finished work and a draft. Nothing leaves this computer\n\
         start: cd {} && trk tui\nremove it: {remove}\n",
        folder.display(),
        quoted(&folder)
    ))
}

fn run(folder: &Path, agent: &str, arguments: &[&str]) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(program);
    command.args(arguments).current_dir(folder).env("TRK_AGENT", agent).env("TRK_SESSION", "practice");
    // They would lead to another tracker or another repository.
    for name in ["TRK_TRACKER", "GIT_DIR", "GIT_WORK_TREE"] {
        command.env_remove(name);
    }
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stdout).trim_end().to_owned()) }
}

/// As a word of a shell.
pub(super) fn quoted(path: impl AsRef<Path>) -> String {
    let text = path.as_ref().display().to_string();
    let plain = text.chars().all(|c| c.is_alphanumeric() || "/._-:@".contains(c));
    if plain { text } else { format!("'{}'", text.replace('\'', r"'\''")) }
}
