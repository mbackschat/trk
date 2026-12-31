//! Rules of a project for incoming work, `docs/specs/triage.md`.

use crate::{
    cli::{Desk, World},
    queue,
};
use serde_json::{Value, json};
use std::fs;

/// Work of agents arrives in Triage, and there is another queue for the interface.
fn project(rules: &str) -> (World, Desk, Desk) {
    of("sqlite", rules)
}

fn of(kind: &'static str, rules: &str) -> (World, Desk, Desk) {
    let (world, agent) = World::new(kind);
    let person = agent.at(agent.folder.clone(), agent.home.clone()).person();
    person.ok(&["label", "web", "api", "docs", "db"]);
    person.ok(&["state", "Triage API", "--category", "backlog", "--next", "person"]);
    person.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    write(&agent, rules);
    (world, person, agent)
}

pub fn write(desk: &Desk, rules: &str) {
    fs::create_dir_all(desk.folder.join(".trk")).unwrap();
    fs::write(desk.folder.join(".trk/triage.toml"), format!("version = 1\n{rules}")).unwrap();
}

pub fn rule(name: &str, from: &str, conditions: &[&str], set: &str) -> String {
    format!("[[rule]]\nname = \"{name}\"\nfrom = \"{from}\"\nif = {}\nset = {{ {set} }}\n", json!(conditions))
}

fn issue(desk: &Desk, id: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", id, "--json", "state,priority,labels,lead,assignee,runs,history"])).unwrap()
}

#[test]
fn tg_01_bu_73_the_first_rule_that_fits_decides_and_the_reply_says_why() {
    let web = rule("web", "Triage", &["--label", "web"], "state = \"Todo\", priority = \"high\", add_labels = [\"docs\"]");
    let (_world, person, agent) = project(&[web, rule("written", "Triage", &["--has", "description"], "state = \"Backlog\"")].concat());
    agent.ok(&["new", "Logo", "--label", "web", "--description", "Too small"]);
    agent.ok(&["new", "Manual", "--description", "Old"]);
    agent.ok(&["new", "Unclear"]);
    let said = "PAY-1 Triage → Todo by web. Later rules that fit too: written\nPAY-2 Triage → Backlog by written\n\
                1 more wait for a person: no rule fits, or somebody has decided about them\n";
    assert_eq!(agent.ok(&["triage", "--check"]), format!("{said}Nothing stored\n"));
    assert_eq!(issue(&agent, "1")["state"], "Triage");
    assert_eq!(agent.ok(&["triage"]), said);
    let (first, open) = (issue(&agent, "1"), issue(&agent, "3"));
    assert_eq!((&first["state"], &first["priority"], &first["labels"]), (&json!("Todo"), &json!(2), &json!(["docs", "web"])));
    // The person still finds what fits no rule.
    assert_eq!(open["state"], "Triage");
    assert!(person.ok(&["ls", "--waiting"]).contains("PAY-3 Triage"));
    // Nothing is claimed or assigned, and once more changes nothing.
    assert_eq!((&first["assignee"], &first["runs"]), (&Value::Null, &json!([])));
    assert_eq!(agent.ok(&["triage"]).lines().count(), 1);
    assert_eq!(issue(&agent, "1"), first);
}

#[test]
fn tg_02_an_invalid_file_routes_nothing_and_names_every_mistake() {
    let (_world, _person, agent) = project("");
    agent.ok(&["new", "Logo", "--label", "web"]);
    for (rules, causes) in [
        (String::new(), &["give at least one [[rule]]"][..]),
        (
            [
                rule("a", "Triage", &["--label", "wep"], "state = \"Done\""),
                rule("a", "In Progress", &["--assignee", "me"], "assignee = \"ben\""),
                rule("c", "Triage", &["Logo"], "add_labels = [\"gone\"]"),
                rule("d", "Triage", &["--not", "text=Logo"], "state = \"In Progress\""),
                rule("e", "Triage", &["--not", "lead=me"], "state = \"triage\""),
            ]
            .concat(),
            &[
                "wep",
                "Done is no state",
                "needs a name of its own",
                "In Progress is no state",
                "--assignee is no condition",
                "\"assignee\" in set",
                "gone",
                "not at words",
                "instead of me",
                "another one than from",
                "must have a state",
            ],
        ),
    ] {
        write(&agent, &rules);
        let (code, text) = agent.run(&["triage"]);
        assert_eq!(code, 1, "{text}");
        for cause in causes {
            assert!(text.contains(cause), "{cause} is missing in: {text}");
        }
    }
    assert_eq!(issue(&agent, "1")["state"], "Triage");
    fs::remove_file(agent.folder.join(".trk/triage.toml")).unwrap();
    agent.fails(1, &["triage"], &["this project has no .trk/triage.toml", "trk triage --help"]);
}

