use super::cli::World;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

/// Guide names are a terminal interface. Compare the installed content with the Markdown that ships.
const GUIDES: &[(&str, &str)] = &[
    ("tour", "walkthrough.md"),
    ("team", "guides/team.md"),
    ("screen", "guides/screen.md"),
    ("trackers", "multiple-trackers.md"),
    ("plans", "guides/plans.md"),
    ("scripts", "scripts.md"),
    ("cookbook", "cookbook.md"),
    ("settings", "settings.md"),
];

fn doc(file: &str) -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join(file)).unwrap()
}

#[test]
fn cl_36_bu_38_all_topics_and_sections_are_local_exact_and_addressable() {
    let (world, desk) = World::new("sqlite");
    let empty = world.root.0.join("offline");
    fs::create_dir(&empty).unwrap();
    let local = |args: &[&str], status| {
        let out =
            Command::new(env!("CARGO_BIN_EXE_trk")).env_clear().env("PATH", "").env("TRK_TRACKER", "missing").current_dir(&empty).args(args).output().unwrap();
        let reply = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(status), "{args:?}: {reply}");
        if status == 0 {
            assert!(out.stderr.is_empty());
        }
        reply
    };
    let list = local(&["guide"], 0);
    assert!(list.len() <= 480 && list.contains("--section docker"), "{list}");
    for &(key, file) in GUIDES {
        let guide = doc(file);
        assert!(
            list.lines().any(|l| l.split_whitespace().next() == Some(key) && l.ends_with(guide.lines().next().unwrap().trim_start_matches("# "))),
            "{list}"
        );
        let all = local(&["guide", key], 0);
        assert_eq!(all, guide);
        let ids = local(&["guide", key, "--sections"], 0);
        assert!(!ids.is_empty() && ids.len() <= 320, "{ids}");
        let mut seen = BTreeSet::new();
        let mut collected = String::new();
        for id in ids.lines() {
            assert!(seen.insert(id) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{id}");
            let part = local(&["guide", key, "--section", id], 0);
            assert!(part.starts_with("## "), "missing heading in {id}");
            if !collected.is_empty() {
                collected.push('\n');
            }
            collected.push_str(&part);
        }
        let start = all.find("\n## ").unwrap() + 1;
        assert_eq!(collected, all[start..], "{key}");
    }
    assert_eq!(fs::read_dir(&empty).unwrap().count(), 0);
    let unknown = local(&["guide", "../doc"], 2);
    assert!(unknown.len() < 160 && GUIDES.iter().all(|(name, _)| unknown.contains(name)), "{unknown}");
    let missing = local(&["guide", "plans", "--section", "typo"], 2);
    assert!(missing.len() <= 150 && missing.contains("retry") && missing.contains("guide plans --section"), "{missing}");
    let selected = local(&["guide", "plans", "--section", "retry"], 0);
    assert!(selected.len() <= 650 && selected.contains("unchanged") && selected.contains("conflicts") && !selected.contains("\n## "), "{selected}");
    assert!(selected.len() + local(&["guide", "plans", "--sections"], 0).len() < 720);
    assert!(local(&["guide", "--sections"], 2).contains("TOPIC"));
    assert!(local(&["guide", "plans", "--sections", "--section", "retry"], 2).contains("--section"));
    let root = desk.folder.join(".trk/issues");
    desk.ok(&["new", "Keep existing view"]);
    let fixture = fs::read_dir(&root).unwrap().map(|x| x.unwrap().path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("PAY-1-")).unwrap();
    fs::remove_file(&fixture).unwrap();
    assert_eq!(desk.ok(&["guide", "plans", "--section", "retry"]), selected);
    assert!(!fixture.exists(), "a guide refreshed the checkout");
}

#[test]
fn cl_36_bu_38_help_and_manual_point_to_direct_recipes() {
    let (_world, desk) = World::new("sqlite");
    let short = desk.ok(&["-h"]);
    let long = desk.ok(&["--help"]);
    assert!(short.contains("guide") && short.lines().count() <= 20 && short.len() <= 1294, "{short}");
    assert!(long.contains("guide") && long.len() < 2700, "{long}");
    let page = doc("man/trk.1");
    assert!(page.contains(".TH TRK 1") && page.len() <= 2800);
    for (command, pointer, limit) in
        [("import", "guide cookbook", 1_150), ("init", "guide trackers", 1700), ("create-many", "guide plans --section retry", 1010)]
    {
        let text = desk.ok(&[command, "--help"]);
        assert!(text.contains(pointer) && text.len() <= limit, "{text}");
        assert!(page.replace("\\-", "-").contains(pointer), "{pointer}");
    }
    for (args, limit) in [(["next", "--help"], 700), (["finish", "--help"], 550)] {
        assert!(desk.ok(&args).len() <= limit);
    }
}

