//! What a screen gets to show, `docs/specs/screen.md`. The commands are the oracle: both ask the same rules, and nobody may notice a difference.

use crate::cli::World;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use trk::{
    rules::{self, Action, Context, Decision, Edit, Issue, Obstacle, Reason, Time, Waits},
    storage::{self, Place},
    tracker::{Collected, Copy, Standing},
    work::{Block, By, Desk, Entry, Page, Quiet, Relation, Span, Split, Style, blocks},
};

fn numbers(page: &Page) -> Vec<u64> {
    page.sections.iter().flat_map(|section| &section.rows).map(|row| row.issue.number).collect()
}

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

/// The program in a terminal of its own, which a test can read.
pub(super) mod terminal {
    use crate::cli::Desk;
    use std::{
        fs::File,
        io::{Read, Write},
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd},
            unix::process::CommandExt,
        },
        process::{Child, ExitStatus},
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    pub struct Terminal {
        pub child: Child,
        keyboard: File,
        seen: Arc<Mutex<Vec<u8>>>,
        /// Set once everything that the program has printed has been read.
        read: Arc<AtomicBool>,
        size: (u16, u16),
        /// Our side, which still tells the settings when the program and its side have gone.
        settings: OwnedFd,
    }

    fn settings(terminal: &OwnedFd) -> (u64, u64) {
        let mut found = std::mem::MaybeUninit::<libc::termios>::zeroed();
        // SAFETY: tcgetattr fills the structure or fails, which is checked.
        let found = unsafe {
            assert_eq!(libc::tcgetattr(terminal.as_raw_fd(), found.as_mut_ptr()), 0);
            found.assume_init()
        };
        #[allow(clippy::unnecessary_cast, reason = "the width differs between macOS and Linux")]
        (found.c_lflag as u64, found.c_oflag as u64)
    }

    impl Terminal {
        pub fn start(desk: &Desk, size: (u16, u16), more: &[(&str, &str)]) -> Self {
            Self::with(desk, &["tui"], size, more)
        }

        pub fn with(desk: &Desk, arguments: &[&str], (columns, rows): (u16, u16), more: &[(&str, &str)]) -> Self {
            let (mut outside, mut inside) = (0, 0);
            let mut size = libc::winsize { ws_row: rows, ws_col: columns, ws_xpixel: 0, ws_ypixel: 0 };
            // SAFETY: openpty writes the two descriptors, and the name and settings may be null.
            let (outside, inside) = unsafe {
                assert_eq!(libc::openpty(&raw mut outside, &raw mut inside, std::ptr::null_mut(), std::ptr::null_mut(), &raw mut size), 0);
                for fd in [outside, inside] {
                    libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
                }
                (File::from_raw_fd(outside), OwnedFd::from_raw_fd(inside))
            };
            let mut command = desk.command(arguments);
            command.stdin(inside.try_clone().unwrap()).stdout(inside.try_clone().unwrap()).stderr(inside.try_clone().unwrap());
            command.env("TERM", "xterm-256color").env_remove("NO_COLOR");
            for (name, value) in more {
                // An empty one means that it is not set.
                if value.is_empty() {
                    command.env_remove(name)
                } else {
                    command.env(name, value)
                };
            }
            // SAFETY: both calls are allowed between fork and exec. They make the terminal the program's own, so that closing it is noticed.
            unsafe {
                command.pre_exec(|| {
                    #[allow(clippy::useless_conversion, reason = "the width differs between macOS and Linux")]
                    let own_terminal = libc::TIOCSCTTY.into();
                    if libc::setsid() < 0 || libc::ioctl(0, own_terminal, 0) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let child = command.spawn().unwrap();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let read = Arc::new(AtomicBool::new(false));
            let (mut screen, bytes, end) = (outside.try_clone().unwrap(), seen.clone(), read.clone());
            thread::spawn(move || {
                let mut part = [0; 4096];
                while let Ok(n @ 1..) = screen.read(&mut part) {
                    bytes.lock().unwrap().extend_from_slice(&part[..n]);
                }
                end.store(true, Ordering::SeqCst);
            });
            Self { child, settings: outside.try_clone().unwrap().into(), keyboard: outside, seen, read, size: (columns, rows) }
        }

        pub fn bytes(&self) -> Vec<u8> {
            self.seen.lock().unwrap().clone()
        }

        /// Everything that a program printed until it ended, with the line ends of a pipe.
        pub fn printed(&mut self) -> String {
            self.ends();
            self.until("the end of the output", |_| self.read.load(Ordering::SeqCst));
            String::from_utf8(self.bytes()).unwrap().replace("\r\n", "\n")
        }

        fn parsed(&self) -> vt100::Parser {
            let mut parser = vt100::Parser::new(self.size.1.try_into().unwrap(), self.size.0.try_into().unwrap(), 0);
            parser.process(&self.bytes());
            parser
        }

        pub fn text(&self) -> String {
            self.parsed().screen().contents()
        }

        pub fn until(&self, what: &str, fits: impl Fn(&str) -> bool) -> String {
            let start = Instant::now();
            loop {
                let text = self.text();
                if fits(&text) {
                    return text;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "{what} did not appear in:\n{text}");
                thread::sleep(Duration::from_millis(20));
            }
        }

        pub fn shows(&self, what: &str) -> String {
            self.until(what, |text| text.contains(what))
        }

        pub fn press(&mut self, keys: &str) {
            self.keyboard.write_all(keys.as_bytes()).unwrap();
        }

        pub fn signal(&self, signal: i32) {
            // SAFETY: the child has not been waited for, so its number still means it.
            unsafe { libc::kill(i32::try_from(self.child.id()).unwrap(), signal) };
        }

        /// Whether it is stopped, as after Ctrl-Z.
        pub fn is_stopped(&self) -> bool {
            let state = std::process::Command::new("ps").args(["-o", "state=", "-p", &self.child.id().to_string()]).output().unwrap();
            String::from_utf8_lossy(&state.stdout).trim_start().starts_with('T')
        }

        pub fn ends(&mut self) -> ExitStatus {
            let start = Instant::now();
            loop {
                if let Some(status) = self.child.try_wait().unwrap() {
                    return status;
                }
                assert!(start.elapsed() < Duration::from_secs(20), "it did not end:\n{}", self.text());
                thread::sleep(Duration::from_millis(20));
            }
        }

        /// Not in the other screen, the cursor to be seen, and line editing and echo as before.
        pub fn is_as_before(&self, before: (u64, u64)) -> bool {
            let parser = self.parsed();
            !parser.screen().alternate_screen() && !parser.screen().hide_cursor() && !parser.screen().bracketed_paste() && settings(&self.settings) == before
        }

        /// How the terminal is set before the program has changed anything. A new one is always the same.
        pub fn fresh() -> (u64, u64) {
            let (mut outside, mut inside) = (0, 0);
            // SAFETY: as above.
            let (outside, _inside) = unsafe {
                assert_eq!(libc::openpty(&raw mut outside, &raw mut inside, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()), 0);
                (OwnedFd::from_raw_fd(outside), OwnedFd::from_raw_fd(inside))
            };
            settings(&outside)
        }
    }

    impl Drop for Terminal {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Two issues for Anna, one of them finished by an agent, with signs in a title that would steer the terminal.
fn small() -> (World, crate::cli::Desk) {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    claude.ok(&["new", "Export for the tax office", "--state", "todo", "--criterion", "Every refund has a row"]);
    anna.ok(&["new", "Blink \u{1b}[5m and \u{202e}turn", "--state", "todo", "--blocked-by", "1", "--description", "Some **bold** words"]);
    claude.ok(&["next", "1"]);
    claude.ok(&["finish", "1", "One row for each refund", "--met", "1"]);
    (world, anna)
}

#[test]
fn ui_07_the_screen_opens_shows_the_work_and_leaves_the_terminal_as_it_was() {
    let (_world, anna) = small();
    let before = terminal::Terminal::fresh();
    // The smallest size, and without colors.
    let mut screen = terminal::Terminal::start(&anna, (60, 15), &[("NO_COLOR", "1")]);
    let text = screen.shows("review  PAY-1  Export for the tax office");
    assert!(text.contains("PAY-2 waits for it") && text.contains("[1 You 1]"), "{text}");
    screen.press("3");
    let text = screen.shows("waits for PAY-1");
    assert!(text.contains("Blink  [5m and turn"), "{text}");
    screen.press("\r");
    screen.shows("Some bold words");
    screen.press("\t\r");
    screen.shows("One row for each refund");
    screen.press("?");
    screen.shows("In a list");
    screen.press("?\u{1b}");
    screen.shows("Some bold words");
    let bytes = String::from_utf8_lossy(&screen.bytes()).into_owned();
    assert!(bytes.contains("\u{1b}[7m") && !bytes.contains("\u{1b}[38;") && !bytes.contains("\u{1b}[;m") && !bytes.contains("\u{1b}[5m"), "{bytes:?}");
    screen.press("q");
    assert!(screen.ends().success());
    assert!(screen.is_as_before(before), "{}", screen.text());
}

#[test]
fn ui_07_every_way_to_end_or_leave_it_restores_the_terminal() {
    use std::os::unix::process::ExitStatusExt;
    let (_world, anna) = small();
    let before = terminal::Terminal::fresh();
    let open = |more: &[(&str, &str)]| {
        let screen = terminal::Terminal::start(&anna, (110, 24), more);
        // Both at once: the list, and the issue beside it.
        screen.until("list and issue", |text| text.contains("review  PAY-1") && text.contains("Every refund has a row"));
        screen
    };
    // A signal from outside.
    let mut screen = open(&[]);
    screen.signal(libc::SIGTERM);
    assert_eq!(screen.ends().signal(), Some(libc::SIGTERM));
    assert!(screen.is_as_before(before));

    // Paused with the key, brought back, and quit with Ctrl-C.
    let mut screen = open(&[]);
    screen.press("\u{1a}");
    let start = std::time::Instant::now();
    while !screen.is_stopped() {
        assert!(start.elapsed().as_secs() < 20, "it did not pause");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(screen.is_as_before(before));
    screen.signal(libc::SIGCONT);
    screen.shows("review  PAY-1");
    screen.press("\u{3}");
    assert!(screen.ends().success() && screen.is_as_before(before));

    // The editor has the terminal as it was, and its change is there afterwards.
    let editor = anna.folder.join("editor");
    crate::kit::program(
        &editor,
        "#!/bin/sh\nstty -a | grep -q ' icanon' && stty -a | grep -q ' echo ' || exit 9\nsed -i.old 's/Export for the tax office/Export for the bank/' \"$1\"\n",
    );
    let mut screen = open(&[("VISUAL", editor.to_str().unwrap())]);
    screen.press("E");
    screen.shows("review  PAY-1  Export for the bank");
    screen.press("q");
    assert!(screen.ends().success() && screen.is_as_before(before));

    // What the system sends when a window is closed.
    let mut screen = open(&[]);
    screen.signal(libc::SIGHUP);
    assert_eq!(screen.ends().code(), Some(128 + libc::SIGHUP));
}

#[test]
fn ui_06_an_agent_and_a_pipe_are_sent_to_the_commands() {
    let (_world, claude) = World::new("sqlite");
    claude.fails(2, &["tui"], &["trk tui is a screen for people", "trk next", "trk mine", "trk status --problems"]);
    claude.person().fails(1, &["tui"], &["needs a terminal", "trk mine"]);
}

#[test]
fn ui_08_footer_help_and_behavior_come_from_one_table() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::{App, KEYS, Over, PLACES, Place, Theme, act, at, draw};
    for (place, _) in PLACES {
        let mut taken = std::collections::BTreeSet::new();
        for binding in at(place) {
            for key in binding.events() {
                assert!(taken.insert(format!("{key:?}")), "{key:?} means two things in {place:?}");
                assert_eq!(act(place, key), Some(binding.act));
            }
        }
        assert!(at(place).any(|binding| binding.foot), "{place:?} has no footer");
    }
    // Where somebody writes, no letter does anything else.
    for (place, letter) in
        [Place::Write, Place::Search, Place::Choose, Place::Check].into_iter().flat_map(|place| ('a'..='z').map(move |letter| (place, letter)))
    {
        let key = crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Char(letter));
        assert_eq!(act(place, key), None, "{letter:?} in {place:?}");
    }
    let mut app = App::default();
    app.over = Some((Over::Help, 0));
    let mut terminal = Terminal::new(TestBackend::new(80, 160)).unwrap();
    terminal.draw(|frame| draw(frame, &mut app, Theme { color: true })).unwrap();
    let help = terminal.backend().to_string();
    for binding in KEYS {
        assert!(help.contains(binding.sign) && help.contains(binding.words), "{} {} is missing in:\n{help}", binding.sign, binding.words);
    }
}

/// The views stand at the top like tabs, so people try Tab first.
#[test]
fn ui_08_tab_goes_round_the_views() {
    let mut app = trk::tui::App::default();
    use trk::tui::View::*;
    for (key, views) in [("\t", [Agents, Work, Milestones, Order, Board, You]), ("⇤", [Board, Order, Milestones, Work, Agents, You])] {
        for view in views {
            deciding::press(&mut app, key);
            assert_eq!(app.view, view, "{key:?}");
        }
    }
    // It does not leave a text, and on the board it does the same as in a list.
    deciding::press(&mut app, "n\t");
    assert_eq!(app.view, trk::tui::View::You);
    let key = crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Tab);
    assert_eq!(trk::tui::act(trk::tui::Place::Board, key), trk::tui::act(trk::tui::Place::List, key));
}

/// In the filter as in a shell.
#[test]
fn ui_12_tab_completes_the_options_of_the_filter() {
    let values = |words: &[&str]| Some(words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>());
    let known = [
        ("--all", None),
        ("--label", values(&["Backend", "Backlog tool", "Web"])),
        ("--lead", values(&["me"])),
        ("--since", values(&[])),
        ("--state", values(&["Todo", "In Progress", "Ben's"])),
    ];
    let known = known.map(|(name, values)| (name.to_owned(), values)).into_iter().collect();
    for (before, after, offers) in [
        ("", "--", "--all --label --lead --since --state"),
        ("--a", "--all ", ""),
        ("words --l", "words --l", "--label --lead"),
        ("--s", "--s", "--since --state"),
        ("--st", "--state ", ""),
        ("--label ", "--label ", "Backend Backlog tool Web"),
        ("--label b", "--label Back", "Backend Backlog tool"),
        ("--label Web,backe", "--label Web,Backend ", ""),
        ("--label=w", "--label=Web ", ""),
        ("--state in", "--state 'In Progress' ", ""),
        ("--state 'in pro", "--state 'In Progress' ", ""),
        ("--state be", "--state \"Ben's\" ", ""),
        ("--since ", "--since ", ""),
        ("--all --s", "--all --s", "--since --state"),
        ("refund", "refund", ""),
        ("--x", "--x", ""),
    ] {
        let (now, found) = trk::tui::complete(before, &known);
        assert_eq!((now.as_str(), found.join(" ").as_str()), (after, offers), "{before:?}");
    }
}

/// A Git that hangs, as with a dead network, must not outlive the screen that has started it.
#[test]
fn ui_07_no_git_stays_behind_when_the_screen_ends() {
    let (world, claude) = World::new("git");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    let real = crate::kit::git(&anna.folder, &["--exec-path"]);
    let (tools, mark) = (world.root.0.join("tools"), world.root.0.join("hanging"));
    std::fs::create_dir(&tools).unwrap();
    let hang = format!("#!/bin/sh\ncase \" $* \" in *' fetch '*) echo $$ > '{}'; sleep 60;; esac\nexec '{}/git' \"$@\"\n", mark.display(), real.trim());
    crate::kit::program(&tools.join("git"), &hang);
    let path = format!("{}:{}", tools.display(), std::env::var("PATH").unwrap());
    for how in ["quit", "closed"] {
        let mut screen = terminal::Terminal::start(&anna, (80, 24), &[("PATH", &path)]);
        // What this computer knows is there while Git still hangs.
        screen.press("3");
        screen.shows("PAY-1  Export");
        let start = std::time::Instant::now();
        let process = loop {
            match std::fs::read_to_string(&mark) {
                Ok(id) if id.ends_with('\n') => break id.trim().to_owned(),
                _ => assert!(start.elapsed().as_secs() < 20, "no fetch"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        match how {
            "quit" => screen.press("q"),
            _ => screen.signal(libc::SIGHUP),
        }
        screen.ends();
        let left = std::process::Command::new("pgrep").args(["-g", &process]).output().unwrap();
        assert!(left.stdout.is_empty(), "{how}: {}", String::from_utf8_lossy(&left.stdout));
        std::fs::remove_file(&mark).unwrap();
    }
}

#[test]
fn ui_05_the_work_of_an_agent_in_the_same_checkout_is_visible_without_git() {
    let (world, claude) = World::new("git");
    claude.ok(&["new", "Export", "--state", "todo", "--criterion", "It works"]);
    claude.ok(&["new", "Import", "--state", "todo", "--blocked-by", "1"]);
    claude.ok(&["new", "Format", "--state", "todo"]);
    let trace = world.root.0.join("trace");
    let person = claude.at(claude.folder.clone(), claude.home.clone()).person();
    // Without a configured name, opening a tracker asks Git for it.
    let mut screen = terminal::Terminal::start(&person, (120, 30), &[("GIT_TRACE2_EVENT", trace.to_str().unwrap()), ("TRK_MEMBER", "")]);
    // The dots stand for the first fetch. After it the tracker is opened once more, and then nothing is asked of Git.
    screen.press("3");
    screen.until("the end of the first fetch", |text| text.contains("PAY-3  Format") && !text.lines().next().unwrap().contains('…'));
    let mut before = 0;
    while std::fs::read(&trace).unwrap().len() > before {
        before = std::fs::read(&trace).unwrap().len();
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    screen.press("j");
    screen.shows("> PAY-2  Import");
    claude.ok(&["next", "1"]);
    let text = screen.until("the claim", |text| text.contains("works on it"));
    assert!(text.contains("> PAY-2  Import"), "the choice follows its issue: {text}");
    screen.press("2");
    let text = screen.until("the claim", |text| text.contains("[2 Agents 1]") && text.contains("PAY-1  Export"));
    assert!(!text.contains("last sign"), "nothing was said yet: {text}");
    claude.ok(&["note", "1", "--plan", "Read the format", "--plan", "Write a row", "--tick", "1"]);
    let text = screen.shows("Write a row");
    assert!(text.contains("2/2 Write a row") && text.contains("last sign") && text.contains("Agents 1"), "{text}");
    // What is chosen on a page stays chosen when something comes before it.
    screen.press("\r\t");
    claude.ok(&["finish", "1", "One row each", "--met", "1"]);
    screen.shows("One row each");
    claude.ok(&["set", "1", "--blocked-by", "3"]);
    screen.until("the blocker", |text| text.contains("PAY-3") && text.contains("PAY-2"));
    screen.press("\r");
    screen.until("the page of the chosen issue", |text| text.contains("PAY-2  Import") && !text.contains("One row each"));
    // Finished work is shown with its commits, which are read once for each handover, by one process for all and one for what is only on other branches. The tracker itself asks nothing of Git.
    let more = String::from_utf8(std::fs::read(&trace).unwrap()[before..].to_vec()).unwrap();
    let started: Vec<&str> = more.lines().filter(|line| line.contains(r#""event":"start""#)).collect();
    assert!(started.len() <= 2 && started.iter().all(|line| line.contains(r#""log","--format"#)), "looking has started Git: {started:#?}");
    screen.press("q");
    assert!(screen.ends().success());
}

#[test]
fn ui_05_it_fetches_once_a_minute_and_not_while_nobody_is_there() {
    use std::time::{Duration, Instant};
    use trk::tui::{App, Due, Message, Pace};
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    let mut pace = Pace::new(start);
    assert_eq!([pace.due(after(59)), pace.due(after(60))], [Due::No, Due::Fetch]);
    pace.fetched(after(60));
    pace.used(after(70));
    assert_eq!([pace.due(after(119)), pace.due(after(120))], [Due::No, Due::Fetch]);
    pace.fetched(after(369));
    // Five minutes after the last key it stops, and a key starts it again at once.
    assert_eq!([pace.due(after(429)), pace.due(after(4_000))], [Due::Unused, Due::Unused]);
    pace.used(after(4_000));
    assert_eq!(pace.due(after(4_000)), Due::Fetch);

    let mut app = App::default();
    app.update(Message::Fetched(Ok(String::new())));
    assert!(app.update(Message::Unused).is_empty() && app.unused, "no question to anybody");
    app.update(Message::Key(crossterm::event::KeyCode::Char('x').into()));
    assert!(!app.unused);
}

/// Everything a person does to three rows, without storage and network: what is asked, what is kept, and what leaves when.
pub(super) mod deciding {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::time::{Duration, Instant};
    use trk::tui::{App, Effect, Message};

    pub fn press(app: &mut App, keys: &str) -> Vec<Effect> {
        let one = |c: char| match c {
            '\n' => KeyEvent::from(KeyCode::Enter),
            '\u{1b}' => KeyEvent::from(KeyCode::Esc),
            '↓' => KeyEvent::from(KeyCode::Down),
            '\t' => KeyEvent::from(KeyCode::Tab),
            '⇤' => KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT),
            c if c.is_uppercase() => KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT),
            c => KeyEvent::from(KeyCode::Char(c)),
        };
        keys.chars().flat_map(|c| app.update(Message::Key(one(c)))).collect()
    }

    /// Whether something is sent so many seconds after the first look.
    pub fn sends(app: &mut App, seconds: u64) -> Vec<Effect> {
        let now = Instant::now();
        let first = app.tick(now);
        assert!(first.is_empty(), "{first:?}");
        app.tick(now + Duration::from_secs(seconds))
    }
}

/// A question, two reviews, one of them with an open point, and an arrival.
fn waiting(kind: &'static str) -> (World, crate::cli::Desk, crate::cli::Desk) {
    let (world, claude) = World::new(kind);
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    for more in
        [&["Round half cents"][..], &["Export", "--criterion", "Every refund has a row"], &["Receipt", "--criterion", "Seen", "--criterion", "Measured"]]
    {
        anna.ok(&[&["new", "--state", "todo"][..], more].concat());
    }
    claude.ok(&["next", "1"]);
    claude.ok(&["ask", "1", "Up or down?", "--blocking"]);
    for (number, points, summary) in [("2", "1", "One row each"), ("3", "1,2", "It has a currency")] {
        claude.ok(&["next", number]);
        claude.ok(&["finish", number, summary, "--met", points]);
    }
    anna.ok(&["set", "3", "--not-met", "2"]);
    claude.ok(&["new", "Crash on an empty cart"]);
    if kind != "git" {
        return (world, claude, anna);
    }
    crate::kit::git(
        &anna.folder,
        &["-c", "user.name=a", "-c", "user.email=a@example.org", "commit", "-q", "--allow-empty", "-m", "feat: export refunds\n\nRefs PAY-2"],
    );
    (world, claude, anna)
}

/// The whole way in a terminal. The storage tells how many publications it took.
#[test]
fn ui_02_a_question_reviews_and_an_arrival_are_decided_in_the_list_and_stored_in_one_push() {
    let (world, claude, anna) = waiting("git");
    let pushes = || crate::kit::git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<usize>().unwrap();
    let before = pushes();
    let mut screen = terminal::Terminal::start(&anna, (140, 40), &[]);
    screen.until("the list", |text| text.contains("> answer  PAY-1  Up or down?") && !text.lines().next().unwrap().contains('…'));
    screen.press("H");
    screen.shows("held until S");
    screen.press("rDown, as the law says\r");
    // The next one has the evidence beside it: points with who confirmed them, the handover and the commit.
    let text = screen.until("the review", |text| text.contains("→ Q1: Down") && text.contains("> review  PAY-2") && text.contains("feat: export refunds"));
    assert!(text.contains("One row each") && text.contains("✔ 1 Every refund has a row  anna (claude)") && text.contains("1 held, S sends"), "{text}");
    screen.press("a");
    screen.until("the third", |text| text.contains("→ Done") && text.contains("> review  PAY-3"));
    // An open point is confirmed or needs a reason.
    screen.press("a");
    screen.shows("○ 2 Measured");
    screen.press("\r");
    screen.shows("Why is PAY-3 accepted with open points?");
    screen.press("Next week\r");
    screen.until("the arrival", |text| text.contains("→ Done, despite: Next week") && text.contains("> sort    PAY-4"));
    screen.press("s");
    screen.shows("Where does PAY-4 go?");
    screen.press("todo\r");
    screen.until("all four", |text| text.contains("→ Todo") && text.contains("4 held"));
    assert_eq!(pushes(), before, "nothing has left yet");
    screen.press("S");
    let text = screen.until("the end", |text| text.contains("4 decisions stored") && text.contains("nothing waits for you"));
    assert!(!text.contains("held") && !text.contains("not sent"), "{text}");
    assert_eq!(pushes(), before + 1);
    screen.press("c");
    let text = screen.shows("trk answer PAY-1 --question Q1 'Down, as the law says'");
    for command in ["trk set PAY-2 --state done", "trk set PAY-3 --state done --despite 'Next week'", "trk set PAY-4 --state todo"] {
        assert!(text.contains(command), "{command} is missing in:\n{text}");
    }
    screen.press("\u{1b}");
    let states = claude.ok(&["ls", "--all", "--sort", "number", "--fresh", "--json", "state"]);
    let states: Value = serde_json::from_str(&states).unwrap();
    assert_eq!(states, json!([{"state": "Todo"}, {"state": "Done"}, {"state": "Done"}, {"state": "Todo"}]));
    screen.press("q");
    assert!(screen.ends().success());
}

/// What somebody else has decided meanwhile is not overwritten, and the rest can still go.
#[test]
fn ui_03_a_decision_about_a_changed_issue_is_refused_with_both_values_and_the_others_can_go() {
    let (world, _claude, anna) = waiting("sqlite");
    let ben = world.joins(&anna, "ben", "");
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[]);
    screen.until("the list", |text| text.contains("> answer  PAY-1") && !text.lines().next().unwrap().contains('…'));
    screen.press("H");
    screen.shows("held until S");
    screen.press("rDown\r");
    screen.until("the second", |text| text.contains("→ Q1: Down") && text.contains("> review  PAY-2"));
    screen.press("a");
    screen.until("both", |text| text.contains("2 held"));
    ben.ok(&["set", "2", "--state", "todo", "--comment", "The header is missing"]);
    screen.press("S");
    screen.shows("nothing was stored: state is Todo now, not Review");
    // It waits for nobody any more, but the decision does.
    screen.until("one refused", |text| text.contains("1 held, S sends · 1 refused") && text.contains("→ state is Todo now, not Review"));
    screen.press("S");
    screen.until("the other one stored", |text| text.contains("1 decision stored") && !text.contains("held"));
    let list: serde_json::Value = serde_json::from_str(&ben.ok(&["ls", "--all", "--sort", "number", "--fresh", "--json", "state"])).unwrap();
    assert_eq!([&list[0]["state"], &list[1]["state"]], ["Todo", "Todo"]);
    // It is still there after the screen has gone, and another one can take it back.
    screen.press("q");
    screen.shows("q again");
    screen.press("q");
    assert!(screen.ends().success() && screen.text().contains("1 decision is not stored yet"), "{}", screen.text());
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[]);
    screen.shows("1 refused");
    screen.press("3");
    screen.shows("PAY-2  Export");
    screen.press("u");
    screen.until("it is gone", |text| !text.contains("refused") && text.contains("taken back"));
    screen.press("q");
    assert!(screen.ends().success() && !screen.text().contains("not stored yet"));
}

/// What a screen of anna shows of this tracker now, with these decisions still kept on her computer.
fn seen(world: &World, collected: Vec<Collected>) -> trk::tui::Message {
    desk(world, |desk, now| loaded(desk, now, collected))
}

pub(super) fn loaded(desk: &Desk, now: Time, collected: Vec<Collected>) -> trk::tui::Message {
    let shown = trk::tui::Shown {
        now,
        editor: "nano".into(),
        decisions: desk.decisions(&[]).unwrap(),
        claims: desk.claims(Time(0)).unwrap(),
        next: desk.next(),
        work: desk.issues(|_| true, Split::State).unwrap(),
        order: desk.issues(Issue::is_open, Split::Priority).unwrap(),
        sprints: desk.issues(Issue::is_open, Split::Sprint).unwrap(),
        fits: Page { sections: Vec::new() },
        found: None,
        rank: BTreeMap::new(),
        member: "anna".into(),
        wrong: None,
        loose: desk.loose().unwrap(),
        today: None,
        milestones: desk.milestones().unwrap(),
        remark: String::new(),
        tracker: desk.tracker.clone(),
        collected,
        issues: desk
            .all()
            .map(|issue| trk::tui::Known { number: issue.number, title: issue.title.clone(), open: issue.is_open(), state: issue.state.clone() })
            .collect(),
        drafts: BTreeMap::new(),
        filter: String::new(),
        options: BTreeMap::new(),
    };
    trk::tui::Message::Loaded(Ok(Box::new(shown)))
}

pub(super) fn desk<T>(world: &World, look: impl FnOnce(&Desk, Time) -> T) -> T {
    aged(world, |_, record| record, look)
}

/// The same, with records that were changed before they are looked at, for example made older.
pub(super) fn aged<T>(world: &World, change: impl Fn(&str, Value) -> Value, look: impl FnOnce(&Desk, Time) -> T) -> T {
    use trk::rules::Queue;
    let place = Place { tracker: "main".into(), directory: world.root.0.clone(), data: world.root.0.join("home/data/trk") };
    let backend = storage::open(json!({"backend": "sqlite", "path": world.root.0.join("home/data/trk/pay.db")}).as_object().unwrap(), &place).unwrap();
    let mut copy = Copy::in_memory();
    copy.sync(&*backend).unwrap();
    let now = Time(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    let context = Context { now, member: "anna".into(), agent: None, machine: "here".into(), used: Default::default() };
    let records: BTreeMap<_, _> = copy.records().unwrap().into_iter().map(|(path, record)| (path.clone(), change(&path, record))).collect();
    let tracker = rules::settings(records["tracker"].clone()).unwrap();
    let read = |record: &Value| {
        let mut issue: Issue = serde_json::from_value(record.clone()).unwrap();
        issue.read_questions::<String>(|| Ok(true)).unwrap();
        issue
    };
    let issues: Vec<Issue> = records.iter().filter(|(path, _)| path.starts_with("issues/")).map(|(_, record)| read(record)).collect();
    let desk = Desk::new(&copy, &context, tracker.clone(), issues, None::<&Queue>).unwrap();
    look(&desk, now)
}

/// A screen of anna, and what the file on her computer keeps for it.
struct Board {
    world: World,
    app: trk::tui::App,
    kept: Vec<Collected>,
    /// No number is ever used again, as in the file.
    last: u64,
}

impl Board {
    fn new(world: World) -> Self {
        let mut app = trk::tui::App::of("here".into());
        app.update(trk::tui::Message::Fetched(Ok(String::new())));
        app.update(seen(&world, Vec::new()));
        Self { world, app, kept: Vec::new(), last: 0 }
    }

    /// Others have stored something.
    fn reload(&mut self) {
        let shown = seen(&self.world, self.kept.clone());
        self.app.update(shown);
    }

    /// Presses the keys and keeps what they decide.
    fn press(&mut self, keys: &str) -> Vec<trk::tui::Effect> {
        let effects = deciding::press(&mut self.app, keys);
        for effect in &effects {
            if let trk::tui::Effect::Decide { instead_of, decided, .. } = effect {
                self.kept.retain(|one| !instead_of.contains(&one.number) || one.standing == Standing::Sent);
                for decision in decided {
                    self.last += 1;
                    let number = self.last;
                    self.kept.push(Collected { number, screen: "here".into(), at: Time(1), decision: decision.clone(), standing: Standing::Waiting });
                }
                self.app.update(trk::tui::Message::Collected(Ok(self.kept.clone())));
            }
        }
        effects
    }

    fn choose(&mut self, number: u64) {
        for _ in 0..self.app.items().len() {
            self.press("k");
        }
        while self.app.items()[self.app.row()].0 != trk::tui::Item::Issue(number) {
            self.press("j");
        }
    }
}

/// The review of 2026-12-31: a point that somebody had replaced was confirmed by whoever still saw the old one.
#[test]
fn ui_03_a_dialog_decides_about_what_was_there_when_it_was_opened() {
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let mut board = Board::new(world);
    board.choose(3);
    board.press("a ");
    ben.ok(&["show", "3"]);
    ben.ok(&["set", "3", "--criteria", "Seen\nLedger closes to the cent"]);
    board.reload();
    board.press("\n");
    assert_eq!(board.kept[0].decision.row["was"]["criteria"], json!(["Seen", "Measured"]));
    // Sent back by somebody else meanwhile, so that it is not in the list any more.
    board.choose(2);
    board.press("b");
    ben.ok(&["set", "2", "--state", "todo", "--comment", "The law has changed"]);
    board.reload();
    board.press("Rounding\n");
    assert_eq!((board.kept.len(), &board.kept[1].decision.row["was"]["state"]), (2, &json!("Review")));
}

/// A key that was meant for the row before must not decide about the one that has taken its place.
#[test]
fn ui_03_a_key_does_not_decide_about_an_issue_that_has_just_moved_there() {
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let mut board = Board::new(world);
    board.choose(2);
    ben.ok(&["set", "2", "--state", "done"]);
    board.reload();
    board.press("a");
    assert!(board.kept.is_empty() && board.app.dialog.is_none());
    let said = board.app.message.clone().unwrap();
    assert!(said.contains("PAY-2") && said.contains("PAY-3"), "{said}");
    board.press("a");
    assert!(board.app.dialog.is_some(), "now it is meant");
}

/// What was read before the confirmation arrived later, and "stored" was "on its way" again for half a second (2027-01-01).
#[test]
fn ui_04_what_is_stored_does_not_come_back_from_an_older_reading() {
    use trk::tui::{Delivery, Effect, Message};
    let (world, _claude, anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press("bRounding\n");
    board.kept[0].standing = Standing::Sent;
    let older = seen(&board.world, board.kept.clone());
    anna.ok(&["set", "2", "--state", "todo", "--comment", "Rounding"]);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Stored(Vec::new()), decisions: std::mem::take(&mut board.kept) }))));
    board.app.update(older);
    assert!(board.app.shown.as_ref().unwrap().collected.is_empty());
    assert_eq!(board.press("u"), [Effect::Undoable(vec![2])], "{:?}", board.app.message);
}

/// The second review of 2026-12-31: a dialog in between, or a decision of one's own long ago, used the warning up.
#[test]
fn ui_03_the_warning_about_a_moved_row_survives_a_dialog_and_earlier_decisions() {
    use trk::tui::{Delivery, Message};
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let mut board = Board::new(world);
    // Sent back from here, stored, and handed over again.
    board.choose(2);
    board.press("bRounding\n");
    let stored = std::mem::take(&mut board.kept);
    ben.ok(&["set", "2", "--state", "todo", "--comment", "Rounding"]);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Stored(Vec::new()), decisions: stored }))));
    board.reload();
    claude.ok(&["next", "2"]);
    claude.ok(&["finish", "2", "Rounded", "--met", "1"]);
    board.reload();
    board.choose(2);
    board.press("b");
    ben.ok(&["set", "2", "--state", "done"]);
    board.reload();
    board.press("\u{1b}a");
    assert!(board.kept.is_empty() && board.app.message.as_ref().unwrap().contains("PAY-2 has just left"), "{:?}", board.app.message);
}

