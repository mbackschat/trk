//! The one table of keys. Behavior, footer and help come from it, so none of them can promise something else (UI-08).
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A tab, which always shows the same list however the person has come to it (UI-30). There are no modes: another list is another tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    You,
    Agents,
    Work,
    /// What nobody has planned yet.
    Backlog,
    Milestones,
    Order,
    Board,
    Documents,
    Figures,
    Sprint,
}

impl View {
    pub const TABS: [Self; 10] =
        [Self::You, Self::Agents, Self::Work, Self::Backlog, Self::Milestones, Self::Order, Self::Board, Self::Documents, Self::Figures, Self::Sprint];

    /// Whether people put its issues in order.
    pub fn is_ranked(self) -> bool {
        matches!(self, Self::Order | Self::Backlog)
    }
}

/// Where the person is. A key can mean something in one place and nothing in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    List,
    /// The same rows in columns.
    Board,
    Issue,
    /// The commands for what was decided.
    Commands,
    /// The list of all keys.
    Keys,
    /// A text is being written. What is not in the table goes into it.
    Write,
    /// The words of the search, in one line.
    Search,
    /// A field of a new issue that is written.
    New,
    /// A field of a new issue that is chosen.
    NewChoice,
    /// The open points of finished work.
    Points,
    /// One of several.
    Choose,
    /// Any of several.
    Check,
    /// Something that is stored at once.
    Sure,
    /// Why a key has nothing to ask here.
    Note,
}

/// What is planned about an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    Priority,
    Labels,
    Milestone,
    Sprint,
    Owner,
    Blockers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Accept,
    SendBack,
    Answer,
    Sort,
    Plan(Plan),
    Raise,
    Lower,
    Mark,
    Clear,
    New,
    NewMilestone,
    /// The issues of one milestone.
    Only,
    Copy,
    Document,
    Release,
    Filter,
    /// The same from a menu.
    Fields,
    Left,
    Right,
    /// The chosen cards, into the column before or the next one.
    MoveLeft,
    MoveRight,
    TakeBack,
    SendNow,
    Hold,
    /// What the list of the work is sectioned by.
    Sections,
    Fold,
    FoldAll,
    Commands,
    Confirm,
    Enter,
    NewLine,
    Close,
    View(View),
    NextView,
    PreviousView,
    /// Of a text: the next step of a new issue, or the rest of an option.
    Forward,
    Backward,
    Down,
    Up,
    PageDown,
    PageUp,
    First,
    Last,
    Open,
    NextLink,
    PreviousLink,
    Back,
    /// Title and description, here.
    Edit,
    /// Everything, in the editor of the person.
    Editor,
    Ask,
    Refresh,
    /// The list of the other projects.
    Projects,
    /// What holds for the whole project.
    Settings,
    Help,
    /// The mouse for this screen or for the terminal.
    Mouse,
    Suspend,
    Quit,
    /// At once, whatever has not been sent.
    Leave,
}

pub struct Binding {
    keys: &'static [(KeyCode, KeyModifiers)],
    pub at: &'static [Place],
    pub act: Act,
    /// How the key is written.
    pub sign: &'static str,
    pub words: &'static str,
    /// Also in the footer. The help has all of them.
    pub foot: bool,
}

