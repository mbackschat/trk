//! Reads the tracker beside the screen, which therefore never waits for the network.
use super::{
    Theme,
    app::{Documents, Elsewhere, MINUTE, Message, Shown, Undoable},
    decide::Order,
    settings::Whose,
};
use crate::{
    rules::Unmerged,
    tracker::{Collected, Decided, Sent},
    work::{Commit, Detail},
};
use std::{
    collections::BTreeMap,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

/// How often to ask whether somebody has stored something on this computer. A change is to be seen within a second (UI-05).
const LOOK: Duration = Duration::from_millis(500);

/// Where the screen has its facts from. The commands supply it, so nothing here knows how a tracker is found or stored.
pub trait Source {
    /// Whether something was stored on this computer since the last load. Asked all the time, so it takes no process and no network.
    fn changed(&mut self) -> bool;
    /// What this computer knows. With `anew` also a changed configuration.
    /// `filter` holds options of `trk ls`. If they are wrong, everything is shown, with the reason as a remark.
    fn load(&mut self, anew: bool, filter: &str) -> Result<Shown, String>;
    fn issue(&mut self, number: u64) -> Result<Option<Detail>, String>;
    /// Runs the editor in the terminal, which the screen has left.
    fn edit(&mut self, number: u64) -> Result<String, String>;
    /// The documents of this checkout, by some Git processes.
    fn documents(&mut self) -> Result<Documents, String>;
    /// Like an issue, but the file itself.
    fn edit_document(&mut self, path: &str) -> Result<String, String>;
    /// Every project that has used trk on this computer, without a process.
    fn projects(&mut self) -> Result<Vec<Elsewhere>, String>;
    /// Whether one of them can be opened, or why not.
    fn try_out(&mut self, to: &Elsewhere) -> Result<(), String>;
    /// Keeps decisions on this computer, in place of earlier ones, and returns all that are kept. None of them has left it yet. In the same step
    /// it forgets the unfinished texts that they were made of.
    fn decide(&mut self, screen: &str, instead_of: &[u64], decided: &[Decided], texts: &[String]) -> Result<Vec<Collected>, String>;
    /// Keeps a text that is not finished, or forgets it if it is empty.
    fn keep(&mut self, place: &str, text: &str) -> Result<(), String>;
    /// Opens a file with settings in the editor, also one that is not there yet.
    fn edit_settings(&mut self, whose: Whose) -> Result<String, String>;
    /// The colors as they are in the file of this person now.
    fn theme(&mut self) -> Result<Theme, String>;
    /// Keeps the colors that this person has chosen, for all projects.
    fn colors(&mut self, theme: Theme) -> Result<(), String>;
    /// Issues that may be about the same as this title.
    fn alike(&mut self, title: &str) -> Vec<u64>;
    /// What the last change of this person to each of these issues was, or why none of them can be taken back.
    fn undoable(&mut self, numbers: &[u64]) -> Result<Undoable, String>;
    /// Stores something at once, in the thread that uses the network, and returns what the command says.
    fn run(order: &Order) -> Result<String, String>;
    /// Gets what others have stored, in a thread of its own, and returns what a person should know about it.
    fn fetch() -> Result<Fetched, String>;
    /// Whether another program lies now where this one was started from. Asked once a minute.
    fn is_replaced(&self) -> bool;
    /// Sends the decisions of this screen, or all without one, in the same thread. None if there was nothing to do or another screen is at it.
    fn send(screen: Option<&str>) -> Result<Option<Delivery>, String>;
    /// What the commits of this clone say about issues, by a few Git processes for all of them.
    fn commits() -> Evidence;
}

/// What a fetch has come to, with what there is to say about it.
pub enum Fetched {
    Now(String),
    /// The tracker was not reached, so what this computer knows can be old.
    CutOff(String),
}

/// What the commits of this clone say about issues.
#[derive(Clone, Debug, Default)]
pub struct Evidence {
    pub commits: BTreeMap<u64, Vec<Commit>>,
    /// Finished work that this checkout does not have, in the words of `trk next`.
    pub elsewhere: BTreeMap<u64, String>,
    /// Files that the work on an issue has changed and that this checkout does not have so.
    pub unmerged: BTreeMap<u64, Unmerged>,
}

/// What became of the decisions that were sent together.
#[derive(Clone, Debug)]
pub struct Delivery {
    pub sent: Sent,
    pub decisions: Vec<Collected>,
}

/// What needs the network.
pub enum Call {
    Fetch,
    Send(Option<String>),
    Run(Order),
}

pub enum Ask {
    Load {
        anew: bool,
        filter: String,
    },
    Keep {
        place: String,
        text: String,
    },
    Colors(Theme),
    Alike(String),
    Undoable(Vec<u64>),
    Issue(u64),
    Edit(u64),
    Documents,
    EditDocument(String),
    EditSettings(Whose),
    /// What the file of the person says about colors now.
    Theme,
    Projects,
    Try(Elsewhere),
    Decide {
        screen: String,
        instead_of: Vec<u64>,
        decided: Vec<Decided>,
        texts: Vec<String>,
    },
}

pub fn work(mut source: impl Source, asked: &Receiver<Ask>, told: &Sender<Message>) {
    let (mut shown, mut loaded, mut looked) = (String::new(), Instant::now(), Instant::now());
    // Said once. After that the next start is the only way to the new one.
    let mut compared = Some(Instant::now());
    loop {
        let mut ask = match asked.recv_timeout(LOOK.saturating_sub(looked.elapsed())) {
            Ok(ask) => ask,
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                looked = Instant::now();
                if compared.is_some_and(|at| at.elapsed() >= MINUTE) {
                    let is_replaced = source.is_replaced();
                    compared = (!is_replaced).then(Instant::now);
                    if is_replaced && told.send(Message::Replaced).is_err() {
                        return;
                    }
                }
                // Once a minute anyway, because the screen says how long ago something was.
                if !source.changed() && loaded.elapsed() < MINUTE {
                    continue;
                }
                Ask::Load { anew: false, filter: shown.clone() }
            }
        };
        // Whoever holds an arrow key down wants to see only the last issue, and whoever types only what is like the whole title, or fits the whole search.
        let mut after = None;
        while matches!(ask, Ask::Issue(_) | Ask::Alike(_) | Ask::Load { .. }) {
            match asked.try_recv() {
                Ok(Ask::Load { anew, filter }) if matches!(ask, Ask::Load { .. }) => {
                    ask = Ask::Load { anew: anew || matches!(ask, Ask::Load { anew: true, .. }), filter };
                }
                Ok(next) if std::mem::discriminant(&next) == std::mem::discriminant(&ask) => ask = next,
                Ok(next) => {
                    after = Some(next);
                    break;
                }
                Err(_) => break,
            }
        }
        for ask in std::iter::once(ask).chain(after) {
            let answer = match ask {
                Ask::Load { anew, filter } => {
                    let found = source.load(anew, &filter).map(Box::new);
                    // Not again and again with options that are wrong.
                    let is_wrong = found.as_ref().is_ok_and(|found| found.wrong.is_some());
                    (shown, loaded) = (if is_wrong { String::new() } else { filter }, Instant::now());
                    Message::Loaded(found)
                }
                Ask::Keep { place, text } => match source.keep(&place, &text) {
                    Ok(()) => Message::TextKept,
                    Err(why) => Message::NotKept(why),
                },
                Ask::Colors(theme) => Message::Colors(source.colors(theme)),
                Ask::EditSettings(whose) => Message::Edited(source.edit_settings(whose)),
                Ask::Theme => match source.theme() {
                    Ok(theme) => Message::Theme(theme),
                    Err(why) => Message::Edited(Err(why)),
                },
                Ask::Alike(title) => {
                    let found = source.alike(&title);
                    Message::Alike(title, found)
                }
                Ask::Undoable(numbers) => Message::Undoable(source.undoable(&numbers)),
                Ask::Issue(number) => Message::Issue(number, source.issue(number).map(|detail| detail.map(Box::new))),
                Ask::Edit(number) => Message::Edited(source.edit(number)),
                Ask::Documents => Message::Documents(source.documents()),
                Ask::Projects => Message::Projects(source.projects()),
                Ask::Try(to) => {
                    let result = source.try_out(&to);
                    Message::Tried(Box::new(to), result)
                }
                Ask::EditDocument(path) => Message::Edited(source.edit_document(&path)),
                Ask::Decide { screen, instead_of, decided, texts } => Message::Collected(source.decide(&screen, &instead_of, &decided, &texts)),
            };
            if told.send(answer).is_err() {
                return;
            }
        }
    }
}

/// Fetches and sends when asked. The other thread notices by itself what has arrived, so a slow network delays nothing that this computer knows.
pub fn call<S: Source>(asked: &Receiver<Call>, told: &Sender<Message>) {
    while let Ok(call) = asked.recv() {
        let answer = match call {
            Call::Fetch => match S::fetch() {
                Ok(Fetched::CutOff(why)) => Message::CutOff(why),
                Ok(Fetched::Now(remark)) => Message::Fetched(Ok(remark)),
                Err(why) => Message::Fetched(Err(why)),
            },
            Call::Send(screen) => Message::Sent(S::send(screen.as_deref())),
            Call::Run(order) => {
                let result = S::run(&order);
                Message::Ran(order, result)
            }
        };
        if told.send(answer).is_err() {
            return;
        }
    }
}
