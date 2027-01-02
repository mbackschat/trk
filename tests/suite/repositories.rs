//! One tracker in several repositories of one computer, `docs/specs/storage.md#several-repositories-on-one-computer`.
use crate::{
    cli::{Desk, World},
    kit::git,
    queue::queue,
    retry::unread,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Another repository of the same person on the same computer, with the same tracker.
fn beside(desk: &Desk, name: &str) -> Desk {
    let folder = desk.folder.with_file_name(name);
    fs::create_dir_all(folder.join(".trk")).unwrap();
    for file in ["config.toml", "local.toml"] {
        if let Ok(text) = fs::read(desk.folder.join(".trk").join(file)) {
            fs::write(folder.join(".trk").join(file), text).unwrap();
        }
    }
    desk.at(folder, desk.home.clone())
}

/// Nobody has told Git on this computer who they are, as on a machine that only runs tests.
fn named(folder: &Path) {
    git(folder, &["config", "user.name", "Anna"]);
    git(folder, &["config", "user.email", "anna@example.invalid"]);
}

fn said(desk: &Desk, session: &str, arguments: &[&str]) -> (bool, String) {
    let output = desk.command(arguments).env("TRK_SESSION", session).output().unwrap();
    (output.status.success(), String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap())
}

fn works(desk: &Desk, session: &str, arguments: &[&str]) -> String {
    let (fine, text) = said(desk, session, arguments);
    assert!(fine, "{arguments:?}: {text}");
    text
}

fn refused(desk: &Desk, session: &str, arguments: &[&str]) -> String {
    let (fine, text) = said(desk, session, arguments);
    assert!(!fine, "{arguments:?}: {text}");
    text
}

/// One issue, one claim, one handover, and work in three repositories.
#[test]
fn mr_07_a_session_works_on_its_claim_from_every_repository() {
    let (_world, core) = World::new("server");
    let (client, research) = (beside(&core, "client"), beside(&core, "research"));
    core.ok(&["new", "Save", "--state", "todo", "--criterion", "core", "--criterion", "client", "--criterion", "research"]);
    core.ok(&["new", "Other", "--state", "todo"]);
    works(&core, "s1", &["next", "1"]);
    works(&core, "s1", &["note", "1", "Guards are published", "--met", "1"]);
    works(&client, "s1", &["note", "1", "The client uses them", "--met", "2"]);
    // Nobody else gets in, wherever they are.
    for desk in [&core, &client, &research] {
        for command in [&["note", "1", "Not mine"][..], &["finish", "1", "Not mine", "--met", "3"]] {
            assert!(refused(desk, "s2", command).contains("claimed by another session"), "{command:?}");
        }
    }
    works(&research, "s1", &["finish", "1", "All three use them", "--met", "3"]);
    // A command that is repeated elsewhere, because its reply was lost, changes nothing a second time.
    works(&client, "s1", &["finish", "1", "All three use them", "--met", "3"]);
    let issue: Value = serde_json::from_str(&core.ok(&["show", "1", "--json", "criteria,comments,progress"])).unwrap();
    let all = issue.to_string();
    for words in ["Guards are published", "The client uses them", "All three use them"] {
        assert_eq!(all.matches(words).count(), 1, "{words}: {all}");
    }
    assert!(issue["criteria"].as_array().unwrap().iter().all(|point| point["done"] == true), "{issue}");
    // A session that ended in one repository is replaced from another one.
    works(&client, "s1", &["next", "2"]);
    works(&research, "s2", &["next", "2", "--take-over"]);
    assert!(refused(&client, "s1", &["note", "2", "Late"]).contains("claimed by another session"));
    works(&core, "s2", &["note", "2", "Goes on"]);
}

/// Points a repository at another file, as somebody does for a trial, or back at the tracker.
fn points_at(desk: &Desk, file: Option<&Path>) {
    for name in ["config.toml", "local.toml"] {
        let path = desk.folder.join(".trk").join(name);
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let text: String = text.lines().filter(|line| !line.starts_with("path")).map(|line| format!("{line}\n")).collect();
        let place = file.map(|file| format!("\npath = \"{}\"", file.display())).unwrap_or_default();
        fs::write(&path, text.replace("backend = \"sqlite\"", &format!("backend = \"sqlite\"{place}"))).unwrap();
    }
}

/// A tracker with the same contents, numbers and claims.
fn copied(world: &World, desk: &Desk) -> PathBuf {
    let file = world.root.0.join("trial.db");
    rusqlite::Connection::open(desk.home.join("data/trk/pay.db")).unwrap().execute("VACUUM INTO ?1", [file.to_str().unwrap()]).unwrap();
    file
}

fn progress(desk: &Desk, number: &str) -> String {
    desk.ok(&["show", number, "--fresh", "--json", "progress"])
}

/// As after an update: each has worked alone, both have a claim and a note, and neither knows of the other.
#[test]
fn mr_08_repositories_that_worked_alone_join_without_a_loss() {
    let (_world, core) = World::new("sqlite");
    core.ok(&["new", "One", "--state", "todo"]);
    core.ok(&["new", "Two", "--state", "todo"]);
    let client = beside(&core, "client");
    works(&core, "s1", &["next", "1"]);
    works(&core, "s1", &["note", "1", "Waits in the first"]);
    let copies = core.home.join("data/trk/copies");
    let first = fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path();
    let hidden = core.home.join("hidden");
    fs::rename(&first, &hidden).unwrap();
    works(&client, "s1", &["next", "2"]);
    works(&client, "s1", &["note", "2", "Waits in the second"]);
    fs::rename(&hidden, &first).unwrap();
    works(&client, "s1", &["note", "1", "From the second"]);
    works(&core, "s1", &["finish", "2", "Done from the first"]);
    works(&core, "s1", &["finish", "1", "Done"]);
    let (one, two) = (progress(&core, "1"), progress(&core, "2"));
    assert!(one.contains("Waits in the first") && one.contains("From the second") && two.contains("Waits in the second"), "{one}{two}");
}

/// Three commands at once, one of which brings the repositories together.
#[test]
fn mr_08_nothing_is_stranded_while_repositories_join() {
    let (_world, core) = World::new("sqlite");
    core.ok(&["new", "One", "--state", "todo"]);
    works(&core, "s1", &["next", "1"]);
    let client = beside(&core, "client");
    let all: Vec<_> = ["first", "second", "third"]
        .iter()
        .map(|words| client.command(&["note", "1", words]).env("TRK_SESSION", "s1").spawn().unwrap())
        .collect::<Vec<_>>()
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    works(&core, "s1", &["finish", "1", "Done"]);
    let found = progress(&core, "1");
    for (words, output) in ["first", "second", "third"].iter().zip(all) {
        // One that met the other's move is told to repeat. What was reported as saved is there.
        assert_eq!(output.status.success(), found.contains(words), "{words}: {output:?} {found}");
    }
}

/// Whoever goes to another tracker takes nothing along that the others still use, and finds it again when they come back.
#[test]
fn mr_08_a_repository_that_leaves_takes_no_note_of_the_others() {
    let (world, core) = World::new("sqlite");
    let client = beside(&core, "client");
    for title in ["One", "Two"] {
        core.ok(&["new", title, "--state", "todo"]);
    }
    client.ok(&["ls"]);
    let trial = copied(&world, &core);
    works(&client, "s1", &["next", "1"]);
    works(&client, "s1", &["note", "1", "Precious"]);
    points_at(&core, Some(&trial));
    works(&core, "s1", &["new", "Only a trial", "--claim"]);
    assert!(works(&client, "s1", &["flush"]).contains("1 confirmed"));
    assert!(!progress(&core, "1").contains("Precious"));
    works(&client, "s1", &["next", "2"]);
    works(&client, "s1", &["note", "2", "While the other was away"]);
    points_at(&core, None);
    works(&core, "s1", &["finish", "2", "Back again"]);
    assert!(progress(&client, "1").contains("Precious") && progress(&client, "2").contains("While the other was away"));
    // The same words are no claim in a copy, although it knows the run.
    points_at(&client, Some(&trial));
    client.ok(&["ls", "--fresh"]);
    let why = refused(&client, "s1", &["note", "2", "In the trial"]);
    assert!(why.contains("PAY-2 is not claimed"), "{why}");
}

/// A tracker that moves house: whoever gets there first brings along what waits, of all of them.
#[test]
fn mr_08_claims_follow_a_tracker_to_its_new_place() {
    let (world, core) = World::new("sqlite");
    let (client, research) = (beside(&core, "client"), beside(&core, "research"));
    core.ok(&["new", "One", "--state", "todo"]);
    for desk in [&client, &research] {
        desk.ok(&["ls"]);
    }
    works(&client, "s1", &["next", "1"]);
    works(&client, "s1", &["note", "1", "Before the move"]);
    let new = copied(&world, &core);
    for desk in [&core, &client, &research] {
        points_at(desk, Some(&new));
    }
    works(&core, "s1", &["finish", "1", "After the move"]);
    assert_eq!(works(&client, "s1", &["flush"]), "No pending notes\n");
    assert!(progress(&research, "1").contains("Before the move"));
}

/// Two go to the new address one after the other, and the second has worked in between. That comes along too, and once.
#[test]
fn mr_08_what_came_after_the_first_had_moved_follows() {
    let (world, core) = World::new("sqlite");
    let client = beside(&core, "client");
    core.ok(&["new", "One", "--state", "todo"]);
    client.ok(&["ls"]);
    works(&client, "s1", &["next", "1"]);
    works(&client, "s1", &["note", "1", "In time"]);
    let new = copied(&world, &core);
    points_at(&core, Some(&new));
    works(&core, "s1", &["flush"]);
    works(&core, "s1", &["note", "1", "From the new place"]);
    works(&client, "s1", &["note", "1", "Too late"]);
    points_at(&client, Some(&new));
    assert!(works(&client, "s1", &["flush"]).contains("2 confirmed"));
    points_at(&client, None);
    client.ok(&["ls"]);
    points_at(&client, Some(&new));
    assert_eq!(works(&client, "s1", &["flush"]), "No pending notes\n");
    let found = progress(&client, "1");
    assert!(["In time", "From the new place", "Too late"].iter().all(|words| found.matches(words).count() == 1), "{found}");
}

/// The address can change while a command is interrupted, a delivery has failed or a note is just being written. Nothing of that stays behind.
#[test]
fn mr_08_what_was_unfinished_follows_to_the_new_address() {
    let (world, core) = World::new("sqlite");
    let (client, slow) = (beside(&core, "client"), beside(&core, "slow"));
    core.ok(&["new", "One", "--state", "todo"]);
    client.ok(&["ls"]);
    slow.ok(&["ls"]);
    works(&client, "s1", &["next", "1"]);
    works(&client, "s1", &["note", "1", "Before"]);
    let tracker = core.home.join("data/trk/pay.db");
    let new = copied(&world, &core);
    points_at(&core, Some(&new));
    works(&core, "s1", &["ls"]);
    works(&client, "s1", &["note", "1", "Between"]);
    // People notice the change by a delivery that fails.
    let away = tracker.with_extension("away");
    fs::rename(&tracker, &away).unwrap();
    fs::create_dir(&tracker).unwrap();
    refused(&client, "s1", &["flush"]);
    fs::remove_dir(&tracker).unwrap();
    fs::rename(&away, &tracker).unwrap();
    points_at(&client, Some(&new));
    works(&client, "s1", &["ls"]);
    // As from a command that began with the former address and ends after this repository has left that.
    works(&slow, "s1", &["note", "1", "Late"]);
    works(&client, "s1", &["finish", "1", "Done"]);
    let found = progress(&client, "1");
    assert!(["Before", "Between", "Late"].iter().all(|words| found.matches(words).count() == 1), "{found}");
}

/// A repository works alone for a moment because another command still runs in it. If its command is interrupted then and the address changes, the
/// command still has to be known after the way back.
#[test]
fn mr_08_an_interrupted_command_is_kept_when_the_address_changes() {
    let (world, core) = World::new("sqlite");
    let (client, research) = (beside(&core, "client"), beside(&core, "research"));
    for desk in [&core, &client, &research] {
        desk.ok(&["ls"]);
    }
    let all = fs::read_dir(core.home.join("data/trk/copies")).unwrap().map(|entry| entry.unwrap().path());
    let own = all.into_iter().find(|folder| fs::read_to_string(folder.join("place.json")).unwrap().contains("research")).unwrap();
    fs::remove_file(own.join("joined")).unwrap();
    let running = fs::File::open(own.join("used.lock")).unwrap();
    running.lock_shared().unwrap();
    unread(&research, &["new", "Once", "--state", "todo"]);
    running.unlock().unwrap();
    assert!(own.join("attempts").read_dir().unwrap().next().is_some(), "it is kept in the folder of this repository");
    points_at(&research, Some(&copied(&world, &core)));
    research.ok(&["ls"]);
    points_at(&research, None);
    research.ok(&["new", "Once", "--state", "todo"]);
    assert_eq!(core.ok(&["ls", "--json", "number"]), "[{\"number\":1}]\n");
}

/// A repository that was alone in a trial comes to others. What it did there stays in the trial and hinders nobody.
#[test]
fn mr_08_a_trial_of_one_repository_does_not_reach_the_others() {
    let (world, core) = World::new("sqlite");
    for title in ["One", "Two"] {
        core.ok(&["new", title, "--state", "todo"]);
    }
    let client = beside(&core, "client");
    let trial = copied(&world, &core);
    points_at(&client, Some(&trial));
    works(&client, "s1", &["next", "2"]);
    works(&client, "s1", &["note", "2", "Only a trial"]);
    works(&core, "s1", &["next", "1"]);
    works(&core, "s1", &["note", "1", "Real"]);
    points_at(&client, None);
    works(&client, "s1", &["note", "1", "From the client"]);
    works(&core, "s1", &["finish", "1", "Done"]);
    let found = progress(&core, "1");
    assert!(found.contains("Real") && found.contains("From the client") && core.ok(&["show", "2"]).starts_with("PAY-2 Todo"), "{found}");
    points_at(&client, Some(&trial));
    assert!(works(&client, "s1", &["flush"]).contains("1 confirmed"));
}

/// What was done in a trial stays there and keeps nobody from the real work.
#[test]
fn mr_08_coming_back_from_a_trial_finds_everything_as_it_was() {
    let (world, core) = World::new("sqlite");
    let client = beside(&core, "client");
    core.ok(&["new", "One", "--state", "todo"]);
    core.ok(&["new", "Two", "--state", "todo"]);
    client.ok(&["ls"]);
    works(&client, "s1", &["next", "1"]);
    let trial = copied(&world, &core);
    points_at(&client, Some(&trial));
    works(&client, "s1", &["next", "2"]);
    works(&client, "s1", &["note", "2", "Only a trial"]);
    points_at(&client, None);
    let hint = "For the former address of this tracker a note waits. It is there again as soon as this repository has that address\n";
    assert_eq!(works(&client, "s1", &["flush"]), format!("No pending notes\n{hint}"));
    works(&client, "s1", &["note", "1", "Real again"]);
    works(&core, "s1", &["finish", "1", "Done"]);
    assert!(progress(&core, "1").contains("Real again") && !progress(&core, "2").contains("Only a trial"));
    points_at(&client, Some(&trial));
    assert!(works(&client, "s1", &["flush"]).contains("1 confirmed"));
}

/// Several commands meet a changed address at once. Each either works in the right folder or says that it has to be repeated.
#[test]
fn mr_08_commands_at_the_moment_of_a_move_lose_nothing() {
    let (world, core) = World::new("sqlite");
    let client = beside(&core, "client");
    for title in ["One", "Two", "Three"] {
        core.ok(&["new", title, "--state", "todo"]);
    }
    client.ok(&["ls"]);
    let new = copied(&world, &core);
    points_at(&client, Some(&new));
    let all: Vec<_> = ["s1", "s2", "s3"].iter().map(|one| (one, client.command(&["next"]).env("TRK_SESSION", one).spawn().unwrap())).collect();
    for (session, child) in all {
        let output = child.wait_with_output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success(), "{text}");
        works(&client, session, &["finish", &text[4..5], "Done"]);
    }
}

