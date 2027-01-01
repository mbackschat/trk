//! One tracker in several repositories of one computer, `docs/specs/storage.md#several-repositories-on-one-computer`.
use crate::{
    cli::{Desk, World},
    kit::git,
    queue::queue,
    retry::unread,
};
use serde_json::Value;
use std::fs;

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

/// What waits somewhere is neither lost nor carried to another tracker.
#[test]
fn mr_08_a_repository_joins_without_a_loss_and_only_the_same_tracker() {
    let (world, core) = World::new("sqlite");
    core.ok(&["new", "One", "--state", "todo"]);
    core.ok(&["new", "Two", "--state", "todo"]);
    let client = beside(&core, "client");
    let data = core.home.join("data/trk/copies");
    let folders = || fs::read_dir(&data).unwrap().map(|entry| entry.unwrap().path()).collect::<Vec<_>>();
    works(&core, "s1", &["next", "1"]);
    // As an earlier trk has left it: the second repository has a claim and a note of its own, and knows nothing of the first.
    works(&client, "s1", &["ls"]);
    let own = folders()
        .into_iter()
        .find(|folder| folder.join("place.json").exists() && fs::read_to_string(folder.join("place.json")).unwrap().contains("client"))
        .unwrap();
    fs::remove_dir_all(&own).unwrap();
    let hidden = core.home.join("hidden");
    let first = folders().remove(0);
    fs::rename(&first, &hidden).unwrap();
    works(&client, "s1", &["next", "2"]);
    works(&client, "s1", &["note", "2", "Waits here"]);
    fs::rename(&hidden, &first).unwrap();
    // It still works alone and says why, until its note is delivered. Then it takes its claim along.
    assert!(refused(&client, "s1", &["note", "1", "From the client"]).contains("a note waits here"));
    works(&client, "s1", &["flush"]);
    works(&client, "s1", &["note", "1", "From the client"]);
    works(&core, "s1", &["finish", "2", "Done from the first"]);
    assert!(core.ok(&["show", "2", "--json", "progress"]).contains("Waits here"));
    // A copy of the tracker has the same contents and the same claims, and another member has claims of their own.
    let copy = beside(&core, "trial");
    let file = world.root.0.join("trial.db");
    rusqlite::Connection::open(core.home.join("data/trk/pay.db")).unwrap().execute("VACUUM INTO ?1", [file.to_str().unwrap()]).unwrap();
    for name in ["config.toml", "local.toml"] {
        let path = copy.folder.join(".trk").join(name);
        if let Ok(text) = fs::read_to_string(&path) {
            let text = text.lines().filter(|line| !line.starts_with("path")).map(|line| format!("{line}\n")).collect::<String>();
            fs::write(&path, text.replace("backend = \"sqlite\"", &format!("backend = \"sqlite\"\npath = \"{}\"", file.display()))).unwrap();
        }
    }
    assert!(refused(&copy, "s1", &["note", "1", "In the trial"]).contains("is held by"));
    let ben = client.command(&["note", "1", "From ben"]).env("TRK_MEMBER", "ben").env("TRK_SESSION", "s1").output().unwrap();
    assert!(!ben.status.success());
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
        git(&desk.folder, &["config", "user.name", "Anna"]);
        git(&desk.folder, &["config", "user.email", "anna@example.invalid"]);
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
    let found: Value = serde_json::from_str(&client.ok(&["commits", "1", "--json"])).unwrap();
    assert!(found.as_array().unwrap().iter().any(|commit| commit["repository"] == "client"), "{found}");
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
    let card = of("research").join("place.json");
    let mut text: Value = serde_json::from_str(&fs::read_to_string(&card).unwrap()).unwrap();
    text.as_object_mut().unwrap().remove("joined").unwrap();
    fs::write(&card, text.to_string()).unwrap();
    let lock = fs::File::open(of("research").join("used.lock")).unwrap();
    lock.lock_shared().unwrap();
    running.fails(1, &["note", "1", "Too early"], &["another trk command is running here"]);
    lock.unlock().unwrap();
    running.ok(&["note", "1", "Now"]);
}