#[test]
fn ui_03_deciding_again_replaces_only_what_was_about_the_same() {
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["ask", "2", "Which color?"]);
    let mut board = Board::new(world);
    board.choose(2);
    board.press("rDown, as the law says\n");
    board.kept[0].standing = Standing::Refused("it was answered".into());
    board.reload();
    board.choose(2);
    board.press("s\n");
    assert_eq!(board.kept.len(), 2, "the typed answer is still there");
    board.choose(2);
    board.press("rUp\n");
    let left: Vec<_> = board.kept.iter().map(|one| one.decision.row.contains_key("answers")).collect();
    assert_eq!(left, [false, true], "another answer takes its place");
}

#[test]
fn ui_04_what_is_held_or_still_being_decided_does_not_leave_after_a_slow_fetch() {
    use trk::tui::{Effect, Message};
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press("R");
    board.choose(2);
    board.press("a");
    let start = std::time::Instant::now();
    let after = |seconds: u64| start + std::time::Duration::from_secs(seconds);
    assert!(board.app.tick(after(0)).is_empty() && board.app.tick(after(9)).is_empty(), "the network is busy");
    board.press("H");
    board.app.update(Message::Fetched(Ok(String::new())));
    assert!(board.app.tick(after(10)).is_empty() && board.app.tick(after(20)).is_empty(), "held meanwhile");
    // Asked for by hand, it goes as soon as it can.
    board.press("R");
    assert!(board.press("S").is_empty());
    assert!(board.app.tick(after(21)).is_empty());
    board.app.update(Message::Fetched(Ok(String::new())));
    assert_eq!(board.app.tick(after(22)), [Effect::Send { all: true }]);
}

