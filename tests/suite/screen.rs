//! What a screen gets to show, `docs/specs/screen.md`. The commands are the oracle: both ask the same rules, and nobody may notice a difference.

mod arrows;
mod backlog;
mod bars;
mod confirming;
mod documents;
mod figures;
mod finding;
mod keys;
mod look;
mod milestones;
mod mouse;
mod notices;
mod planning;
pub(super) mod pressing;
mod projects;
mod reading;
mod rows;
mod sections;
mod settings;
mod starting;
mod stored;
mod typing;
mod window;

use crate::cli::World;
use pressing::{Keys, is_on, keys, label, literally, tab};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use trk::tui::{Act, KEYS, Plan, View, sign};
use trk::{
    rules::{self, Action, Context, Decision, Edit, Issue, Obstacle, Reason, Time, Waits},
    storage::{self, Place},
    tracker::{Collected, Copy, Standing},
    work::{Block, By, Desk, Entry, Page, Quiet, Relation, Span, Split, Style, blocks},
};

fn numbers(page: &Page) -> Vec<u64> {
    page.sections.iter().flat_map(|section| &section.rows).map(|row| row.issue.number).collect()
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
        /// At the first tab, wherever the screen before was left.
        pub fn start(desk: &Desk, size: (u16, u16), more: &[(&str, &str)]) -> Self {
            Self::with(desk, &["tui", "--tab", "you"], size, more)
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
            command.env("TERM", "xterm-256color").env_remove("NO_COLOR").env_remove("TERM_PROGRAM");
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

        /// Anywhere, or in the box over the rest, whose lines are wrapped.
        pub fn shows(&self, what: &str) -> String {
            self.until(what, |text| text.contains(what) || super::in_box(text).contains(what))
        }

        pub fn press(&mut self, keys: super::Keys) {
            for event in keys.0.iter().flat_map(|stroke| stroke.events(None)) {
                let bytes = super::pressing::bytes(event);
                self.sends(&bytes);
                // Directly before another key it would be read as Alt.
                if bytes == "\u{1b}" {
                    thread::sleep(Duration::from_millis(60));
                }
            }
        }

        /// What only a terminal says, such as where the mouse is, in one piece.
        pub fn sends(&mut self, bytes: &str) {
            self.keyboard.write_all(bytes.as_bytes()).unwrap();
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

/// Everything a person does to three rows, without storage and network: what is asked, what is kept, and what leaves when.
pub(super) mod deciding {
    use std::time::{Duration, Instant};
    use trk::tui::{App, Effect, Message};

    pub fn press(app: &mut App, keys: super::Keys) -> Vec<Effect> {
        let mut effects = Vec::new();
        for stroke in keys.0 {
            // Where it is pressed is known only then, because the one before it may have opened something.
            for event in stroke.events(Some(app.place())) {
                effects.extend(app.update(Message::Key(event)));
            }
        }
        effects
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

/// What a screen of anna shows of this tracker now, with these decisions still kept on her computer.
fn seen(world: &World, collected: Vec<Collected>) -> trk::tui::Message {
    desk(world, |desk, now| loaded(desk, now, collected))
}

pub(super) fn loaded(desk: &Desk, now: Time, collected: Vec<Collected>) -> trk::tui::Message {
    let shown = trk::tui::Shown {
        now,
        editor: "nano".into(),
        files: [(trk::tui::Whose::Person, "~/.config/trk/config.toml"), (trk::tui::Whose::Everybody, ".trk/config.toml")]
            .map(|(whose, path)| trk::tui::File { whose, path: path.into(), is_there: true })
            .into(),
        decisions: desk.decisions(&[]).unwrap(),
        claims: desk.claims(Time(0)).unwrap(),
        next: desk.next(),
        work: desk.issues(|_| true, Split::State).unwrap(),
        order: desk.issues(|issue| issue.is_open() && !desk.tracker.is_unplanned(&issue.state), Split::Priority).unwrap(),
        backlog: desk.issues(|issue| desk.tracker.is_unplanned(&issue.state), Split::Priority).unwrap(),
        documents: None,
        shelves: Vec::new(),
        sprints: desk.issues(Issue::is_open, Split::Sprint).unwrap(),
        fits: Page { sections: Vec::new() },
        searched: false,
        found: None,
        by: trk::tui::Sections::default(),
        sectioned: None,
        rank: BTreeMap::new(),
        words: Vec::new(),
        figures: desk.figures(),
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
            .map(|issue| trk::tui::Known {
                number: issue.number,
                title: issue.title.clone(),
                open: issue.is_open(),
                state: issue.state.clone(),
                parent: issue.parent,
                milestone: issue.milestone,
                labels: issue.labels.clone(),
                assignee: issue.assignee.clone(),
            })
            .collect(),
        drafts: BTreeMap::new(),
        filter: String::new(),
        options: BTreeMap::from([("--state".to_owned(), Some(desk.tracker.states.iter().map(|state| state.name.clone()).collect()))]),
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
    fn press(&mut self, keys: Keys) -> Vec<trk::tui::Effect> {
        let effects = deciding::press(&mut self.app, keys);
        self.keep(&effects);
        effects
    }

    fn keep(&mut self, effects: &[trk::tui::Effect]) {
        for effect in effects {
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
    }

    /// The page of an issue arrives.
    fn read(&mut self, number: u64) {
        let page = desk(&self.world, |desk, _| desk.issue(number).unwrap().map(Box::new));
        self.app.update(trk::tui::Message::Issue(number, Ok(page)));
    }

    fn choose(&mut self, number: u64) {
        for _ in 0..self.app.items().len() {
            self.press(keys![Up]);
        }
        while self.app.items()[self.app.row()].0 != trk::tui::Item::Issue(number) {
            self.press(keys![Down]);
        }
    }
}

/// The tracker is read and fetched. The smallest screens have no room for its name.
fn is_open(text: &str) -> bool {
    let tabs = text.lines().next().unwrap_or_default();
    is_on(text, View::You) && !tabs.contains('…') && text.contains("Search: press /")
}

/// Whether this issue has the highlight. Between that and its number stands how far it is.
fn chosen(text: &str, issue: &str) -> bool {
    text.lines().any(|line| {
        let row = left(line).strip_prefix('>').map(|row| row.trim_start_matches([' ', '├', '└', '│', '─', '▾', '▸']));
        row.is_some_and(|row| row.starts_with(issue) || row.split_once(' ').is_some_and(|(sign, rest)| sign.chars().count() == 1 && rest.starts_with(issue)))
    })
}

/// The part of a line that belongs to the list.
fn left(line: &str) -> &str {
    let inside = line.strip_prefix(['│', '┃']);
    inside.unwrap_or(line).split(['│', '┃', '╮', '┓', '╯', '┛']).next().unwrap_or_default()
}

/// What stands in the box over the rest, as one line, or nothing if there is none.
fn in_box(text: &str) -> String {
    let lines: Vec<Vec<char>> = text.lines().map(|line| line.chars().collect()).collect();
    // Only a box says how it is closed.
    let upper = lines.iter().enumerate().find_map(|(at, line)| {
        let close = line.windows(5).position(|part| part == [' ', 'E', 's', 'c', ' '])?;
        let from = line[..close].iter().rposition(|c| "╭┏".contains(*c))?;
        let to = close + line[close..].iter().position(|c| "╮┓".contains(*c))?;
        Some((at, from, to))
    });
    let Some((at, from, to)) = upper else { return String::new() };
    let inside = lines[at + 1..].iter().take_while(|line| line.get(from).is_some_and(|c| "│┃".contains(*c)));
    let words: String = inside.map(|line| line[from + 1..to.min(line.len())].iter().collect::<String>() + " ").collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn opened(desk: &crate::cli::Desk, size: (u16, u16)) -> terminal::Terminal {
    // As over SSH, so that no test writes into the clipboard of whoever runs it.
    let screen = terminal::Terminal::start(desk, size, &[("SSH_CONNECTION", "test")]);
    screen.until("the tracker", is_open);
    screen
}
