//! `trk tui`, a full screen for people: `docs/specs/screen.md`. This file only enters and leaves the terminal and passes messages on.
//!
//! The main thread draws and reads keys, because crossterm allows that to one thread only. Another reads the tracker, and a third
//! fetches, so a slow network delays neither.

mod app;
mod cells;
mod complete;
mod decide;
mod draw;
mod figures;
mod keys;
mod lines;
pub(crate) mod page;
mod row;
pub(crate) mod settings;
mod start;
mod table;
mod worker;

pub use app::{
    App, Bar, Document, Documents, Due, Effect, Elsewhere, Item, KeyLine, Known, Left, Message, Opened, Pace, Part, Said, Scrolls, Sections, Shown, Spot, Tone,
    Undoable,
};
use base64::{Engine, prelude::BASE64_STANDARD};
pub use complete::{SORTS, complete, joined, values, with};
use crossterm::{
    cursor,
    event::{self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture, Event, KeyEventKind, MouseEventKind},
    execute,
    style::Print,
    terminal::{Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
pub use decide::{Dialog, Order, Pick, What};
pub use draw::{Stage, Theme, draw, pie};
pub use figures::{Area, Entry, areas};
pub use keys::{Act, KEYS, PLACES, Place, Plan, View, act, at, event, sign};
use lines::Lines;
use ratatui::{Terminal, backend::CrosstermBackend};
pub use settings::{File, Whose};
use signal_hook::{
    consts::{SIGHUP, SIGINT, SIGTERM, SIGTSTP},
    flag, low_level,
};
pub use start::{Stand, Start};
use std::{
    io::{self, IsTerminal, Stdout, Write, stdout},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    thread,
    time::{Duration, Instant},
};
pub use worker::{Ask, Call, Delivery, Evidence, Fetched, Source, work};

/// How long a signal or an answer can wait for its effect. A key ends the pause at once.
const PAUSE: Duration = Duration::from_millis(100);

/// With whether it is told about the mouse, and the title of its window.
struct Screen(Terminal<CrosstermBackend<Lines<Stdout>>>, bool, String);

impl Screen {
    /// `after` the screen of another project, which has left the terminal half.
    fn open(mouse: bool, after: bool) -> io::Result<Self> {
        enter(mouse, after)?;
        Ok(Self(Terminal::new(CrosstermBackend::new(Lines::new(stdout())))?, mouse, String::new()))
    }

    fn named(&mut self, title: String) -> io::Result<()> {
        if self.2 == title {
            return Ok(());
        }
        self.2 = title;
        execute!(stdout(), Print(titled(&self.2)))
    }

    /// The terminal as it was, for as long as something else needs it.
    fn away<T>(&mut self, there: impl FnOnce() -> T) -> io::Result<T> {
        leave();
        let result = there();
        // A new one draws everything again. Its own way to do that asks the terminal for the place of the cursor, and not each one answers.
        enter(self.1, false)?;
        self.2.clear();
        self.0 = Terminal::new(CrosstermBackend::new(Lines::new(stdout())))?;
        Ok(result)
    }
}

/// For the screen of another project: everything as before but the picture, so that the lines of the shell do not flash up between the two.
fn hand_over() {
    let _ = execute!(stdout(), Print(titled("")), Print("\x1b[23;0t"), DisableMouseCapture, DisableBracketedPaste);
    let _ = disable_raw_mode();
    let _ = stdout().flush();
}

impl Drop for Screen {
    fn drop(&mut self) {
        leave();
    }
}

/// The other sign that can end it is the bell, which has a meaning here.
fn titled(title: &str) -> String {
    format!("\x1b]0;{title}\x1b\\")
}

fn enter(mouse: bool, after: bool) -> io::Result<()> {
    enable_raw_mode()?;
    // The terminal keeps the title that it has.
    execute!(stdout(), Print("\x1b[22;0t"))?;
    // Once more, and some terminals would forget where the cursor was before the first one.
    if !after {
        execute!(stdout(), EnterAlternateScreen)?;
    }
    execute!(stdout(), Clear(ClearType::All), EnableBracketedPaste, cursor::Hide)?;
    if mouse { execute!(stdout(), EnableMouseCapture) } else { Ok(()) }
}

/// Whatever fails here, the rest is still worth trying. A terminal that cannot keep a title is left with an empty one and shows its own.
pub fn leave() {
    let _ = execute!(stdout(), Print(titled("")), Print("\x1b[23;0t"));
    let _ = execute!(stdout(), DisableMouseCapture, DisableBracketedPaste, LeaveAlternateScreen, cursor::Show);
    let _ = disable_raw_mode();
    let _ = stdout().flush();
}

/// Returns when the person quits, with what is not certain to be stored. `source` is made in the thread that uses it, and `remember` is told at once
/// how the lists stand, because a window can be closed at any time.
pub fn run<S: Source>(
    source: impl FnOnce() -> S + Send + 'static,
    (theme, silent, mouse): (Theme, bool, bool),
    start: Start,
    remember: impl Fn(&Stand) + 'static,
) -> Result<Left, String> {
    if !io::stdin().is_terminal() || !stdout().is_terminal() {
        return Err("trk tui needs a terminal. For a pipe or a script use trk mine, trk ls or trk status".into());
    }
    let failed = |error: io::Error| format!("the terminal cannot be used: {error}");
    // With NO_COLOR, crossterm replaces colors by a sequence that also ends bold and reversed, and the chosen row would vanish. The theme
    // leaves colors out itself (seen with 0.29, 2026-12-31).
    crossterm::style::force_color_output(true);
    let (ended, paused) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
    for signal in [SIGTERM, SIGINT] {
        flag::register(signal, ended.clone()).map_err(failed)?;
    }
    flag::register(SIGTSTP, paused.clone()).map_err(failed)?;
    // A closed window. crossterm would read from the missing terminal in a busy loop and never return, so nothing can wait for it.
    let mut closed = signal_hook::iterator::Signals::new([SIGHUP]).map_err(failed)?;
    thread::spawn(move || {
        if closed.forever().next().is_some() {
            crate::storage::stop_reading();
            std::process::exit(128 + SIGHUP);
        }
    });
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        leave();
        before(panic);
    }));
    let (ask, asked) = channel();
    let (tell, told) = channel();
    thread::spawn(move || work(source(), &asked, &tell));
    // Channels of its own, so that the end of either thread is noticed.
    let (call, called) = channel();
    let (answer, answers) = channel();
    thread::spawn(move || worker::call::<S>(&called, &answer));
    let (evidence, found) = channel();
    let commits = Box::new(move || {
        let evidence = evidence.clone();
        // A long history must delay neither the list nor the network, so nothing waits for this one.
        thread::spawn(move || evidence.send(Message::Commits(S::commits())));
    });
    let mut screen = Screen::open(mouse, start.after.is_some()).map_err(failed)?;
    let threads = Threads { ask, told, call, answers, commits, found, remember: Box::new(remember) };
    let result = turn(&mut screen, (theme, silent), start, &threads, [&ended, &paused]);
    if result.as_ref().is_ok_and(|left| left.next.is_some()) && !ended.load(Relaxed) {
        std::mem::forget(screen);
        hand_over();
    } else {
        drop(screen);
    }
    // Nothing that is still being read matters any more, and no process stays behind.
    crate::storage::stop_reading();
    if ended.load(Relaxed) {
        // The caller learns that a signal has ended it.
        let _ = low_level::emulate_default_handler(SIGTERM);
    }
    result
}