#[test]
fn ui_04_pressing_s_twice_does_not_send_what_a_refusal_holds() {
    use trk::tui::{Delivery, Effect, Message};
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    let start = std::time::Instant::now();
    let after = |seconds: u64| start + std::time::Duration::from_secs(seconds);
    board.choose(2);
    board.press("a");
    assert_eq!(board.press("S"), [Effect::Send { all: true }]);
    board.press("S");
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Refused("state is Todo now".into(), Vec::new()), decisions: Vec::new() }))));
    assert!(board.app.tick(after(0)).is_empty() && board.app.tick(after(9)).is_empty());
    assert!(board.app.message.as_ref().unwrap().contains("nothing was stored"));
    // After a success there is nothing left to say or to send.
    board.press("S");
    board.press("S");
    let stored = std::mem::take(&mut board.kept);
    board.app.update(Message::Sent(Ok(Some(Delivery { sent: trk::tracker::Sent::Stored(Vec::new()), decisions: stored }))));
    assert!(board.app.tick(after(20)).is_empty() && board.app.message.as_ref().unwrap().contains("1 decision stored"));
    // What is decided after S has its own five seconds, also if S had to wait for the network.
    board.press("R");
    board.choose(2);
    board.press("a");
    board.press("S");
    board.choose(4);
    board.press("s\n");
    board.app.update(Message::Fetched(Ok(String::new())));
    assert!(board.app.tick(after(30)).is_empty() && board.app.tick(after(34)).is_empty());
    assert_eq!(board.app.tick(after(35)), [Effect::Send { all: true }]);
}

#[test]
fn ui_04_taken_back_is_said_only_when_it_is_so() {
    use trk::tui::Message;
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press("a");
    // It has just left, which the screen does not know yet.
    board.kept[0].standing = Standing::Sent;
    board.choose(2);
    board.press("u");
    let said = board.app.message.clone().unwrap();
    assert!(said.contains("on its way") && !said.contains("taken back:"), "{said}");
    // Nothing is decided on the state from before it.
    board.press("b");
    assert!(matches!(&board.app.dialog, Some(trk::tui::Dialog::Note(why)) if why.contains("on its way")), "{:?}", board.app.dialog);
    board.press("\u{1b}");
    board.kept[0].standing = Standing::Waiting;
    board.app.update(Message::Collected(Ok(board.kept.clone())));
    board.press("u");
    assert!(board.kept.is_empty() && board.app.message.as_ref().unwrap().starts_with("taken back: PAY-2"));
}

#[test]
fn ui_04_another_screen_that_sends_delays_a_decision_by_seconds_and_does_not_forget_q() {
    use trk::tui::{Effect, Message};
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press("a");
    assert_eq!(deciding::sends(&mut board.app, 5), [Effect::Send { all: false }]);
    board.app.update(Message::Sent(Ok(None)));
    assert_eq!(deciding::sends(&mut board.app, 5), [Effect::Send { all: false }]);
    board.press("q");
    let effects = board.app.update(Message::Sent(Ok(None)));
    assert!(!effects.contains(&Effect::Quit) && board.app.message.as_ref().unwrap().contains("q again"), "{:?}", board.app.message);
    // The other screen has stored it.
    board.kept.clear();
    let shown = seen(&board.world, Vec::new());
    assert!(board.app.update(shown).contains(&Effect::Quit));
}

/// Nobody has pressed a key in the editor, but the person was not looking at the decision either.
#[test]
fn ui_04_the_time_in_the_editor_is_no_time_to_think_again() {
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(2);
    board.press("a");
    let start = std::time::Instant::now();
    assert!(board.app.tick(start).is_empty());
    board.app.update(trk::tui::Message::Edited(Ok("nothing changed".into())));
    let later = start + std::time::Duration::from_secs(600);
    assert!(board.app.tick(later).is_empty());
    assert_eq!(board.app.tick(later + std::time::Duration::from_secs(5)).len(), 1);
}

/// "In seven days" is said on the day on which it is decided, also if it is sent later.
#[test]
fn ui_03_a_pause_counts_from_the_decision() {
    let (world, ..) = waiting("sqlite");
    let mut board = Board::new(world);
    board.choose(4);
    let later = board.press("s").len();
    assert_eq!(later, 0);
    board.press("later\n");
    board.press("\n");
    let snooze = board.kept[0].decision.row["snooze"].as_str().unwrap().to_owned();
    let today = Time(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
    let away = today.until(&snooze).unwrap().unwrap().0 - today.0;
    assert!(snooze.ends_with('Z') && (7 * 86_400 - 60..=7 * 86_400).contains(&away), "{snooze}");
}

#[test]
fn ui_04_the_screen_sends_five_seconds_after_the_last_key_and_never_what_is_held() {
    use deciding::{press, sends};
    use trk::{
        tracker::Sent,
        tui::{App, Delivery, Effect, Message},
    };
    let (world, ..) = waiting("sqlite");
    let mut app = App::of("here".into());
    app.update(Message::Fetched(Ok(String::new())));
    app.update(seen(&world, Vec::new()));
    // Plays the file that keeps decisions.
    let mut kept: Vec<Collected> = Vec::new();
    let mut keep = |app: &mut App, effects: Vec<Effect>| {
        for effect in effects {
            if let Effect::Decide { instead_of, decided, .. } = effect {
                kept.retain(|one| !instead_of.contains(&one.number));
                for decision in decided {
                    let number = kept.iter().map(|one| one.number).max().unwrap_or_default() + 1;
                    kept.push(Collected { number, screen: "here".into(), at: Time(1), decision, standing: Standing::Waiting });
                }
                assert!(sends(app, 60).is_empty(), "it is not safe on this computer yet");
                app.update(Message::Collected(Ok(kept.clone())));
            }
        }
    };
    assert!(sends(&mut app, 60).is_empty(), "nothing was decided");
    // What was typed is there again, and an empty answer is none.
    press(&mut app, "rUp\u{1b}r");
    app.update(Message::TextKept);
    let effects = press(&mut app, "\n");
    keep(&mut app, effects);
    assert_eq!(app.collected()[0].decision.row["answers"], json!({"Q1": "Up"}));
    assert_eq!(sends(&mut app, 4), []);
    // While a dialog is open nothing leaves. An open point can also be confirmed here.
    press(&mut app, "↓a");
    assert!(sends(&mut app, 60).is_empty(), "somebody is still deciding");
    let effects = press(&mut app, " \n");
    keep(&mut app, effects);
    assert_eq!(app.collected()[1].decision.row["met"], json!([2]));
    assert_eq!(app.collected()[1].decision.row["was"]["criteria"], json!(["Seen", "Measured"]));
    // Another decision about the same state takes the place of the first.
    press(&mut app, "k");
    let place = app.items().iter().position(|(item, _)| *item == trk::tui::Item::Issue(3)).unwrap();
    while app.row() != place {
        let key = if app.row() < place { "j" } else { "k" };
        press(&mut app, key);
    }
    let effects = press(&mut app, "bThe currency\n");
    keep(&mut app, effects);
    assert_eq!((app.collected().len(), &app.collected()[1].decision.row["comment"]), (2, &json!("The currency")));
    // Held, released, and taken back.
    press(&mut app, "H");
    assert!(sends(&mut app, 3_600).is_empty());
    press(&mut app, "H");
    assert_eq!(sends(&mut app, 5), [Effect::Send { all: false }]);
    assert!(app.tick(std::time::Instant::now()).is_empty(), "only once");
    // Without a connection it is tried again after a minute, and a quit is asked about.
    app.update(Message::Sent(Ok(Some(Delivery { sent: Sent::NotSent("no network".into()), decisions: Vec::new() }))));
    assert_eq!(sends(&mut app, 59), []);
    assert_eq!(press(&mut app, "q"), []);
    assert!(app.message.as_ref().unwrap().contains("q again"), "{:?}", app.message);
    assert_eq!(press(&mut app, "q"), [Effect::Quit]);
    // Otherwise quitting sends first.
    press(&mut app, "z");
    app.update(Message::Sent(Ok(Some(Delivery { sent: Sent::Stored(Vec::new()), decisions: Vec::new() }))));
    assert_eq!(press(&mut app, "q"), [Effect::Send { all: false }]);
    let stored = app.collected().to_vec();
    let effects = app.update(Message::Sent(Ok(Some(Delivery { sent: Sent::Stored(Vec::new()), decisions: stored }))));
    assert_eq!((effects[0].clone(), app.leaves().decisions), (Effect::Quit, 0));
}

/// An issue that waits for two decisions has two rows, and the arrow keys come past them.
#[test]
fn ui_01_an_issue_with_two_open_questions_has_two_rows_to_choose() {
    let (_world, claude, anna) = waiting("sqlite");
    claude.ok(&["ask", "2", "Which color?"]);
    claude.ok(&["ask", "2", "Which size?"]);
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[]);
    screen.until("the list", |text| text.contains("> answer  PAY-1") && !text.lines().next().unwrap().contains('…'));
    let marked = |text: &str| text.lines().find(|line| line.starts_with("> ")).unwrap_or_default().to_owned();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..8 {
        let now = marked(&screen.text());
        seen.insert(now.clone());
        screen.press("j");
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
    screen.press("3");
    screen.shows("PAY-1 is Done, but its commit is not in this branch");
    screen.press("q");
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
    screen.press("3/tax\r");
    screen.shows("PAY-1 (ben, In Progress) has changed the same files, not merged");
    screen.press("q");
    assert!(screen.ends().success());
}

#[test]
fn ui_07_a_question_points_and_a_choice_fit_into_the_smallest_screen() {
    let (_world, _claude, anna) = waiting("sqlite");
    let mut screen = terminal::Terminal::start(&anna, (60, 15), &[("NO_COLOR", "1")]);
    screen.until("the list", |text| text.contains("> answer  PAY-1") && !text.lines().next().unwrap().contains('…'));
    screen.press("H");
    screen.shows("held until S");
    // Several lines, one of them pasted with signs that would steer the terminal, and more than there is room for.
    screen.press(
        "r\u{1b}[200~First line\rSecond\u{1b}[5m line\u{1b}[201~\u{1b}\rThird, which is much longer than the sixty columns that this terminal has for it",
    );
    let text = screen.shows("for it");
    assert!(text.contains("Your answer to question 1 of PAY-1") && text.contains("Second[5m line") && text.contains("> answer  PAY-1"), "{text}");
    screen.press("\u{1b}");
    screen.until("the list again", |text| !text.contains("Third"));
    screen.press("jja");
    screen.until("the way out", |text| text.contains("Not confirmed yet in PAY-3") && text.contains("Esc close"));
    screen.press("\u{1b}");
    screen.until("the list again", |text| !text.contains("Not confirmed"));
    screen.press("s");
    let text = screen.shows("Where does PAY-3 go?");
    assert!(text.contains("the same as another issue") && text.contains("PAY-3"), "{text}");
    screen.press("\u{3}");
    screen.until("the list again", |text| !text.contains("Where does"));
    screen.press("r");
    screen.shows("A comment on PAY-3");
    screen.press("\u{3}");
    screen.until("the list again", |text| !text.contains("A comment on"));
    screen.press("\u{3}");
    assert!(screen.ends().success());
}

#[test]
fn ui_09_what_comes_to_wait_for_the_person_rings_once() {
    let (world, claude) = World::new("sqlite");
    let anna = claude.at(claude.folder.clone(), claude.home.clone()).person();
    let ben = world.joins(&claude, "ben", "codex");
    for title in ["Old", "Refund", "Export", "Receipt", "Of Ben", "By hand", "Put off", "Later"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for number in ["1", "2", "3", "4", "7", "8"] {
        claude.ok(&["next", number]);
    }
    claude.ok(&["finish", "1", "There before"]);
    claude.ok(&["finish", "7", "To be put off"]);
    anna.ok(&["set", "7", "--snooze", "7d"]);
    let mut screen = terminal::Terminal::start(&anna, (100, 30), &[]);
    let mut silent = terminal::Terminal::with(&anna, &["tui", "--silent"], (100, 30), &[]);
    for one in [&screen, &silent] {
        one.until("what was there before", |text| text.contains("review  PAY-1") && !text.lines().next().unwrap().contains('…'));
    }
    let rung = |screen: &terminal::Terminal| screen.bytes().iter().filter(|byte| **byte == 7).count();
    // Work of somebody else, what this person does, and what was put off.
    ben.ok(&["next", "5"]);
    ben.ok(&["finish", "5", "One row each"]);
    anna.ok(&["set", "6", "--state", "review"]);
    screen.press("R");
    screen.until("both", |text| text.contains("review  PAY-5") && text.contains("review  PAY-6") && !text.contains("PAY-7"));
    assert_eq!(rung(&screen), 0, "{}", screen.text());
    // Three at once, as if agents had finished within the same moment.
    std::thread::scope(|scope| {
        for arguments in [&["ask", "2", "Up or down?", "--blocking"][..], &["ask", "3", "Which color?"], &["finish", "4", "It has a currency"]] {
            let claude = &claude;
            scope.spawn(move || claude.ok(arguments));
        }
    });
    let all = |text: &str| text.contains("PAY-2  Up or down?") && text.contains("PAY-3  Which color?") && text.contains("review  PAY-4");
    screen.until("all three", |text| all(text) && text.contains("new for you: PAY-"));
    assert_eq!(rung(&screen), 1, "{}", screen.text());
    silent.until("the same without a sound", |text| all(text) && text.contains("new for you: PAY-"));
    assert_eq!(rung(&silent), 0);
    for one in [&mut screen, &mut silent] {
        one.press("q");
        assert!(one.ends().success());
    }
}

/// The tracker is read and fetched. The smallest screens have no room for its name.
fn is_open(text: &str) -> bool {
    let tabs = text.lines().next().unwrap_or_default();
    tabs.contains("[1 ") && !tabs.contains('…') && text.contains("Search: press /")
}

fn opened(desk: &crate::cli::Desk, size: (u16, u16)) -> terminal::Terminal {
    // As over SSH, so that no test writes into the clipboard of whoever runs it.
    let screen = terminal::Terminal::start(desk, size, &[("SSH_CONNECTION", "test")]);
    screen.until("the tracker", is_open);
    screen
}

/// Everything about several issues in one push, and a loop is refused while the person still looks at it.
#[test]
fn ui_10_several_selected_issues_are_planned_in_one_push_and_a_loop_is_refused_at_once() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["settings", "--add-member", "ben"]);
    anna.ok(&["label", "Backend"]);
    anna.ok(&["label", "Old"]);
    anna.ok(&["milestone", "Cart"]);
    anna.ok(&["new", "Table", "--state", "todo", "--label", "Old"]);
    anna.ok(&["new", "Show it", "--state", "todo"]);
    anna.ok(&["new", "Draw it", "--state", "todo"]);
    // Every publication has one row there, whatever it changes.
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let pushes = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = pushes();
    let mut screen = opened(&anna, (140, 40));
    screen.press("3H");
    screen.shows("held until S");
    screen.press("  ");
    screen.until("two of them", |text| text.contains("2 selected") && text.contains(" *PAY-1  Table") && text.contains(" *PAY-2  Show it"));
    screen.press("phigh\r");
    screen.until("the priority", |text| text.matches("→ priority high").count() == 2);
    // One label for both, and the other one is taken from the only issue that has it.
    screen.press("l");
    screen.until("the labels", |text| text.contains("Labels of PAY-1, PAY-2") && text.contains("– Old  (some of them)") && text.contains("○ Backend"));
    screen.press("back \r");
    screen.until("the label", |text| text.matches("→ +Backend").count() == 2 && !text.contains("-Old"));
    screen.press("mcart\r");
    screen.until("the milestone", |text| text.matches("→ M1").count() == 2);
    screen.press("oben\r");
    screen.until("who does it", |text| text.matches("→ for ben").count() == 2);
    screen.press("w");
    screen.shows("What has to be done before PAY-1, PAY-2?");
    screen.press("draw \r");
    screen.until("the order", |text| text.matches("→ waits for PAY-3").count() == 2 && text.contains("10 held"));
    // PAY-3 cannot wait for one that waits for it, although nothing of this is stored.
    screen.press("\u{1b}");
    screen.until("none selected", |text| !text.contains("selected"));
    screen.press("w");
    screen.shows("What has to be done before PAY-3?");
    screen.press("table \r");
    let text = screen.shows("this was not kept");
    assert!(text.contains("10 held") && text.contains("PAY-1") && text.contains("PAY-3"), "{text}");
    assert_eq!(pushes(), before, "nothing has left yet");
    screen.press("S");
    screen.shows("10 decisions stored");
    assert_eq!(pushes(), before + 1);
    let fields = "priority,labels,milestone,assignee,blocked_by";
    let read = |id: &str| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", fields])).unwrap();
    for (id, labels) in [("1", json!(["Backend", "Old"])), ("2", json!(["Backend"]))] {
        assert_eq!(read(id), json!({"priority": 2, "labels": labels, "milestone": "M1", "assignee": "ben", "blocked_by": [3]}), "{id}");
    }
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-17. A batch moves as a whole, so selecting two of its parts must not make the second one look changed by somebody else.
#[test]
fn ui_17_a_person_plans_a_sprint_on_the_screen() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["One", "Two", "Three", "Four"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "Whole", "3", "4", "--state", "todo"]);
    let mut screen = opened(&anna, (120, 40));
    assert!(!screen.text().contains("7 Sprint"), "a tab that this project cannot use");
    screen.press("3Ht");
    screen.shows("there are no sprints. Plan them with trk sprint --start");
    screen.press("\u{1b}");
    screen.until("the list", |text| !text.contains("there are no sprints"));
    screen.press("7");
    screen.until("how to begin", |text| text.contains("[3 Work") && text.contains("there are no sprints"));
    screen.press("q");
    assert!(screen.ends().success());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    anna.ok(&["sprint", "--start", &Time(now - 86_400).to_string()[..10], "--weeks", "1", "--plan", "2", "--goal", "Refunds"]);
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let pushes = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = pushes();
    let mut screen = opened(&anna, (120, 40));
    screen.press("7H");
    screen.until("by sprint", |text| text.contains("[7 Sprint]") && text.contains("no sprint"));
    // One, and both parts of the batch.
    screen.press(" j  t");
    screen.until("the choice", |text| text.contains("In which sprint is PAY-1, PAY-3, PAY-4?") && text.contains(", current  Refunds"));
    screen.press("current\r");
    screen.until("the plan", |text| text.matches("→ sprint S1").count() == 3);
    screen.press("S");
    screen.shows("3 decisions stored");
    assert_eq!(pushes(), before + 1);
    let planned = || anna.ok(&["ls", "--fresh", "--sprint", "current", "--json", "number"]).matches("number").count();
    assert_eq!(planned(), 4, "the batch goes with its parts");
    screen.until("the section", |text| {
        let place = |word: &str| text.find(word).unwrap_or_default();
        text.contains("PAY-1  One") && place("PAY-5  Whole") < place("PAY-2  Two") && place(", current  Refunds") < place("PAY-1  One")
    });
    // And out of it again, which can be taken back.
    screen.press("\u{1b}");
    screen.until("none selected", |text| !text.contains("selected"));
    screen.press("Htno sprint\r");
    screen.until("out of it", |text| text.contains("→ no sprint"));
    screen.press("u");
    screen.shows("taken back: ");
    screen.press("q");
    assert!(screen.ends().success());
}