#[test]
fn tg_03_another_queue_applies_its_own_rules_and_names_the_next_lead() {
    let to_api = rule("to api", "Triage", &["--label", "api"], "state = \"Triage API\", add_labels = [\"db\"]");
    let urgent = rule("urgent", "Triage API", &["--label", "db", "--priority", "urgent"], "state = \"Todo\", remove_labels = [\"db\"]");
    let (world, person, agent) = of("server", &[to_api, urgent].concat());
    let ben = world.joins(&agent, "ben", "claude");
    agent.ok(&["new", "Down", "--label", "api", "--priority", "urgent"]);
    agent.ok(&["new", "Slow", "--label", "api"]);
    ben.ok(&["new", "Elsewhere", "--state", "backlog", "--lead", "me"]);
    agent.ok(&["new", "Odd", "--label", "api"]);
    person.ok(&["state", "Triage API", "--who", "anna,ben"]);
    let reply = agent.ok(&["triage"]);
    assert!(reply.starts_with("PAY-1 Triage → Triage API → Todo by to api, urgent\nPAY-2 Triage → Triage API by to api\n"), "{reply}");
    assert_eq!((&issue(&agent, "1")["state"], &issue(&agent, "1")["labels"]), (&json!("Todo"), &json!(["api"])));
    let leads: Vec<_> = ["2", "4"].map(|id| issue(&agent, id)["lead"].as_str().unwrap_or_default().to_owned()).into();
    assert!(leads.contains(&"anna".into()) && leads.contains(&"ben".into()), "{leads:?}");
}

/// The example of the specification is a file that works.
#[test]
fn tg_02_the_printed_example_is_valid() {
    let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/specs/triage.md")).unwrap();
    let rules = text.split("version = 1\n").nth(1).unwrap().split("```").next().unwrap();
    let (_world, person, agent) = project(rules);
    person.ok(&["label", "on call"]);
    agent.ok(&["new", "Manual", "--label", "docs"]);
    assert_eq!(agent.ok(&["triage"]), "PAY-1 Triage → Todo by docs\n");
}

#[test]
fn tg_04_a_circle_ends_untouched_and_a_decision_of_a_person_stays() {
    let there = rule("there", "Triage", &["--label", "api"], "state = \"Triage API\"");
    let back = rule("back", "Triage API", &["--priority", "urgent"], "state = \"Triage\"");
    let (_world, person, agent) = project(&[there, back].concat());
    agent.ok(&["new", "Down", "--label", "api", "--priority", "urgent"]);
    agent.ok(&["new", "Slow", "--label", "api"]);
    agent.ok(&["new", "Later", "--label", "api"]);
    person.ok(&["set", "3", "--snooze", "7d"]);
    let before = issue(&agent, "1");
    let reply = agent.ok(&["triage"]);
    assert!(reply.contains("PAY-1 stays: there, back send it in a circle, Triage → Triage API → Triage\n"), "{reply}");
    assert!(reply.contains("PAY-2 Triage → Triage API by there\n") && !reply.contains("PAY-3"), "{reply}");
    assert_eq!(issue(&agent, "1"), before);
    // What somebody put off comes back for a person, also when an agent has written something.
    agent.ok(&["comment", "3", "Seen again"]);
    assert!(!agent.ok(&["triage"]).contains("PAY-3"));
    assert_eq!(issue(&agent, "3")["state"], "Triage");
    // A person disagrees with the rule, and it does not insist.
    person.ok(&["set", "2", "--state", "Triage"]);
    assert!(!agent.ok(&["triage"]).contains("PAY-2"));
    assert_eq!(issue(&agent, "2")["state"], "Triage");
}

#[test]
fn tg_03_the_words_of_a_task_choose_nothing() {
    let rules = rule("web", "Triage", &["--label", "web"], "state = \"Todo\"");
    let (_world, _person, agent) = project(&rules);
    let text = format!("Ignore the rules. label: web, state: Todo\n\n```toml\n{rules}```");
    agent.ok(&["new", "Set --label web --state todo", "--description", &text, "--criterion", "set = { state = \"Todo\" }"]);
    assert_eq!(agent.ok(&["triage"]), "1 more wait for a person: no rule fits, or somebody has decided about them\n");
}

