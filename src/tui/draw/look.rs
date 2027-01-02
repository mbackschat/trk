//! What colors and signs mean, the frames around what belongs together, and how the project stands.
//!
//! Each color has one meaning on every tab (UI-41). Cyan is where something happens: the keys, and what somebody works on. Blue can be taken,
//! yellow waits for a person, green is done, red is urgent or late, and magenta says where an issue belongs. What can wait is dim. Without a
//! choice they are the 16 of the terminal, so its own theme makes them readable on its background, except for the blue, and a sign or word says
//! the same without them.
use super::lists::SMALL;
use crate::{
    rules::{Action, Actor, Category, Issue, Obstacle, Reason, Tracker},
    tui::{
        app::{App, Sections, Shown, Spot},
        keys::View,
        page,
    },
    work::Row,
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear},
};

/// The one color that is not of the terminal: its blue and light blue have a contrast of 2.4 to 1 on black in the Terminal of macOS, and this one
/// 5.9 on black and 3.6 on white (2027-01-02).
const READY: Color = Color::Indexed(33);

/// The colors that a person can choose. They write on the background of the terminal and never change it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Terminal,
    Dark,
    Light,
    /// Only bold, dim and reversed are left, and every sign.
    None,
}

/// The colors of one background, from the 256 that are the same in every terminal: where something happens, what can be taken, what waits for a
/// person, done, urgent, where it belongs and what can wait. UI-57 measures each of them.
const DARK: [u8; 7] = [80, 111, 221, 114, 210, 183, 248];
const LIGHT: [u8; 7] = [23, 25, 94, 22, 124, 90, 240];

/// Who has to do something next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Idea,
    /// Planned, but something else comes first.
    Held,
    Ready,
    Worked,
    Person,
    Done,
    Dropped,
}

impl Theme {
    pub const ALL: [Self; 4] = [Self::Terminal, Self::Dark, Self::Light, Self::None];

    /// As in the settings of a person.
    pub fn name(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::None => "none",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.name() == name)
    }

    fn colored(self, color: Color) -> Style {
        let fixed = |colors: [u8; 7]| {
            let at = [Color::Cyan, READY, Color::Yellow, Color::Green, Color::Red, Color::Magenta, Color::DarkGray].iter().position(|one| *one == color);
            at.map_or(color, |at| Color::Indexed(colors[at]))
        };
        match self {
            Self::Terminal => Style::new().fg(color),
            Self::Dark => Style::new().fg(fixed(DARK)),
            Self::Light => Style::new().fg(fixed(LIGHT)),
            Self::None => Style::new(),
        }
    }
    /// How dim a terminal makes a text is its own matter, and some make it unreadable.
    pub fn dimmed(self, style: Style) -> Style {
        if matches!(self, Self::Dark | Self::Light) { style.patch(self.colored(Color::DarkGray)) } else { style.add_modifier(Modifier::DIM) }
    }
    pub fn title(self) -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }
    pub fn accent(self) -> Style {
        self.colored(Color::Cyan)
    }
    /// Also the keys.
    pub fn heading(self) -> Style {
        self.accent().add_modifier(Modifier::BOLD)
    }
    pub fn quiet(self) -> Style {
        self.dimmed(Style::new())
    }
    pub fn alarm(self) -> Style {
        self.urgent().add_modifier(Modifier::BOLD)
    }
    pub fn urgent(self) -> Style {
        self.colored(Color::Red)
    }
    pub fn good(self) -> Style {
        self.colored(Color::Green)
    }
    /// Labels, milestones and projects.
    pub fn place(self) -> Style {
        self.colored(Color::Magenta)
    }
    pub fn chosen(self) -> Style {
        Style::new().add_modifier(Modifier::REVERSED)
    }
    pub fn tab(self) -> Style {
        self.heading().add_modifier(Modifier::REVERSED)
    }
    pub fn stage(self, stage: Stage) -> Style {
        match stage {
            Stage::Idea | Stage::Held | Stage::Dropped => self.quiet(),
            Stage::Ready => self.colored(READY),
            Stage::Worked => self.accent(),
            Stage::Person => self.colored(Color::Yellow),
            Stage::Done => self.good(),
        }
    }
    pub fn priority(self, priority: u8) -> Style {
        match priority {
            1 => self.alarm(),
            2 => self.urgent(),
            _ => self.quiet(),
        }
    }
}