/// The menu and the typed options are one thing, so the menu must understand and keep what was typed (TRK-298).
#[test]
fn ui_31_a_value_is_replaced_in_the_search_and_the_rest_stays_as_written() {
    let label = ["--any-label", "--label"];
    for (line, options, found, new, after) in [
        ("", &label[..], vec![], vec!["Backend"], "--any-label Backend"),
        ("cart --state 'In Progress',Todo", &["--state"], vec!["In Progress", "Todo"], vec!["Todo"], "cart --state Todo"),
        ("--label=api  \"two words\" --any-label a,b", &label, vec!["api", "a", "b"], vec!["a b", "c"], "\"two words\" --any-label 'a b,c'"),
        ("--state todo round", &["--state"], vec!["todo"], vec![], "round"),
        ("round --state", &["--state"], vec![], vec!["Todo"], "round --state --state Todo"),
    ] {
        assert_eq!(trk::tui::values(line, options), found, "{line}");
        let new: Vec<String> = new.into_iter().map(str::to_owned).collect();
        assert_eq!(trk::tui::with(line, options, &new), after, "{line}");
    }
}

#[test]
fn ui_31_a_filter_is_chosen_without_knowing_an_option() {
    let (_world, _claude, anna) = waiting("sqlite");
    for size in [(60, 15), (130, 40)] {
        let mut screen = opened(&anna, size);
        screen.press("3");
        screen.until("the work", |text| text.contains("[3 ") && text.contains("Search: press / to type, f to choose"));
        // One value takes f, the field and the value, each with Enter. The letters leave only what contains them.
        screen.press("f");
        let text = screen.shows("Show only issues by");
        assert!(text.contains("> State") && text.contains("  Priority") && !text.contains("Sprint"), "{text}");
        screen.press("prio\r");
        screen.shows("Show only these: Priority");
        screen.press("high\r");
        screen.until("one value", |text| text.contains("Search: --priority High") || text.contains("Search: --priority high"));
        // Several are ticked, a second field is added, and the menu says what holds.
        screen.press("f");
        screen.until("what holds", |text| text.contains("Priority   high"));
        screen.press("state\r");
        screen.shows("Show only these: State");
        screen.press("todo review \r");
        let both = screen.until("both", |text| text.contains("--priority high --state ") && text.contains(" · Esc shows all"));
        assert!(size.0 < 80 || both.contains("Todo") && both.contains("Review"), "{both}");
        // Esc goes one step back and changes nothing.
        screen.press("fprio\r");
        screen.shows("✔ high");
        screen.press("\u{1b}");
        screen.shows("Show only issues by");
        // Taking the tick away gives up only that.
        screen.press("prio\r");
        screen.shows("✔ high");
        screen.press(" \r");
        screen.until("without it", |text| text.contains("Search: --state ") && !text.contains("--priority"));
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// UI-30: The owner pressed Enter on a row, was in another tab in another mode, and the list was gone (TRK-295, 2027-01-01).
#[test]
fn ui_30_a_tab_always_shows_the_same_list_and_esc_goes_back_to_it() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Release"]);
    for (title, state) in [("Export", "todo"), ("Refund", "todo"), ("Later", "backlog")] {
        anna.ok(&["new", title, "--state", state]);
    }
    for size in [(60, 15), (80, 24), (130, 40)] {
        let mut screen = opened(&anna, size);
        let list = |text: &str| text.lines().skip(1).map(|line| line.split('│').next().unwrap().trim_end().to_owned()).collect::<Vec<_>>();
        let mut seen: Vec<Vec<String>> = Vec::new();
        for tab in ["1", "2", "3", "4", "5", "6"] {
            screen.press(tab);
            seen.push(list(&screen.until(tab, |text| text.contains(&format!("[{tab} ")))));
        }
        for (tab, before) in ["1", "2", "3", "4", "5", "6"].into_iter().zip(&seen) {
            screen.press(tab);
            screen.until(tab, |text| text.contains(&format!("[{tab} ")) && list(text) == *before);
        }
        // A search narrows every tab in its place. The numbers of the tabs and a bar over the whole width say so until Esc (TRK-296).
        screen.press("3/refund\r");
        for (tab, rows) in [("3", "1 of 3"), ("1", "0 of 0"), ("2", "0 of 0"), ("4", "1 of 3"), ("5", "1 of 2"), ("6", "1 of 3")] {
            screen.press(tab);
            let text = screen.until(tab, |text| text.contains(&format!("[{tab} ")) && text.contains(&format!("Search: refund   {rows} · Esc shows all")));
            assert_eq!((text.contains("PAY-2"), text.contains("PAY-1 ")), (!rows.starts_with('0'), false), "{text}");
            // On a narrow screen the line of the tabs has no room for the numbers, so the text has to say where to look.
            let text = text.replace('│', " ").split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(rows.starts_with('1') || text.contains("nothing here fits the search. Look in 3 Work (1), 4 Milestones (1), 5 Order (1)"), "{text}");
            assert!(size.0 < 80 || text.contains("3 Work 1") && text.contains("5 Order 1"), "{text}");
        }
        // An order is that of all.
        screen.press("5");
        screen.until("the order", |text| text.contains("[5 ") && text.contains("1 of 2"));
        screen.press("K");
        screen.shows("an order needs the whole list. Esc ends the search");
        // What was found stays chosen, so that it is seen among the others.
        screen.press("3");
        screen.until("the work", |text| text.contains("[3 ") && text.contains("> PAY-2"));
        screen.press("\u{1b}");
        let text = screen.until("all", |text| ["[3 ", "PAY-1", "> PAY-2", "PAY-3", "Search: press /"].iter().all(|part| text.contains(part)));
        // Beginning to type moves nothing and leaves no empty line.
        screen.press("/");
        let typing = screen.until("the field", |text| text.contains("Enter search"));
        let place = |text: &str| text.lines().position(|line| line.starts_with(" Search:"));
        assert_eq!(place(&text), place(&typing), "{typing}");
        assert!(size.1 == 15 || typing.lines().last().unwrap().contains("Words, or options"), "{typing}");
        screen.press("\u{1b}");
        screen.shows("Search: press /");
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// UI-16. The list shows the order as it will be, and the whole of it is stored in one push.
#[test]
fn ui_16_issues_are_moved_by_hand_in_the_order_that_the_list_shows() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, priority) in [("One", "high"), ("Two", "high"), ("Three", "high"), ("Four", "low"), ("Five", "high")] {
        anna.ok(&["new", title, "--state", "todo", "--priority", priority]);
    }
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let pushes = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = pushes();
    let order = |text: &str| -> String {
        let place = |word: &&str| text.find(&format!(" {word} "));
        let mut words = ["One", "Two", "Three", "Four", "Five"].into_iter().filter(|word| place(word).is_some()).collect::<Vec<_>>();
        words.sort_by_key(place);
        words.join(" ")
    };
    let mut screen = opened(&anna, (99, 40));
    screen.press("3HK");
    screen.shows("5 shows the order, and K and J move an issue there");
    screen.press("5");
    screen.until("by priority", |text| text.contains("Agents take the highest priority first") && order(text) == "One Two Three Five Four");
    // Pressed faster than anything can be kept.
    screen.press("jjKK");
    screen.until("first of all", |text| order(text) == "Three One Two Five Four" && text.contains("→ before PAY-1") && text.contains("1 held"));
    screen.press("K");
    screen.shows("PAY-3 is the first of its priority already. p changes the priority");
    // Two as one block below the next one, with the moved one between them.
    screen.press("  J");
    screen.until("a block", |text| order(text) == "Two Three One Five Four" && text.contains("2 held"));
    screen.press("\u{1b}");
    screen.until("none selected", |text| !text.contains("selected"));
    // Another tab is another list, and this one is as it was left.
    screen.press("4");
    screen.until("the milestones", |text| text.contains("[4 Milestones"));
    screen.press("5");
    screen.until("the order", |text| text.contains("[5 Order]") && order(text) == "Two Three One Five Four");
    assert_eq!(pushes(), before, "nothing has left yet");
    screen.press("S");
    screen.shows("stored");
    assert_eq!(pushes(), before + 1);
    let numbers = |options: &[&str]| -> Vec<u64> {
        let all: Vec<Value> = serde_json::from_str(&anna.ok(&[&["ls", "--fresh", "--json", "number"], options].concat())).unwrap();
        all.iter().map(|one| one["number"].as_u64().unwrap()).collect()
    };
    assert_eq!(numbers(&["--sort", "priority"]), [2, 3, 1, 5, 4]);
    assert_eq!(numbers(&["--sort", "manual"]), [1, 2, 3, 4, 5]);
    // To and fro is no decision, and what is taken back stands where it was.
    screen.press("\u{1b}[HHJ");
    screen.until("moved", |text| order(text) == "Three Two One Five Four" && text.contains("1 held"));
    screen.press("K");
    screen.until("back", |text| order(text) == "Two Three One Five Four" && !text.contains("→"));
    screen.press("J");
    screen.until("moved", |text| text.contains("→"));
    screen.press("u");
    screen.until("taken back", |text| text.contains("taken back: ") && order(text) == "Two Three One Five Four");
    screen.press("q");
    assert!(screen.ends().success());
}

/// What is chosen again replaces what was not sent, and choosing what is stored only takes that back.
#[test]
fn ui_10_planning_again_adds_nothing_twice_and_binds_only_what_is_changed() {
    let (world, claude) = World::new("sqlite");
    claude.ok(&["label", "Small", "Large", "--group", "Size", "--mode", "single"]);
    claude.ok(&["new", "Table", "--state", "todo", "--priority", "low", "--label", "Small"]);
    claude.ok(&["new", "Chair", "--state", "todo"]);
    let mut board = Board::new(world);
    board.press("3");
    board.choose(1);
    board.press("phigh\n");
    assert_eq!(Value::Object(board.kept[0].decision.row.clone()), json!({"priority": "high", "was": {"priority": "low"}}));
    board.press("purgent\n");
    assert_eq!((board.kept.len(), &board.kept[0].decision.row["priority"]), (1, &json!("urgent")));
    board.press("plow\n");
    assert!(board.kept.is_empty(), "{:?}", board.kept);
    // Of some labels an issue has only one.
    board.press("llarge \n");
    assert_eq!(Value::Object(board.kept[0].decision.row.clone()), json!({"add_labels": ["Large"], "remove_labels": ["Small"]}));
    // The list says what will be, and undoing it by hand leaves nothing.
    board.press("lsmall \n");
    assert!(board.kept.is_empty(), "{:?}", board.kept);
    // A list that was only looked at decides nothing.
    board.press("l\n");
    assert!(board.kept.is_empty());
    // Nobody accepts several with one key if one of them has not been handed over.
    board.press("  a");
    assert!(board.kept.is_empty() && board.app.message.as_ref().unwrap().contains("nobody has handed PAY-1 over yet"));
    // What has left the sight is not changed in passing.
    board.press("13");
    assert!(board.app.selected.is_empty());
}

/// The window closes in the middle of a sentence.
#[test]
fn ui_11_a_new_issue_shows_similar_ones_and_its_text_survives_a_closed_window() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export refunds for the tax office", "--state", "todo"]);
    let mut screen = opened(&anna, (110, 30));
    screen.press("n");
    let text = screen.shows("A new issue");
    assert!(["> Title", "  For", "  Priority", "  Why", "  Done when", "  Due"].iter().all(|field| text.contains(field)), "{text}");
    screen.press("Export the refunds");
    screen.until("a similar one", |text| text.contains("Perhaps it is there already:") && text.contains("PAY-1 Export refunds for the tax office"));
    screen.press(" of a year\t\t\t");
    screen.shows("> Why");
    screen.press("The office asks every spring");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    screen.signal(signal_hook::consts::SIGHUP);
    screen.ends();
    assert_eq!(serde_json::from_str::<Value>(&anna.ok(&["ls", "--all", "--json", "number"])).unwrap(), json!([{"number": 1}]));
    let mut screen = opened(&anna, (110, 30));
    screen.shows("an unfinished text is kept for a new issue");
    screen.press("H");
    screen.shows("held until S");
    screen.press("n");
    screen.until("both texts", |text| text.contains("Export the refunds of a year") && text.contains("The office asks every spring"));
    screen.press("\t\t\t\t");
    screen.shows("> Done when");
    screen.press("Every refund has a row\u{1b}\rThe year is in the name\r");
    screen.until("collected", |text| text.contains("1 held"));
    screen.press("c");
    screen.shows("trk new 'Export the refunds of a year' --description 'The office asks every spring'");
    screen.press("\u{1b}");
    screen.until("the list", |text| !text.contains("Not stored yet"));
    screen.press("S");
    screen.shows("1 decision stored, new: PAY-2");
    screen.press("c");
    screen.until("its command", |text| text.contains("Stored last") && text.contains("trk new 'Export the refunds of a year'"));
    screen.press("\u{1b}");
    screen.until("the list", |text| !text.contains("Stored last"));
    screen.press("u");
    screen.shows("a new issue cannot be taken back");
    let made: Value = serde_json::from_str(&anna.ok(&["show", "2", "--json", "title,description,criteria"])).unwrap();
    assert_eq!((&made["title"], &made["description"]), (&json!("Export the refunds of a year"), &json!("The office asks every spring")));
    assert_eq!(made["criteria"].as_array().unwrap().len(), 2, "{made}");
    // The next one begins empty.
    screen.press("n");
    let text = screen.shows("> Title");
    assert!(!text.contains("refunds of a year\n") || !text.contains("Perhaps"), "{text}");
    screen.press("\u{3}q");
    assert!(screen.ends().success());
}

