//! What rows and pages say, in every size.
use super::*;

#[test]
fn ui_01_a_screen_has_the_same_issues_order_and_reasons_as_the_commands() {
    let (world, claude) = World::new("sqlite");
    let ben = world.joins(&claude, "ben", "codex");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["settings", "--add-member", "ben"]);
    anna.ok(&["milestone", "First"]);
    anna.ok(&["milestone", "Second"]);
    anna.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    for (title, more) in [
        // 1 to 4: finished, with an open point, with a question, and asked in passing.
        ("Finished", &["--milestone", "M1", "--criterion", "Seen"][..]),
        ("Point open", &["--milestone", "M1", "--criterion", "Seen", "--criterion", "Measured"]),
        ("Stopped", &["--priority", "urgent", "--milestone", "M2"]),
        ("Running", &["--priority", "high"]),
        // 5 to 7: one after the other, across a milestone.
        ("After the stopped one", &["--milestone", "M1", "--blocked-by", "3"]),
        ("Last", &["--milestone", "M2", "--blocked-by", "5,1", "--priority", "low"]),
        ("Free", &["--priority", "low"]),
        // 8 to 10: a parent, what becomes part of a batch, and what is for somebody else.
        ("Parent", &["--priority", "high"]),
        ("Part", &["--blocked-by", "7"]),
        ("For Ben", &["--assignee", "ben"]),
    ] {
        anna.ok(&[&["new", title, "--state", "todo"][..], more].concat());
    }
    anna.ok(&["new", "Child", "--state", "todo", "--parent", "8", "--blocked-by", "7"]);
    anna.ok(&["batch", "Batch", "9", "--state", "todo"]);
    anna.ok(&["new", "Idea"]);
    claude.ok(&["new", "Arrived"]);
    anna.ok(&["new", "Again", "--state", "todo"]);
    anna.ok(&["set", "15", "--duplicate-of", "7"]);
    ben.ok(&["next", "1"]);
    ben.ok(&["finish", "1", "Look at the receipt", "--met", "1"]);
    ben.ok(&["next", "2"]);
    ben.ok(&["finish", "2", "Measured", "--met", "1,2"]);
    anna.ok(&["set", "2", "--not-met", "2"]);
    ben.ok(&["next", "3"]);
    ben.ok(&["ask", "3", "Up or down?", "--blocking"]);
    ben.ok(&["next", "4"]);
    ben.ok(&["note", "4", "half done", "--next", "the other half", "--flush"]);
    ben.ok(&["ask", "4", "Which color?"]);

    let place = Place { tracker: "main".into(), directory: world.root.0.clone(), data: world.root.0.join("home/data/trk") };
    let backend = storage::open(json!({"backend": "sqlite", "path": world.root.0.join("home/data/trk/pay.db")}).as_object().unwrap(), &place).unwrap();
    let mut copy = Copy::in_memory();
    copy.sync(&*backend).unwrap();
    let now = Time(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    let context = Context { now, member: "anna".into(), agent: None, machine: "here".into(), used: Default::default() };
    let records = copy.records().unwrap();
    let tracker = rules::settings(records["tracker"].clone()).unwrap();
    let issues: Vec<Issue> = records
        .iter()
        .filter(|(path, _)| path.starts_with("issues/"))
        .map(|(_, record)| {
            let mut issue: Issue = serde_json::from_value(record.clone()).unwrap();
            issue.read_questions::<String>(|| Ok(true)).unwrap();
            issue
        })
        .collect();
    let desk = Desk::new(&copy, &context, tracker.clone(), issues.clone(), None).unwrap();
    let data = |arguments: &[&str]| -> Value { serde_json::from_str(&anna.ok(arguments)).unwrap() };
    let listed = |value: &Value| value.as_array().unwrap().iter().map(|row| row["number"].as_u64().unwrap()).collect::<Vec<_>>();

    // What waits for a person, with the question or points it is about.
    let page = desk.decisions(&[]).unwrap();
    let asked: Vec<_> = page.sections[0].rows.iter().map(|row| row.asks.as_ref().unwrap()).collect();
    let problems = data(&["status", "--problems", "--json"]);
    let waiting: Vec<_> = problems["findings"].as_array().unwrap().iter().filter(|finding| finding["kind"] == "waiting").collect();
    assert_eq!(asked.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), waiting.iter().map(|f| f["name"].as_str().unwrap()).collect::<Vec<_>>());
    assert_eq!((asked[0].kind, asked[0].question, asked[0].waiting), (Waits::Stopped, Some(1), 2));
    assert!(asked.iter().any(|item| item.issue == 2 && item.kind == Waits::Review && item.open_points == (1, 2)));

    // Work, by state and by step, and what the next claim takes.
    let backlog = |issue: &Issue| issue.is_open() && issue.state != rules::state::BACKLOG;
    // In the order of the command, except that the two parts of 9 and 10 follow where the first of them stands.
    let (mut shown, order) = (numbers(&desk.issues(backlog, Split::State).unwrap()), listed(&data(&["ls", "--json", "number"])));
    assert_eq!(shown[6..9], [12, 9, 10], "{order:?}");
    shown[6..9].rotate_left(1);
    assert_eq!(shown, order);
    let steps = data(&["ls", "--steps", "--json", "number"]);
    let page = desk.issues(backlog, Split::State).unwrap();
    for listed in steps["issues"].as_array().unwrap() {
        let row = page.sections.iter().flat_map(|section| &section.rows).find(|row| json!(row.issue.number) == listed["number"]).unwrap();
        assert_eq!(json!(row.step), listed["step"], "{listed}");
        let after: Vec<_> = row.waits_for.iter().map(|n| json!(tracker.name(*n))).collect();
        assert_eq!(after, listed["after"].as_array().unwrap().iter().map(|a| a["name"].clone()).collect::<Vec<_>>(), "{listed}");
    }
    assert_eq!(json!(desk.next().map(|n| tracker.name(n))), steps["next"]);
    // What nobody has planned yet comes last.
    let page = desk.issues(Issue::is_open, Split::State).unwrap();
    assert_eq!(page.sections.last().unwrap().by, By::State(rules::state::BACKLOG.into()));

    // Claims, with what the agent has said about them.
    let page = desk.claims(Time(now.0 - 3600)).unwrap();
    assert_eq!(numbers(&page), listed(&data(&["ls", "--state", "in-progress", "--json", "number"])));
    let claim = page.sections[0].rows[0].claim.as_ref().unwrap();
    assert_eq!((claim.member.as_str(), claim.next.as_str(), claim.note.as_deref(), claim.quiet), ("ben", "the other half", Some("half done"), None));
    assert!(matches!(desk.claims(Time(now.0 + 1)).unwrap().sections[0].rows[0].claim.as_ref().unwrap().quiet, Some(Quiet::Hours(0))));

    // Milestones.
    let shown: Vec<_> = desk.milestones().unwrap().iter().map(|m| (m.milestone.name(), m.done, m.all)).collect();
    let status = data(&["status", "--json"]);
    let told: Vec<_> = status["milestones"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["name"].as_str().unwrap().to_owned(), m["done"].as_u64().unwrap() as usize, m["issues"].as_u64().unwrap() as usize))
        .collect();
    assert_eq!(shown, told);

    // What can be done with each, and why not. The rule that would carry it out is asked as well.
    let decided = |action: Action, number: u64| -> Result<(), String> {
        let edit = |state: &str| Edit { state: Some(state.into()), ..Edit::default() };
        let refused = |refusal: Option<rules::Refusal>| refusal.map_or(Ok(()), |refusal| Err(refusal.reason));
        fn of<T>(decision: storage::Result<Decision<T>>) -> Option<rules::Refusal> {
            match decision.unwrap() {
                Decision::Refuse(refusal) => Some(refusal),
                _ => None,
            }
        }
        refused(match action {
            Action::Claim => of(rules::claim_all(&copy, &context, &[(number, "11111111-1111-4111-8111-111111111111".into())], None)),
            Action::Answer | Action::SendBack => of(rules::answer(&copy, &context, number, "Down")),
            Action::Accept => of(rules::edit(&copy, &context, number, &edit("done"))),
            Action::Move => of(rules::edit(&copy, &context, number, &edit("backlog"))),
            Action::Release => of(rules::release(&copy, &context, number, None)),
        })
    };
    let all = desk.issues(|_| true, Split::State).unwrap();
    let mut seen = BTreeMap::new();
    for row in all.sections.iter().flat_map(|section| &section.rows) {
        let number = row.issue.number;
        assert_eq!((row.tracker.as_str(), row.can.len()), ("PAY", Action::ALL.len()));
        for (action, can) in &row.can {
            *seen.entry((*action, can.is_ok())).or_insert(0) += 1;
            let rule = decided(*action, number);
            match can {
                // An answer goes to its question, which another rule takes.
                Ok(()) if *action == Action::Answer => {}
                Ok(()) => assert_eq!(rule, Ok(()), "{action:?} {number}"),
                Err(Reason::Obstacle(obstacle)) if *action == Action::Claim => {
                    assert_eq!(rule, Err(format!("nothing was claimed. {}", obstacle.text(&tracker, number, usize::MAX))));
                }
                Err(Reason::OpenPoints(open)) => {
                    let rule = rule.unwrap_err();
                    assert!(open.iter().flat_map(|(_, points)| points).all(|(mark, text)| rule.contains(&format!("{mark} {text}"))), "{rule}");
                }
                Err(Reason::Obstacle(Obstacle::Question(_))) => assert!(rule.unwrap_err().contains("is blocking")),
                // Stricter than the command: a screen ends no claim in passing, and offers nothing without a meaning.
                Err(_) => {}
            }
        }
        let reason = data(&["impact", &number.to_string(), "--json"]);
        let said = row.can[&Action::Claim].as_ref().err().map(|reason| match reason {
            Reason::Obstacle(obstacle) => obstacle.text(&tracker, number, 20),
            other => panic!("{other:?}"),
        });
        assert_eq!(json!(said), reason["reason"], "{number}");
    }
    assert_eq!(seen.len(), 2 * Action::ALL.len(), "every action is possible somewhere and impossible elsewhere: {seen:?}");
    let row = |number| desk.issue(number).unwrap().unwrap().row;
    assert_eq!(row(4).can[&Action::Move], row(4).can[&Action::Claim], "a claim is not ended by moving");
    assert!(row(1).may(Action::Accept) && !row(2).may(Action::Accept) && row(2).may(Action::SendBack) && !row(14).may(Action::Accept));

    // What depends on it matters most when a question has stopped it.
    assert_eq!(data(&["impact", "3", "--json"])["unlocks"], json!([5]));

    // One issue, with its relations in both directions and what it lets go on.
    let free = desk.issue(7).unwrap().unwrap();
    let related: Vec<_> = free.relations.iter().map(|one| (one.relation, one.number, one.issue.is_some())).collect();
    assert_eq!(related, [(Relation::Blocks, 9, true), (Relation::Blocks, 11, true), (Relation::Duplicate, 15, true)]);
    assert_eq!(json!(free.unlocks), data(&["impact", "7", "--json"])["unlocks"]);
    assert!(desk.issue(99).unwrap().is_none());
}