/// The process ended after it had noted where everything goes, and before it was there.
#[test]
fn mr_08_an_interrupted_join_is_done_again_with_everything() {
    let (_world, core) = World::new("sqlite");
    core.ok(&["new", "One", "--state", "todo"]);
    works(&core, "s1", &["next", "1"]);
    works(&core, "s1", &["note", "1", "Only copy"]);
    let own = fs::read_dir(core.home.join("data/trk/copies")).unwrap().next().unwrap().unwrap().path();
    fs::write(own.join("joined"), "pay-000000000000").unwrap();
    fs::create_dir_all(core.home.join("data/trk/shared/draft-left")).unwrap();
    // Two others meet at the same address before it goes on, and find what it has.
    let research = beside(&core, "research");
    research.ok(&["ls"]);
    let client = beside(&core, "client");
    works(&client, "s1", &["finish", "1", "Done"]);
    assert!(progress(&client, "1").contains("Only copy") && !core.home.join("data/trk/shared/draft-left").exists());
}

/// A repository that has used its own folder for longer changes nothing for those that share already.
#[test]
fn mr_08_an_older_repository_joins_the_others() {
    let (world, core) = World::new("sqlite");
    core.ok(&["new", "One", "--state", "todo"]);
    let older = beside(&core, "older");
    points_at(&older, Some(&copied(&world, &core)));
    older.ok(&["ls"]);
    let client = beside(&core, "client");
    works(&client, "s1", &["next", "1"]);
    works(&client, "s1", &["note", "1", "Waits"]);
    points_at(&older, None);
    works(&older, "s1", &["note", "1", "From the older one"]);
    works(&client, "s1", &["finish", "1", "Done"]);
    let found = progress(&core, "1");
    assert!(found.contains("Waits") && found.contains("From the older one"), "{found}");
}

