//! Issues in commit messages and release notes, `docs/specs/commits.md`.

use crate::{
    cli::{Desk, World},
    kit::git,
};
use serde_json::{Value, json};
use std::fs;

fn commit(desk: &Desk, message: &str) -> String {
    git(&desk.folder, &["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", message]);
    git(&desk.folder, &["rev-parse", "HEAD"])
}

fn json_of(desk: &Desk, words: &[&str]) -> Value {
    serde_json::from_str(&desk.ok(words)).unwrap()
}

#[test]
fn gc_01_gc_02_issues_and_commits_are_found_from_each_other() {
    let (_world, anna) = World::new("git");
    anna.ok(&["new", "Round half cents", "--state", "todo"]);
    anna.ok(&["new", "Show the currency", "--state", "todo"]);
    let start = git(&anna.folder, &["rev-parse", "HEAD"]);
    let fixed = commit(&anna, "fix: round to even\n\nFixes PAY-1. Refs PAY-2, OPS-1 and PAY-99\n\n> Fixes PAY-3\nAs in `Fixes PAY-3`");
    let wrong = commit(&anna, "feat: show EUR\n\nCloses PAY-2");
    commit(&anna, &format!("Revert \"feat: show EUR (PAY-2)\"\n\nThis reverts commit {wrong}."));
    // The same work after a rebase, on a branch of its own.
    git(&anna.folder, &["branch", "old"]);
    git(&anna.folder, &["checkout", "-q", "-b", "again", &start]);
    git(&anna.folder, &["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", "chore: other base"]);
    git(&anna.folder, &["cherry-pick", "--allow-empty", &fixed]);
    git(&anna.folder, &["checkout", "-q", "old"]);

    let one = anna.ok(&["commits", "1"]);
    assert_eq!(one.matches("closes fix: round to even").count(), 1, "{one}");
    assert!(one.starts_with("PAY-1 Todo") && one.contains("trk set PAY-1 --state done"), "{one}");
    let two = anna.ok(&["commits", "pay-2"]);
    assert!(two.contains("names fix: round to even") && two.contains("reverted by") && !two.contains("closes it"), "{two}");
    let range = format!("{start}..old");
    let all = anna.ok(&["commits", &range]);
    assert!(all.contains("PAY-1 Todo") && all.contains("PAY-2 Todo") && all.contains("PAY-99 does not exist here") && !all.contains("OPS"), "{all}");
    let found = json_of(&anna, &["commits", &fixed, "--json"]);
    assert_eq!((found.as_array().unwrap().len(), &found[0]["issues"][0]), (1, &json!({"number": 1, "closes": true})));
    assert_eq!(anna.ok(&["commits", "HEAD"]), "no commit names an issue of PAY\n");
    anna.ok(&["new", "Only quoted"]);
    assert!(anna.ok(&["commits", "3"]).ends_with("no commit in this repository names PAY-3\n"));
    anna.fails(1, &["commits", "4"], &["no PAY-4"]);
    anna.fails(1, &["commits", "nowhere..HEAD"], &["git log:"]);
    anna.fails(1, &["commits", "--", "--output=x"], &["git log:"]);
    assert!(!anna.folder.join("x").exists());
}