/// The programs that reach the clipboard of the person here, the best one first. Over SSH none does, because the clipboard is elsewhere.
pub fn clipboards(system: &str, is_set: impl Fn(&str) -> bool) -> Vec<&'static [&'static str]> {
    let mut all: Vec<&'static [&'static str]> = Vec::new();
    if is_set("SSH_CONNECTION") {
        return all;
    }
    if system == "macos" {
        return vec![&["/usr/bin/pbcopy"]];
    }
    if is_set("WAYLAND_DISPLAY") {
        all.push(&["wl-copy"]);
    }
    if is_set("DISPLAY") {
        all.extend([&["xclip", "-selection", "clipboard"][..], &["xsel", "--clipboard", "--input"]]);
    }
    all
}

/// Into the clipboard of the person. Where no program does it, the terminal is asked. One that does not know the sequence ignores it, and the
/// one of macOS is such a terminal.
fn copy(text: &str) -> io::Result<()> {
    use std::process::{Command, Stdio};
    for program in clipboards(std::env::consts::OS, |name| std::env::var_os(name).is_some_and(|value| !value.is_empty())) {
        // On Linux it stays in the background for as long as it owns the clipboard, so it must not keep the terminal.
        let started = Command::new(program[0]).args(&program[1..]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let Ok(mut started) = started else { continue };
        // Without its input it would wait for ever.
        let written = started.stdin.take().map(|mut input| input.write_all(text.as_bytes()));
        if started.wait().is_ok_and(|status| status.success()) && matches!(written, Some(Ok(()))) {
            return Ok(());
        }
    }
    write!(stdout(), "\x1b]52;c;{}\x07", BASE64_STANDARD.encode(text))?;
    stdout().flush()
}

/// The one that reads and stores on this computer, and the one that fetches.
struct Threads {
    ask: Sender<Ask>,
    told: Receiver<Message>,
    call: Sender<Call>,
    answers: Receiver<Message>,
    commits: Box<dyn Fn()>,
    found: Receiver<Message>,
    remember: Box<dyn Fn(&Stand)>,
}

/// https://no-color.org: any value but an empty one.
pub fn without_color() -> bool {
    std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
}

fn turn(screen: &mut Screen, (theme, silent): (Theme, bool), start: Start, threads: &Threads, [ended, paused]: [&AtomicBool; 2]) -> Result<Left, String> {
    const GONE: &str = "reading the tracker has ended unexpectedly";
    let failed = |error: io::Error| format!("the terminal cannot be used: {error}");
    let send = |question: Ask| threads.ask.send(question).map_err(|_| GONE.to_owned());
    let call = |what: Call| threads.call.send(what).map_err(|_| GONE.to_owned());
    let mut app = App::of(uuid::Uuid::new_v4().to_string());
    app.without_mouse = !screen.1;
    (app.theme, app.plain) = (theme, without_color());
    app.begin(start);
    let mut stood = app.stand();
    // What this computer knows is there at once. What others have changed follows.
    send(Ask::Load { anew: true, filter: app.query() })?;
    call(Call::Fetch)?;
    send(Ask::Projects)?;
    let mut pace = Pace::new(Instant::now());
    let (mut changed, mut messages) = (true, Vec::new());
    while !ended.load(Relaxed) {
        if changed {
            screen
                .0
                .draw(|frame| {
                    let theme = app.theme();
                    draw(frame, &mut app, theme)
                })
                .map_err(failed)?;
            screen.named(app.shown.as_ref().map_or("trk".into(), |shown| shown.window())).map_err(failed)?;
        }
        changed = !messages.is_empty();
        if event::poll(if changed { Duration::ZERO } else { PAUSE }).map_err(failed)? {
            changed = true;
            let message = match event::read().map_err(failed)? {
                Event::Key(key) if key.kind != KeyEventKind::Release => Some(Message::Key(key)),
                // Whoever only crosses the window is not at work in it.
                Event::Mouse(event) if event.kind == MouseEventKind::Moved => {
                    changed = app.feels(event) || !messages.is_empty();
                    None
                }
                Event::Mouse(event) => app.feels(event).then_some(Message::Mouse(event)),
                Event::Paste(text) => Some(Message::Paste(text)),
                _ => None,
            };
            if let Some(message) = message {
                messages.push(message);
                pace.used(Instant::now());
            }
        }
        for thread in [&threads.answers, &threads.told] {
            loop {
                match thread.try_recv() {
                    Ok(message) => messages.push(message),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Err(GONE.into()),
                }
            }
        }
        messages.extend(threads.found.try_iter());
        match pace.due(Instant::now()) {
            Due::Fetch if !app.fetching => {
                app.fetching = true;
                pace.fetched(Instant::now());
                call(Call::Fetch)?;
            }
            Due::Unused if !app.unused => messages.push(Message::Unused),
            _ => {}
        }
        changed |= !messages.is_empty();
        let mut effects: Vec<Effect> = std::mem::take(&mut messages).into_iter().flat_map(|message| app.update(message)).collect();
        if app.stand() != stood {
            stood = app.stand();
            (threads.remember)(&stood);
        }
        let left = app.left;
        effects.extend(app.tick(Instant::now()));
        changed |= app.left != left;
        changed |= app.notice_ends(Instant::now());
        if app.calls(Instant::now()) {
            changed = true;
            // The bell. What it does is decided by the terminal: a sound, a mark on the tab or a jumping icon. No text leaves the program.
            if !silent {
                stdout().write_all(b"\x07").and_then(|()| stdout().flush()).map_err(failed)?;
            }
        }
        if paused.swap(false, Relaxed) {
            effects.push(Effect::Suspend);
        }
        for effect in effects {
            match effect {
                Effect::Quit => return Ok(app.leaves()),
                Effect::Suspend => {
                    screen.away(|| low_level::emulate_default_handler(SIGTSTP)).map_err(failed)?.map_err(failed)?;
                    app.returned();
                    changed = true;
                }
                Effect::Load { anew, filter } => send(Ask::Load { anew, filter })?,
                Effect::Keep { place, text } => send(Ask::Keep { place, text })?,
                Effect::Alike(title) => send(Ask::Alike(title))?,
                Effect::Undoable(numbers) => send(Ask::Undoable(numbers))?,
                Effect::Run(order) => call(Call::Run(order))?,
                Effect::Mouse(on) => {
                    screen.1 = on;
                    if on { execute!(stdout(), EnableMouseCapture) } else { execute!(stdout(), DisableMouseCapture) }.map_err(failed)?;
                }
                Effect::Colors(theme) => send(Ask::Colors(theme))?,
                Effect::Copy(text) => copy(&text).map_err(failed)?,
                Effect::Fetch => {
                    pace.fetched(Instant::now());
                    call(Call::Fetch)?;
                }
                Effect::Send { all } => call(Call::Send((!all).then(|| app.screen.clone())))?,
                Effect::Decide { instead_of, decided, texts } => send(Ask::Decide { screen: app.screen.clone(), instead_of, decided, texts })?,
                Effect::Commits => (threads.commits)(),
                Effect::Issue(number) => send(Ask::Issue(number))?,
                Effect::Documents => send(Ask::Documents)?,
                Effect::Projects => send(Ask::Projects)?,
                Effect::Try(to) => send(Ask::Try(to))?,
                Effect::Edit(_) | Effect::EditDocument(_) | Effect::EditSettings(_) => {
                    let has_colors = matches!(effect, Effect::EditSettings(_));
                    send(match effect {
                        Effect::EditDocument(path) => Ask::EditDocument(path),
                        Effect::Edit(number) => Ask::Edit(number),
                        Effect::EditSettings(whose) => Ask::EditSettings(whose),
                        _ => unreachable!("one of the three"),
                    })?;
                    if has_colors {
                        send(Ask::Theme)?;
                    }
                    // Until its answer comes, the terminal and its keys belong to the editor.
                    let until_edited = || {
                        while let Ok(message) = threads.told.recv() {
                            let last = matches!(message, Message::Edited(_));
                            messages.push(message);
                            if last {
                                break;
                            }
                        }
                    };
                    screen.away(until_edited).map_err(failed)?;
                }
            }
        }
    }
    Ok(app.leaves())
}