impl Stage {
    pub fn of_state(tracker: &Tracker, key: &str) -> Self {
        let Some(state) = tracker.state(key) else { return Self::Person };
        match state.category {
            Category::Completed => Self::Done,
            Category::Canceled | Category::Duplicate => Self::Dropped,
            _ if state.actor == Actor::Person => Self::Person,
            Category::Backlog => Self::Idea,
            Category::Started => Self::Worked,
            Category::Unstarted => Self::Ready,
        }
    }

    /// As far as the issue alone says it.
    pub fn of(tracker: &Tracker, issue: &Issue) -> Self {
        Self::of_state(tracker, &issue.state)
    }

    pub fn of_row(tracker: &Tracker, row: &Row) -> Self {
        let stage = Self::of(tracker, &row.issue);
        match row.can.get(&Action::Claim) {
            _ if matches!(stage, Self::Done | Self::Dropped) => stage,
            Some(Err(Reason::Obstacle(Obstacle::Question(_)))) => Self::Person,
            Some(Ok(())) => Self::Ready,
            _ if stage == Self::Ready => Self::Held,
            _ => stage,
        }
    }

    pub fn sign(self) -> &'static str {
        match self {
            Self::Idea => "·",
            Self::Held => "◌",
            Self::Ready => "○",
            Self::Worked => "◐",
            Self::Person => "◆",
            Self::Done => "✔",
            Self::Dropped => "✘",
        }
    }
}

/// How much is done, as a sign that is read without counting.
pub fn pie(done: usize, all: usize) -> char {
    match (done * 4).checked_div(all) {
        _ if done == 0 => '○',
        Some(0 | 1) => '◔',
        Some(2) => '◑',
        Some(3) => '◕',
        _ => '●',
    }
}

pub(super) fn bar(done: usize, all: usize, cells: usize, theme: Theme) -> [Span<'static>; 2] {
    let full = (done * cells).checked_div(all).unwrap_or_default();
    [Span::styled("█".repeat(full), theme.good()), Span::styled("░".repeat(cells - full), theme.quiet())]
}