/// The commits of an issue, wherever they are on this computer.
#[test]
fn mr_09_the_commits_of_an_issue_are_found_in_every_repository() {
    let (_world, core) = World::new("server");
    let (client, research) = (beside(&core, "client"), beside(&core, "research"));
    core.ok(&["new", "Save", "--state", "todo"]);
    core.ok(&["new", "Alone", "--state", "todo"]);
    for (desk, subject) in [(&core, "feat: guards"), (&client, "feat: use the guards")] {
        git(&desk.folder, &["init", "-q", "-b", "main"]);
        named(&desk.folder);
        git(&desk.folder, &["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", subject, "-m", "Refs PAY-1"]);
    }
    // As long as nobody works in a second one, nothing is different.
    let alone = core.ok(&["commits", "1"]);
    assert!(alone.contains(" names feat: guards") && !alone.contains("searched") && !core.ok(&["commits", "1", "--json"]).contains("repository"), "{alone}");
    assert!(core.ok(&["commits", "2"]).ends_with("no commit in this repository names PAY-2\n"));
    client.ok(&["ls"]);
    research.ok(&["ls"]);
    for desk in [&core, &client] {
        let all = desk.ok(&["commits", "1"]);
        assert!(all.contains(" client names feat: use the guards") && all.contains("names feat: guards"), "{all}");
        assert!(all.contains("searched here and in ") && all.contains("no Git history in research"), "{all}");
    }
    // Each is marked by what its own remote has (found in a trial with three repositories, 2027-01-01).
    let here = |text: String| text.matches("(not pushed)").count();
    assert_eq!(here(core.ok(&["commits", "1"])), 0, "nobody can push without a remote");
    git(&client.folder, &["remote", "add", "origin", "nowhere"]);
    assert_eq!((here(core.ok(&["commits", "1"])), here(client.ok(&["commits", "1"]))), (1, 1));
    git(&core.folder, &["remote", "add", "origin", "nowhere"]);
    works(&core, "s1", &["next", "1"]);
    let left = works(&core, "s1", &["finish", "1", "Both are in place"]);
    assert!(left.contains("not pushed yet: 1 commit in ") && left.contains(", 1 commit in client ("), "{left}");
    let found: Value = serde_json::from_str(&client.ok(&["commits", "1", "--json"])).unwrap();
    assert!(found.as_array().unwrap().iter().any(|commit| commit["repository"] == "client"), "{found}");
    // A hash is found wherever it is, and the release notes count the work in every repository.
    let hash = git(&client.folder, &["rev-parse", "HEAD"]);
    assert!(core.ok(&["commits", &hash[..9]]).contains(" client names feat: use the guards"));
    core.fails(1, &["commits", "abcdef1234"], &["git log: "]);
    core.ok(&["milestone", "Saving"]);
    let person = core.at(core.folder.clone(), core.home.clone()).person();
    person.ok(&["set", "1", "--milestone", "M1", "--state", "done"]);
    assert!(!research.ok(&["changelog", "M1"]).contains("Without a summary"));
    // Another clone of one of them has the same commits and the same name, and adds neither.
    let again = beside(&client, "again/client");
    fs::remove_dir_all(&again.folder).unwrap();
    git(&core.home, &["clone", "-q", &client.folder.display().to_string(), &again.folder.display().to_string()]);
    let again = beside(&client, "again/client");
    let all = again.ok(&["commits", "1"]);
    assert!(all.matches("feat: use the guards").count() == 1 && !all.contains("again/client"), "{all}");
    assert!(all.contains("/client, research") || all.contains("/client, "), "{all}");
    // One that has been deleted is no longer searched.
    fs::remove_dir_all(&research.folder).unwrap();
    assert!(!core.ok(&["commits", "1"]).contains("research"));
}