const NONE: KeyModifiers = KeyModifiers::NONE;
const CONTROL: KeyModifiers = KeyModifiers::CONTROL;
const EVERYWHERE: &[Place] = &[Place::List, Place::Board, Place::Issue, Place::Commands];
/// Where a page can be turned.
const TURNS: &[Place] = &[Place::List, Place::Board, Place::Issue, Place::Commands, Place::Keys];
const ALL: &[Place] = &[
    Place::List,
    Place::Board,
    Place::Issue,
    Place::Commands,
    Place::Keys,
    Place::Write,
    Place::Search,
    Place::New,
    Place::NewChoice,
    Place::Points,
    Place::Choose,
    Place::Check,
    Place::Sure,
    Place::Note,
];
const PAGES: &[Place] = &[Place::List, Place::Board, Place::Issue];
const LISTS: &[Place] = &[Place::List, Place::Board];
const DIALOGS: &[Place] = &[Place::Keys, Place::Write, Place::Search, Place::New, Place::NewChoice, Place::Points, Place::Choose, Place::Check, Place::Note];
/// Every place with its title in the help.
pub const PLACES: [(Place, &str); 14] = [
    (Place::List, "In a list"),
    (Place::Board, "On the board, besides"),
    (Place::Issue, "On an opened page"),
    (Place::Write, "While you write"),
    (Place::Search, "While you search"),
    (Place::New, "In a new issue, or in a title and description"),
    (Place::NewChoice, "In its choices"),
    (Place::Points, "With open points"),
    (Place::Choose, "While you choose"),
    (Place::Check, "While you choose several"),
    (Place::Sure, "Before something is stored at once"),
    (Place::Note, "When a key has nothing to ask"),
    (Place::Commands, "Over the commands"),
    (Place::Keys, "In the list of all keys"),
];

macro_rules! key {
    ($at:expr, $act:expr, $sign:expr, $words:expr, $foot:expr, $($key:expr),+) => {
        Binding { keys: &[$($key),+], at: $at, act: $act, sign: $sign, words: $words, foot: $foot }
    };
}