#[test]
fn gc_03_closing_words_change_nothing_and_the_advice_can_be_turned_off() {
    let (_world, anna) = World::new("git");
    anna.ok(&["new", "Round", "--criterion", "tested", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    commit(&anna, "fix: round\n\nFixes PAY-1");
    let before = json_of(&anna, &["show", "1", "--json", "state,runs,criteria,history"]);
    assert!(anna.ok(&["commits", "1"]).contains("trk finish PAY-1"));
    assert_eq!(json_of(&anna, &["show", "1", "--fresh", "--json", "state,runs,criteria,history"]), before);
    let config = anna.folder.join(".trk/config.toml");
    let text = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("closing_words = false\n{text}")).unwrap();
    let quiet = anna.ok(&["commits", "1"]);
    assert!(quiet.contains("closes fix: round") && !quiet.contains("trk finish"), "{quiet}");
}

#[test]
fn gc_04_bu_65_a_changelog_is_one_read_and_reports_only_what_was_delivered() {
    let (_world, anna) = World::new("git");
    let start = git(&anna.folder, &["rev-parse", "HEAD"]);
    anna.ok(&["milestone", "Refunds"]);
    let cleo = |words: &[&str]| anna.command(words).env("TRK_AGENT", "").status().unwrap().success();
    for title in ["Show the currency", "Drop --old", "Never built", "Same again", "Half done", "Bare"] {
        anna.ok(&["new", title, "--state", "todo", "--milestone", "M1", "--description", &"long ".repeat(300)]);
    }
    anna.ok(&["next", "1"]);
    let long = format!("Receipts show the currency. {}\n\nDetails nobody needs in the notes", "Checked with EUR and USD. ".repeat(20));
    anna.ok(&["finish", "1", &long, "--pr", "https://example.invalid/pull/7"]);
    assert!(cleo(&["set", "1", "--state", "done"]));
    commit(&anna, "feat(cli)!: drop --old\n\nBREAKING CHANGE: use --new\n\nCloses PAY-2");
    assert!(cleo(&["set", "2", "--state", "done"]) && cleo(&["set", "3", "--state", "canceled"]) && cleo(&["set", "4", "--duplicate-of", "1"]));
    // Reopened, so it is not delivered.
    assert!(cleo(&["set", "5", "--state", "done"]) && cleo(&["set", "5", "--state", "todo"]) && cleo(&["set", "6", "--state", "done"]));
    let notes = anna.ok(&["changelog", "M1"]);
    assert!(notes.starts_with("# M1 Refunds\n\n- **Show the currency** (PAY-1): Receipts show the currency."), "{notes}");
    assert!(notes.contains("https://example.invalid/pull/7") && notes.contains("**Breaking change:** use --new") && !notes.contains("nobody needs"), "{notes}");
    assert!(notes.contains("Without a summary, link or commit: PAY-6\n"), "{notes}");
    assert!(notes.contains("Not included: PAY-3 Canceled, PAY-4 Duplicate, PAY-5 Todo\n"), "{notes}");
    assert!(anna.ok(&["changelog", "M1", "--full"]).contains("nobody needs"));
    // Against reading the same issues one by one.
    let each: usize = ["1", "2", "6"].iter().map(|id| anna.ok(&["show", id, "--comments"]).len()).sum();
    assert!(notes.len() < 800 && notes.len() * 4 < each, "{} of {each}", notes.len());
    let ranged = json_of(&anna, &["changelog", &format!("{start}..HEAD"), "--json"]);
    assert_eq!((&ranged["completed"][0]["number"], ranged["completed"].as_array().unwrap().len()), (&json!(2), 1));
    assert_eq!(ranged["completed"][0]["breaking"], json!(["use --new"]));
    anna.fails(1, &["changelog", "M9"], &["M9"]);
}

/// Somebody finishes on a branch, and the next one begins on another. One Git process says that nothing is missing, a second one makes sure.
#[test]
fn fe_01_fe_02_a_claim_names_finished_work_that_is_only_on_another_branch() {
    let (world, anna) = World::new("sqlite");
    // Only the code is in Git here, so the claims start no process of their own.
    git(&anna.folder, &["init", "-q", "--initial-branch", "main"]);
    git(&anna.folder, &["config", "user.name", "anna"]);
    git(&anna.folder, &["config", "user.email", "anna@example.invalid"]);
    commit(&anna, "chore: begin");
    // 1 only elsewhere, 2 merged, 3 squashed under the same name, 4 without commits, 5 canceled, 6 taken back there, 7 still open.
    for title in ["Table", "Merged", "Squashed", "Talk", "Canceled", "Reverted"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for (branch, message) in [("issue/PAY-1", "feat: a table\n\nRefs PAY-1"), ("two", "feat: two\n\nRefs PAY-2"), ("three", "wip PAY-3"), ("five", "wip PAY-5")]
    {
        git(&anna.folder, &["checkout", "-q", "-b", branch, "main"]);
        commit(&anna, message);
    }
    git(&anna.folder, &["checkout", "-q", "issue/PAY-1"]);
    let newest = commit(&anna, "fix: the table\n\nFixes PAY-1");
    git(&anna.folder, &["checkout", "-q", "-b", "six", "main"]);
    let wrong = commit(&anna, "feat: six\n\nRefs PAY-6");
    commit(&anna, &format!("Revert \"feat: six (PAY-6)\"\n\nThis reverts commit {wrong}."));
    git(&anna.folder, &["checkout", "-q", "main"]);
    git(&anna.folder, &["merge", "-q", "--no-ff", "--no-gpg-sign", "-m", "Merge branch 'two'", "two"]);
    commit(&anna, "feat: three (PAY-3)");
    let person = anna.at(anna.folder.clone(), anna.home.clone()).person();
    person.ok(&["set", "1", "2", "3", "4", "6", "--state", "done"]);
    person.ok(&["set", "5", "--state", "canceled"]);
    for (title, blockers) in [("Show it", "1,2,3,4,5,6"), ("Nothing missing", "2,4"), ("Free", "")] {
        let more: &[&str] = if blockers.is_empty() { &[] } else { &["--blocked-by", blockers] };
        anna.ok(&[&["new", title, "--state", "todo"], more].concat());
    }
    let started = |arguments: &[&str]| {
        let trace = world.root.0.join("trace");
        let _ = fs::remove_file(&trace);
        let output = anna.command(arguments).env_remove("GIT_TRACE2_PARENT_SID").env("GIT_TRACE2_EVENT", &trace).output().unwrap();
        assert!(output.status.success());
        let logs =
            fs::read_to_string(&trace).unwrap_or_default().lines().filter(|line| line.contains(r#""event":"start""#) && line.contains(r#""log""#)).count();
        (String::from_utf8(output.stdout).unwrap(), logs)
    };
    let short = &newest[..8];
    let remark = format!("PAY-1 is Done, but 2 of its commits are not in this branch: {short} on issue/PAY-1. Merge that first, or start from there\n");
    assert_eq!(started(&["next", "9"]).1, 0, "nothing was finished for it, and nobody has begun anything else");
    let (text, logs) = started(&["next", "7"]);
    assert!(text.starts_with("PAY-7 In Progress") && text.contains(&remark) && text.matches("not in this branch").count() == 1, "{text}");
    assert_eq!((logs, remark.len() <= 130), (2, true));
    let (text, logs) = started(&["next", "8"]);
    assert_eq!((text.contains("branch"), logs), (false, 1), "{text}");
    let fields = json_of(&anna, &["show", "7", "--json", "blockers_elsewhere"]);
    assert_eq!(fields, json!({"blockers_elsewhere": [{"number": 1, "commits": 2, "newest": short, "branch": "issue/PAY-1"}]}));
    // Several at once, and from the branch that has it.
    anna.ok(&["release", "7"]);
    anna.ok(&["release", "9"]);
    assert_eq!(anna.ok(&["next", "7", "9"]).matches(&remark).count(), 1);
    anna.ok(&["release", "7"]);
    git(&anna.folder, &["checkout", "-q", "issue/PAY-1"]);
    let text = anna.ok(&["next", "7"]);
    assert!(!text.contains("PAY-1 is Done, but") && text.contains("PAY-3 is Done, but 2 of its commits are not in this branch"), "{text}");
}

/// SF-01, SF-02: Two branches change the same file, and both agents learn it before somebody merges.
#[test]
fn sf_01_sf_02_unmerged_work_on_the_same_files_is_named_at_a_claim_and_a_handover() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "claude");
    git(&anna.folder, &["init", "-q", "--initial-branch", "main"]);
    git(&anna.folder, &["config", "user.name", "anna"]);
    git(&anna.folder, &["config", "user.email", "anna@example.invalid"]);
    let write = |files: &[&str], message: &str| {
        for file in files {
            let path = anna.folder.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, message).unwrap();
            git(&anna.folder, &["add", "--", file]);
        }
        commit(&anna, message)
    };
    write(&["src/cart.rs", "src/tax.rs", "src/other.rs"], "chore: begin");
    for (title, text) in [("Cart", ""), ("Tax", "It is in src/tax.rs"), ("Free", ""), ("Closed", ""), ("Größe", "")] {
        anna.ok(&["new", title, "--state", "todo", "--description", text]);
    }
    let started = |arguments: &[&str]| {
        let trace = world.root.0.join("trace");
        let _ = fs::remove_file(&trace);
        let output = anna.command(arguments).env_remove("GIT_TRACE2_PARENT_SID").env("GIT_TRACE2_EVENT", &trace).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let logs =
            fs::read_to_string(&trace).unwrap_or_default().lines().filter(|line| line.contains(r#""event":"start""#) && line.contains(r#""log""#)).count();
        (String::from_utf8(output.stdout).unwrap(), logs)
    };
    // Ben works on two and has finished a third, each on a branch that this clone has fetched.
    for (number, name, files) in
        [("1", "cart", &["src/cart.rs", "src/tax.rs", "docs/größe.md"][..]), ("5", "size", &["src/tax.rs"]), ("4", "closed", &["src/tax.rs", "src/cart.rs"])]
    {
        git(&anna.folder, &["checkout", "-q", "-b", name, "main"]);
        write(files, &format!("feat: {name}\n\nRefs PAY-{number}"));
        git(&anna.folder, &["update-ref", &format!("refs/remotes/origin/{name}"), "HEAD"]);
        git(&anna.folder, &["checkout", "-q", "main"]);
        git(&anna.folder, &["branch", "-q", "-D", name]);
    }
    let person = anna.at(anna.folder.clone(), anna.home.clone()).person();
    person.ok(&["set", "4", "--state", "done"]);
    assert_eq!(started(&["next", "3"]).1, 0, "nobody else has begun anything");
    anna.ok(&["release", "3"]);
    ben.ok(&["next", "1"]);
    ben.ok(&["next", "5"]);
    // At the claim the text says which file it is about.
    let (text, logs) = started(&["next", "2"]);
    let cart = "PAY-1 (ben, In Progress) has changed the same files, not merged yet: src/tax.rs on origin/cart\n";
    let size = "PAY-5 (ben, In Progress) has changed the same files, not merged yet: src/tax.rs on origin/size\n";
    assert!(text.contains(cart) && text.contains(size) && !text.contains("PAY-4"), "{text}");
    assert_eq!(logs, 2);
    // At the handover its commits do.
    git(&anna.folder, &["checkout", "-q", "-b", "tax", "main"]);
    write(&["src/cart.rs", "docs/größe.md"], "feat: tax\n\nRefs PAY-2");
    let fields = json_of(&anna, &["show", "2", "--json", "same_files"]);
    assert_eq!(
        fields["same_files"],
        json!([{"number": 1, "files": ["docs/größe.md", "src/cart.rs", "src/tax.rs"], "branch": "origin/cart"}, {"number": 5, "files": ["src/tax.rs"], "branch": "origin/size"}])
    );
    let (text, _) = started(&["finish", "2", "Taxes are in the cart"]);
    assert!(
        text.starts_with(
            "PAY-2 Review\nPAY-1 (ben, In Progress) has changed the same files, not merged yet: docs/größe.md, src/cart.rs, src/tax.rs on origin/cart\n"
        ),
        "{text}"
    );
    // Rebased and merged here, it is no news any more, although the old commit is still there.
    git(&anna.folder, &["cherry-pick", "origin/size"]);
    let fields = json_of(&anna, &["show", "2", "--json", "same_files"]);
    assert_eq!(fields["same_files"].as_array().unwrap().len(), 1, "{fields}");
    // Neither is it after a squash, which leaves the old commits on their branch.
    let begin = git(&anna.folder, &["rev-parse", "HEAD"]);
    write(&["src/cart.rs"], "feat: the cart as one commit\n\nRefs PAY-1");
    assert_eq!(json_of(&anna, &["show", "2", "--json", "same_files"]), json!({"same_files": []}));
    git(&anna.folder, &["reset", "-q", "--hard", begin.trim()]);
    git(&anna.folder, &["merge", "-q", "--no-gpg-sign", "-s", "ours", "-m", "Merge", "origin/cart"]);
    assert_eq!(json_of(&anna, &["show", "2", "--json", "same_files"]), json!({"same_files": []}));
    // Nothing about it can stop a claim: without a Git history there is just nothing to say.
    fs::remove_dir_all(anna.folder.join(".git")).unwrap();
    assert!(anna.ok(&["next", "3"]).starts_with("PAY-3 In Progress"));
}
