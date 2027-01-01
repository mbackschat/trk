use std::{collections::BTreeSet, fs, path::Path};

/// ST-09: only the storage module may know how data is stored.
#[test]
fn st_09_nothing_outside_storage_depends_on_a_backend() {
    fn check(folder: &Path) {
        for entry in fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()) {
            if entry.is_dir() {
                if !entry.ends_with("src/storage") {
                    check(&entry);
                }
                continue;
            }
            // Finder leaves files of its own in each folder that somebody opens.
            if entry.extension().is_none_or(|kind| kind != "rs") {
                continue;
            }
            let source = fs::read_to_string(&entry).unwrap().to_lowercase();
            // The copy, the pending notes, the private list and the collected decisions on this machine are files of our own, the same for every backend.
            let own_files = ["copy", "pending", "focus", "collected"].iter().any(|name| entry.ends_with(format!("src/tracker/{name}.rs")));
            for word in ["rusqlite", "sqlite", "refs/heads", "\"git\"", "ureq", "select ", "branch"] {
                // Who somebody is and which clone they work in comes from git, whatever the backend.
                let own_git = entry.ends_with("src/project.rs") && word == "\"git\"";
                // It reads the commits of the project, which is always in git. That has nothing to do with the tracker's storage.
                let on_project = entry.ends_with("src/cli/commits.rs");
                let project_git = on_project && ["\"git\"", "branch", "refs/heads"].contains(&word);
                if own_git || project_git || own_files && ["rusqlite", "sqlite", "select "].contains(&word) {
                    continue;
                }
                assert!(!source.contains(word), "{} mentions {word}", entry.display());
            }
        }
    }
    check(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
}

/// A screen in the terminal and one in the browser are to show the same, so what both use has no words, no terminal and no command in it.
#[test]
fn ui_01_the_layer_below_the_screens_knows_none_of_them() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for file in ["work.rs", "work/text.rs"] {
        let source = fs::read_to_string(root.join(file)).unwrap();
        for word in ["cli", "clap", "std::io", "print!", "println", "ratatui", "crossterm", "tracker::", "format!"] {
            assert!(!source.contains(word), "{file} mentions {word}");
        }
        let storage = source.matches("storage::").count();
        assert!(storage == source.matches("storage::Result").count(), "{file} uses more of the storage than its errors");
    }
}

/// Every test with a tracker in Git starts dozens of processes. With Git nearly everywhere, one full check started 64,594 (2026-12-29).
/// Raise the number only for a test whose subject is Git: a remote, a branch, a hook, waiting notes or a lost reply.
#[test]
fn only_tests_about_git_keep_their_tracker_in_git() {
    fn count(folder: &Path) -> usize {
        let files = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
        files.map(|path| if path.is_dir() { count(&path) } else { fs::read_to_string(path).unwrap().matches("\"git\"").count() }).sum()
    }
    let found = count(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/suite"));
    assert!(found <= 219, "{found} mentions of git in tests/suite. Use sqlite, server or office, see docs/architecture.md");
}

/// A check without a test is a promise nobody keeps. One about batches had none until 2026-12-27, and it did not hold.
#[test]
fn every_check_of_the_tracker_is_named_by_a_test() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    fn read(folder: &Path, kind: &str) -> String {
        let mut contents = String::new();
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let file_type = entry.file_type().unwrap();
            let path = entry.path();
            // The test suite can nest modules. Historical specifications live outside today's check list.
            if file_type.is_dir() && kind == "rs" {
                contents.push_str(&read(&path, kind));
            } else if file_type.is_file() && path.extension().is_some_and(|e| e == kind) {
                contents.push_str(&fs::read_to_string(path).unwrap());
            }
        }
        contents
    }
    let mut tests = read(&root.join("tests/suite"), "rs");
    // Match test names from the gate. A quoted example or fixture can mention an unrelated check.
    let gate = fs::read_to_string(root.join("scripts/check.sh")).unwrap();
    let mut suites: Vec<_> = gate.split_whitespace().filter(|s| s.starts_with("scripts/test_") && s.ends_with(".py")).map(|s| root.join(s)).collect();
    if gate.contains("unittest discover -s packaging") {
        let files = fs::read_dir(root.join("packaging")).unwrap().map(|entry| entry.unwrap().path());
        suites.extend(files.filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("test_"))));
    }
    for file in suites {
        let suite = fs::read_to_string(file).unwrap();
        for name in suite.lines().filter_map(|s| s.trim_start().strip_prefix("def test_")) {
            tests.push('\n');
            tests.push_str(name.split('(').next().unwrap());
        }
    }
    let tests = tests.to_uppercase().replace('_', "-");
    let specified = read(&root.join("docs/specs"), "md");
    let ids = specified.lines().filter_map(|line| {
        let (id, proof) = line.strip_prefix("| ")?.split_once(" | ")?;
        let (area, n) = id.split_once('-')?;
        if area.len() != 2 || !area.chars().all(|c| c.is_ascii_uppercase()) || n.len() != 2 || !n.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        if let Some(open) = proof.strip_prefix("**Open** ") {
            let ticket = open.strip_prefix("(TRK-").and_then(|s| s.split_once(") ")).and_then(|(id, _)| id.parse::<std::num::NonZeroU64>().ok());
            assert!(ticket.is_some(), "{id} needs a delivery issue");
            return None;
        }
        // The real host check is manual. Its evidence belongs with the contract.
        (id != "GB-05").then_some(id)
    });
    let every: Vec<_> = ids.collect();
    let ids: BTreeSet<_> = every.iter().copied().collect();
    let twice: Vec<_> = ids.iter().filter(|id| every.iter().filter(|other| other == id).count() > 1).collect();
    assert!(twice.is_empty(), "a check needs a number of its own, or its test proves nothing about the other: {twice:?}");
    assert!(ids.len() > 50, "found only {ids:?}");
    let missing: Vec<_> = ids.into_iter().filter(|id| !tests.contains(id)).collect();
    assert!(missing.is_empty(), "no test names {missing:?}");
}