/// The board is the list in columns, and the filter is that of `trk ls`.
#[test]
fn ui_12_the_board_shows_the_sections_of_the_list_and_the_filter_is_that_of_the_command() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["label", "Backend"]);
    for (title, more) in [("Table", &["--state", "todo", "--label", "Backend"][..]), ("Show it", &["--state", "todo", "--blocked-by", "1"]), ("Idea", &[])] {
        anna.ok(&[&["new", title][..], more].concat());
    }
    claude.ok(&["next", "1"]);
    let mut screen = opened(&anna, (130, 30));
    screen.press("6");
    let text = screen.until("the board", |text| text.contains("In Progress · 1") && text.contains("Todo · 1") && text.contains("waits for PAY-1"));
    let head = text.lines().find(|line| line.contains("Todo · 1")).unwrap();
    assert!(head.contains("In Progress · 1"), "beside each other: {text}");
    // From one column to the next, and into an issue and out again. What it waits for can be opened too.
    screen.press("\r");
    screen.shows("┃ Waits for");
    screen.press("\t\r");
    screen.until("what it waits for", |text| text.contains("┃ PAY-1  Table") && text.contains("Waits for this one"));
    screen.press("\u{1b}");
    std::thread::sleep(std::time::Duration::from_millis(200));
    screen.press("\u{1b}");
    screen.until("the board again", |text| text.contains("> PAY-2") && !text.contains(['│', '┃']));
    // Moving a claimed issue would end the claim.
    screen.press("\u{1b}[Cs");
    screen.shows("anna works on PAY-1. trk release 1 would end that");
    screen.press("\u{1b}");
    screen.until("the board without the note", |text| !text.contains("trk release 1"));
    screen.press("/");
    screen.shows("Words, or options of trk ls");
    // The options come from the command, and their values from the tracker.
    screen.press("--lab\tb\t");
    screen.shows("--label Backend");
    screen.press("\u{15}--no blockers --all\r");
    let text = screen.until("the filter", |text| text.contains("Search: --no blockers --all   2 of 3 · Esc shows all"));
    assert!(text.contains("PAY-1") && text.contains("PAY-3"), "{text}");
    screen.press("/\u{15}--lable x\r");
    // It is corrected where it was typed.
    let text = screen.until("the reason", |text| text.contains("Search: --lable x") && text.contains("unexpected argument '--lable'"));
    assert!(text.contains("Enter search"), "{text}");
    screen.press("\u{15}");
    screen.until("nothing typed", |text| !text.contains("--lable x"));
    screen.press("\u{1b}");
    screen.until("the board again", |text| text.contains("[6 Board]") && text.contains("Todo · 1"));
    // The command for an agent, as over SSH by the terminal itself.
    screen.press("/table\r");
    screen.until("one", |text| text.contains("Search: table   1 of 3"));
    screen.press("y");
    screen.shows("copied: trk show 1");
    let copied = b"\x1b]52;c;dHJrIHNob3cgMQ==\x07";
    assert!(screen.bytes().windows(copied.len()).any(|part| part == copied));
    screen.press("q");
    assert!(screen.ends().success());
}

#[test]
fn ui_13_what_is_stored_can_be_taken_back_and_unfinished_work_is_closed_with_a_reason() {
    let (world, claude, anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    anna.ok(&["set", "4", "--state", "todo"]);
    let mut screen = opened(&anna, (130, 40));
    // Nobody has handed it over.
    screen.press("3/crash\r");
    screen.until("one", |text| text.contains("Search: crash   1 of 4") && text.contains("> PAY-4"));
    screen.press("sdone\r");
    screen.shows("Nobody has handed PAY-4 over. Why is it done?");
    screen.press("It was the cable\rS");
    screen.shows("1 decision stored");
    let state = |id: &str| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", "state"])).unwrap()["state"].clone();
    assert_eq!(state("4"), "Done");
    screen.press("u");
    screen.shows("Take back your last change of PAY-4: ");
    screen.press("\r");
    screen.until("it is there again", |text| text.contains("taken back:") && text.contains("> PAY-4"));
    assert_eq!(state("4"), "Todo");
    // Somebody has gone on from there.
    screen.press("pu\r");
    screen.shows("→ priority urgent");
    screen.press("S");
    screen.shows("1 decision stored");
    ben.ok(&["set", "4", "--priority", "low"]);
    screen.press("R");
    std::thread::sleep(std::time::Duration::from_millis(700));
    screen.press("u");
    let text = screen.until("why not", |text| text.lines().last().unwrap().contains("ben"));
    assert!(!text.contains("Take back your last change"), "{text}");
    // An answer becomes a proposed decision once it is stored.
    screen.press("\u{1b}");
    screen.shows("Search: press /");
    screen.press("1");
    screen.until("the question", |text| text.contains("PAY-1  Up or down?"));
    screen.press("rDown\r");
    screen.shows("→ Q1: Down");
    screen.press("S");
    screen.shows("1 decision stored");
    screen.press("3/round\r");
    screen.until("one", |text| text.contains("Search: round   1 of ") && text.contains("> PAY-1"));
    screen.press("d");
    screen.shows("docs/decisions/up-or-down.md");
    screen.press("\r");
    screen.shows("proposes PAY-1/Q1 v1");
    let document = std::fs::read_to_string(anna.folder.join("docs/decisions/up-or-down.md")).unwrap();
    assert!(document.contains("Status: Proposed") && document.contains("Down"), "{document}");
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-14: Each claim says what is known about it, and ending one is asked first and means only that claim.
#[test]
fn ui_14_a_claim_shows_what_is_known_and_is_ended_only_after_a_question() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let ben = world.joins(&claude, "ben", "claude");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["new", "Import", "--state", "todo"]);
    ben.ok(&["next", "1", "--run", "night"]);
    ben.ok(&["note", "1", "Half of the rows", "--plan", "Read the format", "--plan", "Write a row", "--tick", "1"]);
    ben.ok(&["record", "1", "--run", "night", "--facts", r#"{"tokens":{"input":20256,"cached":259663,"output":2014}}"#, "--minutes-left", "30"]);
    let mut screen = opened(&anna, (150, 40));
    screen.press("2");
    screen.until("the claim", |text| {
        ["ben (claude)", "2/2 Write a row", "last sign", "note: Half of the rows", "20k input, 260k cached input, 2k output tokens"]
            .iter()
            .all(|part| text.contains(part))
    });
    // Nobody holds the other one.
    screen.press("3");
    screen.shows("PAY-2  Import");
    screen.press("/import\r");
    screen.until("one", |text| text.contains("Search: import   1 of 2") && text.contains("> PAY-2  Import"));
    screen.press("x");
    screen.shows("nobody works on PAY-2");
    screen.press("\u{1b}");
    screen.shows("Search: press /");
    screen.press("2");
    screen.shows("Half of the rows");
    screen.press("x");
    let asked = screen.shows("End the claim of ben (claude) on PAY-1?");
    assert!(asked.contains("2/2 Write a row") && asked.contains("Held for"), "{asked}");
    screen.press("\u{1b}");
    screen.until("closed", |text| !text.contains("End the claim"));
    assert!(claude.ok(&["show", "1"]).contains("In Progress"));
    // While the question is there, the claim ends and another begins. That one was not meant.
    screen.press("x");
    screen.shows("End the claim of ben");
    ben.ok(&["release", "1"]);
    ben.ok(&["next", "1", "--run", "morning"]);
    screen.press("\r");
    screen.shows("this run no longer holds PAY-1");
    assert!(claude.ok(&["show", "1"]).contains("In Progress"));
    // Nothing is said about what nobody has said, because it would look like something to do.
    screen.until("the new claim", |text| text.contains("ben (claude)") && !text.contains("20k input"));
    assert!(!["unknown", "no note", "no step"].iter().any(|word| screen.text().contains(word)), "{}", screen.text());
    screen.press("x");
    screen.shows("End the claim of ben");
    screen.press("\r");
    screen.shows("nobody works on anything");
    let left = claude.ok(&["show", "1"]);
    assert!(left.contains("Todo") && left.contains("Half of the rows"), "{left}");
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-24: The owner could not get from the number of these issues to the issues, and the advice on the screen showed 1 of 30 (2027-01-01).
#[test]
fn ui_24_the_issues_without_a_milestone_stand_with_the_milestones() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Release"]);
    anna.ok(&["state", "Ready to ship", "--category", "started", "--next", "person"]);
    for (title, options) in [
        ("Planned", &["--milestone", "1", "--state", "todo"][..]),
        ("For later", &[]),
        ("Next", &["--state", "todo"]),
        ("Packed", &["--state", "Ready to ship"]),
        ("Over", &["--state", "canceled"]),
    ] {
        anna.ok(&["new", title].iter().chain(options).copied().collect::<Vec<_>>());
    }
    let mut screen = opened(&anna, (120, 30));
    screen.press("4");
    let list = screen.shows("No milestone");
    let list: String = list.lines().map(|line| line.split('│').next().unwrap().to_owned() + "\n").collect();
    let below = list.split("No milestone").nth(1).unwrap();
    assert!(["PAY-2", "PAY-3", "PAY-4", "3 open"].iter().all(|name| below.contains(name)) && !below.contains("PAY-1 ") && !list.contains("PAY-5"), "{list}");
    // An entry before it is opened and left again without going anywhere else (TRK-295).
    screen.press("jj\r");
    screen.shows("┃ PAY-");
    screen.press("\u{1b}");
    screen.until("the same list", |text| text.contains("[4 Milestones 1]") && text.contains("No milestone") && !text.contains("┃"));
    // They are planned there as everywhere, and then the heading has nothing left to show.
    screen.press("   m");
    screen.shows("Where does ");
    screen.press("Release\r");
    screen.until("planned", |text| text.matches("→ Release").count() >= 3 || text.matches("→ M1").count() >= 3);
    screen.press("S");
    screen.until("none left", |text| text.contains("[4 Milestones 1]") && !text.contains("No milestone"));
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-25: The owner had used the screen for days and never found out how to search (2027-01-01).
#[test]
fn ui_25_the_search_is_visible_from_the_start() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, state) in [("Export rows", "todo"), ("Export later", "backlog"), ("Refund", "todo"), ("Export before", "canceled")] {
        anna.ok(&["new", title, "--state", state]);
    }
    for size in [(60, 15), (120, 30)] {
        let mut screen = opened(&anna, size);
        for view in ["1", "2", "3", "4"] {
            screen.press(view);
            screen.until(view, |text| text.contains(&format!("[{view} ")) && text.lines().any(|line| line.starts_with(" Search: press / ")));
        }
        // Backlog is in the list, and words find it all the same. They are typed in the line that names the search (TRK-294).
        screen.press("3");
        screen.shows("Backlog · 1");
        screen.press("/exp");
        let typing = screen.until("the words", |text| {
            text.lines().any(|line| line.starts_with(" Search: exp ") && line.trim_end().ends_with("2 of 3")) && text.contains("Enter search")
        });
        assert!(typing.matches("exp").count() == 1 && !typing.contains("new line"), "{typing}");
        // The list has followed already.
        assert!(typing.contains("PAY-1") && typing.contains("PAY-2") && !typing.contains("PAY-3"), "{typing}");
        screen.press("\u{1b}");
        screen.shows("Search: press /");
        screen.press("/export\r");
        let found = screen.until("both", |text| text.contains("Search: export   2 of 3 · Esc shows all"));
        assert!(found.contains("PAY-1") && found.contains("PAY-2") && !found.contains("PAY-3") && !found.contains("PAY-4"), "{found}");
        // The same key refines it or begins another one, and the key that is named ends it.
        screen.press("/\u{1b}[F later\r");
        screen.until("one", |text| text.contains("Search: export later   1 of 3") && !text.contains("PAY-1 "));
        screen.press("/refund\r");
        screen.until("another", |text| text.contains("Search: refund   1 of 3") && text.contains("PAY-3"));
        screen.press("\u{1b}");
        screen.until("all", |text| text.contains("PAY-3") && text.contains("Search: press /"));
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// UI-26: A newcomer wanted to comment on a review. The key was refused, and "a good idea, but" accepted the work (TRK-279, 2027-01-01).
#[test]
fn ui_26_a_sentence_after_a_refused_key_decides_nothing() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["Finished", "Running", "Planned"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    claude.ok(&["next", "1"]);
    claude.ok(&["finish", "1", "Look at the receipt"]);
    claude.ok(&["next", "2"]);
    let mut screen = opened(&anna, (100, 30));
    // Without a question the key for an answer takes a comment, also on what an agent works on.
    screen.press("r");
    screen.shows("A comment on PAY-1. It changes nothing else");
    screen.press("a good idea, but\r");
    screen.shows("comment: a good idea, but");
    screen.press("S");
    screen.shows("1 decision stored");
    screen.press("2r");
    screen.shows("A comment on PAY-2");
    screen.press("Mind the cents\rS");
    screen.until("the second one", |text| text.contains("1 decision stored") && !text.contains("not sent"));
    let issue = |number: &str| serde_json::from_str::<Value>(&anna.ok(&["show", number, "--json", "state,comments,assignee"])).unwrap();
    let (first, second) = (issue("1"), issue("2"));
    assert!(first["state"] == "Review" && first.to_string().contains("a good idea, but"), "{first}");
    assert!(second["state"] == "In Progress" && second.to_string().contains("Mind the cents"), "{second}");
    // A key that has nothing to ask says so in a box of its own. Letters do nothing there, and arrows go on.
    for (key, why) in [("b", "nobody has handed PAY-3 over yet"), ("d", "PAY-3 has no open question"), ("t", "no sprint")] {
        screen.press("3");
        screen.press(key);
        screen.shows(why);
        screen.press("a sad plan, please");
        screen.until(why, |text| text.contains(why) && text.contains("Esc close"));
        screen.press("\u{1b}");
        screen.until("the list", |text| !text.contains(why) && text.contains("all keys"));
    }
    screen.press("b");
    screen.shows("nobody has handed PAY-3 over yet");
    screen.press("\u{1b}[B");
    screen.until("the next row", |text| text.contains("> PAY-2") && !text.contains("nobody has handed"));
    assert!(screen.text().contains("PAY-1") && !screen.text().contains("not sent"), "{}", screen.text());
    assert_eq!((issue("3")["state"].as_str(), issue("3")["assignee"].as_str()), (Some("Todo"), None));
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-27: A newcomer moved an issue and then made it urgent. The priority was refused, and only the move was stored (TRK-279, 2027-01-01).
#[test]
fn ui_27_a_new_priority_outlives_a_move_in_the_old_one() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["One", "Two", "Three", "Four"] {
        anna.ok(&["new", title, "--state", "todo", "--priority", "high"]);
    }
    let order = || serde_json::from_str::<Value>(&anna.ok(&["ls", "--sort", "priority", "--json", "number,priority"])).unwrap();
    let mut screen = opened(&anna, (120, 30));
    screen.press("5");
    screen.shows("Agents take the highest priority first");
    // The third goes up by one and the fourth behind it. Then the third becomes urgent, so it gives its place up, and the fourth keeps its own.
    screen.press("jjK");
    screen.shows("→ after PAY-1");
    screen.press("jjK");
    screen.until("both", |text| text.contains("→ after PAY-3"));
    screen.press("kpUrgent\r");
    let text = screen.until("the priority", |text| text.contains("→ priority urgent") && !text.contains("→ after PAY-3"));
    assert!(!text.contains("--within") && !text.contains("not kept") && text.contains("→ after PAY-1"), "{text}");
    // The other way round it is said before anything is decided.
    screen.press("K");
    screen.shows("PAY-3 gets another priority first");
    screen.press("S");
    screen.shows("decisions stored");
    assert_eq!(order().as_array().unwrap().iter().map(|row| row["number"].as_u64().unwrap()).collect::<Vec<_>>(), [3, 1, 4, 2], "{}", order());
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-28: Of two issues that got a priority with one key, taking back after the push returned one and was silent about the other (TRK-279).
#[test]
fn ui_28_what_was_decided_together_is_taken_back_together() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["One", "Two", "Three"] {
        anna.ok(&["new", title, "--state", "todo", "--priority", "low"]);
    }
    const HIGH: u64 = 2;
    const MEDIUM: u64 = 3;
    const LOW: u64 = 4;
    let priorities = || -> Vec<u64> {
        let rows: Value = serde_json::from_str(&anna.ok(&["ls", "--json", "number,priority"])).unwrap();
        let mut rows: Vec<_> = rows.as_array().unwrap().iter().map(|row| (row["number"].as_u64(), row["priority"].as_u64().unwrap())).collect();
        rows.sort();
        rows.into_iter().map(|(_, priority)| priority).collect()
    };
    let mut screen = opened(&anna, (120, 30));
    // Before it is sent.
    screen.press("3  pHigh\r");
    screen.until("both", |text| text.matches("→ priority high").count() >= 2);
    screen.press("u");
    screen.until("neither", |text| text.contains("taken back: PAY-1, PAY-2 → priority high") && !text.contains("not sent"));
    // After it.
    screen.press("pHigh\rS");
    screen.shows("2 decisions stored");
    assert_eq!(priorities(), [HIGH, HIGH, LOW]);
    screen.press("\u{1b}");
    screen.until("nothing selected", |text| !text.contains("selected ──"));
    screen.press("u");
    screen.shows("Take back your last change of PAY-1, PAY-2: priority of ");
    screen.press("\r");
    screen.until("taken back", |text| text.contains("taken back: priority"));
    assert_eq!(priorities(), [LOW, LOW, LOW]);
    // What somebody has changed since is named and stays.
    screen.press("\u{1b}[H");
    screen.until("the first, as it is stored now", |text| text.contains("> PAY-1") && text.contains("Todo · low"));
    screen.press("  pUrgent\rS");
    screen.shows("2 decisions stored");
    world.joins(&claude, "ben", "").ok(&["set", "1", "--priority", "medium"]);
    screen.press("\u{1b}");
    screen.until("nothing selected", |text| !text.contains("selected ──"));
    screen.press("u");
    let text = screen.shows("Take back your last change of PAY-2: priority");
    assert!(text.contains("was changed again by ben"), "{text}");
    screen.press("\r");
    screen.until("taken back", |text| text.contains("taken back: priority"));
    assert_eq!(priorities(), [MEDIUM, LOW, LOW]);
    screen.press("q");
    assert!(screen.ends().success());
}

/// UI-15: The milestones with their work are the schedule of `trk milestone --steps`, in its order and with its numbers.
#[test]
fn ui_15_the_schedule_is_that_of_the_command() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["settings", "--milestones-in-order", "true"]);
    for name in ["Later", "First", "Empty", "Over"] {
        anna.ok(&["milestone", name, "--due", "2020-01-31"]);
    }
    anna.ok(&["milestone", "2", "--before", "1"]);
    anna.ok(&["milestone", "4", "--close"]);
    for (title, options) in [
        ("Low", &["--milestone", "2", "--priority", "low"][..]),
        ("High", &["--milestone", "2", "--priority", "high"]),
        ("Second", &["--milestone", "2", "--priority", "urgent", "--blocked-by", "1"]),
        ("Far", &["--milestone", "1", "--blocked-by", "6"]),
        ("Done", &["--milestone", "1"]),
        ("Loose", &[]),
    ] {
        let words: Vec<&str> = ["new", title, "--state", "todo"].into_iter().chain(options.iter().copied().filter(|_| title != "Far")).collect();
        anna.ok(&words);
    }
    anna.ok(&["set", "4", "--milestone", "1", "--blocked-by", "6"]);
    anna.ok(&["set", "5", "--state", "done"]);
    // It is held and waits for an answer, and the next one is not planned yet and waits as well.
    claude.ok(&["next", "2"]);
    claude.ok(&["ask", "2", "Which rows?"]);
    anna.ok(&["set", "4", "--state", "backlog"]);
    let told = anna.ok(&["milestone", "--steps"]);
    let named = |text: &str| -> Vec<String> {
        text.split_whitespace()
            .filter(|word| word.starts_with("PAY-") || word.len() == 2 && word.starts_with('M'))
            .map(|word| word.trim_end_matches([')', ',', '!', '↑', '↓']).to_owned())
            .collect()
    };
    let mut screen = opened(&anna, (90, 40));
    screen.press("4");
    let shown = screen.shows("No milestone");
    let list: Vec<&str> = shown
        .lines()
        .skip(2)
        .take_while(|line| !line.contains("No milestone"))
        .filter(|line| !line.contains("waits for others:") && !line.contains("waits for a person:"))
        .collect();
    assert_eq!(named(&list.join("\n")), named(&told), "{told}\n{shown}");
    for part in
        ["1/2", "0/3", "0/0", "due 2020-01-31, ", "waits for others: PAY-6", "waits for a person: PAY-2", "Backlog, waits for PAY-6", "Closed milestones"]
    {
        assert!(shown.contains(part), "{part} is missing in:\n{shown}");
    }
    // UI-29: The number stands before the bar, so that all bars end at the edge, however long the numbers are.
    let bars: Vec<usize> = list.iter().filter_map(|line| line.chars().collect::<Vec<_>>().iter().rposition(|c| ['█', '░'].contains(c))).collect();
    assert_eq!(bars, [89; 3], "{shown}");
    // Issues are chosen and planned here as in the other lists.
    screen.press("jpurgent\r");
    screen.shows("→ priority urgent");
    screen.press("uk\r");
    let page = screen.until("the milestone", |text| text.contains("Step 1") && text.contains("Step 2"));
    assert!(page.contains("0 of 3 done"), "{page}");
    screen.press("q");
    assert!(screen.ends().success());
}

/// The review of 2026-12-31: the key went to the row below when the chosen issue had left the list.
#[test]
fn ui_10_a_chosen_issue_that_leaves_the_list_gives_its_key_to_no_other() {
    let (world, claude, _anna) = waiting("sqlite");
    let ben = world.joins(&claude, "ben", "");
    ben.ok(&["set", "3", "--criteria", "Seen"]);
    ben.ok(&["set", "3", "--met", "1"]);
    let mut board = Board::new(world);
    board.choose(2);
    board.press(" ");
    ben.ok(&["set", "2", "--state", "done"]);
    board.reload();
    board.press("a");
    assert!(board.kept.is_empty() && board.app.dialog.is_none(), "{:?}", board.kept);
    let said = board.app.message.clone().unwrap_or_default();
    assert!(said.contains("PAY-2") && said.contains("PAY-3"), "{said}");
}

/// The review of 2026-12-31: planning several issues dropped what one of them already had, because only some had it.
#[test]
fn ui_10_what_is_not_touched_keeps_what_was_decided_about_it() {
    let (world, claude, anna) = waiting("sqlite");
    anna.ok(&["label", "Crate", "Yard"]);
    claude.ok(&["new", "Paint", "--state", "todo"]);
    let mut board = Board::new(world);
    board.press("3");
    board.choose(2);
    board.press("lcrate \n");
    board.press("w");
    board.press("paint \n");
    board.choose(2);
    board.press(" ");
    board.choose(3);
    board.press(" ");
    board.press("lyard \n");
    board.press("wround \n");
    let of = |field: &str, number: u64| -> Vec<Value> {
        let own = board.kept.iter().filter(|one| one.decision.issue == Some(number));
        own.filter_map(|one| one.decision.row.get(field)?.as_array().cloned()).flatten().collect()
    };
    assert_eq!((of("add_labels", 2), of("add_labels", 3)), (vec![json!("Crate"), json!("Yard")], vec![json!("Yard")]));
    assert_eq!((of("blocked_by", 2), of("blocked_by", 3)), (vec![json!(5), json!(1)], vec![json!(1)]));
}

/// The review of 2026-12-31: a new issue that was refused at once took its text along.
#[test]
fn ui_11_a_text_is_forgotten_only_when_its_decision_is_kept() {
    use trk::tui::{Dialog, Message};
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let typed = |board: &Board| match &board.app.dialog {
        Some(Dialog::Write { input, .. }) => input.value().to_owned(),
        other => panic!("{other:?}"),
    };
    deciding::press(&mut board.app, "nexport\tnow\t\tevery spring\tone\n");
    board.app.update(Message::Collected(Err("same criterion".into())));
    let said = board.app.message.clone().unwrap_or_default();
    assert!(said.contains("same criterion") && said.contains("same key"), "{said}");
    deciding::press(&mut board.app, "n");
    assert_eq!(typed(&board), "export");
    assert!(board.app.form().iter().any(|(_, value)| value == "now: Todo"), "{:?}", board.app.form());
    deciding::press(&mut board.app, "\t\t\t");
    assert_eq!(typed(&board), "every spring");
    deciding::press(&mut board.app, "\t");
    assert_eq!(typed(&board), "one");
    // Kept as a decision, it is not offered again.
    deciding::press(&mut board.app, "\n");
    board.app.update(Message::Collected(Ok(Vec::new())));
    deciding::press(&mut board.app, "n");
    assert_eq!(typed(&board), "");
}

/// Back and forth between title, reason and points, which Enter alone cannot do.
#[test]
fn ui_11_tab_goes_through_the_steps_of_a_new_issue() {
    use trk::tui::Dialog;
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let typed = |board: &Board| match &board.app.dialog {
        Some(Dialog::Write { input, wrong, .. }) => (input.value().to_owned(), wrong.is_some()),
        other => panic!("{other:?}"),
    };
    // Nothing is missing before somebody stores it, and then it is asked for where it belongs.
    deciding::press(&mut board.app, "n\t\n");
    assert_eq!(typed(&board), (String::new(), true), "a title is needed");
    assert_eq!(board.app.part(), Some(trk::tui::Part::Title));
    // One letter answers for when it is and how urgent.
    deciding::press(&mut board.app, "export\tn\th\tspring\tone");
    assert_eq!(typed(&board).0, "one");
    deciding::press(&mut board.app, "⇤");
    assert_eq!(typed(&board).0, "spring");
    // Round, and nothing is stored by it.
    deciding::press(&mut board.app, "⇤⇤⇤");
    assert_eq!(typed(&board).0, "export");
    deciding::press(&mut board.app, "⇤soon\n");
    assert_eq!(typed(&board), ("soon".into(), true), "no date");
    // Everything is still there after Esc, and Enter stores it from any field.
    deciding::press(&mut board.app, "\u{1b}");
    assert!(board.app.dialog.is_none());
    deciding::press(&mut board.app, "n⇤");
    for _ in 0..4 {
        board.app.update(trk::tui::Message::Key(crossterm::event::KeyCode::Backspace.into()));
    }
    let kept = deciding::press(&mut board.app, "2031-02-01\t\t\n");
    let decided = kept.iter().find_map(|effect| if let trk::tui::Effect::Decide { decided, .. } = effect { decided.first() } else { None }).unwrap();
    assert_eq!(
        Value::Object(decided.row.clone()),
        json!({"title": "export", "description": "spring", "criteria": ["one"], "state": "todo", "priority": "high", "due": "2031-02-01"})
    );
}

/// After the first trial of the owner: Enter on an issue that already stood beside the list changed nothing that could be seen.
#[test]
fn ui_18_it_is_visible_which_side_has_the_keys() {
    use ratatui::{Terminal, backend::TestBackend, style::Modifier};
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    // Without colors, so that the signs have to be enough.
    let look = |board: &mut Board, width: u16| {
        let mut terminal = Terminal::new(TestBackend::new(width, 30)).unwrap();
        terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, trk::tui::Theme { color: false })).unwrap();
        let screen = terminal.backend().buffer().clone();
        // Above are the views and a rule, below a rule, the search and the keys.
        let of = |columns: std::ops::Range<u16>, sign: Modifier| {
            (2..26).flat_map(|y| columns.clone().map(move |x| (x, y))).filter(|at| screen[*at].modifier.contains(sign) && screen[*at].symbol() != " ").count()
        };
        let half = if width > 100 { width / 2 } else { 0 };
        (
            of(0..half, Modifier::REVERSED) > 0,
            of(half..width, Modifier::REVERSED) > 0,
            of(0..half, Modifier::DIM) > of(0..half, Modifier::empty()) / 2,
            screen[(half, 5)].symbol() == "┃",
        )
    };
    deciding::press(&mut board.app, "1");
    let list = look(&mut board, 130);
    assert_eq!(list, (true, false, false, false));
    deciding::press(&mut board.app, "\n");
    assert_eq!(look(&mut board, 130), (false, true, true, true));
    // Where the issue covers the list, its title says the same.
    assert!(look(&mut board, 80).1);
    deciding::press(&mut board.app, "\u{1b}");
    assert_eq!(look(&mut board, 130), list);
}

