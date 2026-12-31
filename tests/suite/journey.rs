//! One issue from a private idea through a refused edit, another worker, a withdrawn approval and a failed landing, told by several people and
//! agents. The single rules have their own checks. This one looks for what gets lost between them. `docs/specs/workflows.md`.

use crate::{
    cli::{Desk, World},
    efficiency::Cost,
    repair::previous_settings,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const DECISION: &str = "docs/decisions/rounding.md";
const REPORT: &str = "https://example.invalid/tickets/PAY-1";

struct Team {
    world: World,
    /// Reports, decides and accepts.
    anna: Desk,
    /// Answers for the work.
    ivo: Desk,
    /// Two agents of different people.
    first: Desk,
    second: Desk,
    /// The issue, whose number differs after an upgrade.
    id: String,
}

fn read(desk: &Desk, id: &str, fields: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", id, "--fresh", "--json", fields])).unwrap()
}

/// Classified work with components, a form for bugs and a queue for what comes in. The upgraded one has a history from before.
fn team(kind: &'static str, upgraded: bool) -> Team {
    let (world, agent) = World::new(kind);
    if upgraded {
        previous_settings(&world);
        agent.ok(&["label", "Database", "CLI", "Bug"]);
        agent.ok(&["new", "From before", "--label", "CLI", "--state", "todo", "--criterion", "Still here"]);
        fs::write(agent.folder.join("map.json"), r#"{"label_groups":[{"name":"Component","labels":["Database","CLI"]}]}"#).unwrap();
        let report: Value = serde_json::from_str(&agent.ok(&["upgrade", "--map", "map.json", "--json"])).unwrap();
        let backup = world.root.0.join("before.json");
        agent.ok(&["upgrade", "--map", "map.json", "--apply", report["token"].as_str().unwrap(), "--backup", backup.to_str().unwrap()]);
    } else {
        agent.ok(&["label", "Database", "CLI", "Bug"]);
        agent.ok(&["label", "--group", "Component", "--mode", "multi", "Database", "CLI"]);
    }
    let anna = agent.person();
    anna.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "everybody"]);
    anna.ok(&["milestone", "Receipts", "--description", "Proof: none is lost."]);
    let form = json!({"issue": {"labels": ["Bug"], "priority": "medium"}, "require": ["Component"], "questions": [{"name": "Steps", "required": true}]});
    fs::write(anna.folder.join("bug.json"), form.to_string()).unwrap();
    anna.ok(&["template", "bug", "--define", "bug.json"]);
    let [ivo, first, second] = [("ivo", ""), ("bob", "claude"), ("eve", "codex")].map(|(member, agent)| world.joins(&anna, member, agent));
    Team { world, anna, ivo, first, second, id: if upgraded { "PAY-2" } else { "PAY-1" }.into() }
}

impl Team {
    /// Whoever looks finds the issue by its number and by what it refers to, wherever it stands.
    fn found(&self, state: &str) {
        for query in [&["--link", REPORT][..], &[self.id.as_str()]] {
            let rows: Value = serde_json::from_str(&self.ivo.ok(&[&["ls", "--all", "--fresh", "--json", "name,state"], query].concat())).unwrap();
            assert_eq!(rows, json!([{"name": self.id, "state": state}]), "{query:?}");
        }
    }

    /// A private draft becomes one issue that waits for a decision, and somebody takes it.
    fn intake(&self) {
        let (anna, ivo, id) = (&self.anna, &self.ivo, self.id.as_str());
        fs::write(ivo.folder.join("failure.png"), "pixels").unwrap();
        anna.ok(&["new", "Receipt lost", "--description", "Half cents.", "--label", "Bug", "--link", REPORT, "--draft"]);
        assert!(!ivo.ok(&["ls", "--all"]).contains("Receipt lost") && ivo.ok(&["draft"]).starts_with("no "), "only Anna sees it");
        unread(anna, &["draft", "D1", "--publish"]);
        assert!(anna.ok(&["draft", "D1", "--publish"]).contains(id), "the repetition finds the one that is there");
        self.found("Triage");
        // It has a kind and still lacks a component. Nobody has classified it by the way.
        assert!(ivo.ok(&["ls", "--fresh", "--waiting", "--not", "label=Component"]).contains("Receipt lost"));
        assert!(!self.first.ok(&["ls", "--ready", "--fresh", "--json", "name"]).contains(id), "nobody can take it yet");
        let accept = [
            "set",
            id,
            "--state",
            "todo",
            "--lead",
            "ivo",
            "--milestone",
            "M1",
            "--label",
            "Database,CLI",
            "--criterion",
            "No receipt is lost",
            "--criterion",
            "A test",
        ];
        ivo.ok(&accept);
        ivo.ok(&["set", id, "--attach", "failure.png"]);
        self.found("Todo");
    }
}