/// CL-62: the owner took batches, lists and label groups for the same thing, because all of them were called groups (2026-12-30).
#[test]
fn cl_62_group_is_said_only_of_labels_and_in_full() {
    fn files(path: &Path, found: &mut Vec<std::path::PathBuf>) {
        if path.is_dir() {
            fs::read_dir(path).unwrap().for_each(|e| files(&e.unwrap().path(), found));
        } else if path.extension().is_some_and(|e| e == "md" || e == "rs" || e == "txt") {
            found.push(path.to_owned());
        }
    }
    // The option of `trk label`, names of fields and what stands in braces are code.
    let plain = |text: &str| {
        let text = text.to_lowercase();
        text.match_indices("group").any(|(at, _)| {
            let before = &text[..at];
            !before.ends_with("label ") && !before.ends_with("[label ") && !before.ends_with(|c: char| c.is_alphanumeric() || "-_{#`/\"".contains(c))
        })
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    ["src", "docs/specs", "docs/guides", "README.md", "CLAUDE.md"].iter().for_each(|name| files(&root.join(name), &mut found));
    let mut wrong = Vec::new();
    // What earlier formats said stays as it was.
    for path in found.iter().filter(|path| !path.starts_with(root.join("docs/specs/formats"))) {
        for (n, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
            let code = path.extension().is_some_and(|e| e == "rs");
            // In a program, people read the texts in quotes and the descriptions of its options.
            let shown = match line.trim_start() {
                _ if !code => plain(line),
                comment if comment.starts_with("///") => path.starts_with(root.join("src/cli")) && plain(comment),
                comment if comment.starts_with("//") => false,
                _ => line.split('"').skip(1).step_by(2).any(|text| text != "group" && text != "groups" && plain(text)),
            };
            if shown {
                wrong.push(format!("{}:{}: {}", path.strip_prefix(root).unwrap().display(), n + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "say \"label group\", or batch, list, several:\n{}", wrong.join("\n"));
}

/// CL-63: the README said task, work item and issue for the same thing (2026-12-31).
#[test]
fn cl_63_an_issue_is_called_nothing_else() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let markdown = |folder: &str| fs::read_dir(root.join(folder)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "md"));
    let own = ["README.md", "CLAUDE.md", "src/cli/agent-instructions.md", "src/cli/mod.rs"].map(|name| root.join(name));
    // The feedback log says what was said then, and tests with agents give them tasks of their own.
    let pages = ["docs", "docs/specs", "docs/guides"].into_iter().flat_map(markdown).filter(|p| !p.ends_with("feedback.md") && !p.ends_with("agent-tests.md"));
    let mut wrong = Vec::new();
    for path in own.into_iter().chain(pages) {
        for (n, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            // Other tools have tasks: Backlog.md, and Claude Code in its own list.
            if ["Backlog.md", "backlog:", "from-backlog", "dotted", "Claude", "task IDs"].iter().any(|word| line.contains(word)) {
                continue;
            }
            // What a link leads to is no word of the text.
            let parts = line.split("](").enumerate();
            let text: String = parts.map(|(n, part)| if n == 0 { part } else { part.split_once(')').map_or("", |(_, rest)| rest) }).collect();
            let fine = [
                "task tracker",
                "task list",
                "task tools",
                "task_list",
                "the tasks of other tools",
                "(task, bug, idea)",
                "a task, a ticket or a work item",
                "not task, ticket or work item",
                "task, ticket, work item",
            ];
            let text = fine.iter().fold(text.to_lowercase(), |text, known| text.replace(known, ""));
            let mut words = text.split(|c: char| !c.is_alphanumeric());
            if words.any(|word| word == "task" || word == "tasks") || text.contains("work item") {
                wrong.push(format!("{}:{}: {line}", path.strip_prefix(root).unwrap().display(), n + 1));
            }
        }
    }
    assert!(wrong.is_empty(), "say issue:\n{}", wrong.join("\n"));
}
