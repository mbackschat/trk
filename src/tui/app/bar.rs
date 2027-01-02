//! The bar in the frame of what does not fit: how long it is and where it stands, and scrolling with it (UI-64).
use super::{App, Effect};
use crate::tui::decide::Dialog;
use ratatui::layout::{Position, Rect};
use std::sync::Arc;

/// What a bar scrolls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scrolls {
    /// One of the lists of a tab, by its number there.
    List(usize),
    Page,
    Box,
}

/// How much is seen of something, in lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    pub scrolls: Scrolls,
    pub from: usize,
    pub tall: usize,
    pub all: usize,
    /// What stands in each line and can be chosen: a row or a choice, or the first letter in a text that is written.
    pub rows: Arc<[Option<usize>]>,
}

/// The button is held on a bar, this far below its upper end.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pulled {
    scrolls: Scrolls,
    below: usize,
}

impl Bar {
    pub fn hidden(&self) -> (bool, bool) {
        (self.from > 0, self.from + self.tall < self.all)
    }

    /// Where it begins in a line of this height and how long it is. None if everything is seen, or if the line is too short to say anything.
    pub fn stands(&self, height: usize) -> Option<(usize, usize)> {
        const LEAST: usize = 3;
        let last = self.all.saturating_sub(self.tall);
        if last == 0 || height < LEAST {
            return None;
        }
        // It touches an end only if that is seen, so there has to be a place between them as soon as somebody can be there.
        let long = ((height * self.tall + self.all / 2) / self.all).clamp(1, height - last.min(2));
        let free = height - long;
        let top = match self.from {
            0 => 0,
            from if from >= last => free,
            from => ((from * free + last / 2) / last).clamp(1, free - 1),
        };
        Some((top, long))
    }

    /// The first line that is seen once it begins here.
    fn first(&self, top: usize, height: usize) -> usize {
        let last = self.all.saturating_sub(self.tall);
        let free = self.stands(height).map_or(0, |(_, long)| height - long);
        match top {
            0 => 0,
            top if top >= free => last,
            top => ((top * last + free / 2) / free).min(last),
        }
    }
}

impl App {
    /// The button is pressed on the line of a bar. Beside the bar itself this goes there, with its middle under the pointer.
    pub(super) fn pull(&mut self, at: Position, place: Rect, bar: &Bar) -> Vec<Effect> {
        let y = usize::from(at.y - place.y);
        let Some((top, long)) = bar.stands(place.height.into()) else { return Vec::new() };
        let is_on_it = (top..top + long).contains(&y);
        self.pulled = Some(Pulled { scrolls: bar.scrolls, below: if is_on_it { y - top } else { long / 2 } });
        if is_on_it { Vec::new() } else { self.pull_to(at) }
    }

    /// The pointer may leave the line on the way, as everywhere else.
    pub(super) fn pull_to(&mut self, at: Position) -> Vec<Effect> {
        let Some(Pulled { scrolls, below }) = self.pulled else { return Vec::new() };
        let Some((place, bar)) = self.bar(scrolls) else { return Vec::new() };
        let top = usize::from(at.y.saturating_sub(place.y)).saturating_sub(below);
        self.scroll_to(&bar, bar.first(top, place.height.into()))
    }

    fn scroll_to(&mut self, bar: &Bar, from: usize) -> Vec<Effect> {
        match bar.scrolls {
            Scrolls::Page => match self.opened.last_mut() {
                Some(opened) => (opened.scroll, opened.link, opened.seeks) = (from, None, false),
                None => self.beside = (self.subject(), from),
            },
            Scrolls::List(list) => {
                self.tops.borrow_mut().insert((self.view as usize, list), from);
                self.opened.clear();
                // The chosen row is always in sight, so it comes along.
                let seen: Vec<_> = bar.rows.iter().skip(from).take(bar.tall).flatten().copied().collect();
                let (Some(first), Some(last)) = (seen.first().copied(), seen.last().copied()) else { return Vec::new() };
                // One that is seen only in part would move the list again.
                let is_cut = |row: usize| bar.rows.iter().take(from).chain(bar.rows.iter().skip(from + bar.tall)).any(|one| *one == Some(row));
                let first = if is_cut(first) && first < last { first + 1 } else { first };
                let last = if is_cut(last) && first < last { last - 1 } else { last };
                let is_here = bar.rows.contains(&Some(self.row()));
                return self.choose_row(if is_here { self.row().clamp(first, last) } else { first });
            }
            Scrolls::Box if self.over.is_some() => self.over = Some(from),
            Scrolls::Box => {
                (self.box_top.1, self.by_mouse) = (from, true);
                let seen = || bar.rows.iter().skip(from).take(bar.tall).flatten().copied();
                let (Some(first), Some(last)) = (seen().min(), seen().max()) else { return Vec::new() };
                match &mut self.dialog {
                    Some(Dialog::Write { input, .. }) => {
                        let cursor = input.cursor().clamp(first, last);
                        *input = std::mem::take(input).with_cursor(cursor);
                    }
                    Some(Dialog::Choose { row, .. } | Dialog::Check { row, .. } | Dialog::Keys { row, .. } | Dialog::Points { row, .. }) => {
                        *row = (*row).clamp(first, last);
                    }
                    _ => {}
                }
            }
        }
        Vec::new()
    }
}
