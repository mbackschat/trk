//! The mouse. Everything that is drawn says what it is, and a click or the wheel does what the key for it does, by the same rules (UI-42).
use super::{App, Bar, Effect, Field, Item, Opened, Part, Scrolls, order::Move, said::Said};
use crate::tui::{
    decide::{Dialog, Means, Pick, Ticks},
    keys::{self, Act, View},
};
use crate::work::By;
use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

/// What stands at a place of the screen. What is drawn later lies above what was drawn before.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Tab(View),
    /// The same as its key.
    Key(Act),
    Menu(Field),
    /// The list, for the wheel.
    List,
    /// A row, by its place among all.
    Row(usize),
    /// A column of the board: its first row, how many it has and its state. None is what was closed.
    Column(usize, usize, Option<String>),
    /// The issue or milestone beside or over the list.
    Page,
    /// An issue that it names.
    Link(usize),
    /// The name of a section, which folds and opens it.
    Fold(By),
    /// The sign before the parent in this row, which folds and opens its parts.
    Family(usize),
    /// The words of a search, or a milestone: what a number in the line of the project counts.
    Finds(String),
    Goal(u64),
    /// Everything around a box.
    Behind,
    Inside,
    /// The line in which a bar stands.
    Bar(Bar),
    Choice(usize),
    Point(usize),
    Part(Part),
    /// A row of a text that is written: its first and last letter.
    Letters(usize, usize),
}

/// A row that the button is held on.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Held {
    row: usize,
    /// What stands there, because the list can change meanwhile.
    item: Option<(Item, usize)>,
    /// It was the chosen one already, so letting go opens it.
    again: bool,
}

impl App {
    /// Says what was just drawn there.
    pub fn spot(&self, place: Rect, spot: Spot) {
        if place.area() > 0 {
            self.spots.borrow_mut().push((place, spot));
        }
    }

    pub fn no_spots(&self) {
        self.spots.borrow_mut().clear();
    }

    /// From the top one to those below it.
    fn at(&self, at: Position) -> Vec<(Rect, Spot)> {
        self.spots.borrow().iter().rev().filter(|(place, _)| place.contains(at)).cloned().collect()
    }

    /// Where the bar of this stands now.
    pub(super) fn bar(&self, scrolls: Scrolls) -> Option<(Rect, Bar)> {
        self.spots.borrow().iter().rev().find_map(|(place, spot)| match spot {
            Spot::Bar(bar) if bar.scrolls == scrolls => Some((*place, bar.clone())),
            _ => None,
        })
    }

    /// What is under the pointer and can be clicked, if that is worth a sign. A row shows it well enough when it is chosen.
    pub fn pointed_at(&self) -> Option<Rect> {
        let (place, spot) = self.at(self.pointer?).into_iter().next()?;
        let speaks = matches!(
            spot,
            Spot::Tab(_)
                | Spot::Key(_)
                | Spot::Menu(_)
                | Spot::Link(_)
                | Spot::Fold(_)
                | Spot::Family(_)
                | Spot::Finds(_)
                | Spot::Goal(_)
                | Spot::Choice(_)
                | Spot::Point(_)
                | Spot::Part(_)
        );
        speaks.then_some(place)
    }

