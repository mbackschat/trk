//! The documents of the checkout as rows and as a page.
use super::{
    Stage, Theme,
    lists::{FOLDED, Head, OPENED, head, heading, nothing},
    page::{self, Page, clean},
};
use crate::{
    tui::{
        app::{App, Document, Shown, Spot, stage_of_status},
        keys::{self, Act},
    },
    work::{Block, blocks},
};
use ratatui::{
    style::Style,
    text::{Line, Span},
};
use std::cmp::Reverse;

type Rows = Vec<(Option<usize>, Line<'static>)>;

/// What somebody has to know about one beside its name.
fn marks(one: &Document, theme: Theme) -> Vec<Span<'static>> {
    let mut marks = Vec::new();
    if !one.twins.is_empty() {
        marks.push(Span::styled("  same number twice", theme.alarm()));
    }
    if one.uncommitted {
        marks.push(Span::styled("  not committed", theme.stage(Stage::Person)));
    }
    marks
}

pub(super) fn rows(app: &App, shown: &Shown, theme: Theme, width: usize, heads: &mut Vec<Head>) -> Rows {
    let mut lines: Rows = Vec::new();
    let quiet = |words: &str| -> Rows { page::wrap(vec![Span::styled(words.to_owned(), theme.quiet())], width).into_iter().map(|line| (None, line)).collect() };
    let Some(documents) = &shown.documents else { return quiet("reading the documents …") };
    if shown.shelves.is_empty() {
        return quiet(&nothing(app, shown));
    }
    let (chosen, mut row) = (app.row(), 0);
    let here = if app.opened.is_empty() { theme.chosen() } else { theme.title() };
    for (by, papers) in &shown.shelves {
        let (is_folded, name) = (app.is_folded(by), heading(shown, by, papers.len(), theme));
        heads.push((lines.len(), Spot::Fold(by.clone()), None));
        if is_folded {
            let mut name = name;
            name.insert(0, Span::raw(if row == chosen { "> " } else { FOLDED }));
            let line = Line::from(page::ends(name, vec![Span::styled("folded", theme.quiet())], width));
            lines.push((Some(row), if row == chosen { page::plain(&line, here) } else { line }));
            row += 1;
            continue;
        }
        lines.push((None, head(OPENED, name, Vec::new(), theme, width)));
        for (at, found) in papers {
            let one = &documents.all[*at];
            let mut left = vec![Span::raw(if row == chosen { "> " } else { "  " })];
            left.extend(page::mark(vec![Span::raw(clean(&one.title))], &shown.words));
            left.extend(marks(one, theme));
            // The page beside it has the whole path.
            let name = one.path.rsplit('/').next().unwrap_or_default();
            let line = Line::from(page::ends(left, vec![Span::styled(format!("  {}", clean(name)), theme.quiet())], width));
            lines.push((Some(row), if row == chosen { page::plain(&line, here) } else { line }));
            if let Some(found) = found {
                let mut left = vec![Span::raw("    ")];
                left.extend(page::mark(vec![Span::styled(around(&clean(found), &shown.words, width.saturating_sub(4)), theme.quiet())], &shown.words));
                lines.push((Some(row), Line::from(left)));
            }
            row += 1;
        }
    }
    if documents.left > 0 {
        lines.extend(quiet(&format!("  {} more documents are not read", documents.left)));
    }
    lines
}

/// The part of a long line in which the first word stands.
fn around(line: &str, words: &[String], width: usize) -> String {
    let letters: Vec<char> = line.chars().collect();
    let small: Vec<char> = letters.iter().map(|letter| letter.to_lowercase().next().unwrap_or(*letter)).collect();
    let places = words.iter().filter_map(|word| {
        let word: Vec<char> = word.chars().collect();
        small.windows(word.len().max(1)).position(|part| part == word).map(|at| at + word.len())
    });
    let end = places.min().unwrap_or_default();
    if end <= width.saturating_sub(1) {
        return page::fit(line, width);
    }
    let from = end.saturating_sub(width / 2);
    page::fit(&format!("…{}", letters[from..].iter().collect::<String>()), width)
}

