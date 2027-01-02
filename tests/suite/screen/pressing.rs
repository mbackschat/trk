//! What a person presses, by what it does. The key for it comes from the table of the program, so another key for something changes no test, and
//! whoever looks for a use finds it by its name (TRK-332).
//!
//! `keys![View(Work), Filter, "refund", Enter]` opens a tab, types a search and runs it.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use trk::tui::{Act, KEYS, Place, View, act, event, sign};

#[derive(Clone, Debug)]
pub enum Stroke {
    Do(Act),
    /// The same with the last of its keys, such as Ctrl-C for what Esc closes.
    Also(Act),
    Type(String),
    /// Only for a test about the keys themselves.
    Raw(char),
}

#[derive(Clone, Debug, Default)]
pub struct Keys(pub Vec<Stroke>);

impl std::fmt::Display for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?}", self.0)
    }
}

/// What a field of text knows by itself: an empty line, and one letter less.
pub const WIPE: &str = "\u{15}";
pub const RUB: &str = "\u{7f}";

/// The names in `keys!`. What is planned about an issue has one of its own, because a view and a plan are both called a sprint.
#[allow(non_upper_case_globals)]
pub mod names {
    pub use super::{RUB, Stroke::Also, WIPE};
    use trk::tui::Plan;
    pub use trk::tui::{Act::*, View::*};
    pub const Priority: super::Act = Plan(Plan::Priority);
    pub const Labels: super::Act = Plan(Plan::Labels);
    pub const Milestone: super::Act = Plan(Plan::Milestone);
    pub const InSprint: super::Act = Plan(Plan::Sprint);
    pub const Owner: super::Act = Plan(Plan::Owner);
    pub const Blockers: super::Act = Plan(Plan::Blockers);
}

macro_rules! keys {
    ($($one:expr),* $(,)?) => {{
        #[allow(unused_imports)]
        use $crate::screen::pressing::names::*;
        $crate::screen::pressing::Keys(vec![$($crate::screen::pressing::Stroke::from($one)),*])
    }};
}
pub(crate) use keys;

/// What the last lines and a box say of it, such as "Esc close", for a text that is expected or clicked.
pub fn label(wanted: Act) -> String {
    // Where several fit equally, the last one wins, and that shall be the first of the table.
    let all = KEYS.iter().rev().filter(|binding| binding.act == wanted);
    let binding = all.max_by_key(|binding| (binding.foot, binding.at.len())).unwrap();
    format!("{} {}", binding.sign, binding.words)
}

/// A tab as the first line names it, without how many are in it.
pub fn tab(view: View) -> String {
    let name = match view {
        View::Figures => "Stats".into(),
        View::Documents => "Docs".into(),
        _ => format!("{view:?}"),
    };
    format!("{} {name}", sign(Act::View(view)))
}

/// The chosen tab is this one, whatever the first line has room for.
pub fn is_on(text: &str, view: View) -> bool {
    text.lines().next().is_some_and(|tabs| tabs.contains(&format!("[{}", sign(Act::View(view)))))
}

/// Each letter is the key that it names, whatever that does.
pub fn literally(keys: &str) -> Keys {
    Keys(keys.chars().map(Stroke::Raw).collect())
}

impl From<Act> for Stroke {
    fn from(act: Act) -> Self {
        Self::Do(act)
    }
}

impl From<&str> for Stroke {
    fn from(text: &str) -> Self {
        Self::Type(text.into())
    }
}

/// The key for it in this place, or the first one in the table for a screen of which only the text is known.
fn key(wanted: Act, place: Option<Place>) -> KeyEvent {
    let place = place.or_else(|| KEYS.iter().find(|binding| binding.act == wanted).map(|binding| binding.at[0]));
    place.and_then(|place| event(place, wanted)).unwrap_or_else(|| panic!("no key for {wanted:?} in {place:?}"))
}

fn last(wanted: Act, place: Option<Place>) -> KeyEvent {
    let mut all = KEYS.iter().filter(|binding| binding.act == wanted && place.is_none_or(|place| binding.at.contains(&place)));
    all.next().and_then(|binding| binding.events().last()).unwrap_or_else(|| panic!("no key for {wanted:?} in {place:?}"))
}

fn letter(c: char) -> KeyEvent {
    match c {
        '\u{15}' => KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
        '\t' => KeyEvent::from(KeyCode::Tab),
        '\u{7f}' => KeyEvent::from(KeyCode::Backspace),
        c if c.is_uppercase() => KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT),
        c => KeyEvent::from(KeyCode::Char(c)),
    }
}

impl Stroke {
    /// Where the place is known, a letter that is a key there is no text, and the other way round. So a test cannot name a key by accident.
    pub fn events(&self, place: Option<Place>) -> Vec<KeyEvent> {
        match self {
            Self::Do(wanted) => vec![key(*wanted, place)],
            Self::Also(wanted) => vec![last(*wanted, place)],
            Self::Raw(c) => vec![letter(*c)],
            Self::Type(text) => {
                let events: Vec<KeyEvent> = text.chars().map(letter).collect();
                if let Some(place) = place {
                    let writes = [Place::Write, Place::Search, Place::New, Place::NewChoice, Place::Choose, Place::Check, Place::Keys, Place::Note];
                    assert!(writes.contains(&place), "nobody writes in {place:?}: {text:?}");
                    if let Some(known) = events.iter().find_map(|event| act(place, *event)) {
                        panic!("{text:?} is no text in {place:?}, because a letter of it does {known:?}");
                    }
                }
                events
            }
        }
    }
}

/// As a terminal sends it.
pub fn bytes(event: KeyEvent) -> String {
    let (control, alt) = (event.modifiers.contains(KeyModifiers::CONTROL), event.modifiers.contains(KeyModifiers::ALT));
    let arrow = |letter: char| match (alt, event.modifiers.contains(KeyModifiers::SHIFT)) {
        (true, _) => format!("\u{1b}[1;3{letter}"),
        (_, true) => format!("\u{1b}[1;2{letter}"),
        _ => format!("\u{1b}[{letter}"),
    };
    let plain = match event.code {
        KeyCode::Char(c) if control => char::from(c as u8 & 0x1f).to_string(),
        KeyCode::Char(c) => c.to_string(),
        KeyCode::Enter => "\r".into(),
        KeyCode::Esc => "\u{1b}".into(),
        KeyCode::Tab => "\t".into(),
        KeyCode::Backspace => "\u{7f}".into(),
        KeyCode::BackTab => return "\u{1b}[Z".into(),
        KeyCode::Up => return arrow('A'),
        KeyCode::Down => return arrow('B'),
        KeyCode::Right => return arrow('C'),
        KeyCode::Left => return arrow('D'),
        KeyCode::Home => return arrow('H'),
        KeyCode::End => return arrow('F'),
        KeyCode::PageUp => return "\u{1b}[5~".into(),
        KeyCode::PageDown => return "\u{1b}[6~".into(),
        other => panic!("{other:?} is not known here"),
    };
    if alt { format!("\u{1b}{plain}") } else { plain }
}