/// Everything the readers must agree about. Attachments and links are compared by what a person sees of them.
fn story(desk: &Desk, id: &str) -> Value {
    read(desk, id, "name,title,state,priority,lead,labels,criteria,questions,comments,history,links,attachments,runs,times,duplicate_of,parent,blocked_by")
}

/// What each step leaves behind is checked at the end by somebody who has seen nothing of it.
fn walk(kind: &'static str, upgraded: bool) -> Cost {
    let team = team(kind, upgraded);
    let Team { world, anna, ivo, first, second, id } = &team;
    let id = id.as_str();
    team.intake();
    let mut agent = Cost::default();

    // One of two specialists gets it. Security work would have stayed out of this queue.
    let claim = ["next", "--label", "Database", "--not", "label=Bug"];
    assert!(first.ok(&claim).starts_with("nothing is ready"), "an excluded label keeps it out");
    let shown = agent.call(first, &["next", "--label", "Database"], 0);
    assert!(shown.starts_with(&format!("{id} In Progress")) && shown.contains("No receipt is lost"), "{shown}");
    assert!(second.ok(&["next", "--label", "Database"]).starts_with("nothing is ready"));
    team.found("In Progress");

    // An advisory question, its answer, and a decision proposed from it.
    agent.call(first, &["ask", id, "How are half cents rounded?"], 0);
    anna.ok(&["answer", id, "--question", "Q1", "Always up"]);
    anna.ok(&["answer", id, "--question", "Q1", "--decision", DECISION]);
    assert_eq!(read(anna, id, "state")["state"], "In Progress", "an answer and a proposal move nothing");

    // Two people decide about the priority. The later one has read an old value.
    anna.ok(&["set", id, "--priority", "high"]);
    ivo.fails(1, &["set", id, "--was", "priority=none", "--priority", "low"], &["nothing changed", "High"]);
    // The requirement and the answer change before the agent is done. One refusal shows both, and one repetition is enough.
    ivo.ok(&["set", id, "--criteria", "No receipt is lost\nA test with half cents"]);
    anna.ok(&["answer", id, "--question", "Q1", "--revise", "1", "To even"]);
    let refused = agent.call(first, &["finish", id, "Rounded up", "--met", "1,2"], 1);
    assert!(refused.contains("To even") && refused.contains("A test with half cents"), "{refused}");
    team.found("In Progress");

    // The first agent stops. Another one goes on with what it has left, and the first can no longer hand anything over.
    agent.call(first, &["note", id, "The formatter rounds up", "--next", "Round to even", "--flush"], 0);
    ivo.ok(&["release", id]);
    assert!(agent.call(second, &["next", id], 0).contains("Round to even"));
    first.fails(1, &["finish", id, "Rounded up after all", "--met", "1,2"], &[id]);
    // A lost reply and its repetition hand over once.
    let finish = ["finish", id, "Rounds to even, tested with half cents", "--met", "1,2"];
    unread(second, &finish);
    agent.call(second, &finish, 0);
    team.found("Review");

    // Anna accepts, and Ivo takes the approval back before anything has landed.
    assert!(anna.ok(&["show", id, "--fresh"]).contains("A test with half cents"));
    anna.ok(&["set", id, "--state", "merging"]);
    team.found("Merging");
    second.fails(1, &["set", id, "--state", "done", "--was", "state=review"], &["Merging"]);
    ivo.ok(&["set", id, "--was", "state=merging", "--state", "review", "--comment", "Not before the audit"]);
    team.found("Review");
    // Accepted again. The landing fails and says so, which is no completion.
    anna.ok(&["set", id, "--state", "merging"]);
    anna.ok(&["set", id, "--state", "todo", "--not-met", "2", "--comment", "Landing failed: the test is red on the server"]);
    assert!(!ivo.ok(&["changelog", "M1"]).contains("Receipt lost"), "nothing was delivered");
    team.found("Todo");
    assert!(agent.call(second, &["next", id], 0).contains("Landing failed"));
    agent.call(second, &["finish", id, "Test repaired, to even"], 1);
    agent.call(second, &["finish", id, "Test repaired, to even", "--met", "2"], 0);
    // An agent does not accept its own work around the open point of a person.
    anna.ok(&["set", id, "--not-met", "2"]);
    assert_eq!(second.run(&["set", id, "--state", "done"]).0, 1);
    anna.ok(&["set", id, "--met", "2", "--state", "done"]);
    team.found("Done");
    // Reopened, it is no longer delivered, and what was said and accepted stays. Then it is accepted again.
    ivo.ok(&["set", id, "--state", "review", "--comment", "Does it hold for refunds too?"]);
    team.found("Review");
    assert!(!anna.ok(&["changelog", "M1"]).contains("Receipt lost\n\n"), "it is not finished now");
    anna.ok(&["set", id, "--state", "done", "--comment", "Checked with a refund"]);
    team.found("Done");

    // Somebody who joins only now reads the same as everybody else.
    let story_ = story(&world.joins(anna, "nora", ""), id);
    for desk in [anna, ivo, first, second] {
        let mut seen = story(desk, id);
        // The time since the last change goes on between two reads.
        let last = story_["times"].as_array().unwrap().len() - 1;
        seen["times"][last]["seconds"] = story_["times"][last]["seconds"].clone();
        assert_eq!(seen, story_, "{kind}: {}", desk.member);
    }
    let states: Vec<_> = story_["times"].as_array().unwrap().iter().map(|time| time["state"].as_str().unwrap()).collect();
    let expected = [
        "Triage",
        "Todo",
        "In Progress",
        "Todo",
        "In Progress",
        "Review",
        "Merging",
        "Review",
        "Merging",
        "Todo",
        "In Progress",
        "Review",
        "Done",
        "Review",
        "Done",
    ];
    assert_eq!(states, expected, "{kind}");
    let ends: Vec<_> = story_["runs"].as_array().unwrap().iter().map(|run| (run["member"].as_str().unwrap(), run["end"].as_str().unwrap())).collect();
    assert_eq!(ends, [("bob", "released"), ("eve", "finished"), ("eve", "finished")]);
    assert_eq!((&story_["lead"], &story_["priority"], story_["attachments"].as_array().unwrap().len()), (&json!("ivo"), &json!(2), 1));
    let answers: Vec<_> = story_["questions"][0]["answers"].as_array().unwrap().iter().map(|answer| answer["text"].as_str().unwrap()).collect();
    assert_eq!(answers, ["Always up", "To even"]);
    let said = story_["comments"].to_string();
    assert!(["Rounds to even", "Not before the audit", "Landing failed", "Test repaired"].iter().all(|text| said.contains(text)), "{said}");
    assert!(!said.contains("Rounded up"), "what was refused is no evidence: {said}");
    // The proposal is a document of the project, linked and not copied. It says that its answer is no longer the latest.
    let links: Vec<_> = story_["links"].as_array().unwrap().iter().map(|link| (link["kind"].as_str().unwrap(), link["url"].as_str().unwrap())).collect();
    assert_eq!(links, [("other", REPORT), ("decision", DECISION)]);
    assert!(anna.ok(&["questions", "--review", "--all"]).contains("The answer has changed since"));
    assert!(first.ok(&["questions", "--review", "--all"]).contains(if kind == "sqlite" { "changed since" } else { "not in this checkout" }));
    assert!(ivo.ok(&["changelog", "M1"]).contains("Receipt lost"));
    if upgraded {
        let before = read(ivo, "1", "state,label_groups,criteria");
        assert_eq!((&before["state"], &before["label_groups"]["Component"]), (&json!("Todo"), &json!(["CLI"])));
    }
    agent
}