/// An issue for two repositories is work for both, and only one session gets it.
#[test]
fn mr_10_an_issue_in_two_queues_is_ready_in_both_and_claimed_once() {
    let (_world, web) = World::new("server");
    let api = beside(&web, "api");
    web.ok(&["label", "web", "api"]);
    web.ok(&["label", "--group", "Repository", "web", "api"]);
    web.ok(&["new", "Currency", "--state", "todo", "--priority", "high", "--label", "web,api"]);
    web.ok(&["new", "Logo", "--state", "todo", "--label", "web"]);
    queue(&web, "web");
    queue(&api, "api");
    for (desk, name) in [(&web, "web"), (&api, "api")] {
        assert!(desk.ok(&["ls", "--ready", "--label", name]).contains("PAY-1"), "{name}");
    }
    assert!(works(&api, "s1", &["next"]).starts_with("PAY-1 In Progress"));
    assert!(works(&web, "s2", &["next"]).starts_with("PAY-2 In Progress"));
    works(&web, "s1", &["finish", "1", "Both show it"]);
}

/// A command whose reply never arrived is the same command in the next repository. While another one runs, nothing is taken away from it.
#[test]
fn mr_07_mr_08_an_interrupted_command_goes_on_elsewhere_and_a_running_one_is_left_alone() {
    let (_world, core) = World::new("sqlite");
    let client = beside(&core, "client");
    core.ok(&["ls"]);
    client.ok(&["ls"]);
    unread(&core, &["new", "Once", "--state", "todo"]);
    client.ok(&["new", "Once", "--state", "todo"]);
    assert_eq!(client.ok(&["ls", "--json", "number"]), "[{\"number\":1}]\n");
    unread(&client, &["next", "1"]);
    assert!(core.ok(&["next", "1"]).starts_with("PAY-1 In Progress"));
    let running = beside(&core, "research");
    running.ok(&["ls"]);
    let copies = core.home.join("data/trk/copies");
    let of = |name: &str| {
        let all = fs::read_dir(&copies).unwrap().map(|entry| entry.unwrap().path());
        all.into_iter().find(|folder| fs::read_to_string(folder.join("place.json")).unwrap().contains(name)).unwrap()
    };
    // As if it had not joined yet.
    fs::remove_file(of("research").join("joined")).unwrap();
    let lock = fs::File::open(of("research").join("used.lock")).unwrap();
    lock.lock_shared().unwrap();
    running.fails(1, &["note", "1", "Too early"], &["Another trk command is running in research"]);
    lock.unlock().unwrap();
    running.ok(&["note", "1", "Now"]);
}

