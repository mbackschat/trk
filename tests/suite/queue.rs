//! Several repositories with one tracker, `docs/specs/selection.md#a-queue-for-each-repository`.

use crate::{
    cli::{Desk, World},
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const VIEWS: &str = "\n[views]\nweb = [\"--ready\", \"--label\", \"web\"]\napi = [\"--label\", \"api\"]\nfirst = [\"--label\", \"web\", \"--milestone\", \"M1\"]\napi2 = [\"--not\", \"label=web\"]\nurgent = [\"--priority\", \"urgent\"]\nold = [\"--label\", \"gone\"]\n";

/// Names the queue of a repository in its configuration.
pub fn queue(desk: &Desk, name: &str) {
    for file in ["config.toml", "local.toml"] {
        let path = desk.folder.join(".trk").join(file);
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let mut text: Vec<_> = text.lines().filter(|line| !line.starts_with("queue = ")).map(str::to_owned).collect();
        if let Some(at) = text.iter().position(|line| line.starts_with("key = \"PAY\"")) {
            text.insert(at + 1, format!("queue = \"{name}\""));
            let text = text.join("\n") + "\n";
            fs::write(path, if text.contains("[views]") { text } else { text + VIEWS }).unwrap();
        }
    }
}

/// PAY-1 is for api, PAY-2 for web, PAY-3 for nobody, and PAY-4 for web after PAY-1.
fn product() -> (World, Desk, Desk) {
    let (world, web) = World::new("server");
    let api = world.joins(&web, "ben", "codex");
    web.ok(&["label", "web", "api"]);
    web.ok(&["label", "--group", "Repository", "web", "api"]);
    web.ok(&["new", "Return the currency", "--state", "todo", "--priority", "urgent", "--label", "api"]);
    web.ok(&["new", "Show the logo", "--state", "todo", "--label", "web"]);
    web.ok(&["new", "Rename the product", "--state", "todo", "--priority", "high"]);
    web.ok(&["new", "Show the currency", "--state", "todo", "--priority", "high", "--label", "web", "--blocked-by", "1"]);
    queue(&web, "web");
    queue(&api, "api");
    (world, web, api)
}

#[test]
fn mr_01_mr_02_each_repository_claims_its_own_queue_and_hears_what_is_outside() {
    let (_world, web, api) = product();
    let steps: Value = serde_json::from_str(&web.ok(&["ls", "--steps", "--json", "number"])).unwrap();
    assert_eq!(steps["next"], "PAY-2", "{steps}");
    assert!(web.ok(&["next"]).starts_with("PAY-2 In Progress"));
    let nothing = "nothing is ready for \"web\". 2 ready outside it, 1 of them without a label of Repository: trk ls --ready";
    assert_eq!(web.ok(&["next"]).trim(), nothing);
    let program: Value = serde_json::from_str(&web.ok(&["next", "--json", "name"])).unwrap();
    assert_eq!(program, json!({"nothing_ready": nothing}));
    // What is named must be in the queue too, alone and together with others.
    let refusal = "PAY-1 is outside the queue \"web\" of this repository. To take it here anyway, add --view none";
    web.fails(1, &["next", "1"], &[refusal]);
    web.fails(1, &["next", "2", "1", "3"], &["nothing was claimed", refusal, "PAY-3 is outside"]);
    // PAY-4 waits for the other repository.
    web.fails(1, &["next", "4"], &["PAY-4 is blocked by PAY-1"]);
    assert!(api.ok(&["next"]).starts_with("PAY-1 In Progress"));
    api.ok(&["finish", "1", "Returned"]);
    api.ok(&["set", "1", "--state", "done"]);
    assert!(web.ok(&["next"]).starts_with("PAY-4 In Progress"));
    // An issue that was claimed here goes on here, whatever its label says by now.
    api.ok(&["set", "4", "--not-label", "web", "--label", "api"]);
    assert!(web.ok(&["next", "4", "--take-over"]).starts_with("PAY-4 In Progress"));
    assert!(web.ok(&["finish", "4", "Shown"]).starts_with("PAY-4 Review"));
    assert!(web.ok(&["next", "--view", "none"]).starts_with("PAY-3 In Progress"));
    assert_eq!(web.ok(&["next"]).trim().split(':').next(), Some("nothing is ready"));
}

#[test]
fn mr_01_more_options_narrow_the_queue_and_a_view_replaces_it() {
    let (_world, web, api) = product();
    web.ok(&["label", "css"]);
    web.ok(&["new", "Colors", "--state", "todo", "--label", "web,css"]);
    web.ok(&["new", "Styles of the manual", "--state", "todo", "--label", "api,css", "--priority", "urgent"]);
    // An alternative in both places must not widen either of them.
    assert!(web.ok(&["next", "--any-label", "css,api"]).starts_with("PAY-5 In Progress"));
    assert_eq!(web.ok(&["next", "--label", "css"]).trim(), "nothing is ready for this selection in the queue \"web\"");
    assert!(web.ok(&["next", "--view=api", "--label", "css"]).starts_with("PAY-6 In Progress"));
    // Reading shows everything, and says beside a new issue that it is not for this repository.
    assert_eq!(web.ok(&["ls", "--ready"]), api.ok(&["ls", "--ready"]));
    assert_eq!(web.ok(&["new", "Limit the rate", "--label", "api"]), "PAY-7 Backlog  Limit the rate\nlabels api\nnot in the queue \"web\"\n");
    assert!(!web.ok(&["new", "Round the corners", "--label", "web"]).contains("queue"));
    // A view that a claim cannot use is refused, and nothing is claimed instead.
    for (name, words) in [("urgent", "--milestone"), ("old", "gone"), ("webb", "Valid: api, api2, first, old, urgent, web")] {
        queue(&web, name);
        let (code, reply) = web.run(&["next"]);
        assert!(code != 0 && reply.contains(words), "{name}: {code} {reply}");
        web.ok(&["ls"]);
        web.ok(&["new", "Still possible"]);
    }
}

#[test]
fn mr_01_a_queue_belongs_to_one_tracker_and_moves_with_it() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "web"]);
    anna.ok(&["new", "Style", "--state", "todo", "--label", "web"]);
    anna.ok(&["new", "Other", "--state", "todo", "--priority", "urgent"]);
    queue(&anna, "web");
    anna.ok(&["move", "main", "next", "--backend", "sqlite", "--path", "next.db"]);
    // Without a group nobody here can know whose the other one is.
    anna.ok(&["next"]);
    assert_eq!(anna.ok(&["next"]).trim(), "nothing is ready for \"web\". 1 ready outside it: trk ls --ready");
    anna.ok(&["init", "notes", "--key", "MY", "--backend", "sqlite"]);
    let mine = |args: &[&str]| anna.command(args).env("TRK_TRACKER", "notes").output().unwrap();
    assert!(mine(&["new", "Remember", "--state", "todo"]).status.success());
    assert!(String::from_utf8(mine(&["next"]).stdout).unwrap().starts_with("MY-1 In Progress"));
}

