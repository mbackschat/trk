//! What a file says on the branches of a clone that are not checked out.
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn git(root: &Path, arguments: &[&str], input: &str) -> Option<Vec<u8>> {
    let mut command = Command::new(crate::project::git());
    command.arg("-C").arg(root).args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    child.stdin.take()?.write_all(input.as_bytes()).ok()?;
    let output = child.wait_with_output().ok()?;
    output.status.success().then_some(output.stdout)
}

/// The content of a file on each branch that has it, with `branch NAME`, the one with the newest commit first. Two processes, however
/// many branches there are, and only the newest 50 are looked at.
pub fn other_versions(root: &Path, file: &str) -> Vec<(String, Vec<u8>)> {
    let list = ["for-each-ref", "--sort=-committerdate", "--count=50", "--format=%(refname)", "refs/heads", "refs/remotes"];
    let Some(branches) = git(root, &list, "").and_then(|text| String::from_utf8(text).ok()) else { return Vec::new() };
    let wanted: String = branches.lines().map(|branch| format!("{branch}:{file}\n")).collect();
    let Some(contents) = git(root, &["cat-file", "--batch"], &wanted) else { return Vec::new() };
    let (mut rest, mut found) = (&contents[..], Vec::new());
    for branch in branches.lines() {
        let Some(end) = rest.iter().position(|byte| *byte == b'\n') else { break };
        let head = String::from_utf8_lossy(&rest[..end]);
        rest = &rest[end + 1..];
        // Otherwise it says that the file is missing there.
        let Some(size) = head.rsplit_once(" blob ").and_then(|(_, size)| size.parse::<usize>().ok()) else { continue };
        let Some(content) = rest.get(..size) else { break };
        rest = rest.get(size + 1..).unwrap_or_default();
        let name = branch.trim_start_matches("refs/heads/").trim_start_matches("refs/remotes/");
        found.push((format!("branch {name}"), content.to_vec()));
    }
    found
}