/// Whoever wants to know who shares the tracker had to go into each repository (TRK-329).
#[test]
fn mr_08_trk_use_names_the_repositories_that_share_the_tracker() {
    let (_world, core) = World::new("sqlite");
    core.ok(&["label", "Api"]);
    assert_eq!(core.ok(&["use"]).lines().count(), 1, "nothing about a repository alone");
    let (client, research) = (beside(&core, "client"), beside(&core, "research"));
    let local = client.folder.join(".trk/local.toml");
    let text = fs::read_to_string(&local).unwrap();
    fs::write(&local, text.replace("key = \"PAY\"", "key = \"PAY\"\nqueue = \"api\"") + "\n[views]\napi = [\"--label\", \"Api\"]\n").unwrap();
    client.ok(&["ls"]);
    research.ok(&["ls"]);
    let list = core.ok(&["use"]);
    assert!(list.ends_with("claims and notes are shared by: here, client (queue api), research\n") && list.lines().count() == 2, "{list}");
    assert!(client.ok(&["use"]).contains("shared by: here (queue api), "));
    // As if it had been interrupted before it joined.
    let copies = core.home.join("data/trk/copies");
    let all = fs::read_dir(&copies).unwrap().map(|entry| entry.unwrap().path());
    let folder = all.into_iter().find(|folder| fs::read_to_string(folder.join("place.json")).unwrap().contains("research")).unwrap();
    fs::remove_file(folder.join("joined")).unwrap();
    fs::create_dir_all(folder.join("attempts")).unwrap();
    fs::write(folder.join("attempts/one"), "{}").unwrap();
    let list = core.ok(&["use"]);
    assert!(
        list.contains("research does not share its claims yet: an interrupted command waits there. Repeat it") && !list.contains("api), research"),
        "{list}"
    );
}