#[test]
fn mr_05_nothing_changes_without_a_queue() {
    let (_world, anna) = World::new("sqlite");
    let path = anna.folder.join(".trk/local.toml");
    fs::write(&path, fs::read_to_string(&path).unwrap() + VIEWS).unwrap();
    anna.ok(&["label", "web"]);
    assert_eq!(anna.ok(&["new", "Style", "--state", "todo", "--label", "web", "--criterion", "Builds"]), "PAY-1 Todo  Style\n1 \"done when\" point\n");
    assert_eq!(anna.ok(&["new", "Other", "--state", "todo", "--criterion", "Builds"]), "PAY-2 Todo  Other\n1 \"done when\" point\n");
    // Several views are still one selection.
    assert_eq!(anna.ok(&["next", "--view", "web", "--view", "api2"]).trim(), "nothing is ready for this selection");
    // Also with a view that switches off what is not there. It is the same request, so a lost reply is found again.
    unread(&anna, &["next"]);
    assert!(anna.ok(&["next", "--view", "none"]).starts_with("PAY-1 In Progress"));
    assert!(anna.ok(&["next"]).starts_with("PAY-2 In Progress"));
    assert_eq!(anna.ok(&["next"]).trim(), "nothing is ready: 2 being worked on (PAY-1 anna, PAY-2 anna)");
}

#[test]
fn sc_03_sc_04_a_milestone_title_means_what_it_means_now_and_a_lost_claim_is_found_again() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "codex");
    for title in ["Now", "Later"] {
        anna.ok(&["milestone", title]);
        anna.ok(&["new", title, "--state", "todo", "--milestone", title]);
        anna.ok(&["new", title, "--state", "todo", "--milestone", title]);
    }
    ben.ok(&["ls", "--fresh"]);
    anna.ok(&["milestone", "M1", "--title", "Released"]);
    anna.ok(&["milestone", "M2", "--title", "Now"]);
    // The copy of Ben still says that M1 is "Now".
    unread(&ben, &["next", "--milestone", "now"]);
    let runs = |n: &str| serde_json::from_str::<Value>(&anna.ok(&["show", n, "--fresh", "--json", "runs"])).unwrap()["runs"].as_array().unwrap().len();
    assert_eq!([runs("1"), runs("3")], [0, 1]);
    // The same request finds its claim, although the title is another one's or nobody's by now.
    anna.ok(&["milestone", "M2", "--title", "Done"]);
    anna.ok(&["milestone", "M1", "--title", "Now"]);
    ben.ok(&["ls", "--fresh"]);
    assert!(ben.ok(&["next", "--milestone", "now"]).starts_with("PAY-3 In Progress"));
    assert_eq!([runs("1"), runs("2"), runs("3"), runs("4")], [0, 0, 1, 0]);
}