#[test]
fn ui_01_texts_arrive_as_blocks() {
    let plain = |text: &str| Span { text: text.into(), ..Span::default() };
    let bold = |text: &str| Span { text: text.into(), style: Style { strong: true, ..Style::default() }, link: None };
    let entry = |done, spans| Entry { done, blocks: vec![Block::Paragraph(spans)] };
    let text = "# Export\n\nOne **row** for\neach refund, see [the law](https://example.com).\n\n- a **b** c\n  1. deep\n- [x] done\n- [ ] open\n\n> Quoted\n\n```sh\ntrk ls\n```\n\n| A | **B** |\n|---|---|\n| 1 | 2 |\n\n<b>raw</b>\n\n![](a.png)\n";
    let link = Span { link: Some("https://example.com".into()), ..plain("the law") };
    let deep = Block::List(Some(1), vec![entry(None, vec![plain("deep")])]);
    let first = Entry { done: None, blocks: vec![Block::Paragraph(vec![plain("a "), bold("b"), plain(" c")]), deep] };
    let cell = |text: &str| vec![plain(text)];
    assert_eq!(
        blocks(text),
        [
            Block::Heading(1, vec![plain("Export")]),
            Block::Paragraph(vec![plain("One "), bold("row"), plain(" for each refund, see "), link, plain(".")]),
            Block::List(None, vec![first, entry(Some(true), vec![plain("done")]), entry(Some(false), vec![plain("open")])]),
            Block::Quote(vec![Block::Paragraph(vec![plain("Quoted")])]),
            Block::Code("sh".into(), "trk ls\n".into()),
            Block::Table(vec![vec![cell("A"), vec![bold("B")]], vec![cell("1"), cell("2")]]),
            Block::Paragraph(vec![plain("<b>raw</b>")]),
            Block::Paragraph(vec![Span { link: Some("a.png".into()), ..plain("a.png") }]),
        ]
    );
    assert!(blocks("").is_empty());
}