/// The owner after the first trial: feedback that can be seen matters. A key that changes nothing and says nothing looks broken.
#[test]
fn ui_19_every_key_has_a_visible_answer() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::{App, Effect, Message, at};
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["new", "Next", "--state", "todo"]);
    claude.ok(&["next", "5"]);
    let picture = |app: &mut App, width: u16| {
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        terminal.draw(|frame| trk::tui::draw(frame, app, trk::tui::Theme { color: false })).unwrap();
        terminal.backend().buffer().clone()
    };
    let silent = desk(&world, |desk, now| {
        let shown = |way: &str, known: bool| {
            let mut app = App::of("here".into());
            app.update(Message::Fetched(Ok(String::new())));
            app.update(loaded(desk, now, Vec::new()));
            for key in way.chars() {
                deciding::press(&mut app, &key.to_string());
                if let Some(trk::tui::Item::Issue(number)) = app.subject().filter(|_| known) {
                    app.update(Message::Issue(number, Ok(desk.issue(number).unwrap().map(Box::new))));
                }
            }
            app
        };
        let mut silent = Vec::new();
        // On a wide and a small screen, and also while an issue is still being read.
        for (width, known) in [(80, true), (130, true), (130, false)] {
            for way in ["1", "2", "3", "4", "3v", "1\n", "2\n", "3\n", "?", "c", "n", "/", "1r", "1↓a", "3s", "3p", "3m", "3l", "3w", "3o", "2x"] {
                let mut app = shown(way, known);
                let (place, before) = (app.place(), picture(&mut app, width));
                for binding in at(place) {
                    let mut app = shown(way, known);
                    let effects = app.update(Message::Key(binding.events().next().unwrap()));
                    // They leave the screen, which is an answer as well.
                    let leaves = effects.iter().any(|effect| matches!(effect, Effect::Quit | Effect::Suspend | Effect::Edit(_)));
                    if !leaves && app.message.is_none() && picture(&mut app, width) == before {
                        silent.push(format!("{width} {way:?} {place:?}: {} {}", binding.sign, binding.words));
                    }
                }
            }
        }
        silent
    });
    assert!(silent.is_empty(), "{}:\n{}", silent.len(), silent.join("\n"));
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
    screen.press("3u");
    // The words are broken inside the frame of the dialog.
    let words = |text: &str| text.replace('│', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    screen.until(&format!("the change of {local}"), |text| words(text).contains(&format!("priority of {local}? It is")));
    screen.press("\u{1b}");
    screen.until("closed", |text| !text.contains("Take back"));
    screen.press("q");
    assert!(screen.ends().success());

    // The same zone for a day that is typed.
    anna.ok(&["new", "Wait", "--state", "needs-attention"]);
    let mut screen = terminal::Terminal::start(&anna, (120, 40), &[("SSH_CONNECTION", "test"), ("TZ", "XXX-05:45")]);
    screen.until("what waits", |text| text.contains("Wait"));
    screen.press("slater\r");
    screen.until("the question", |text| words(text).contains("come back?"));
    screen.press("\u{15}2030-07-15\r");
    screen.until("the decision", |text| !words(text).contains("come back?"));
    screen.press("q");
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
    terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, trk::tui::Theme { color: false })).unwrap();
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

/// What takes time is seen until its end, and what does not fit is announced.
#[test]
fn ui_19_waiting_holding_and_hidden_lines_are_visible() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::Message;
    let (world, _claude, anna) = waiting("sqlite");
    for n in 0..12 {
        anna.ok(&["new", &format!("More {n}"), "--state", "todo"]);
    }
    let mut board = Board::new(world);
    let text = |board: &mut Board| {
        let mut terminal = Terminal::new(TestBackend::new(110, 15)).unwrap();
        terminal.draw(|frame| trk::tui::draw(frame, &mut board.app, trk::tui::Theme { color: false })).unwrap();
        terminal.backend().to_string()
    };
    deciding::press(&mut board.app, "R");
    assert!(text(&mut board).contains("fetching"));
    board.app.update(Message::Fetched(Ok(String::new())));
    let after = text(&mut board);
    assert!(!after.contains("fetching") && after.contains("this is the newest state"), "{after}");
    // One that was not asked for says nothing.
    deciding::press(&mut board.app, "3");
    board.app.update(Message::Fetched(Ok(String::new())));
    let list = text(&mut board);
    assert!(!list.contains("newest state") && list.contains("↓ more") && !list.contains("↑"), "{list}");
    for _ in 0..20 {
        deciding::press(&mut board.app, "↓");
    }
    let end = text(&mut board);
    assert!(end.contains("↑ more") && end.contains("this is the end"), "{end}");
    deciding::press(&mut board.app, "Hj");
    assert!(text(&mut board).contains("held until S"));
    deciding::press(&mut board.app, "z");
    assert!(text(&mut board).contains("z does nothing here. ? shows all keys"));
    // Whoever writes is not disturbed.
    deciding::press(&mut board.app, "nz");
    assert_eq!(board.app.message, None);
}