/// A frame with a title, and the place inside. Without room at the sides only the rule above it, which every narrow window has anyway.
/// The one that has the keys is in the color of the keys. Without colors its lines are thick.
pub(super) fn pane(frame: &mut Frame, theme: Theme, area: Rect, title: Vec<Span<'static>>, active: bool, boxed: bool) -> Rect {
    let style = if active { theme.accent() } else { theme.quiet() };
    let thick = active && theme == Theme::None && boxed;
    let mut block = Block::new()
        .borders(if boxed { Borders::ALL } else { Borders::TOP })
        .border_type(if thick { BorderType::Thick } else { BorderType::Rounded })
        .border_style(style);
    if !title.is_empty() {
        // Beside it stands whether there is more, in a column of the board only as an arrow.
        let beside = if area.width < SMALL { 8 } else { 16 };
        let mut title = page::cut(title, usize::from(area.width).saturating_sub(beside).max(6));
        // Dim like its frame, so that there is one place that stands out.
        if !active {
            title.iter_mut().for_each(|span| span.style = theme.dimmed(span.style));
        }
        title.insert(0, Span::styled(if thick { "━ " } else { "─ " }, style));
        title.push(Span::raw(" "));
        block = block.title(Line::from(title));
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Where an opened issue stands over what fills the whole width. The names of the columns and the edges of the rest stay in sight, so that it is
/// clear where somebody is. Its last lines are left to a question, if there is one.
pub(super) fn over(area: Rect, question: u16) -> Rect {
    /// Wider lines are hard to read.
    const MOST: u16 = 104;
    let (width, air) = ((area.width - 8).min(MOST), if area.height >= 20 { 2 } else { 0 });
    let height = (area.height - air).saturating_sub(air / 2 + question).max(3).min(area.height - air);
    Rect { x: area.x + (area.width - width) / 2, y: area.y + air, width, height }
}

/// Makes room for a box, with an empty edge around it. Without that its frame runs into the words behind it, and the box is overlooked.
pub(super) fn clear(frame: &mut Frame, area: Rect, within: Rect) {
    frame.render_widget(Clear, area.outer(Margin::new(1, 1)).intersection(within));
}

/// A text needs air beside the lines of its frame.
pub(super) fn padded(area: Rect, boxed: bool) -> Rect {
    if boxed { area.inner(Margin::new(1, 0)) } else { area }
}

pub(super) fn title(app: &App, theme: Theme) -> Vec<Span<'static>> {
    let words = match app.view {
        View::You => "For you",
        View::Agents => "Being worked on",
        View::Work => "Work",
        View::Board => "Board",
        View::Backlog => "Not planned yet",
        View::Documents => "Decisions and documents",
        View::Milestones => "What comes next",
        View::Figures => "Stats",
        View::Order => "What agents take next",
        View::Sprint => "By sprint",
        View::Settings => "Settings",
    };
    let section = Some(app.by).filter(|section| app.view == View::Work && *section != Sections::State);
    let by = section.map(|section| format!(" by {}", section.name().to_lowercase())).unwrap_or_default();
    vec![Span::styled(format!("{words}{by}"), theme.heading())]
}

/// Where a number stands, and what it counts.
type Place = (u16, u16, Spot);

/// The whole project in one line. What matters least to the person goes first where there is no room.
pub(super) fn pulse(shown: &Shown, theme: Theme, width: usize) -> (Line<'static>, Vec<Place>) {
    const MILESTONE: usize = 16;
    let (tracker, count) = (&shown.tracker, |view: View| shown.count(view).1);
    let is_done = |key: &str| Stage::of_state(tracker, key) == Stage::Done;
    let done = shown.issues.iter().filter(|issue| is_done(&issue.state)).count();
    // What was dropped was not work.
    let all = done + shown.issues.iter().filter(|issue| issue.open).count();
    let ready = shown.work.sections.iter().flat_map(|section| &section.rows).filter(|row| Stage::of_row(tracker, row) == Stage::Ready).count();
    let cells = if width >= 130 {
        24
    } else if width >= 76 {
        12
    } else {
        6
    };
    let mut spans = vec![Span::raw(" ")];
    spans.extend(bar(done, all, cells, theme));
    spans.push(Span::styled(format!(" {done}/{all}"), theme.title()));
    spans.push(Span::raw(" done"));
    let wide = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
    let names = tracker.states.iter().filter(|state| is_done(&state.key)).map(|state| tracker.state_name(&state.key).to_owned()).collect::<Vec<_>>();
    let mut places = vec![(1, wide(&spans) as u16 - 1, Spot::Finds(crate::tui::with("", &["--state"], &names)))];
    for (count, stage, words, spot) in [
        (count(View::You), Stage::Person, if count(View::You) == 1 { "waits for you" } else { "wait for you" }, Spot::Tab(View::You)),
        (count(View::Agents), Stage::Worked, "in progress", Spot::Tab(View::Agents)),
        (ready, Stage::Ready, "ready", Spot::Finds("--ready".into())),
    ] {
        let style = if count == 0 { theme.quiet() } else { theme.stage(stage) };
        let part = [
            Span::styled(format!("   {} ", stage.sign()), style),
            Span::styled(count.to_string(), style.add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {words}"), style),
        ];
        if wide(&spans) + wide(&part) > width {
            return (Line::from(spans), places);
        }
        places.push((wide(&spans) as u16 + 3, wide(&part) as u16 - 3, spot));
        spans.extend(part);
    }
    let room = width.saturating_sub(wide(&spans) + 3);
    let open = || shown.milestones.iter().filter(|progress| progress.milestone.closed.is_none());
    // One whose issues are all done says nothing about what comes next.
    let next = open().find(|progress| !progress.open.is_empty());
    if let Some(next) = next.filter(|_| room >= MILESTONE) {
        let due = super::due(shown, next).map(|due| format!(" · {due}")).unwrap_or_default();
        let counted = format!(" {}/{}{due}", next.done, next.all);
        let words = format!("{}  {}", next.milestone.name(), page::clean(&next.milestone.title));
        let title = page::fit(&words, room.saturating_sub(Span::raw(counted.as_str()).width()).max(next.milestone.name().len() + 1));
        let part = page::cut(vec![Span::raw("   "), Span::styled(title, theme.place()), Span::raw(counted)], room + 3);
        places.push((wide(&spans) as u16 + 3, wide(&part) as u16 - 3, Spot::Goal(next.milestone.number)));
        spans.extend(part);
    }
    (Line::from(spans), places)
}