pub(super) fn page(shown: &Shown, one: &Document, theme: Theme, link: Option<usize>, width: usize) -> Page {
    let stage = stage_of_status(&one.status);
    let title = match (stage, one.status.as_str()) {
        (_, "") => Span::styled("Document", theme.heading()),
        (Some(stage), status) => Span::styled(format!("{} {}", stage.sign(), clean(status)), theme.stage(stage)),
        (None, status) => Span::styled(clean(status), theme.heading()),
    };
    let mut page = Page { title: vec![title], name: clean(&one.title), ..Page::default() };
    page.say(&one.title, theme.title(), width);
    page.say(&one.path, theme.quiet(), width);
    if !one.status.is_empty() {
        // Its status stands in the frame, where it can be clicked.
        page.facts = vec![(String::new(), Act::Sort)];
    }
    if one.uncommitted {
        page.say("not committed: others do not have it so yet", theme.stage(Stage::Person), width);
    }
    if let Some(next) = &one.successor {
        page.say(&format!("superseded by {next}"), theme.stage(Stage::Person), width);
    }
    if !one.twins.is_empty() {
        page.say(&format!("the same number as {}. Give one of them another", one.twins.join(" and ")), theme.alarm(), width);
    }
    page.lines.push(Line::default());
    let from = page.lines.len();
    let mut text = blocks(one.text.get(one.body..).unwrap_or_default());
    // Its title stands above.
    if matches!(text.first(), Some(Block::Heading(1, _))) {
        text.remove(0);
    }
    page::blocks(&text, &mut page.lines, theme, width, "");
    if one.is_cut {
        page.say(&format!("It goes on. {} opens all of it", keys::sign(Act::Editor)), theme.quiet(), width);
    }
    if shown.searched && !shown.words.is_empty() {
        page.mark(from, &shown.words);
        // The first of the lines that have most of the words, because "the" stands everywhere.
        let says = |line: &Line| {
            let text = line.to_string().to_lowercase();
            shown.words.iter().filter(|word| text.contains(word.as_str())).count()
        };
        let lines = page.lines.iter().enumerate().skip(from).map(|(at, line)| (says(line), Reverse(at)));
        page.found = lines.max().filter(|(words, _)| *words > 0).map(|(_, Reverse(at))| at);
    }
    let issues = shown.named_in(one);
    if !issues.is_empty() {
        page.heading("Issues named here", theme);
    }
    page.issues(shown, &issues, theme, link, width);
    page
}

/// The documents of a folded section.
pub(super) fn folded(app: &App, shown: &Shown, theme: Theme, width: usize) -> Page {
    let by = app.subject().and_then(|item| app.section_of(item));
    let Some((by, papers)) = by.and_then(|by| shown.shelves.iter().find(|(one, _)| one == by)) else { return Page::default() };
    let mut page = Page { title: vec![Span::styled("Folded", theme.heading())], ..Page::default() };
    page.name = heading(shown, by, papers.len(), theme).iter().map(|span| span.content.as_ref()).collect();
    page.say(&page.name.clone(), theme.title(), width);
    page.lines.push(Line::default());
    for one in papers.iter().filter_map(|(at, _)| shown.documents.as_ref()?.all.get(*at)) {
        page.say(&one.title, Style::new(), width);
    }
    page
}

/// What the project has, in the line above the list.
pub(super) fn counted(shown: &Shown, theme: Theme) -> Vec<Span<'static>> {
    let Some(documents) = &shown.documents else { return Vec::new() };
    let count = |fits: &dyn Fn(&&Document) -> bool| documents.all.iter().filter(fits).count();
    let all = documents.all.len();
    let mut spans = vec![Span::styled(format!(" {all} document{} in this checkout", if all == 1 { "" } else { "s" }), theme.quiet())];
    for (count, words) in [
        (count(&|one| stage_of_status(&one.status) == Some(Stage::Person)), "to decide"),
        (count(&|one| one.uncommitted), "not committed"),
        (count(&|one| !one.twins.is_empty()), "with a number that another one has"),
    ] {
        if count > 0 {
            spans.extend([Span::styled(" · ", theme.quiet()), Span::styled(format!("{count} {words}"), theme.stage(Stage::Person))]);
        }
    }
    spans
}