/// An issue that waits for two decisions has two rows, and the arrow keys come past them.
#[test]
fn ui_01_an_issue_with_two_open_questions_has_two_rows_to_choose() {
    let (_world, claude, anna) = waiting("sqlite");
    claude.ok(&["ask", "2", "Which color?"]);
    claude.ok(&["ask", "2", "Which size?"]);
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[]);
    screen.until("the list", |text| text.contains("> answer  PAY-1") && !text.lines().next().unwrap().contains('…'));
    let marked = |text: &str| text.lines().map(left).find(|line| line.starts_with("> ")).unwrap_or_default().to_owned();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..8 {
        let now = marked(&screen.text());
        seen.insert(now.clone());
        screen.press(keys![Down]);
        let start = std::time::Instant::now();
        while marked(&screen.text()) == now && start.elapsed().as_millis() < 700 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    for text in ["Which color?", "Which size?", "PAY-4"] {
        assert!(seen.iter().any(|line| line.contains(text)), "{text} cannot be chosen: {seen:#?}");
    }
}

/// The same words as `trk next`, before somebody hands the issue to an agent.
#[test]
fn fe_01_the_screen_says_that_finished_work_is_only_on_another_branch() {
    let (_world, claude) = World::new("sqlite");
    let git = |arguments: &[&str]| crate::kit::git(&claude.folder, &[&["-c", "user.name=a", "-c", "user.email=a@example.invalid"], arguments].concat());
    git(&["init", "-q", "--initial-branch", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "chore: begin"]);
    git(&["checkout", "-q", "-b", "issue/PAY-1"]);
    git(&["commit", "-q", "--allow-empty", "-m", "feat: a table\n\nRefs PAY-1"]);
    git(&["checkout", "-q", "main"]);
    let anna = claude.at(claude.folder.clone(), claude.home.clone()).person();
    anna.ok(&["new", "Table", "--state", "done"]);
    anna.ok(&["new", "Show it", "--state", "todo", "--blocked-by", "1"]);
    let mut screen = terminal::Terminal::start(&anna, (150, 40), &[]);
    screen.press(keys![View(Work)]);
    screen.shows("PAY-1 is Done, but its commit is not in this branch");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// SF-01 on the screen: the same words as at a claim, beside work that goes on.
#[test]
fn sf_01_the_screen_names_unmerged_work_on_the_same_files() {
    let (world, claude) = World::new("sqlite");
    let git = |arguments: &[&str]| crate::kit::git(&claude.folder, &[&["-c", "user.name=a", "-c", "user.email=a@example.invalid"], arguments].concat());
    git(&["init", "-q", "--initial-branch", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "chore: begin"]);
    git(&["checkout", "-q", "-b", "cart"]);
    std::fs::create_dir(claude.folder.join("src")).unwrap();
    std::fs::write(claude.folder.join("src/tax.rs"), "tax").unwrap();
    git(&["add", "src/tax.rs"]);
    git(&["commit", "-q", "-m", "feat: a cart\n\nRefs PAY-1"]);
    git(&["checkout", "-q", "main"]);
    let anna = world.joins(&claude, "anna", "");
    let ben = world.joins(&claude, "ben", "claude");
    anna.ok(&["new", "Cart", "--state", "todo"]);
    anna.ok(&["new", "Tax", "--state", "todo", "--description", "It is in src/tax.rs"]);
    ben.ok(&["next", "1"]);
    claude.ok(&["next", "2"]);
    let mut screen = opened(&claude.at(claude.folder.clone(), claude.home.clone()).person(), (190, 40));
    screen.press(keys![View(Work), Filter, "tax", Enter]);
    screen.shows("PAY-1 (ben, In Progress) has changed the same files, not merged");
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
}

/// A person asked what the lines belong to (2026-12-31): the short form has few headings, because agents pay for each.
#[test]
fn ui_22_a_person_at_a_terminal_reads_an_issue_with_headings_and_an_agent_the_short_form() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Orders", "--state", "todo"]);
    let description = "Receipts omit the currency.\n\n- refunds\n- partial refunds \u{1b}[31mred";
    anna.ok(&[
        "new",
        "Currency",
        "--description",
        description,
        "--criterion",
        "EUR is shown",
        "--criterion",
        "A test covers it",
        "--state",
        "todo",
        "--priority",
        "high",
        "--blocks",
        "1",
    ]);
    claude.ok(&["next", "2"]);
    claude.ok(&["ask", "2", "Is the ISO code enough?"]);
    claude.ok(&["finish", "2", "Shown and tested", "--met", "1,2"]);
    anna.ok(&["comment", "2", "Also on refunds"]);
    let show = |desk: &crate::cli::Desk, more: &[(&str, &str)]| {
        let mut terminal = terminal::Terminal::with(desk, &["show", "2"], (70, 60), more);
        terminal.child.wait().unwrap();
        // The program ends before its last bytes have been read here.
        terminal.until("the last comment", |text| text.contains("Also on refunds"));
        (terminal.text(), String::from_utf8(terminal.bytes()).unwrap())
    };
    let (text, bytes) = show(&anna, &[]);
    let places: Vec<_> = [
        "PAY-2  Currency",
        "State:",
        "Description:",
        "- partial refunds",
        "Done when:",
        "✔ 1  EUR is shown",
        "✔ 2  A test",
        "Relations:",
        "PAY-1",
        "Question Q1",
        "Comments",
        "Shown and tested",
        "Also on refunds",
    ]
    .iter()
    .map(|part| text.find(part).unwrap_or_else(|| panic!("no {part} in\n{text}")))
    .collect();
    assert!(places.is_sorted(), "{places:?}\n{text}");
    assert!(bytes.contains("\u{1b}[") && !bytes.contains("\u{1b}[31mred"), "a text of somebody steers the terminal: {bytes:?}");
    assert!(!show(&anna, &[("NO_COLOR", "1")]).1.contains("[1;36m") && !show(&anna, &[("TERM", "dumb")]).1.contains('\u{1b}'));
    // The same words for an agent in a terminal as in a pipe.
    let short = claude.ok(&["show", "2"]);
    let agent = show(&anna, &[("TRK_AGENT", "claude")]).1.replace("\r\n", "\n");
    assert!(short.contains("done when: [x]1 EUR is shown") && !short.contains("Description:"), "{short}");
    assert_eq!(agent.lines().next(), short.lines().next());
}