#[test]
fn cl_37_bu_39_the_readme_refuses_an_unchecked_handover_then_accepts_it() {
    // Match the exact transcript and run only the reviewed argument vectors, never shell commands from Markdown.
    let commands: &[&[&str]] = &[
        &["init", "demo", "--key", "PAY", "--backend", "sqlite"],
        &["new", "Refund currency", "--criterion", "Receipt contains EUR", "--state", "todo"],
        &["next", "1"],
        &["finish", "1", "Checked EUR"],
        &["finish", "1", "Checked EUR", "--met", "1"],
        &["ls", "--state", "review"],
    ];
    let spelling = commands
        .iter()
        .map(|args| {
            let words = args.iter().map(|s| if s.contains(' ') { format!("\"{s}\"") } else { (*s).to_owned() }).collect::<Vec<_>>().join(" ");
            format!("trk {words}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(doc("../README.md").contains(&spelling), "{spelling}");
    let root = super::kit::Folder::new();
    let cli = |args: &[&str], status| {
        let out = Command::new(env!("CARGO_BIN_EXE_trk"))
            .env_clear()
            .env("HOME", &root.0)
            .env("XDG_DATA_HOME", root.0.join("data"))
            .env("TRK_MEMBER", "anna")
            .env("TRK_TRACKER", "demo")
            .current_dir(&root.0)
            .args(args)
            .output()
            .unwrap();
        let reply = String::from_utf8(out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(status), "{args:?} {reply}");
        reply
    };
    let mut total = 0;
    for (index, args) in commands.iter().enumerate() {
        let out = cli(args, i32::from(index == 3));
        total += out.len();
        if index == 3 {
            assert!(out.contains("--met 1"), "{out}");
            let saved = cli(&["show", "1", "--json", "state,criteria"], 0);
            let saved: serde_json::Value = serde_json::from_str(&saved).unwrap();
            assert_eq!(saved["state"], "In Progress");
            assert_eq!(saved["criteria"][0]["done"], false);
        }
        if index == 5 {
            assert!(out.contains("PAY-1 Review") && out.contains("Refund currency"), "{out}");
        }
    }
    let final_state: serde_json::Value = serde_json::from_str(&cli(&["show", "1", "--json", "state,criteria"], 0)).unwrap();
    assert_eq!(final_state, serde_json::json!({"state":"Review","criteria":[{"text":"Receipt contains EUR","done":true}]}));
    assert!(total <= 2050, "{total} reply bytes");
}

/// The words for a project can be printed again, and a copy of them can be compared at any time.
#[test]
fn ai_01_ai_03_the_lines_for_agents_are_printed_again_and_a_copy_is_checked() {
    let (_world, desk) = World::unset("sqlite");
    let first = desk.ok(&["init", "--key", "PAY", "--backend", "sqlite"]);
    let lines = desk.ok(&["guide", "agents"]);
    assert!(first.ends_with(&lines) && first.contains("again: trk guide agents") && lines.len() <= 1_540, "{first}");
    let file = desk.folder.join("AGENTS.md");
    let check = ["guide", "agents", "--check", "AGENTS.md"];
    desk.fails(2, &check, &["AGENTS.md: "]);
    let write = |text: &str| fs::write(&file, text).unwrap();
    write("# Rules\n\nBe kind.\n");
    desk.fails(1, &check, &["no lines about trk", "trk guide agents"]);
    write(&format!("# Rules\n\n{}\n## Style\n\nShort.\n", lines.replace('\n', "\r\n")));
    assert_eq!(desk.ok(&check), "AGENTS.md has the current lines\n");
    // The order is up to the project, and so is an earlier heading with the same words.
    let (heading, rest) = lines.split_once("\n\n").unwrap();
    let turned = rest.lines().rev().collect::<Vec<_>>().join("\n");
    write(&format!("{heading}\n\nNone today.\n\n{heading}\n{turned}\n"));
    assert_eq!(desk.ok(&check), "AGENTS.md has the current lines\n");
    // The README puts only a reference into the files of other agents.
    fs::write(desk.folder.join("CLAUDE.md"), "# For Claude\n\n@./AGENTS.md\n").unwrap();
    let included = ["guide", "agents", "--check", "CLAUDE.md"];
    assert!(desk.ok(&included).ends_with("AGENTS.md has the current lines\n"));
    // As it was printed until 2026-12-29.
    let earlier = include_str!("guide-agents-2026-12-29.md");
    write(&format!("{earlier}\n## Style\n"));
    desk.fails(1, &check, &["an earlier version"]);
    desk.fails(1, &included, &["AGENTS.md has the lines of an earlier version"]);
    let line = lines.lines().find(|line| line.contains("trk stuck")).unwrap();
    let changed = lines.replace(line, "- Ask in the chat.");
    write(&changed);
    desk.fails(1, &check, &["has been changed", &format!("- {line}"), "+ - Ask in the chat."]);
    assert_eq!(fs::read_to_string(&file).unwrap(), changed, "it writes nothing");
    write("Use `trk next` here.\n");
    desk.fails(1, &check, &["lines of its own"]);
    desk.fails(2, &["guide", "plans", "--check", "AGENTS.md"], &["trk guide agents"]);
}

#[test]
fn ai_01_ai_02_only_an_agent_is_told_that_a_planned_issue_has_no_point() {
    let (_world, desk) = World::new("sqlite");
    let hint = "No \"done when\" point yet. Say what can be checked, without this conversation: trk set 1 --criterion \"...\"\n";
    assert_eq!(desk.ok(&["new", "Export", "--state", "todo"]), format!("PAY-1 Todo  Export\n{hint}"));
    assert!(hint.len() <= 115);
    desk.ok(&["set", "1", "--criterion", "An empty export has the headers"]);
    for args in
        [&["new", "Idea"][..], &["new", "Print", "--state", "todo", "--criterion", "Prints EUR"], &["new", "Parent", "--state", "todo", "--children", "1"]]
    {
        assert!(!desk.ok(args).contains("done when\" point yet"), "{args:?}");
    }
    let person = desk.person();
    assert_eq!(person.ok(&["new", "By hand", "--state", "todo"]), "PAY-5 Todo  By hand\n");
    // The advice on a whole plan is read only by whoever makes one.
    let advice = person.ok(&["guide", "plans", "--section", "good-issues"]);
    assert!(advice.len() <= 600 && advice.contains("one session") && advice.contains("trk ls --like"), "{}: {advice}", advice.len());
}

/// The keys and defaults are compared inside the program. This is what somebody sees who has only the program.
#[test]
fn ai_04_a_refused_key_and_an_option_are_explained_on_the_page() {
    let (_world, desk) = World::new("sqlite");
    let page = desk.ok(&["guide", "settings"]);
    let options = desk.ok(&["settings", "--help"]);
    for option in options.lines().filter_map(|line| line.split_whitespace().next()).filter(|word| word.starts_with("--")) {
        assert!(page.contains(&format!("| `{option}` | ")), "{option}");
    }
    let path = desk.folder.join(".trk/local.toml");
    fs::write(&path, format!("isue_files = true\n{}", fs::read_to_string(&path).unwrap())).unwrap();
    let (code, refusal) = desk.run(&["ls"]);
    assert!(code != 0 && refusal.contains("isue_files"), "{refusal}");
    for key in refusal.split("Valid: ").nth(1).expect("the valid keys").trim().trim_end_matches('.').split(", ") {
        assert!(page.contains(&format!("| `{key}")), "{key}");
    }
}

/// GU-01. What the page for teams tells three people to type works, in the order in which it happens: set up, plan, first day.
#[test]
fn gu_01_the_page_for_teams_can_be_followed() {
    let page = doc("guides/team.md");
    let (world, anna) = World::new("server");
    let blocks = |from: &str, to: &str, kind: &str| -> Vec<String> {
        let part = page.split_once(&format!("\n## {from}\n")).unwrap().1.split_once(&format!("\n## {to}\n")).unwrap().0;
        part.split(&format!("```{kind}\n")).skip(1).map(|block| block.split("```").next().unwrap().to_owned()).collect()
    };
    // The files of the project, and the one of a member.
    let toml = [blocks("Set up once", "Later", "toml"), blocks("The first day", "Every day", "toml")].concat();
    let (views, rules, own) = (&toml[0], &toml[1], &toml[2]);
    let config = anna.folder.join(".trk/config.toml");
    fs::write(&config, format!("{}\n{views}", fs::read_to_string(&config).unwrap())).unwrap();
    fs::write(anna.folder.join(".trk/triage.toml"), rules).unwrap();
    let ben = world.joins(&anna, "ben", "claude");
    fs::write(ben.folder.join(".trk/local.toml"), own).unwrap();
    let cleo = world.joins(&anna, "cleo", "codex");
    let anna = anna.person();
    let follow = |blocks: Vec<String>| {
        let mut said = Vec::new();
        for block in blocks {
            let who = block.lines().next().unwrap().to_owned();
            for line in block.lines().filter(|line| line.starts_with("trk ") && who.starts_with("# ")) {
                // Words in quotes are one argument.
                let parts = line.split('"').enumerate();
                let words: Vec<String> =
                    parts.flat_map(|(n, part)| if n % 2 == 1 { vec![part.to_owned()] } else { part.split_whitespace().map(str::to_owned).collect() }).collect();
                let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
                said.push(if who.starts_with("# ben") { ben.ok(&words) } else { anna.ok(&words) });
            }
        }
        said
    };
    // Issue 1 is the one that the first day begins with.
    let mut setup = blocks("Set up once", "Later", "sh");
    let sprints = setup.pop().unwrap();
    let plan = setup.pop().unwrap();
    follow(setup);
    anna.ok(&["new", "Receipts lack the currency", "--state", "todo", "--label", "storefront", "--criterion", "EUR and USD are shown"]);
    let planned = follow(vec![plan]);
    let schedule = &planned[planned.len() - 2];
    assert!(schedule.contains("PAY-3 Todo  Show the currency (after PAY-2)"), "{schedule}");
    let sprints = follow(vec![sprints]);
    assert!(sprints[0].contains("in all, up to S"), "{sprints:?}");
    assert!(sprints[2].contains("planned 1\n") && sprints[2].contains("PAY-2 Todo"), "{sprints:?}");
    let day = follow(blocks("The first day", "Every day", "sh"));
    assert!(day.iter().any(|reply| reply.starts_with("PAY-1 In Progress")) && day.last().unwrap().starts_with("PAY-1 Done"), "{day:?}");
    // Nothing else is for this team until the other one is done.
    assert!(ben.ok(&["next"]).contains("nothing is ready for \"storefront\""));
    assert!(cleo.ok(&["next"]).starts_with("PAY-2 In Progress"));
    cleo.ok(&["new", "Cart loses an item", "--label", "checkout"]);
    assert_eq!(anna.ok(&["triage"]), "PAY-4 Triage → Todo by checkout\n");
    assert!(ben.ok(&["next"]).starts_with("PAY-4 In Progress"));
}

/// AI-05, BU-85: the lines were the same where `trk next` refuses half of the issues and where there is a second tracker (TRK-328).
#[test]
fn ai_05_bu_85_the_lines_for_agents_fit_the_repository_and_name_nothing_private() {
    let (_world, desk) = World::new("server");
    let usual = desk.ok(&["guide", "agents"]);
    let folder = desk.folder.join(".trk");
    let (shared, local) = (folder.join("config.toml"), folder.join("local.toml"));
    let before = fs::read_to_string(&shared).unwrap();
    let entry = |name: &str, key: &str| format!("\n[trackers.{name}]\nkey = \"{key}\"\nbackend = \"git\"\nbranch = \"{name}\"\n");
    // What one person has chosen for themselves is not in a file for everybody.
    let own = fs::read_to_string(&local).unwrap_or_default();
    fs::write(&local, format!("{own}{}", entry("solo", "SOLO"))).unwrap();
    assert_eq!(desk.ok(&["guide", "agents"]), usual);
    fs::write(
        &shared,
        format!("default = \"shop\"\n{}queue = \"web\"\n{}\n[views]\nweb = [\"--label\", \"web\"]\n", entry("shop", "SHOP"), entry("docs", "DOCS")),
    )
    .unwrap();
    let lines = desk.ok(&["guide", "agents"]);
    let more = lines.strip_prefix(usual.as_str()).unwrap();
    assert!(more.contains("queue `web`") && more.contains("trk next ID --view none"), "{more}");
    assert!(more.contains("usual tracker is `shop`") && more.contains("`docs`: `TRK_TRACKER=docs trk ls`") && !more.contains("solo"), "{more}");
    assert!(more.len() <= 300, "{} bytes, paid for in every session", more.len());
    // A copy is compared with these, so a queue with another name is found.
    let check = ["guide", "agents", "--check", "AGENTS.md"];
    fs::write(desk.folder.join("AGENTS.md"), &lines).unwrap();
    assert_eq!(desk.ok(&check), "AGENTS.md has the current lines\n");
    fs::write(desk.folder.join("AGENTS.md"), &usual).unwrap();
    desk.fails(1, &check, &["- - `trk next` gives only"]);
    let earlier = include_str!("guide-agents-2026-12-29.md");
    fs::write(desk.folder.join("AGENTS.md"), format!("{earlier}{more}")).unwrap();
    desk.fails(1, &check, &["an earlier version"]);
    fs::write(&shared, before).unwrap();
}