/// A remote can be given another address at any time. Nothing may then cross from one tracker to the other, and the way back is open.
#[test]
fn mr_08_a_remote_with_another_address_shares_nothing() {
    let (world, here) = World::unset("git");
    let root = &world.root.0;
    let other = here.at(world.joins(&here, "ben", "claude").folder, here.home.clone());
    for name in ["one.git", "two.git"] {
        git(root, &["init", "-q", "--bare", name]);
    }
    let address = |name: &str| root.join(name).display().to_string();
    for desk in [&here, &other] {
        git(&desk.folder, &["remote", "add", "issues", &address("one.git")]);
    }
    here.ok(&["init", "shop", "--key", "PAY", "--remote", "issues"]);
    other.ok(&["init", "shop", "--key", "PAY", "--remote", "issues", "--existing"]);
    works(&here, "s1", &["new", "First", "--claim"]);
    works(&other, "s1", &["note", "1", "From the other"]);
    // Another tracker with the same key and the same numbers.
    git(&other.folder, &["remote", "set-url", "issues", &address("two.git")]);
    let third = here.at(root.join("third"), here.home.clone());
    git(root, &["clone", "-q", &address("two.git"), "third"]);
    named(&third.folder);
    git(&third.folder, &["remote", "rename", "origin", "issues"]);
    third.ok(&["init", "shop", "--key", "PAY", "--remote", "issues"]);
    works(&other, "s1", &["new", "Second", "--claim"]);
    works(&here, "s1", &["note", "1", "Still mine"]);
    works(&third, "s1", &["note", "1", "Of the second tracker"]);
    git(&other.folder, &["remote", "set-url", "issues", &address("one.git")]);
    works(&other, "s1", &["finish", "1", "Back again"]);
    let first: Value = serde_json::from_str(&here.ok(&["show", "1", "--json", "title,progress"])).unwrap();
    assert!(first["title"] == "First" && first.to_string().contains("Still mine") && !first.to_string().contains("Of the second"), "{first}");
    // As long as nobody can tell which tracker it is, nothing is stored for either.
    git(&other.folder, &["remote", "set-url", "--add", "--push", "issues", &address("one.git")]);
    git(&other.folder, &["remote", "set-url", "--add", "--push", "issues", &address("two.git")]);
    assert!(refused(&other, "s1", &["new", "Nowhere"]).contains("the address of the tracker has changed and cannot be read"));
}