/// Taking back is the one place where the screen writes a time of day. The time is that of now, so the zone is one that no computer has:
/// 5:45 ahead of UTC.
#[test]
fn ui_23_the_screen_has_the_local_time_for_what_it_takes_back_and_for_a_day_that_is_typed() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["set", "1", "--priority", "high"]);
    let history: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "history"])).unwrap();
    let at: Time = history["history"].as_array().unwrap().last().unwrap()["at"].as_str().unwrap().parse().unwrap();
    let local = at.plus(5 * 3600 + 45 * 60).to_string()[..16].replace('T', " ");
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[("SSH_CONNECTION", "test"), ("TZ", "XXX-05:45")]);
    screen.until("the tracker", is_open);
    screen.press(keys![View(Work), TakeBack]);
    // The words are broken inside the frame of the dialog.
    let words = |text: &str| text.replace('│', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    screen.until(&format!("the change of {local}"), |text| words(text).contains(&format!("priority of {local}? It is")));
    screen.press(keys![Clear]);
    screen.until("closed", |text| !text.contains("Take back"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());

    // The same zone for a day that is typed.
    anna.ok(&["new", "Wait", "--state", "needs-attention"]);
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[("SSH_CONNECTION", "test"), ("TZ", "XXX-05:45")]);
    screen.until("what waits", |text| text.contains("Wait"));
    screen.press(keys![Sort, "later", Enter]);
    screen.until("the question", |text| words(text).contains("come back?"));
    screen.press(keys![WIPE, "2030-07-15", Enter]);
    screen.until("the decision", |text| !words(text).contains("come back?"));
    screen.press(keys![Quit]);
    assert!(screen.ends().success());
    let snoozed = anna.ok(&["show", "2", "--json", "snoozed"]);
    assert!(snoozed.contains("2030-07-14T18:15:00Z"), "{snoozed}");
}