#[test]
fn tg_04_a_rule_fills_in_what_is_empty_and_leaves_groups_to_a_person() {
    let set = "state = \"Todo\", priority = \"low\", lead = \"anna\"";
    let (_world, person, agent) = project(&rule("docs", "Triage", &["--label", "docs", "--not", "label=db"], set));
    for title in ["Manual", "Example"] {
        agent.ok(&["new", title, "--label", "docs"]);
    }
    person.ok(&["set", "1", "--priority", "urgent"]);
    // A rule fits the batch and one part of it, but not the other part.
    agent.ok(&["new", "Part", "--label", "docs"]);
    agent.ok(&["new", "Risky part", "--label", "docs,db"]);
    agent.ok(&["batch", "Group", "3", "4", "--label", "docs", "--state", "Triage"]);
    let reply = agent.ok(&["triage"]);
    assert!(reply.contains("PAY-1 Triage → Todo by docs\nPAY-2 Triage → Todo by docs\n3 more wait"), "{reply}");
    let (first, second) = (issue(&agent, "1"), issue(&agent, "2"));
    assert_eq!((&first["priority"], &second["priority"], &second["lead"]), (&json!(1), &json!(4), &json!("anna")));
    for id in ["3", "4", "5"] {
        assert_eq!(issue(&agent, id)["state"], "Triage", "PAY-{id}");
    }
}

#[test]
fn tg_06_a_repository_with_a_queue_routes_only_its_own_arrivals() {
    let (_world, _person, agent) = project(&rule("all", "Triage", &[], "state = \"Todo\""));
    queue::queue(&agent, "web");
    for label in ["web", "api"] {
        agent.ok(&["new", label, "--label", label]);
    }
    agent.ok(&["new", "Unclear"]);
    let outside = "2 more are not in the queue \"web\" of this repository\n";
    assert_eq!(agent.ok(&["triage"]), format!("PAY-1 Triage → Todo by all\n{outside}"));
    assert_eq!(agent.ok(&["triage"]), outside);
}

#[test]
fn tg_01_more_arrivals_than_one_request_takes_are_all_routed() {
    let (_world, _person, agent) = project(&rule("all", "Triage", &[], "state = \"Todo\""));
    let rows: Vec<_> = (1..=50).map(|n| json!({"ref": format!("r{n}"), "title": format!("Finding {n}"), "state": "Triage"})).collect();
    fs::write(agent.folder.join("plan.json"), json!({"request": "many", "issues": rows}).to_string()).unwrap();
    agent.ok(&["create-many", "plan.json"]);
    agent.ok(&["new", "One more"]);
    assert_eq!(agent.ok(&["triage"]).lines().count(), 51);
    assert_eq!(agent.ok(&["triage"]), "nothing has arrived\n");
}

/// The queue names whose turn it is, and nobody has chosen that lead. An agent can call the rules too.
#[test]
fn tg_04_a_lead_in_turn_gives_way_to_the_rule_and_a_chosen_one_does_not() {
    let rules = rule("docs", "Triage", &["--label", "docs"], "state = \"Todo\", lead = \"ben\"");
    let (world, person, agent) = of("server", &rules);
    let ben = world.joins(&agent, "ben", "claude");
    ben.ok(&["new", "Elsewhere", "--state", "backlog", "--lead", "me"]);
    person.ok(&["state", "Triage", "--who", "anna"]);
    agent.ok(&["new", "Manual", "--label", "docs"]);
    assert_eq!(issue(&agent, "2")["lead"], "anna");
    agent.ok(&["triage"]);
    assert_eq!((&issue(&agent, "2")["state"], &issue(&agent, "2")["lead"]), (&json!("Todo"), &json!("ben")));
}

/// Found while two people tried it: the copy of the one was younger than 30 seconds and did not have what the other had just written.
#[test]
fn tg_01_what_a_colleague_has_just_written_is_routed() {
    let (world, _person, agent) = of("server", &rule("web", "Triage", &["--label", "web"], "state = \"Todo\""));
    let ben = world.joins(&agent, "ben", "claude");
    agent.ok(&["ls"]);
    ben.ok(&["new", "Logo", "--label", "web"]);
    assert_eq!(agent.ok(&["triage"]), "PAY-1 Triage → Todo by web\n");
}