/// Git reads a relative address from the repository, wherever the command is given.
#[test]
fn mr_08_the_same_relative_address_in_two_places_means_two_trackers() {
    let (world, desk) = World::unset("git");
    let mut all = Vec::new();
    for place in ["p1", "p2"] {
        let around = world.root.0.join(place);
        fs::create_dir_all(around.join("a")).unwrap();
        git(&around, &["init", "-q", "--bare", "x.git"]);
        git(&around.join("a"), &["init", "-q"]);
        named(&around.join("a"));
        git(&around.join("a"), &["remote", "add", "issues", "../x.git"]);
        let desk = desk.at(around.join("a"), desk.home.clone());
        desk.ok(&["init", "shop", "--key", "PAY", "--remote", "issues"]);
        works(&desk, "s1", &["new", place, "--claim"]);
        all.push(desk);
    }
    for desk in &all {
        works(desk, "s1", &["note", "1", "Mine"]);
        works(desk, "s1", &["flush"]);
    }
    assert!(!desk.home.join("data/trk/shared").exists());
}

/// The code that somebody needs next can wait on a branch of another repository.
#[test]
fn mr_09_a_claim_names_finished_work_that_another_repository_has_not_merged() {
    let (_world, core) = World::new("sqlite");
    let client = beside(&core, "client");
    core.ok(&["new", "Endpoint", "--state", "todo"]);
    core.ok(&["new", "Button", "--state", "todo", "--blocked-by", "1"]);
    for desk in [&core, &client] {
        git(&desk.folder, &["init", "-q", "-b", "main"]);
        named(&desk.folder);
        git(&desk.folder, &["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", "chore: begin"]);
    }
    client.ok(&["ls"]);
    works(&core, "s1", &["next", "1"]);
    git(&core.folder, &["checkout", "-q", "-b", "endpoint"]);
    git(&core.folder, &["commit", "-q", "--allow-empty", "--no-gpg-sign", "-m", "feat: endpoint", "-m", "Refs PAY-1"]);
    works(&core, "s1", &["finish", "1", "Endpoint is there"]);
    core.at(core.folder.clone(), core.home.clone()).person().ok(&["set", "1", "--state", "done"]);
    git(&core.folder, &["checkout", "-q", "main"]);
    let text = works(&client, "s1", &["next", "2"]);
    let name = core.folder.canonicalize().unwrap().file_name().unwrap().to_string_lossy().into_owned();
    assert!(text.contains(&format!("PAY-1 is Done, but its commit is not in the branch checked out in {name}: ")) && text.contains(" on endpoint\n"), "{text}");
    works(&client, "s1", &["release", "2"]);
    git(&core.folder, &["merge", "-q", "endpoint"]);
    assert!(!works(&client, "s1", &["next", "2"]).contains("but its commit"));
}

/// A recent copy says nothing about another tracker.
#[test]
fn mr_08_the_first_look_after_a_move_asks_the_new_tracker() {
    let (world, core) = World::new("sqlite");
    core.ok(&["new", "One", "--state", "todo"]);
    let trial = copied(&world, &core);
    core.ok(&["new", "Two", "--state", "todo"]);
    assert!(core.ok(&["ls"]).contains("PAY-2"));
    points_at(&core, Some(&trial));
    assert!(!core.ok(&["ls"]).contains("PAY-2"));
    points_at(&core, None);
    assert!(core.ok(&["ls"]).contains("PAY-2"));
}