/// Everything that describes one thing has the same form as an issue. The owner asked for all commands, not only `trk show` (2026-12-31).
#[test]
fn ui_22_goals_questions_drafts_and_templates_have_headings_for_a_person() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["project", "Checkout", "--description", "A guest can pay"]);
    anna.ok(&["milestone", "First payment", "--description", "Ten orders", "--project", "Checkout", "--due", "2027-01-31"]);
    anna.ok(&["new", "Refund lacks currency", "--state", "todo", "--milestone", "M1", "--description", "Shows 12.00"]);
    anna.ok(&["new", "Round half cents", "--state", "todo", "--blocked-by", "1"]);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    anna.ok(&["sprint", "--start", &Time(now - 86_400).to_string()[..10], "--weeks", "2"]);
    anna.ok(&["ask", "1", "Which currency?"]);
    anna.ok(&["comment", "1", "Look at mixed orders"]);
    anna.ok(&["new", "Receipts by mail", "--description", "After payment", "--draft"]);
    let form = r#"{"issue":{"labels":["Bug"]},"questions":[{"name":"Steps"}]}"#;
    std::fs::write(anna.folder.join("bug.json"), form).unwrap();
    anna.ok(&["label", "Bug"]);
    anna.ok(&["template", "bug", "--define", "bug.json"]);
    let cases: &[(&[&str], &[&str])] = &[
        (&["milestone", "M1"], &["M1  First payment", "Done:", "Goal:", "Open issues:"]),
        (&["project", "Checkout"], &["Checkout", "Goal:", "Milestones:"]),
        (&["sprint"], &["Sprint S1", "Period:", "Capacity:"]),
        (&["questions"], &["PAY-1/Q1  Refund lacks currency", "Nobody has answered yet"]),
        (&["show", "1/C1"], &["PAY-1  Refund lacks currency", "State:", "Look at mixed orders"]),
        (&["draft", "D1"], &["D1  Receipts by mail", "Saved:", "Description:"]),
        (&["template", "bug"], &["Template bug", "Fills in:", "Asks, answered with"]),
        (&["impact", "1"], &["PAY-1  Refund lacks currency", "These wait for it:", "PAY-2  Round half cents"]),
        (&["next", "1"], &["PAY-1  Refund lacks currency", "State:", "Description:", "blocks PAY-2  Round half cents"]),
    ];
    for (words, wanted) in cases {
        let mut terminal = terminal::Terminal::with(&anna, words, (80, 60), &[]);
        terminal.child.wait().unwrap();
        let text = terminal.until("the reply", |text| text.contains(wanted[wanted.len() - 1]));
        for part in *wanted {
            assert!(text.contains(part), "trk {words:?}: {part}\n{text}");
        }
    }
}

