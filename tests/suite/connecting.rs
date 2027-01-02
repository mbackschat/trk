//! A clone connected to a tracker without anything to commit, `docs/specs/trackers.md#for-one-clone-only`.
use crate::{
    cli::{Desk, World},
    kit::git,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn repository(folder: PathBuf) -> PathBuf {
    fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "--quiet", "--initial-branch", "main"]);
    for (name, value) in [("user.name", "Anna"), ("user.email", "anna@example.invalid")] {
        git(&folder, &["config", name, value]);
    }
    git(&folder, &["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", "chore: begin"]);
    folder
}

fn is_clean(folder: &Path) {
    assert_eq!(git(folder, &["status", "--porcelain", "--untracked-files=all"]), "");
}

/// Types what the refusal proposes, as somebody would who copies the line.
fn follow(desk: &Desk, refusal: &str) -> String {
    let line = refusal.lines().find(|line| line.contains("trk init") && line.contains("--local")).unwrap_or_else(|| panic!("{refusal}"));
    let programs = Path::new(env!("CARGO_BIN_EXE_trk")).parent().unwrap();
    let path = format!("{}:{}", programs.display(), std::env::var("PATH").unwrap());
    let typed = desk.command(&[]);
    let mut shell = Command::new("sh");
    shell.args(["-c", line]).current_dir(&desk.folder).env("PATH", path);
    for (name, value) in typed.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    shell.env("PATH", format!("{}:{}", programs.display(), std::env::var("PATH").unwrap()));
    let output = shell.output().unwrap();
    assert!(output.status.success(), "{line}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn tr_18_a_clone_is_connected_without_a_trace_in_git() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    let other = anna.at(repository(world.root.0.join("other")), anna.home.clone());
    let (_, refusal) = other.run(&["ls"]);
    assert!(refusal.contains("there is no tracker here yet") && refusal.contains("git remote add issues ") && refusal.contains("as in work-anna"), "{refusal}");
    let said = follow(&other, &refusal);
    assert!(said.contains(".git/trk/config.toml, for this clone and its worktrees") && !said.contains("trk finish"), "{said}");
    assert!(other.ok(&["ls"]).contains("PAY-1"));
    assert!(other.ok(&["use"]).contains("* main PAY  this clone only"));
    is_clean(&other.folder);
    // A new worktree needs nothing.
    let tree = world.root.0.join("tree");
    git(&other.folder, &["worktree", "add", "-q", "-b", "tree", tree.to_str().unwrap()]);
    let tree = anna.at(tree, anna.home.clone());
    assert!(tree.ok(&["next"]).contains("PAY-1 In Progress"));
    tree.ok(&["use", "main"]);
    is_clean(&tree.folder);
    // On a branch where the project names the same tracker by now, in its own words, that counts.
    fs::create_dir(tree.folder.join(".trk")).unwrap();
    let config = "default = \"shop\"\n\n[trackers.shop]\nkey = \"PAY\"\nremote = \"issues\"\n";
    fs::write(tree.folder.join(".trk/config.toml"), config).unwrap();
    assert!(tree.ok(&["show", "1"]).contains("PAY-1 In Progress"));
    assert!(tree.ok(&["use"]).starts_with("* shop PAY\n"));
    assert!(other.ok(&["use"]).contains("* main PAY"));
}

/// The configuration is on the branch of a program, and somebody begins on `main`.
#[test]
fn tr_18_the_refusal_names_a_tracker_of_another_branch() {
    let (world, anna) = World::new("server");
    let folder = repository(world.root.0.join("other"));
    let other = anna.at(folder.clone(), anna.home.clone());
    git(&folder, &["checkout", "-q", "-b", "program"]);
    fs::create_dir(folder.join(".trk")).unwrap();
    fs::copy(anna.folder.join(".trk/config.toml"), folder.join(".trk/config.toml")).unwrap();
    git(&folder, &["add", ".trk/config.toml"]);
    git(&folder, &["commit", "-q", "--no-gpg-sign", "-m", "chore: connect"]);
    git(&folder, &["checkout", "-q", "main"]);
    let (_, refusal) = other.run(&["next"]);
    assert!(refusal.contains("as on branch program") && refusal.contains("--backend server"), "{refusal}");
    follow(&other, &refusal);
    assert!(other.ok(&["new", "From here"]).starts_with("PAY-1"));
    is_clean(&folder);
}

/// What lies beside a repository without being a neighbour of it is not offered, and without Git there is no clone.
#[test]
fn tr_18_only_what_can_be_connected_is_proposed() {
    let (world, anna) = World::new("sqlite");
    let far = anna.at(repository(world.root.0.join("else/where")), anna.home.clone());
    let (code, refusal) = far.run(&["ls"]);
    assert!(code != 0 && refusal.ends_with("there is no tracker here yet. Create one with trk init --key KEY\n"), "{refusal}");
    anna.fails(2, &["init", "second", "--key", "SEC", "--backend", "sqlite", "--local"], &["needs a Git repository"]);
}