    /// Whether anything looks or works differently after this. A pointer that only crosses the window must not draw it a hundred times.
    pub fn feels(&mut self, event: MouseEvent) -> bool {
        let before = self.pointed_at();
        self.pointer = Some(Position::new(event.column, event.row));
        match event.kind {
            MouseEventKind::Moved => before != self.pointed_at(),
            MouseEventKind::Drag(MouseButton::Left) => self.held.is_some() || self.pulled.is_some(),
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left) => true,
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => true,
            _ => false,
        }
    }

    pub(super) fn mouse(&mut self, event: MouseEvent) -> Vec<Effect> {
        let at = Position::new(event.column, event.row);
        self.pointer = Some(at);
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => self.click(at, event.modifiers),
            MouseEventKind::Drag(MouseButton::Left) if self.pulled.is_some() => self.pull_to(at),
            MouseEventKind::Drag(MouseButton::Left) => {
                if self.held.is_some() {
                    (self.message, self.landing) = match self.over_row(at) {
                        Some((place, Ok((.., words)))) => (Some(Said::told(words)), Some(place)),
                        Some((_, Err(why))) => (Some(Said::no(why)), None),
                        None => (self.over_column(at).map(|(words, _)| Said::told(words)), None),
                    };
                }
                Vec::new()
            }
            MouseEventKind::Up(MouseButton::Left) => self.let_go(at),
            MouseEventKind::ScrollUp => self.wheel(at, -1),
            MouseEventKind::ScrollDown => self.wheel(at, 1),
            _ => Vec::new(),
        }
    }

    /// As if the key for it was pressed here, with everything that belongs to that.
    pub(super) fn press(&mut self, act: Act) -> Vec<Effect> {
        match keys::event(self.place(), act) {
            Some(key) => self.update(super::Message::Key(key)),
            None => Vec::new(),
        }
    }

    /// What a click means is seen, so nothing of the last key is waited for.
    fn begun(&mut self) {
        (self.message, self.arrived, self.gone, self.leaving) = (None, None, None, None);
        (self.unused, self.due, self.left, self.trying) = (false, None, None, None);
        (self.replaces, self.landing, self.pulled) = (false, None, None);
    }

    fn click(&mut self, at: Position, with: KeyModifiers) -> Vec<Effect> {
        let Some((place, spot)) = self.at(at).into_iter().next() else { return Vec::new() };
        if !matches!(spot, Spot::Key(_) | Spot::Tab(_)) {
            self.begun();
        }
        match spot {
            Spot::Tab(view) => return self.press(Act::View(view)),
            Spot::Key(act) => return self.press(act),
            Spot::Menu(field) => {
                self.opened.clear();
                return self.values(field);
            }
            Spot::Row(row) => {
                let again = self.opened.is_empty() && self.row() == row;
                self.opened.clear();
                let effects = self.choose_row(row);
                // Ctrl, or Alt where a terminal keeps that for itself, adds it to the selected ones.
                if with.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
                    self.mark_here();
                } else {
                    self.held = Some(Held { row, item: self.items().get(row).copied(), again });
                }
                return effects;
            }
            Spot::Link(link) => {
                if let Some(number) = self.links().get(link).copied() {
                    return self.open_page(number);
                }
            }
            Spot::Fold(by) => return self.fold(&by),
            Spot::Family(row) => {
                self.opened.clear();
                let effects = self.choose_row(row);
                return if let Some(number) = self.parent_here() { self.fold_family(number) } else { effects };
            }
            Spot::Finds(filter) => return self.show_found(filter),
            Spot::Goal(number) => return self.show_milestone(number),
            Spot::Behind => return self.leave_box(),
            Spot::Bar(bar) => return self.pull(at, place, &bar),
            Spot::Choice(row) => return self.take_choice(row),
            Spot::Point(place) => {
                if let Some(Dialog::Points { own, row, .. }) = &mut self.dialog
                    && let Some((.., checked)) = own.get_mut(place)
                {
                    (*checked, *row) = (!*checked, place);
                }
            }
            Spot::Part(part) => return self.step_to(part),
            Spot::Letters(from, to) => {
                if let Some(Dialog::Write { input, .. }) = &mut self.dialog {
                    let cursor = (from + usize::from(at.x - place.x)).min(to);
                    *input = std::mem::take(input).with_cursor(cursor);
                }
            }
            Spot::Column(from, count, _) if count > 0 && !(from..from + count).contains(&self.row()) => return self.choose_row(from),
            Spot::List | Spot::Column(..) | Spot::Page | Spot::Inside => {}
        }
        Vec::new()
    }

    pub(super) fn choose_row(&mut self, row: usize) -> Vec<Effect> {
        let items = self.items();
        let Some(item) = items.get(row) else { return Vec::new() };
        self.chosen[self.view as usize] = Some(*item);
        self.by_mouse = true;
        self.look()
    }

    fn open_page(&mut self, number: u64) -> Vec<Effect> {
        self.opened.push(Opened::of(Item::Issue(number)));
        self.look()
    }

    fn take_choice(&mut self, place: usize) -> Vec<Effect> {
        let in_form = self.part().is_some();
        match &mut self.dialog {
            Some(Dialog::Choose { row, .. } | Dialog::Keys { row, .. }) => {
                *row = place;
                if in_form { Vec::new() } else { self.press(Act::Enter) }
            }
            Some(Dialog::Check { row, .. }) => {
                *row = place;
                self.toggle();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// A click beside a box closes it. Ticks of the search are taken then, as in every menu of a window, because nothing is stored by that.
    fn leave_box(&mut self) -> Vec<Effect> {
        match &self.dialog {
            _ if self.over.is_some() => return self.press(Act::Back),
            // Beside the window with an opened issue. All that was opened there is closed.
            None => {
                self.opened.clear();
                return self.look();
            }
            Some(Dialog::Check { what: Ticks::Shown(_), checks, .. }) if checks.iter().any(|check| check.touched) => return self.press(Act::Enter),
            Some(Dialog::Check { what: Ticks::Shown(_), .. } | Dialog::Choose { what: Pick::Value(_), .. }) => self.dialog = None,
            _ => return self.press(Act::Close),
        }
        Vec::new()
    }

    /// The column under a held card, if it is another one, in words.
    fn over_column(&self, at: Position) -> Option<(String, Option<String>)> {
        let held = self.held.as_ref().filter(|_| self.view == View::Board && self.dialog.is_none())?;
        let (_, Spot::Column(from, count, state)) = self.at(at).into_iter().find(|(_, spot)| matches!(spot, Spot::Column(..)))? else { return None };
        if (from..from + count).contains(&held.row) {
            return None;
        }
        let tracker = &self.shown.as_ref()?.tracker;
        let (Item::Issue(number), _) = held.item? else { return None };
        let goal = state.as_ref().map_or("Done", |key| tracker.state_name(key));
        Some((format!("let go: {} → {goal}", tracker.name(number)), state))
    }

    /// The row under a held issue of the order, if it is another one, and what letting go would do there. From above it goes after that one, and
    /// from below before it, so that it can reach both ends.
    #[allow(clippy::type_complexity)]
    fn over_row(&self, at: Position) -> Option<((usize, bool), Result<(Vec<u64>, Move, String), String>)> {
        let held = self.held.as_ref().filter(|_| self.view.is_ranked() && self.dialog.is_none())?;
        let (_, Spot::Row(row)) = self.at(at).into_iter().find(|(_, spot)| matches!(spot, Spot::Row(_)))? else { return None };
        let items = self.items();
        let from = items.iter().position(|item| Some(*item) == held.item)?;
        let (Item::Issue(own), (Item::Issue(target), _)) = (held.item?.0, items.get(row).copied()?) else { return None };
        (row != from).then(|| ((row, row > from), self.would_stand(own, target, row > from)))
    }

    fn let_go(&mut self, at: Position) -> Vec<Effect> {
        let (column, place) = (self.over_column(at), self.over_row(at));
        (self.landing, self.pulled) = (None, None);
        let Some(held) = self.held.take() else { return Vec::new() };
        match place {
            Some((_, Ok((numbers, to, _)))) => {
                self.message = None;
                return self.put(numbers, to);
            }
            Some((_, Err(why))) => {
                self.message = Some(Said::no(why));
                return Vec::new();
            }
            None => {}
        }
        if let Some((_, state)) = column {
            self.message = None;
            return self.drop_on(state);
        }
        let here = self.at(at).into_iter().next().is_some_and(|(_, spot)| spot == Spot::Row(held.row));
        if here && held.again && self.dialog.is_none() { self.press(Act::Open) } else { Vec::new() }
    }

    /// Another state by the same rules, and with the same questions, as with the keys.
    fn drop_on(&mut self, state: Option<String>) -> Vec<Effect> {
        let Some(state) = state else { return self.press(Act::Accept) };
        let mut effects = self.press(Act::Sort);
        let Some(Dialog::Choose { what: Pick::State, choices, row, .. }) = &mut self.dialog else { return effects };
        match choices.iter().position(|choice| matches!(&choice.means, Means::State(key) if *key == state)) {
            Some(place) => {
                *row = place;
                effects.extend(self.press(Act::Enter));
            }
            None => {
                self.dialog = None;
                let name = self.shown.as_ref().map(|shown| shown.tracker.state_name(&state).to_owned()).unwrap_or_default();
                self.message = Some(Said::no(format!("only work brings an issue into {name}. {} says where it can go", keys::sign(Act::Sort))));
            }
        }
        effects
    }

    /// A row at a time in a list, and more of a text.
    fn wheel(&mut self, at: Position, by: isize) -> Vec<Effect> {
        const LINES: isize = 3;
        for (_, spot) in self.at(at) {
            match spot {
                Spot::Behind => return Vec::new(),
                Spot::Inside => {
                    return match self.dialog {
                        _ if self.over.is_some() => self.go(by * LINES),
                        Some(Dialog::Choose { .. } | Dialog::Check { .. } | Dialog::Keys { .. } | Dialog::Points { .. }) => self.go(by),
                        _ => Vec::new(),
                    };
                }
                Spot::List if !self.searches() => {
                    self.begun();
                    self.opened.clear();
                    self.by_mouse = true;
                    return self.go(by);
                }
                Spot::Column(from, count, _) if count > 0 && !self.searches() => {
                    self.begun();
                    let now = self.row();
                    let row = if (from..from + count).contains(&now) { now.saturating_add_signed(by).clamp(from, from + count - 1) } else { from };
                    return self.choose_row(row);
                }
                Spot::Page if self.opened.is_empty() => {
                    let last = self.length.saturating_sub(self.height);
                    let subject = self.subject();
                    let now = if self.beside.0 == subject { self.beside.1 } else { 0 };
                    self.beside = (subject, now.saturating_add_signed(by * LINES).min(last));
                    return Vec::new();
                }
                Spot::Page => return self.go(by * LINES),
                _ => {}
            }
        }
        Vec::new()
    }

    /// Whether the mouse belongs to this screen now, or to the terminal, which selects text with it.
    pub(super) fn switch_mouse(&mut self) -> Vec<Effect> {
        self.without_mouse = !self.without_mouse;
        (self.pointer, self.held, self.pulled) = (None, None, None);
        let key = keys::sign(Act::Mouse);
        self.message = Some(Said::told(if self.without_mouse {
            format!("the mouse selects text now. {key} gives it back, and TRK_MOUSE=off begins like this")
        } else {
            "the mouse works here again".into()
        }));
        vec![Effect::Mouse(!self.without_mouse)]
    }

    /// How far the page beside the list is scrolled.
    pub fn scrolled(&self) -> usize {
        if self.beside.0 == self.subject() { self.beside.1 } else { 0 }
    }
}