/// The owner found the help confusing beside that of another tool (2026-12-31).
#[test]
fn cl_75_help_fits_the_terminal_of_a_person_and_sorts_many_options() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let help = |desk: &crate::cli::Desk, command: &str, more: &[(&str, &str)]| {
        let mut terminal = terminal::Terminal::with(desk, &[command, "--help"], (80, 200), more);
        terminal.child.wait().unwrap();
        terminal.until("the end", |text| text.contains("Print help"))
    };
    for command in ["set", "new", "ls", "show"] {
        let text = help(&anna, command, &[]);
        assert!(text.lines().all(|line| line.chars().count() <= 80), "{text}");
    }
    let text = help(&anna, "set", &[]);
    let sections: Vec<_> = text.lines().filter(|line| line.ends_with(':') && !line.starts_with(' ')).collect();
    assert_eq!(
        sections,
        ["Arguments:", "Options:", "Texts:", "Done when:", "State and people:", "Planning:", "Labels:", "Other issues:", "Links and files:", "Safety:"]
    );
    // One line for each option and no sections, so that a search finds all of it.
    let short = claude.ok(&["set", "--help"]);
    assert!(short.contains("\n      --title <TITLE>") && !short.contains("Texts:"), "{short}");
}

/// The picture for the front page showed both: a row out of line, and "PAY-4, PAY-5 waits for it".
#[test]
fn ui_01_the_rows_that_wait_stand_in_line_and_count_right() {
    let (world, claude, _anna) = waiting("sqlite");
    for title in ["Mail", "Several"] {
        claude.ok(&["new", title, "--state", "todo", "--blocked-by", "2"]);
    }
    let mut board = Board::new(world);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(110, 24)).unwrap();
    terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, trk::tui::Theme::None)).unwrap();
    let text = terminal.backend().to_string();
    let columns: Vec<usize> = text
        .lines()
        .filter_map(|line| line.split_once("PAY-").map(|(before, _)| (line, before)))
        .filter(|(line, _)| ["answer", "review", "sort"].iter().any(|word| line.contains(&format!(" {word} "))))
        .map(|(_, before)| before.chars().count())
        .collect();
    assert!(columns.len() >= 4 && columns.iter().all(|column| *column == columns[0]), "{columns:?} in\n{text}");
    assert!(text.contains("PAY-5, PAY-6 wait for it"), "{text}");
}