/// The footer had left out Tab on an opened issue, because it did not fit, and nobody could know of it.
#[test]
fn ui_08_the_footer_takes_a_second_line_before_it_leaves_a_key_out() {
    use ratatui::{Terminal, backend::TestBackend};
    use trk::tui::{Message, Place, at};
    let (world, claude, _anna) = waiting("sqlite");
    claude.ok(&["new", "Later", "--state", "todo", "--blocked-by", "1"]);
    desk(&world, |desk, now| {
        let mut app = trk::tui::App::of("here".into());
        app.update(Message::Fetched(Ok(String::new())));
        app.update(loaded(desk, now, Vec::new()));
        let foot = |app: &mut trk::tui::App, size: (u16, u16)| {
            let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
            terminal.draw(|frame| trk::tui::draw(frame, app, trk::tui::Theme { color: false })).unwrap();
            let text = terminal.backend().to_string();
            let lines: Vec<&str> = text.lines().map(|line| line.trim_matches('"').trim_end()).collect();
            // Everything below the last rule, without the search.
            let below = &lines[lines.iter().rposition(|line| line.starts_with('─')).unwrap() + 1..];
            below.iter().filter(|line| !line.starts_with(" Search:")).map(|line| (*line).to_owned()).collect::<Vec<_>>()
        };
        for (keys, place) in [("", Place::List), ("\n", Place::Issue)] {
            deciding::press(&mut app, keys);
            app.update(Message::Issue(1, Ok(desk.issue(1).unwrap().map(Box::new))));
            for width in [100, 120, 240] {
                let shown = foot(&mut app, (width, 30));
                assert_eq!(shown.len(), if width == 240 { 1 } else { 2 }, "{width} {shown:?}");
                for key in at(place).filter(|key| key.foot) {
                    assert!(shown.join(" ").contains(&format!(" {} {}", key.sign, key.words)), "{} at {width}: {shown:?}", key.sign);
                }
            }
            let small = foot(&mut app, (80, 15));
            assert!(small.len() == 1 && small[0].ends_with("? all keys"), "{small:?}");
        }
        // What nobody can go to is not promised.
        deciding::press(&mut app, "\u{1b}3\n");
        let alone = app.items().iter().find_map(|(item, _)| if let trk::tui::Item::Issue(n) = item { Some(*n).filter(|n| *n == 3) } else { None }).unwrap();
        app.opened.last_mut().unwrap().item = trk::tui::Item::Issue(alone);
        app.update(Message::Issue(alone, Ok(desk.issue(alone).unwrap().map(Box::new))));
        let shown = foot(&mut app, (120, 30)).join(" ");
        assert!(!shown.contains(" Tab ") && !shown.contains("Enter") && shown.contains("Esc back"), "{shown}");
    });
}

/// The commands and the keys are taken from the page, so it cannot promise something else.
#[test]
fn ui_20_the_practice_in_the_guide_can_be_followed() {
    let page = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/guides/screen.md")).unwrap();
    let part = page.split_once("\n## Practice\n").unwrap().1.split_once("\n## ").unwrap().0;
    let setup = part.split_once("```sh\n").unwrap().1.split_once("trk tui\n```").unwrap().0;
    let (world, desk) = World::new("sqlite");
    let mut anna = desk.person();
    // Outside the checkout of the test, which has a tracker already.
    let home = world.root.0.join("practice");
    std::fs::create_dir(&home).unwrap();
    let programs = std::path::Path::new(env!("CARGO_BIN_EXE_trk")).parent().unwrap();
    let path = format!("{}:{}", programs.display(), std::env::var("PATH").unwrap());
    let out = std::process::Command::new("sh")
        .args(["-e", "-c", setup])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", &path)
        .env("TRK_MEMBER", "anna")
        // As somebody has it who works in another tracker.
        .env("TRK_TRACKER", "other")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    anna.folder = home.join("trk-practice");
    let data = home.join(".local/share").display().to_string();
    let mut screen = terminal::Terminal::start(&anna, (124, 30), &[("SSH_CONNECTION", "test"), ("XDG_DATA_HOME", &data), ("HOME", home.to_str().unwrap())]);
    screen.until("the question", |text| text.contains("Up or down?"));
    let quoted = |cell: &str| cell.split('`').skip(1).step_by(2).map(str::to_owned).collect::<Vec<_>>();
    let steps: Vec<Vec<&str>> = part
        .lines()
        .filter(|line| line.starts_with("| ") && !line.starts_with("| To |") && !line.starts_with("| ---"))
        .map(|line| line.trim_matches('|').split(" | ").collect())
        .collect();
    assert!(steps.len() > 15);
    for step in steps {
        for key in quoted(step[1]) {
            let keys = match key.as_str() {
                "Enter" => "\r",
                "Tab" => "\t",
                "Esc" => "\u{1b}",
                "Space" => " ",
                "Ctrl-U" => "\u{15}",
                other => other,
            };
            screen.press(keys);
            // An escape directly before another key would be read as Alt.
            std::thread::sleep(std::time::Duration::from_millis(if keys == "\u{1b}" { 150 } else { 20 }));
        }
        let wanted = step.get(2).map(|cell| quoted(cell)).unwrap_or_default();
        screen.until(&format!("{step:?}"), |text| wanted.iter().all(|part| text.contains(part.as_str())));
    }
    assert!(screen.ends().success());

    // TR-17: the command in the reply leaves nothing of it.
    let reply = String::from_utf8(out.stdout).unwrap();
    let remove = reply.lines().last().unwrap().strip_prefix("remove it: ").unwrap();
    assert!(std::process::Command::new("sh").args(["-e", "-c", remove]).status().unwrap().success(), "{remove}");
    let left = |folder: &std::path::Path| std::fs::read_dir(folder).unwrap().count();
    assert_eq!((anna.folder.exists(), left(&home.join(".local/share/trk/copies"))), (false, 0), "{reply}");
}

/// What the documents promise about each key. If this fails, first correct the lines that it names, then this list.
const PROMISED: &[(&str, &[trk::tui::Act])] = {
    use trk::tui::{Act::*, Plan as Of, View::*};
    &[
        ("a", &[Accept]),
        ("b", &[SendBack]),
        ("r", &[Answer]),
        ("s", &[Sort]),
        ("<", &[MoveLeft]),
        ("Shift-→", &[MoveRight]),
        ("Shift-←", &[MoveLeft]),
        ("p", &[Plan(Of::Priority)]),
        ("l", &[Plan(Of::Labels)]),
        ("m", &[Plan(Of::Milestone)]),
        ("t", &[Plan(Of::Sprint)]),
        ("o", &[Plan(Of::Owner)]),
        ("w", &[Plan(Of::Blockers)]),
        ("K", &[Raise]),
        ("J", &[Lower]),
        ("n", &[New]),
        ("y", &[Copy]),
        ("d", &[Document]),
        ("x", &[Release]),
        ("/", &[Filter]),
        ("f", &[Fields]),
        ("e", &[Edit]),
        ("E", &[Editor]),
        ("Q", &[Ask]),
        ("u", &[TakeBack]),
        ("S", &[SendNow]),
        ("H", &[Hold]),
        ("c", &[Commands]),
        ("R", &[Refresh]),
        ("?", &[Help]),
        ("q", &[Quit]),
        ("j", &[Down]),
        ("1", &[View(You)]),
        ("2", &[View(Agents)]),
        ("3", &[View(Work)]),
        ("4", &[View(Milestones)]),
        ("5", &[View(Order)]),
        ("6", &[View(Board)]),
        ("7", &[View(Sprint)]),
        ("Space", &[Mark, Confirm]),
        ("Enter", &[Open, Enter]),
        ("Alt-Enter", &[NewLine]),
        ("Esc", &[Back, Close, Clear]),
        ("Tab", &[NextView, NextLink, Forward, Down]),
        ("Shift-Tab", &[PreviousView, PreviousLink, Backward, Up]),
        ("Ctrl-Z", &[Suspend]),
        ("Ctrl-C", &[Leave]),
    ]
};

/// The guide would go stale unnoticed if a key got another meaning.
#[test]
fn ui_21_documents_and_messages_name_the_keys_of_the_table() {
    use std::{fs, path::Path};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let known = |sign: &str| PROMISED.iter().find(|(key, _)| *key == sign);
    // A single sign in code, or one with a name. Ctrl-U belongs to the text field, and > also marks the chosen row. It does the same as Shift-→.
    let is_key = |code: &str| {
        (code.chars().count() == 1 || known(code).is_some() || ["Ctrl-", "Alt-", "Shift-"].iter().any(|held| code.starts_with(held)))
            && !["Ctrl-U", ">"].contains(&code)
    };
    let keys = |line: &str| line.split('`').skip(1).step_by(2).filter(|code| is_key(code)).map(str::to_owned).collect::<Vec<_>>();
    let holds = |key: &str, act| trk::tui::KEYS.iter().any(|binding| binding.act == act && binding.sign.split(' ').any(|sign| sign == key));
    let stale = |line: &str, promised: &[(&str, &[trk::tui::Act])]| -> Vec<String> {
        let mut found = Vec::new();
        for key in keys(line) {
            match promised.iter().find(|(sign, _)| *sign == key) {
                None => found.push(format!("nothing is promised about {key}")),
                Some((_, acts)) => found.extend(acts.iter().filter(|act| !holds(&key, **act)).map(|act| format!("{key} is not the key for {act:?} any more"))),
            }
        }
        found
    };
    // What it says once r is not the key for accepting, and about a key that nobody knows.
    assert_eq!(stale("Press `r`", &[("r", &[trk::tui::Act::Accept])]), ["r is not the key for Accept any more"]);
    assert_eq!(stale("Press `z`", PROMISED), ["nothing is promised about z"]);
    let mut wrong = Vec::new();
    let mut named = std::collections::BTreeSet::new();
    for file in ["docs/guides/screen.md", "docs/specs/screen.md"] {
        for (at, line) in fs::read_to_string(root.join(file)).unwrap().lines().enumerate() {
            wrong.extend(stale(line, PROMISED).iter().map(|what| format!("{file}:{}: {what}", at + 1)));
            named.extend(keys(line));
        }
    }
    let unused: Vec<_> = PROMISED.iter().filter(|(key, _)| !named.contains(*key)).map(|(key, _)| key).collect();
    assert!(unused.is_empty(), "no document names {unused:?}");
    // Every other page leads to the guide, also one that is written later. Research, proposals and the log of feedback tell what was true on a day.
    let mut folders = vec![root.to_path_buf()];
    let mut pages = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(root).unwrap().display().to_string();
            if path.is_dir() {
                let skipped = name.starts_with('.') || ["target", "dist", "node_modules", "docs/research", "docs/proposals"].contains(&name.as_str());
                folders.extend((!skipped).then_some(path));
            } else if name.ends_with(".md") && !["docs/guides/screen.md", "docs/specs/screen.md", "docs/feedback.md"].contains(&name.as_str()) {
                pages += 1;
                let text = fs::read_to_string(&path).unwrap();
                let about = |line: &str| {
                    line.contains("trk tui") || line.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|word| ["press", "presses", "keys"].contains(&word))
                };
                let lines = text.lines().enumerate().filter(|(_, line)| about(line) && !keys(line).is_empty());
                wrong.extend(lines.map(|(at, _)| format!("{name}:{}: link to the guide instead of naming keys", at + 1)));
            }
        }
    }
    assert!(pages > 20, "only {pages} pages were read");
    // Messages of the program. The letters a and x and the digits are words and numbers as well, so only the review sees them.
    for file in [
        "src/tui.rs",
        "src/tui/app.rs",
        "src/tui/app/answer.rs",
        "src/tui/app/order.rs",
        "src/tui/app/plan.rs",
        "src/tui/decide.rs",
        "src/tui/draw.rs",
        "src/cli/screen.rs",
    ] {
        for (at, line) in fs::read_to_string(root.join(file)).unwrap().lines().enumerate().filter(|(_, line)| !line.trim_start().starts_with("//")) {
            for text in line.split('"').skip(1).step_by(2).filter(|text| text.contains(' ')) {
                let words: Vec<&str> = text.split(' ').collect();
                for (n, word) in words.iter().enumerate() {
                    let key = word.trim_matches(['.', ',', ':', '(', ')']);
                    // Directly after a value it is a unit, as in "5 s".
                    let is_unit = n > 0 && words[n - 1].ends_with('}');
                    if known(key).is_some() && !is_unit && !["a", "x", "1", "2", "3", "4", "/"].contains(&key) {
                        wrong.push(format!("{file}:{}: {key} is written by hand, take it from the table", at + 1));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// What a dialog offers is reached with Tab as well, and a text that has no other step stays as it is.
#[test]
fn ui_08_tab_moves_in_every_dialog() {
    use trk::tui::Dialog;
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let row = |board: &Board| match &board.app.dialog {
        Some(Dialog::Choose { row, .. } | Dialog::Check { row, .. } | Dialog::Points { row, .. }) => *row,
        other => panic!("{other:?}"),
    };
    for key in ["3p", "w"] {
        deciding::press(&mut board.app, key);
        deciding::press(&mut board.app, "\t\t⇤");
        assert_eq!(row(&board), 1, "{key}");
        deciding::press(&mut board.app, "\u{1b}");
    }
    deciding::press(&mut board.app, "1↓bno\tt");
    assert!(matches!(&board.app.dialog, Some(Dialog::Write { input, .. }) if input.value() == "not"), "{:?}", board.app.dialog);
}

/// The review of 2026-12-31: a claim could not be ended, and the screen had closed without a word.
#[test]
fn ui_14_leaving_waits_for_what_is_stored_at_once_and_says_that_it_failed() {
    use trk::tui::{Dialog, Effect, Message, Order};
    let (world, claude, anna) = waiting("sqlite");
    claude.ok(&["new", "Paint", "--state", "todo"]);
    claude.ok(&["next", "5"]);
    let ben = world.joins(&claude, "ben", "claude");
    anna.ok(&["new", "Wash", "--state", "todo"]);
    ben.ok(&["next", "6"]);
    let mut board = Board::new(world);
    board.press("2");
    // The chosen one is meant, not the row to which the mark has moved on.
    board.choose(5);
    board.press(" x");
    let order = match &board.app.dialog {
        Some(Dialog::Sure { order, .. }) => order.clone(),
        other => panic!("{other:?}"),
    };
    assert!(matches!(order, Order::Release { issue: 5, .. }), "{order:?}");
    let effects = board.press("\nq");
    assert!(effects.contains(&Effect::Run(order.clone())) && !effects.contains(&Effect::Quit), "{effects:?}");
    let effects = board.app.update(Message::Ran(order, Err("this run no longer holds PAY-5".into())));
    let said = board.app.message.clone().unwrap_or_default();
    assert!(!effects.contains(&Effect::Quit) && said.contains("no longer holds"), "{effects:?} {said}");
    assert!(board.press("q").contains(&Effect::Quit));
    let mut board = Board::new(board.world);
    board.press("2");
    board.press("  x");
    assert!(board.app.dialog.is_none() && board.app.message.clone().unwrap_or_default().contains("one"), "{:?}", board.app.message);
}

/// The review of 2026-12-31: pressed at once, `u` offered to take back older work that was stored.
#[test]
fn ui_13_a_decision_that_is_still_being_kept_is_not_mistaken_for_a_stored_one() {
    use trk::tui::Effect;
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    board.press("3");
    board.choose(2);
    let effects = board.press("phigh\nu");
    assert!(!effects.iter().any(|effect| matches!(effect, Effect::Undoable(_))), "{effects:?}");
    board.press("u");
    assert!(board.kept.is_empty(), "{:?}", board.kept);
}

/// The review of 2026-12-31: another change came between the question and the answer, and that one was taken back.
#[test]
fn ui_13_only_the_change_that_was_named_is_taken_back() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["set", "1", "--priority", "high"]);
    let mut screen = opened(&anna, (120, 40));
    screen.press("3u");
    screen.shows("Take back your last change of PAY-1: priority");
    anna.ok(&["set", "1", "--title", "Export the refunds"]);
    screen.press("\r");
    screen.shows("press u again");
    let now: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "title,priority"])).unwrap();
    assert_eq!(now, json!({"title": "Export the refunds", "priority": 2}));
    screen.press("u");
    screen.shows("Take back your last change of PAY-1: title");
    screen.press("\u{1b}");
    screen.until("closed", |text| !text.contains("Take back"));
    screen.press("q");
    assert!(screen.ends().success());
}

/// The review of 2026-12-31: a text that was closed and left at once was still on its way to the file when the program ended.
#[test]
fn ui_11_leaving_waits_until_a_closed_text_is_kept() {
    use trk::tui::{Effect, Message};
    let (world, _claude, _anna) = waiting("sqlite");
    let mut board = Board::new(world);
    let effects = board.press("nidea\u{1b}q");
    assert!(effects.iter().any(|effect| matches!(effect, Effect::Keep { text, .. } if text == "idea")) && !effects.contains(&Effect::Quit), "{effects:?}");
    assert!(board.app.update(Message::TextKept).contains(&Effect::Quit));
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
        ((99, 24), &["PAY-1↑ Export all refunds", "Api", "0/1 parts", " d late", "waits for a part", "1/2 done", "PAY-2↓ Keep"][..], &["…"][..]),
        ((60, 15), &["PAY-1↑ Export all", " d late", "waits for a part"], &["Api"]),
        ((40, 12), &["PAY-1↑ Export all", "PAY-2↓ Keep the cart", "PAY-3", "PAY-4", "PAY-5"], &["Api", " d late"]),
        ((20, 6), &["PAY-1↑ Export"], &["needs"]),
    ] {
        let mut screen = terminal::Terminal::start(&anna, size, &[("SSH_CONNECTION", "test")]);
        screen.until("the tracker", |text| text.contains("ou") && !text.contains("reading") && !text.contains('…'));
        screen.press("3");
        let text = screen.until("the rows", |text| text.contains("PAY-1↑"));
        for word in says {
            assert!(text.contains(word), "{size:?} {word}: {text}");
        }
        for word in lacks {
            assert!(!text.contains(word), "{size:?} {word}: {text}");
        }
        // The line of tabs always says where one is, and that there are others.
        let tabs = text.lines().next().unwrap();
        assert!(tabs.contains("[3 Work") && (size.0 > 50 || tabs.contains('‹')), "{text}");
        // All rows end their columns at the same place.
        if size.0 == 99 {
            let end = |word: &str| text.lines().find_map(|line| line.find(word).map(|at| line[..at].chars().count() + word.chars().count())).unwrap();
            assert_eq!(end("0/1 parts"), end("1/2 done"), "{text}");
        }
        screen.press("6");
        let text = screen.until("the board", |text| text.contains("[6 Board"));
        assert!(text.contains("PAY-1↑ Export"), "{size:?}: {text}");
        if size == (60, 15) {
            assert!(text.contains("Todo · 4") && text.contains("Backlog · 1"), "two columns: {text}");
            assert!(text.contains("of a year as a file") || text.contains("a year as a file"), "the title goes on: {text}");
        }
        screen.press("q");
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
    for keys in ["1", "2", "3", "4", "5", "6", "3r", "3p", "3n", "3\n", "3/", "3f", "?", "c"] {
        let mut app = trk::tui::App::of("here".into());
        app.update(seen(&world, Vec::new()));
        deciding::press(&mut app, keys);
        for (width, height) in [(20, 6), (24, 9), (31, 7), (40, 12), (52, 10), (59, 15), (60, 15), (99, 20), (100, 20), (200, 50)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| trk::tui::draw(frame, &mut app, trk::tui::Theme { color: false })).unwrap();
            let text = terminal.backend().to_string();
            assert!(!text.contains("needs 20"), "{keys} {width} x {height}: {text}");
            assert!(keys.len() > 1 || "2?c".contains(keys) || text.contains("> "), "{keys} {width} x {height}: {text}");
        }
    }
}