pub const KEYS: &[Binding] = &[
    key!(PAGES, Act::Accept, "a", "accept", true, (KeyCode::Char('a'), NONE)),
    key!(PAGES, Act::SendBack, "b", "send back", true, (KeyCode::Char('b'), NONE)),
    key!(PAGES, Act::Answer, "r", "reply", true, (KeyCode::Char('r'), NONE)),
    key!(PAGES, Act::Ask, "Q", "ask a question", false, (KeyCode::Char('Q'), KeyModifiers::SHIFT), (KeyCode::Char('Q'), NONE)),
    key!(PAGES, Act::Sort, "s", "change state", true, (KeyCode::Char('s'), NONE)),
    key!(LISTS, Act::Mark, "Space", "choose several, the next key means all of them", false, (KeyCode::Char(' '), NONE)),
    key!(LISTS, Act::Clear, "Esc", "only the marked row again, or all without the search", false, (KeyCode::Esc, NONE)),
    key!(PAGES, Act::Plan(Plan::Priority), "p", "priority", true, (KeyCode::Char('p'), NONE)),
    key!(PAGES, Act::Plan(Plan::Milestone), "m", "milestone", true, (KeyCode::Char('m'), NONE)),
    key!(PAGES, Act::Plan(Plan::Labels), "l", "labels", true, (KeyCode::Char('l'), NONE)),
    key!(PAGES, Act::New, "n", "new issue", true, (KeyCode::Char('n'), NONE)),
    key!(PAGES, Act::NewMilestone, "N", "new milestone", true, (KeyCode::Char('N'), KeyModifiers::SHIFT), (KeyCode::Char('N'), NONE)),
    key!(PAGES, Act::Plan(Plan::Sprint), "t", "sprint", false, (KeyCode::Char('t'), NONE)),
    key!(PAGES, Act::Plan(Plan::Owner), "o", "who is to work on it", false, (KeyCode::Char('o'), NONE)),
    key!(PAGES, Act::Plan(Plan::Blockers), "w", "what it waits for", false, (KeyCode::Char('w'), NONE)),
    key!(
        LISTS,
        Act::Raise,
        "K",
        "up in the order, also of what is not planned",
        false,
        (KeyCode::Char('K'), KeyModifiers::SHIFT),
        (KeyCode::Char('K'), NONE),
        (KeyCode::Up, KeyModifiers::ALT)
    ),
    key!(
        LISTS,
        Act::Lower,
        "J",
        "down in it",
        false,
        (KeyCode::Char('J'), KeyModifiers::SHIFT),
        (KeyCode::Char('J'), NONE),
        (KeyCode::Down, KeyModifiers::ALT)
    ),
    key!(PAGES, Act::Copy, "y", "copy the command for an agent, its number or a link", false, (KeyCode::Char('y'), NONE)),
    key!(PAGES, Act::Document, "d", "propose its last answer as a decision", false, (KeyCode::Char('d'), NONE)),
    key!(PAGES, Act::Release, "x", "end the claim of somebody", false, (KeyCode::Char('x'), NONE)),
    key!(PAGES, Act::TakeBack, "u", "take back", true, (KeyCode::Char('u'), NONE)),
    key!(PAGES, Act::SendNow, "S", "store all decisions now", false, (KeyCode::Char('S'), KeyModifiers::SHIFT), (KeyCode::Char('S'), NONE)),
    key!(PAGES, Act::Hold, "H", "hold them until you store them", false, (KeyCode::Char('H'), KeyModifiers::SHIFT), (KeyCode::Char('H'), NONE)),
    key!(PAGES, Act::Commands, "c", "the same as commands", false, (KeyCode::Char('c'), NONE)),
    key!(&[Place::Write], Act::Enter, "Enter", "decide", true, (KeyCode::Enter, NONE)),
    // The last one is what terminals without an Alt key send for it.
    key!(&[Place::Write], Act::NewLine, "Alt-Enter", "new line", true, (KeyCode::Enter, KeyModifiers::ALT), (KeyCode::Char('j'), CONTROL)),
    key!(&[Place::New, Place::NewChoice], Act::Enter, "Enter", "store it", true, (KeyCode::Enter, NONE)),
    key!(&[Place::New], Act::Forward, "Tab", "next field", true, (KeyCode::Tab, NONE)),
    key!(&[Place::New], Act::Backward, "Shift-Tab", "field before", false, (KeyCode::BackTab, KeyModifiers::SHIFT), (KeyCode::BackTab, NONE)),
    key!(&[Place::New, Place::Write], Act::Down, "↓", "a line down, then the next field", false, (KeyCode::Down, NONE)),
    key!(&[Place::New, Place::Write], Act::Up, "↑", "a line up, then the field before", false, (KeyCode::Up, NONE)),
    key!(&[Place::NewChoice], Act::Forward, "Tab", "next field", true, (KeyCode::Tab, NONE)),
    key!(&[Place::NewChoice], Act::Backward, "Shift-Tab", "field before", false, (KeyCode::BackTab, KeyModifiers::SHIFT), (KeyCode::BackTab, NONE)),
    key!(&[Place::NewChoice], Act::Down, "↓", "next, letters search", true, (KeyCode::Down, NONE)),
    key!(&[Place::NewChoice], Act::Up, "↑", "previous", false, (KeyCode::Up, NONE)),
    key!(&[Place::NewChoice], Act::Confirm, "Space", "take it, or yes and no for labels", false, (KeyCode::Char(' '), NONE)),
    key!(&[Place::Search], Act::Enter, "Enter", "search", true, (KeyCode::Enter, NONE)),
    key!(&[Place::Search], Act::Forward, "Tab", "complete an option or a name", true, (KeyCode::Tab, NONE)),
    key!(&[Place::Points], Act::Confirm, "Space", "I have checked it", true, (KeyCode::Char(' '), NONE)),
    key!(&[Place::Points], Act::Enter, "Enter", "accept", true, (KeyCode::Enter, NONE)),
    key!(&[Place::Keys], Act::Enter, "Enter", "run it, letters search", true, (KeyCode::Enter, NONE)),
    key!(&[Place::Choose], Act::Enter, "Enter", "choose, letters search", true, (KeyCode::Enter, NONE)),
    key!(&[Place::Check], Act::Confirm, "Space", "tick, letters search", true, (KeyCode::Char(' '), NONE)),
    key!(&[Place::Check], Act::Enter, "Enter", "decide", true, (KeyCode::Enter, NONE)),
    key!(&[Place::Sure], Act::Enter, "Enter y", "yes", true, (KeyCode::Enter, NONE), (KeyCode::Char('y'), NONE)),
    key!(&[Place::Sure], Act::Close, "Esc n", "no", true, (KeyCode::Esc, NONE), (KeyCode::Char('n'), NONE), (KeyCode::Char('c'), CONTROL)),
    key!(&[Place::Choose, Place::Check, Place::Keys], Act::Down, "↓ Tab", "next", false, (KeyCode::Down, NONE), (KeyCode::Tab, NONE)),
    key!(
        &[Place::Choose, Place::Check, Place::Keys],
        Act::Up,
        "↑ Shift-Tab",
        "previous",
        false,
        (KeyCode::Up, NONE),
        (KeyCode::BackTab, KeyModifiers::SHIFT),
        (KeyCode::BackTab, NONE)
    ),
    key!(&[Place::Points], Act::Down, "↓ j Tab", "next", false, (KeyCode::Down, NONE), (KeyCode::Char('j'), NONE), (KeyCode::Tab, NONE)),
    key!(
        &[Place::Points],
        Act::Up,
        "↑ k Shift-Tab",
        "previous",
        false,
        (KeyCode::Up, NONE),
        (KeyCode::Char('k'), NONE),
        (KeyCode::BackTab, KeyModifiers::SHIFT),
        (KeyCode::BackTab, NONE)
    ),
    key!(DIALOGS, Act::Close, "Esc", "close", true, (KeyCode::Esc, NONE), (KeyCode::Char('c'), CONTROL)),
    // After the key that closes it, because a small window has room for three.
    key!(&[Place::New], Act::NewLine, "Alt-Enter", "new line", true, (KeyCode::Enter, KeyModifiers::ALT), (KeyCode::Char('j'), CONTROL)),
    key!(&[Place::Note], Act::Close, "Enter", "close", false, (KeyCode::Enter, NONE)),
    key!(&[Place::List], Act::Open, "Enter", "open", true, (KeyCode::Enter, NONE)),
    key!(&[Place::List], Act::Left, "←", "fold", true, (KeyCode::Left, NONE)),
    key!(&[Place::List], Act::Right, "→", "unfold, or open", false, (KeyCode::Right, NONE)),
    key!(&[Place::Board], Act::Open, "Enter", "open", true, (KeyCode::Enter, NONE)),
    key!(&[Place::Board], Act::Left, "←", "the column before", true, (KeyCode::Left, NONE)),
    key!(&[Place::Board], Act::Right, "→", "the next column", true, (KeyCode::Right, NONE)),
    // Not every terminal tells an arrow with Shift from one without.
    key!(
        &[Place::Board],
        Act::MoveRight,
        "Shift-→ >",
        "move it there",
        true,
        (KeyCode::Right, KeyModifiers::SHIFT),
        (KeyCode::Char('>'), NONE),
        (KeyCode::Char('>'), KeyModifiers::SHIFT)
    ),
    key!(
        &[Place::Board],
        Act::MoveLeft,
        "Shift-← <",
        "move it back",
        false,
        (KeyCode::Left, KeyModifiers::SHIFT),
        (KeyCode::Char('<'), NONE),
        (KeyCode::Char('<'), KeyModifiers::SHIFT)
    ),
    key!(&[Place::Issue], Act::Back, "Esc", "back", true, (KeyCode::Esc, NONE), (KeyCode::Left, NONE), (KeyCode::Backspace, NONE)),
    key!(&[Place::Commands], Act::Back, "Esc", "close", true, (KeyCode::Esc, NONE), (KeyCode::Char('q'), NONE)),
    // It opens the list, so people press it again to close it. No key and no word is searched with it.
    key!(&[Place::Keys], Act::Close, "?", "close", false, (KeyCode::Char('?'), NONE), (KeyCode::Char('?'), KeyModifiers::SHIFT)),
    key!(&[Place::Issue], Act::NextLink, "Tab", "next link", true, (KeyCode::Tab, NONE)),
    key!(
        &[Place::Issue],
        Act::PreviousLink,
        "Shift-Tab",
        "previous issue named here",
        false,
        (KeyCode::BackTab, KeyModifiers::SHIFT),
        (KeyCode::BackTab, NONE)
    ),
    key!(&[Place::Issue], Act::Open, "Enter", "open it", true, (KeyCode::Enter, NONE)),
    key!(LISTS, Act::Down, "↓ j", "next", false, (KeyCode::Down, NONE), (KeyCode::Char('j'), NONE)),
    key!(LISTS, Act::Up, "↑ k", "previous", false, (KeyCode::Up, NONE), (KeyCode::Char('k'), NONE)),
    key!(&[Place::Issue, Place::Commands], Act::Down, "↓ j", "scroll down", false, (KeyCode::Down, NONE), (KeyCode::Char('j'), NONE)),
    key!(&[Place::Issue, Place::Commands], Act::Up, "↑ k", "scroll up", false, (KeyCode::Up, NONE), (KeyCode::Char('k'), NONE)),
    key!(TURNS, Act::PageDown, "PgDn Ctrl-D", "a page down", false, (KeyCode::PageDown, NONE), (KeyCode::Char('d'), CONTROL)),
    key!(TURNS, Act::PageUp, "PgUp Ctrl-U", "a page up", false, (KeyCode::PageUp, NONE), (KeyCode::Char('u'), CONTROL)),
    key!(EVERYWHERE, Act::First, "Home", "to the beginning", false, (KeyCode::Home, NONE)),
    key!(EVERYWHERE, Act::Last, "End", "to the end", false, (KeyCode::End, NONE)),
    // Not on an opened page, where Tab goes through the issues that are named, as through the links of a website.
    key!(LISTS, Act::NextView, "Tab", "next view", true, (KeyCode::Tab, NONE)),
    key!(LISTS, Act::PreviousView, "Shift-Tab", "the view before", false, (KeyCode::BackTab, KeyModifiers::SHIFT), (KeyCode::BackTab, NONE)),
    key!(PAGES, Act::View(View::You), "1", "what waits for you", false, (KeyCode::Char('1'), NONE)),
    key!(PAGES, Act::View(View::Agents), "2", "who works on what", false, (KeyCode::Char('2'), NONE)),
    key!(PAGES, Act::View(View::Work), "3", "what is planned and worked on, by state", false, (KeyCode::Char('3'), NONE)),
    key!(PAGES, Act::View(View::Backlog), "4", "what nobody has planned yet, to put it in order and plan it", false, (KeyCode::Char('4'), NONE)),
    key!(PAGES, Act::View(View::Milestones), "5", "the milestones with their issues", false, (KeyCode::Char('5'), NONE)),
    key!(PAGES, Act::View(View::Order), "6", "what agents take next, to put it in order", false, (KeyCode::Char('6'), NONE)),
    key!(PAGES, Act::View(View::Board), "7", "the work in columns", false, (KeyCode::Char('7'), NONE)),
    key!(PAGES, Act::View(View::Documents), "8", "decisions and documents, to read and decide them", false, (KeyCode::Char('8'), NONE)),
    key!(PAGES, Act::View(View::Figures), "9", "how the project develops, in figures", false, (KeyCode::Char('9'), NONE)),
    key!(PAGES, Act::View(View::Sprint), "0", "the sprints, if there are any", false, (KeyCode::Char('0'), NONE)),
    // Not in the footer, because the line above it names it.
    key!(PAGES, Act::Filter, "/", "search", false, (KeyCode::Char('/'), NONE), (KeyCode::Char('/'), KeyModifiers::SHIFT)),
    key!(PAGES, Act::Fields, "f", "choose what to show", true, (KeyCode::Char('f'), NONE)),
    key!(LISTS, Act::Sections, "g", "list the work by milestone, label, assignee or parent", false, (KeyCode::Char('g'), NONE)),
    key!(LISTS, Act::Fold, "z", "fold this section, or open it", false, (KeyCode::Char('z'), NONE)),
    key!(LISTS, Act::FoldAll, "Z", "fold all sections, or open them", false, (KeyCode::Char('Z'), KeyModifiers::SHIFT), (KeyCode::Char('Z'), NONE)),
    key!(PAGES, Act::Only, "v", "view only its milestone", true, (KeyCode::Char('v'), NONE)),
    key!(PAGES, Act::Edit, "e", "edit its text", true, (KeyCode::Char('e'), NONE)),
    key!(PAGES, Act::Editor, "E", "edit the whole issue", false, (KeyCode::Char('E'), KeyModifiers::SHIFT), (KeyCode::Char('E'), NONE)),
    key!(PAGES, Act::Refresh, "R", "refresh", false, (KeyCode::Char('R'), KeyModifiers::SHIFT), (KeyCode::Char('R'), NONE)),
    key!(PAGES, Act::Projects, "P", "open another project of this computer", false, (KeyCode::Char('P'), KeyModifiers::SHIFT), (KeyCode::Char('P'), NONE)),
    key!(PAGES, Act::Settings, ",", "settings: states, labels, points, members and rules", false, (KeyCode::Char(','), NONE)),
    key!(PAGES, Act::Mouse, "M", "the mouse selects text, or works here again", false, (KeyCode::Char('M'), KeyModifiers::SHIFT), (KeyCode::Char('M'), NONE)),
    key!(PAGES, Act::Help, "?", "all keys", true, (KeyCode::Char('?'), NONE), (KeyCode::Char('?'), KeyModifiers::SHIFT)),
    key!(ALL, Act::Suspend, "Ctrl-Z", "pause, fg brings it back", false, (KeyCode::Char('z'), CONTROL)),
    key!(EVERYWHERE, Act::Leave, "Ctrl-C", "quit at once, what is not stored stays here", false, (KeyCode::Char('c'), CONTROL)),
    key!(PAGES, Act::Quit, "q", "quit", true, (KeyCode::Char('q'), NONE)),
];