/// UI-32: Whoever compares issues had to open one after the other, because a row said only the title and who is at it (TRK-299).
#[test]
fn ui_32_a_row_says_what_decides_about_it_and_gives_up_the_least_important_first() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["label", "Api"]);
    for more in [
        &["Export all refunds of a year as a file", "--state", "todo", "--priority", "high", "--label", "Api", "--due", "2020-01-02"][..],
        &["Keep the cart", "--state", "todo", "--priority", "low"],
        &["Write the rows", "--state", "todo", "--parent", "1", "--criterion", "One", "--criterion", "Two"],
        &["Round half cents", "--state", "todo"],
        &["Later", "--state", "backlog"],
    ] {
        anna.ok(&[&["new"], more].concat());
    }
    anna.ok(&["set", "3", "--met", "2"]);
    for (size, says, lacks) in [
        ((99, 24), &["▾ ◌ PAY-1↑ Export all refunds of a year", "Api", "0/1 parts", " d late", "waits for a part", "◑ 1/2", "PAY-2↓ Keep"][..], &[][..]),
        ((60, 15), &["PAY-1↑ Export all", " d late", "waits for a part"], &["Api"]),
        ((40, 12), &["PAY-1↑ Export all", "PAY-2↓ Keep the cart", "PAY-3", "PAY-4"], &["PAY-5", "Api", " d late"]),
        ((20, 6), &["PAY-1↑ Export"], &["needs"]),
    ] {
        let mut screen = terminal::Terminal::start(&anna, size, &[("SSH_CONNECTION", "test")]);
        screen.until("the tracker", |text| text.contains("ou") && !text.contains("reading") && !text.lines().next().unwrap_or_default().contains('…'));
        screen.press(keys![View(Work)]);
        let text = screen.until("the rows", |text| text.contains("PAY-1↑"));
        for word in says {
            assert!(text.contains(word), "{size:?} {word}: {text}");
        }
        for word in lacks {
            assert!(!text.contains(word), "{size:?} {word}: {text}");
        }
        // The line of tabs always says where one is, and that there are others.
        let tabs = text.lines().next().unwrap();
        assert!(tabs.replace(' ', "").contains(&format!("[{}", tab(View::Work).replace(' ', ""))) && (size.0 >= 60 || tabs.contains(['‹', '›'])), "{text}");
        // All rows end their columns at the same place.
        if size.0 == 99 {
            let end = |word: &str| text.lines().find_map(|line| line.find(word).map(|at| line[..at].chars().count() + word.chars().count())).unwrap();
            assert_eq!(end("○ 0/1 parts"), end("◑ 1/2"), "{text}");
        }
        screen.press(keys![View(Board)]);
        let text = screen.until("the board", |text| is_on(text, View::Board));
        assert!(text.contains("PAY-1↑ Export"), "{size:?}: {text}");
        if size == (60, 15) {
            assert!(text.contains("Todo · 4") && text.contains("Backlog · 1"), "two columns: {text}");
            assert!(text.contains("of a year as a file") || text.contains("a year as a file"), "the title goes on: {text}");
        }
        screen.press(keys![Quit]);
        assert!(screen.ends().success());
    }
}