/// UI-33: What is done was nowhere on the screen, and a line named an option instead of leading there (TRK-289).
#[test]
fn ui_33_closed_issues_stay_in_sight_for_a_week_and_enter_leads_to_all() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for title in ["Export", "Refund", "Receipt", "Cart"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["set", "2", "--state", "done"]);
    anna.ok(&["set", "3", "--state", "canceled"]);
    let mut screen = opened(&anna, (80, 24));
    screen.press("3");
    let text = screen.shows("Closed in the last seven days · 2");
    assert!(text.contains("[3 Work 2]") && text.find("PAY-4") < text.find("PAY-2"), "{text}");
    assert!(text.contains("PAY-2") && text.contains("Done") && text.contains("Canceled") && !text.contains("closed earlier"), "{text}");
    // Whoever accepts work stays where they are.
    screen.press("a");
    screen.until("kept or refused", |text| text.contains("PAY-1"));
    screen.press("/--state closed\r");
    let text = screen.shows("2 fit ·");
    assert!(text.contains("PAY-2") && text.contains("PAY-3") && !text.contains("PAY-1"), "{text}");
    screen.press("\u{1b}");
    screen.shows("PAY-1");
    screen.press("q");
    assert!(screen.ends().success());
    // Long ago: one row leads to them, and Enter lists them.
    let month = 30 * 24 * 3600;
    let mut app = trk::tui::App::of("here".into());
    desk(&world, |desk, _| {
        assert_eq!(desk.closed(Time(0)).unwrap().rows.len(), 2);
        let later = Time(desk.issue(2).unwrap().unwrap().row.issue.completed.unwrap().0 + month);
        assert!(desk.closed(later).unwrap().rows.is_empty());
        let trk::tui::Message::Loaded(Ok(mut shown)) = loaded(desk, later, Vec::new()) else { unreachable!() };
        shown.work = desk.issues(Issue::is_open, Split::State).unwrap();
        app.update(trk::tui::Message::Loaded(Ok(shown)));
    });
    deciding::press(&mut app, "3↓↓↓↓");
    assert!(app.items().last().is_some_and(|(item, _)| *item == trk::tui::Item::Earlier));
    deciding::press(&mut app, "\n");
    assert_eq!(app.filter, "--state closed", "{:?} {:?}", app.subject(), app.message);
}

/// UI-34: The same rule as the command, and the selection of several searches together (TRK-290).
#[test]
fn ui_34_the_next_issue_is_marked_and_a_selection_outlives_a_search() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, priority) in [("Export refunds", "low"), ("Round cents", "high"), ("Keep the cart", "high")] {
        anna.ok(&["new", title, "--state", "todo", "--priority", priority]);
    }
    let mut screen = opened(&anna, (80, 24));
    screen.press("3");
    let text = screen.shows("next up");
    let marked = text.lines().find(|line| line.contains("next up")).unwrap().to_owned();
    assert!(marked.contains("PAY-2") && text.matches("next up").count() == 1, "{text}");
    screen.press("/export\r");
    screen.shows("1 of 3 · Esc shows all");
    screen.press(" ");
    screen.shows("1 selected");
    screen.press("/cart\r");
    screen
        .until("one more to select", |text| text.contains("1 selected, 1 of them not in sight") && text.contains("> PAY-3") && text.contains("Esc shows all"));
    screen.press(" ");
    screen.shows("2 selected, 1 of them not in sight");
    // Esc ends the search first, as its line says.
    screen.press("\u{1b}");
    screen.until("both", |text| text.contains(" 2 selected ") && text.contains("PAY-2"));
    screen.press("p");
    screen.shows("How urgent is PAY-3, PAY-1?");
    screen.press("urg\r");
    screen.shows("priority urgent");
    screen.press("Sq");
    assert!(screen.ends().success());
    assert!(claude.ok(&["next"]).contains("PAY-1"), "the one that is urgent now");
}

/// UI-35: Results came only after Enter, no list could be sorted, and a filter hid Backlog without a word (TRK-300).
#[test]
fn ui_35_the_lists_follow_what_is_typed_and_are_sorted_in_the_same_line() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, more) in [
        ("Round cents", &["--state", "todo", "--priority", "high", "--due", "2031-05-01"][..]),
        ("Export rows", &["--state", "todo", "--due", "2030-01-01"]),
        ("Keep the cart", &["--state", "todo"]),
        ("Another day", &["--state", "backlog", "--priority", "high"]),
    ] {
        anna.ok(&[&["new", title], more].concat());
    }
    let order = |text: &str| -> Vec<u32> {
        let rows = text.lines().filter_map(|line| line.get(2..)?.strip_prefix("PAY-")?.chars().next()?.to_digit(10));
        rows.collect()
    };
    for size in [(60, 15), (80, 24), (99, 40)] {
        let mut screen = opened(&anna, size);
        screen.press("3");
        screen.until("the tab", |text| text.contains("[3 ") && order(text) == [1, 2, 3, 4]);
        screen.press("jj/");
        screen.press("ex");
        screen.until("one while typing", |text| order(text) == [2] && text.contains("1 of 4"));
        // An option is not wrong before it is finished.
        screen.press("\u{7f}\u{7f}--pri");
        let text = screen.shows("Search: --pri");
        assert!(!text.contains("unexpected") && !text.contains("error"), "{text}");
        screen.press("ority high");
        screen.until("also in Backlog", |text| order(text) == [1, 4] && text.contains("2 of 4"));
        // Whoever stops typing is where they were.
        screen.press("\u{1b}");
        let text = screen.until("all again", |text| order(text) == [1, 2, 3, 4] && text.contains("Search: press /"));
        assert!(text.contains("> PAY-3"), "{text}");
        // The menu says what each value would show.
        screen.press("fprio\r");
        let text = screen.shows("high · 2");
        assert!(text.contains("none · 2") || size.1 < 24, "{text}");
        screen.press("\u{1b}");
        screen.shows("Show only issues by");
        screen.press("sort\r");
        screen.shows("newest first");
        screen.press("title\r");
        let text = screen.until("sorted", |text| order(text) == [2, 3, 1, 4]);
        assert!(text.contains("--sort title") && text.contains("4 of 4"), "{text}");
        screen.press("fsort\rdue\r");
        screen.until("by date", |text| order(text) == [2, 1, 3, 4] && text.contains("--sort due"));
        // What agents take has an order of its own.
        screen.press("5");
        screen.until("their order", |text| order(text) == [1, 2, 3] && text.contains("the order in which agents"));
        screen.press("3\u{1b}");
        screen.until("as it was", |text| order(text) == [1, 2, 3, 4] && text.contains("Search: press /"));
        screen.press("q");
        assert!(screen.ends().success());
    }
}

/// UI-36: A new issue went to Backlog without a word, and a newcomer took it for lost (TRK-287).
#[test]
fn ui_36_a_new_issue_is_written_in_one_form_and_chosen_afterwards() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["label", "Api", "Web"]);
    anna.ok(&["milestone", "Release"]);
    for title in ["Export", "Refund", "Receipt"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for (number, size) in [(4, (60, 15)), (5, (80, 24)), (6, (130, 40))] {
        let mut screen = opened(&anna, size);
        screen.press("3");
        screen.shows("PAY-3");
        // An idea takes its title and one key.
        screen.press("nRound cents");
        let text = screen.until("the form", |text| text.contains("> Title       Round cents"));
        assert!(["For", "later: Backlog", "Priority", "Labels", "Milestone", "Due"].iter().all(|word| text.contains(word)), "{text}");
        screen.press("\tn\tu\t\t\tweb \tM1\r");
        screen.until("on its way", |text| {
            text.contains("→ Todo, new: Round cents, priority urgent, M1, Web") || size.0 < 80 && text.contains("→ Todo, new: Round cents")
        });
        screen.press("S");
        let text = screen.until("chosen", |text| text.contains(&format!("> PAY-{number}! Round cents")));
        assert!(text.contains(&format!("new: PAY-{number}")), "{text}");
        // Where a tab does not have it, or a search hides it, that is said.
        if size.0 == 80 {
            screen.press("1nLater\r");
            screen.shows("new: Later");
            screen.press("S");
            screen.shows("PAY-6 is stored and chosen in 3");
            screen.press("3");
            screen.until("in Backlog", |text| text.contains("> PAY-6  Later"));
            anna.ok(&["set", "6", "--state", "canceled"]);
            break;
        }
        screen.press("q");
        assert!(screen.ends().success());
    }
    let made: Value = serde_json::from_str(&anna.ok(&["show", "4", "--json", "state,priority,labels,milestone"])).unwrap();
    assert_eq!((&made["labels"], &made["priority"]), (&json!(["Web"]), &json!(1)), "{made}");
}

/// UI-37: One word needed the editor, which nobody expects behind a key of a screen (TRK-291).
#[test]
fn ui_37_title_and_description_are_corrected_in_place_and_nobody_is_overwritten() {
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    let text = "The first line.\n\nThe second one is long enough that it takes two rows in a narrow window of sixty columns.";
    anna.ok(&["new", "Exprt", "--state", "todo", "--description", text]);
    let told = |fields: &str| serde_json::from_str::<Value>(&anna.ok(&["show", "1", "--json", fields])).unwrap();

    let mut screen = opened(&anna, (60, 15));
    screen.press("3e");
    screen.until("both texts", |text| text.contains("> Title       Exprt") && text.contains("  Description The first line."));
    // Through the rows of a long text with the arrow keys, and only from its edge to the other field.
    screen.press("\u{7f}\u{7f}\u{7f}port\t");
    screen.shows("> Description");
    screen.press("\u{1b}[A\u{1b}[A\u{1b}[A");
    screen.press("X");
    screen.until("in the first row", |text| text.lines().any(|line| line.contains("> Description") && line.contains('X')));
    screen.press("\u{7f}\u{1b}[A");
    screen.shows("> Title       Export");
    screen.press("\t Really.\r");
    screen.shows("title: Export");
    screen.press("S");
    screen.shows("1 decision stored");
    assert_eq!(told("title,description"), json!({"title": "Export", "description": format!("{text} Really.")}));

    // Somebody else was faster. Theirs stays, and the own text is there again with a word about it.
    screen.press("He of refunds\r");
    screen.shows("title: Export of refunds");
    ben.ok(&["set", "1", "--title", "Export of everything"]);
    screen.press("S");
    screen.shows("refused");
    assert_eq!(told("title"), json!({"title": "Export of everything"}));
    screen.press("e");
    screen.until("both", |text| text.contains("> Title       Export of refunds") && text.contains("Somebody has changed it"));
    screen.press("\r");
    screen.until("bound to the present words", |text| text.contains("title: Export of refunds") && !text.contains("refused"));
    screen.press("S");
    screen.shows("1 decision stored");
    assert_eq!(told("title"), json!({"title": "Export of refunds"}));
    screen.shows("> PAY-1  Export of refunds");

    // The arrows end at the edge of the form. What was only begun is compared as well, also days later.
    screen.press("e now\u{1b}[B\u{1b}[B\u{1b}[B\u{1b}[B");
    screen.shows("> Description");
    std::thread::sleep(std::time::Duration::from_millis(50));
    screen.press("\u{1b}");
    screen.until("closed", |text| !text.contains("> Description"));
    ben.ok(&["set", "1", "--title", "Export again"]);
    screen.press("q");
    assert!(screen.ends().success());
    let mut screen = opened(&anna, (80, 24));
    screen.press("3");
    screen.shows("PAY-1  Export again");
    screen.press("e");
    screen.until("the old draft", |text| text.contains("Export of refunds now") && text.contains("Somebody has changed it"));
}

/// UI-38: What people know from the command was missing on the page (TRK-301).
#[test]
fn ui_38_the_page_of_an_issue_shows_everything_and_a_person_can_ask_there() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["milestone", "Refunds work"]);
    for title in ["Money back", "Form", "Button", "Receipt", "Bank", "Contract"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let edits = json!({"request": "r", "edits": [
        {"id": 4, "state": "done"},
        {"id": 1, "milestone": "M1", "blocked_by": [5]},
        {"id": 5, "blocked_by": [6]},
    ]});
    std::fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    anna.ok(&["set", "2", "4", "--parent", "1"]);
    anna.ok(&["set", "3", "--parent", "2"]);
    anna.ok(&["set", "1", "--link", "https://example.com/form"]);
    anna.ok(&["ask", "1", "Which currency?"]);
    anna.ok(&["answer", "1", "--question", "Q1", "EUR"]);
    anna.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "EUR and CHF"]);

    let mut screen = opened(&anna, (130, 40));
    screen.press("/Money\r");
    screen.shows("Esc shows all");
    screen.press("3\r");
    let text = screen.until("the page", |text| text.contains("Money back") && text.contains("EUR and CHF"));
    let wanted = ["M1 Refunds work", "created", "by anna", "answered before that", "- https://example.com/form", "Parts · 1 of 2 done", "0 of 1 done · Todo"];
    for words in wanted {
        assert!(text.contains(words), "{words} in {text}");
    }
    let indent = |name: &str| text.lines().filter_map(|line| line.rfind(name)).max().unwrap_or_else(|| panic!("{name} in {text}"));
    assert!(indent("PAY-3  Button") > indent("PAY-2  Form") && indent("PAY-6  Contract") > indent("PAY-5  Bank"), "{text}");

    // Without words nothing is asked, and afterwards it is there without a key.
    screen.press("Q\r");
    screen.shows("It needs some words");
    screen.press("By when?\r");
    screen.until("asked", |text| text.contains("Question 2 from anna") && text.contains("By when?"));
    // It is for whoever works on it next, and no decision for the one who asks.
    assert!(!anna.ok(&["mine"]).contains("waits for a person") && claude.ok(&["next", "6"]).contains("Contract"));
    assert!(claude.ok(&["status"]).contains("1 question"), "the others can answer it");
    screen.press("Q");
    let text = screen.shows("What do you ask about PAY-1?");
    assert!(!text.lines().last().unwrap().contains("By when?") && text.matches("By when?").count() == 1, "the text is not offered again: {text}");
}

/// UI-39: A state needed a menu, and in a usual window nobody saw which columns there are (TRK-292, TRK-302).
#[test]
fn ui_39_cards_move_to_the_next_column_and_nothing_gets_there_that_work_has_to_bring() {
    const RIGHT: &str = "\u{1b}[1;2C";
    const LEFT: &str = "\u{1b}[1;2D";
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    for (title, state) in [("Invoice", "todo"), ("Idea", "backlog"), ("Receipt", "todo"), ("Total", "todo"), ("Tax", "todo"), ("Layout", "backlog")] {
        anna.ok(&["new", title, "--state", state]);
    }
    // The urgent part takes its parent along, and one in another column says where it belongs.
    anna.ok(&["set", "4", "6", "--parent", "1"]);
    anna.ok(&["set", "4", "--priority", "urgent"]);
    claude.ok(&["next", "5"]);
    claude.ok(&["finish", "5", "19 % everywhere"]);
    let state = |number: &str| serde_json::from_str::<Value>(&anna.ok(&["show", number, "--json", "state"])).unwrap()["state"].as_str().unwrap().to_owned();

    let mut screen = opened(&anna, (60, 20));
    screen.press("6");
    let text = screen.until("the columns beside", |text| text.contains("Backlog 2 ›"));
    let at = |name: &str| text.lines().position(|line| line.contains(name)).unwrap_or_else(|| panic!("{name} in {text}"));
    assert!(at("PAY-1  Invoice") < at("  PAY-4! Total") && at("PAY-4! Total") < at("PAY-3  Receipt"), "{text}");

    // Work is begun by whoever claims it.
    screen.press(RIGHT);
    screen.shows("it gets to In Progress by work and not by hand. y copies");
    // Handed over goes to done as with the key for it, and the other way asks what is missing.
    screen.press("\u{1b}[C>");
    screen.shows("→ Done");
    screen.press(LEFT);
    screen.until("taken back", |text| !text.contains("→ Done"));
    screen.press("<");
    screen.shows("What is missing in PAY-5?");
    screen.press("\u{3}");

    // Two ideas together, also while a search hides the rest.
    screen.press("\u{1b}[C \u{1b}[B ");
    screen.shows("2 selected");
    screen.press("<");
    screen.shows("this is the first column");
    screen.press("/Idea\r");
    screen.shows("Esc shows all");
    screen.press(RIGHT);
    screen.shows("→ Todo");
    screen.press("S");
    screen.shows("2 decisions stored");
    assert_eq!((state("2"), state("6"), state("5")), ("Todo".into(), "Todo".into(), "Review".into()));
}