/// The guide is what somebody types, so its commands are typed here.
#[test]
fn mr_02_the_guide_sets_up_two_repositories_with_one_release() {
    let (world, anna) = World::unset("git");
    // One person with two repositories.
    let web = anna.at(world.joins(&anna, "ben", "codex").folder, anna.home.clone());
    let guide = fs::read_to_string("docs/multiple-trackers.md").unwrap();
    let part = guide.split("## One product in several repositories").nth(1).unwrap().split("\n## ").next().unwrap();
    let address = world.root.0.join("issues.git");
    crate::kit::git(&world.root.0, &["init", "-q", "--bare", "issues.git"]);
    let mut count = 0;
    let mut desk = &anna;
    for block in part.split("```sh\n").skip(1).map(|rest| rest.split("```").next().unwrap()) {
        for line in block.lines() {
            match line {
                "# in api" => desk = &anna,
                "# in web" | "# in web, in the same session" => desk = &web,
                line => {
                    let line = line.replace("git@example.invalid:shop/issues.git", &address.display().to_string());
                    let line = line.replace("git commit", "git commit --quiet --no-gpg-sign --allow-empty");
                    let mut shell = std::process::Command::new("sh");
                    let model = desk.command(&[]);
                    shell.args(["-c", &line]).current_dir(&desk.folder).env("TRK_SESSION", "s1");
                    for (name, value) in model.get_envs().filter(|(name, _)| *name != "TRK_SESSION") {
                        match value {
                            Some(value) => shell.env(name, value),
                            None => shell.env_remove(name),
                        };
                    }
                    let program = std::path::Path::new(env!("CARGO_BIN_EXE_trk")).parent().unwrap();
                    shell.env("PATH", format!("{}:{}", program.display(), std::env::var("PATH").unwrap()));
                    let output = shell.output().unwrap();
                    assert!(output.status.success(), "{line}: {output:?}");
                    if line == "trk commits 1" {
                        let said = String::from_utf8(output.stdout).unwrap();
                        assert!(said.contains("feat: return the currency") && said.contains("feat: show the currency"), "{said}");
                    }
                    count += 1;
                }
            }
        }
        // The configuration that the guide shows after the first block.
        if count < 10 {
            for (desk, name) in [(&anna, "api"), (&web, "web")] {
                let path = desk.folder.join(".trk/config.toml");
                let toml = part.split("```toml\n").nth(1).unwrap().split("```").next().unwrap();
                fs::write(path, toml.replace("queue = \"web\"", &format!("queue = \"{name}\""))).unwrap();
            }
        }
    }
    assert!(count > 8, "{count} commands");
    assert!(web.ok(&["next"]).starts_with("nothing is ready for \"web\""), "the dependency holds");
    assert!(anna.ok(&["next"]).starts_with("SHOP-2 In Progress"));
}

/// Three teams share one repository, and each developer has their own team as the default.
#[test]
fn mr_06_a_person_chooses_their_own_queue_and_nothing_else_of_a_shared_tracker() {
    let (_world, web, api) = product();
    let own = |text: &str| fs::write(web.folder.join(".trk/local.toml"), text).unwrap();
    let name = web.ok(&["use"]).split_whitespace().find(|word| *word != "*").unwrap().to_owned();
    let shared = fs::read_to_string(web.folder.join(".trk/config.toml")).unwrap();
    own(&format!("[trackers.{name}]\nqueue = \"api\"\n"));
    assert!(web.ok(&["next"]).starts_with("PAY-1 In Progress"));
    // The choice stays with this person when the tracker moves, and the project keeps its own.
    web.ok(&["finish", "1", "Returned"]);
    let person = web.at(web.folder.clone(), web.home.clone()).person();
    let url = shared.lines().find_map(|line| line.strip_prefix("url = ")).unwrap().trim_matches('"');
    let tokens = web.home.join("config/trk/config.toml");
    let known = fs::read_to_string(&tokens).unwrap();
    let token = known.lines().find(|line| line.contains(url)).unwrap().replace(url, &format!("{url}-moved"));
    fs::write(&tokens, format!("{known}\n{token}\n")).unwrap();
    person.ok(&["move", &name, "elsewhere", "--backend", "server", "--url", &format!("{url}-moved")]);
    let text = |file: &str| fs::read_to_string(web.folder.join(".trk").join(file)).unwrap();
    assert!(text("config.toml").contains("queue = \"web\"") && !text("config.toml").contains("queue = \"api\""), "{}", text("config.toml"));
    assert!(text("local.toml").contains("[trackers.elsewhere]\nqueue = \"api\"") && !text("local.toml").contains(&name), "{}", text("local.toml"));
    fs::write(web.folder.join(".trk/config.toml"), shared).unwrap();
    // Anything more would be another tracker under the same name, and an unknown one stays an error.
    own(&format!("[trackers.{name}]\nqueue = \"api\"\nbranch = \"mine\"\n"));
    web.fails(1, &["ls"], &["has no key"]);
    own("[trackers.unknown]\nqueue = \"api\"\n");
    web.fails(1, &["ls"], &["\"unknown\"", "has no key"]);
    drop(api);
}