#[test]
fn lc_01_lc_02_lc_03_or_03_an_issue_keeps_its_story_from_a_private_idea_to_its_acceptance() {
    for (kind, upgraded) in [("git", false), ("server", true)] {
        let cost = walk(kind, upgraded);
        println!("{kind}: {} calls of agents, {} bytes", cost.calls, cost.bytes);
        cost.check(9, 2_000);
    }
}

#[test]
fn or_01_or_02_or_04_an_incomplete_idea_is_welcome_and_a_planned_one_is_corrected_once() {
    let team = team("sqlite", false);
    let (anna, first) = (&team.anna, &team.first);
    // An idea needs no classification, and stays visible as unclassified although it has another label.
    anna.ok(&["new", "Perhaps faster", "--label", "Bug"]);
    // Whoever uses the form learns everything that is missing at once.
    let refused = ["new", "Slow export", "--template", "bug", "--priority", "low"];
    anna.fails(1, &refused, &["Component", "Steps"]);
    anna.ok(&[&refused[..], &["--label", "Database,CLI", "--answer", "Steps=Export a year", "--state", "todo"]].concat());
    let issue = read(anna, "2", "priority,labels,assignee,due,parent,milestone");
    assert_eq!(issue["priority"], 4, "a given value counts more than the default");
    assert_eq!(issue["labels"].as_array().unwrap().len(), 3);
    assert!(["assignee", "due", "parent", "milestone"].iter().all(|field| issue[field].is_null()), "nothing else was assumed: {issue}");
    assert_eq!(anna.ok(&["ls", "--waiting", "--not", "label=Component", "--count"]), "1: 1 Triage\n");
    // An issue of two components is one row, and a group that nobody knows is no empty queue.
    let rows: Value = serde_json::from_str(&first.ok(&["ls", "--any-label", "Database,CLI", "--json", "number"])).unwrap();
    assert_eq!(rows, json!([{"number": 2}]));
    first.fails(1, &["next", "--not", "label=Componnt"], &["componnt"]);
    anna.ok(&["label", "Component", "--rename", "Area"]);
    assert_eq!(anna.ok(&["ls", "--waiting", "--not", "label=Area", "--count"]), "1: 1 Triage\n");
    assert!(first.ok(&["next", "--label", "Component"]).starts_with("PAY-2 "), "the earlier name still selects");
}