/// UI-32: No window makes the program fail, and what is chosen is in sight in each of them.
#[test]
fn ui_32_every_tab_and_box_can_be_drawn_in_every_size() {
    use ratatui::{Terminal, backend::TestBackend};
    let (world, _claude, anna) = waiting("sqlite");
    anna.ok(&["milestone", "Release"]);
    anna.ok(&["set", "1", "--milestone", "M1"]);
    // An empty tab and one about figures have no chosen row, and a box may cover it.
    use trk::tui::View;
    let has_row = |view| matches!(view, View::You | View::Work | View::Milestones | View::Order | View::Board);
    let tabs = View::TABS.map(|view| (keys![View(view)], has_row(view)));
    let others =
        [keys![Answer], keys![Priority], keys![New], keys![Open], keys![Filter], keys![Fields]].map(|keys| Keys([keys![View(Work)].0, keys.0].concat()));
    for (keys, has_row) in tabs.into_iter().chain(others.into_iter().chain([keys![Help], keys![Commands]]).map(|keys| (keys, false))) {
        let mut app = trk::tui::App::of("here".into());
        app.update(seen(&world, Vec::new()));
        deciding::press(&mut app, keys.clone());
        for (width, height) in [(20, 6), (24, 9), (31, 7), (40, 12), (52, 10), (59, 15), (60, 15), (99, 20), (100, 20), (200, 50)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| trk::tui::draw(frame, &mut app, trk::tui::Theme::None)).unwrap();
            let text = terminal.backend().to_string();
            assert!(!text.contains("needs 20"), "{keys} {width} x {height}: {text}");
            assert!(!has_row || text.contains("> "), "{keys} {width} x {height}: {text}");
        }
    }
}

/// UI-48: an indent without a line looked like a fault to the owner (TRK-339).
#[test]
fn ui_48_lines_lead_from_a_parent_to_its_parts() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["Parent", "Part", "Group", "Below it", "Last with words that do not fit into one line of a card", "Alone"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["set", "2", "3", "5", "--parent", "1"]);
    anna.ok(&["set", "4", "--parent", "3"]);
    let mut screen = opened(&anna, (130, 40));
    screen.press(keys![View(Work)]);
    for line in ["▾ ◌ PAY-1  Parent", "├── ○ PAY-2  Part", "├ ▾ ◌ PAY-3  Group", "│ └── ○ PAY-4  Below it", "└── ○ PAY-5  Last with", "    ○ PAY-6  Alone"]
    {
        screen.shows(line);
    }
    // A search shows what it has found, and the whole list is as it was after it (TRK-340).
    screen.press(keys![First, Fold]);
    screen.until("one row", |text| text.contains("▸ ◌ PAY-1  Parent · 4 folded") && !text.contains("── ○ PAY-4"));
    screen.press(keys![Filter, "--state todo", Enter]);
    screen.until("what was found", |text| text.contains("── ○ PAY-4  Below it") && !text.contains("4 folded"));
    screen.press(keys![Clear]);
    screen.until("folded as before", |text| text.contains("· 4 folded") && !text.contains("── ○ PAY-4"));
    // Nobody sees a parent in a folded section, so nothing makes room for its sign.
    anna.ok(&["set", "2", "3", "4", "5", "--parent", "none"]);
    anna.ok(&["set", "1", "--state", "done"]);
    anna.ok(&["set", "2", "--state", "done"]);
    anna.ok(&["set", "2", "--parent", "1"]);
    screen.until("no free place", |text| text.contains("  ○ PAY-6  Alone") && !text.contains("    ○ PAY-6  Alone") && text.contains("▸ ✔ Closed"));
    anna.ok(&["set", "1", "2", "--state", "todo"]);
    anna.ok(&["set", "3", "5", "--parent", "1"]);
    anna.ok(&["set", "4", "--parent", "3"]);
    // On the board a title wraps, and the line goes on beside it.
    screen.press(keys![View(Board)]);
    let text = screen.until("the cards", |text| text.contains("└ PAY-5 Last with") || text.contains("└ PAY-5  Last with"));
    assert!(text.contains("├ PAY-2") && text.contains("│ └ PAY-4"), "{text}");
    screen.press(keys![Quit]);
}