impl Act {
    /// Whether it opens a box that letters go into. If it cannot, whoever types on must not press other keys with that (UI-26).
    pub fn asks(self) -> bool {
        matches!(
            self,
            Self::Answer
                | Self::SendBack
                | Self::Sort
                | Self::Plan(_)
                | Self::Document
                | Self::New
                | Self::NewMilestone
                | Self::Filter
                | Self::Fields
                | Self::Settings
        )
    }
}

/// What this key does here.
pub fn act(place: Place, key: KeyEvent) -> Option<Act> {
    KEYS.iter().find(|binding| binding.at.contains(&place) && binding.keys.contains(&(key.code, key.modifiers))).map(|binding| binding.act)
}

/// The key for this, as if it was pressed in this place.
pub fn event(place: Place, act: Act) -> Option<KeyEvent> {
    KEYS.iter().find(|binding| binding.act == act && binding.at.contains(&place)).and_then(|binding| binding.events().next())
}

/// How the key for this is written, so that a message cannot name another one.
pub fn sign(act: Act) -> &'static str {
    KEYS.iter().find(|binding| binding.act == act).map_or("", |binding| binding.sign)
}

pub fn at(place: Place) -> impl Iterator<Item = &'static Binding> {
    KEYS.iter().filter(move |binding| binding.at.contains(&place))
}

impl Binding {
    pub fn events(&self) -> impl Iterator<Item = KeyEvent> {
        self.keys.iter().map(|(code, modifiers)| KeyEvent::new(*code, *modifiers))
    }
}
