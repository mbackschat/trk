//! The picture of `trk tui` on the front page, drawn by the code of the screen from a synthetic tracker. SVG is text, so it stays small and sharp.
//! After a change of the screen: `cargo test --test suite picture -- --ignored`
use super::screen::pressing::keys;
use super::{
    cli::World,
    screen::{aged, loaded},
};
use ratatui::{
    Terminal,
    backend::TestBackend,
    buffer::{Buffer, Cell},
    style::{Color, Modifier},
};
use serde_json::{Value, json};
use std::{fmt::Write, fs, path::Path};
use trk::{
    rules::Time,
    tui::{App, Message, Theme, draw},
};

const SIZE: (u16, u16) = (122, 31);
/// Width and height of a character, and where the first one stands.
const CELL: (f32, f32) = (8.4, 19.0);
const EDGE: (f32, f32) = (14.0, 40.0);
const PAPER: &str = "#0d1117";

#[test]
#[ignore = "writes the picture for the front page, on request only"]
fn picture_of_the_screen() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    let issues: &[&[&str]] = &[
        &["Round half cents", "--criterion", "0.005 becomes 0.01"],
        &["Show the currency on receipts", "--criterion", "Refund receipts show EUR and USD", "--criterion", "A test covers both"],
        &["Export refunds as CSV", "--criterion", "Every refund has a row", "--criterion", "Empty exports keep the headers"],
        &["Send a receipt by mail", "--blocked-by", "2"],
        &["Refund several orders at once", "--blocked-by", "2"],
        &["Keep the cart after a login"],
        &["Search orders by customer"],
    ];
    let done = ["Read the refunds of a shop", "Keep the rate of the day", "List refunds by order"];
    anna.ok(&["milestone", "Refunds abroad", "--due", "2099-02-26"]);
    for issue in issues {
        anna.ok(&[&["new", "--state", "todo", "--milestone", "M1"][..], issue].concat());
    }
    anna.ok(&["set", "1", "2", "4", "6", "--priority", "high"]);
    claude.ok(&["next", "1"]);
    claude.ok(&["ask", "1", "Up or down? I advise up, as the tax office does.", "--blocking"]);
    claude.ok(&["next", "2"]);
    claude.ok(&["finish", "2", "Receipts take the currency of the order. Tested with EUR and USD, also for partial refunds.", "--met", "1,2"]);
    claude.ok(&["next", "3"]);
    claude.ok(&["finish", "3", "One row for each refund, with headers", "--met", "1,2"]);
    claude.ok(&["next", "6"]);
    claude.ok(&["new", "Crash on an empty cart"]);
    for title in done {
        anna.ok(&["new", title, "--state", "done", "--milestone", "M1"]);
    }
    claude.ok(&["next", "7"]);
    anna.ok(&["label", "Checkout"]);
    // Nobody hands over everything in the same second.
    let minutes = |number: u64| match number {
        1 => 14,
        2 => 42,
        3 => 65,
        8 => 190,
        _ => 300,
    };
    aged(
        &world,
        |path, record| older(record, minutes(path.strip_prefix("issues/").and_then(|n| n.parse().ok()).unwrap_or(0)) * 60),
        |desk, now| {
            let mut app = App::of("here".into());
            app.update(Message::Fetched(Ok(String::new())));
            let Message::Loaded(Ok(mut shown)) = loaded(desk, now, Vec::new()) else { unreachable!() };
            let complete = |shown: &mut trk::tui::Shown| {
                shown.work = desk.issues(trk::rules::Issue::is_open, trk::work::Split::State).unwrap();
                shown.work.sections.push(desk.closed(Time(0)).unwrap());
                for option in ["--state", "--priority", "--label", "--milestone", "--assignee", "--sort"] {
                    shown.options.insert(option.into(), Some(["urgent", "high", "medium", "low", "none"].map(String::from).into()));
                }
            };
            complete(&mut shown);
            // Since when each one waits is read from the copy, which still has the present times.
            for row in shown.decisions.sections.iter_mut().flat_map(|section| &mut section.rows) {
                let age = minutes(row.issue.number) * 60;
                row.asks.iter_mut().for_each(|asked| asked.seconds = Some(age));
            }
            app.update(Message::Loaded(Ok(shown)));
            super::screen::deciding::press(&mut app, keys![Down]);
            app.update(Message::Issue(2, Ok(desk.issue(2).unwrap().map(Box::new))));
            let mut terminal = Terminal::new(TestBackend::new(SIZE.0, SIZE.1)).unwrap();
            terminal.draw(|frame| draw(frame, &mut app, Theme { color: true })).unwrap();
            keep("screen.svg", terminal.backend().buffer(), "PAY-2");
            // The board while somebody chooses what it shows.
            super::screen::deciding::press(&mut app, keys![View(Board)]);
            super::screen::deciding::press(&mut app, keys![Fields, "prio", Enter, Down, Confirm]);
            let mut terminal = Terminal::new(TestBackend::new(SIZE.0, 24)).unwrap();
            terminal.draw(|frame| draw(frame, &mut app, Theme { color: true })).unwrap();
            keep("board.svg", terminal.backend().buffer(), "✔ high");
        },
    );
}

/// The figures of six weeks. What is finished falls behind at first and then catches up.
#[test]
#[ignore = "writes a picture for the guide, on request only"]
fn picture_of_the_figures() {
    const DAY: u64 = 86_400;
    const HOUR: u64 = 3_600;
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    anna.ok(&["milestone", "Refunds abroad", "--due", "2099-02-26"]);
    anna.ok(&["milestone", "Search for customers"]);
    let titles = ["Round half cents", "Show the currency on receipts", "Export refunds as CSV", "Send a receipt by mail", "Refund several orders at once"];
    let (made, finished) = (64_u64, 47_u64);
    let all: Vec<Value> = (1..=made)
        .map(|n| {
            let priority = ["high", "medium", "medium", "low", "none"][n as usize % 5];
            let title = if n > finished { titles[n as usize % 5] } else { "Part of the work" };
            let text = if n > 59 { "See src/refunds/receipt.rs" } else { "" };
            json!({"ref": format!("i{n}"), "title": title, "state": "todo", "priority": priority, "description": text, "milestone": if n % 4 == 0 { "M2" } else { "M1" }})
        })
        .collect();
    for (at, issues) in all.chunks(32).enumerate() {
        let plan = anna.folder.join("plan.json");
        fs::write(&plan, json!({"request": format!("r{at}"), "issues": issues}).to_string()).unwrap();
        anna.ok(&["create-many", plan.to_str().unwrap()]);
    }
    for (desk, name, rest) in [(&anna, "anna", 1), (&ben, "ben", 0)] {
        let own: Vec<String> = (1..=finished).filter(|n| u64::from(n % 3 == 0) != rest).map(|n| n.to_string()).collect();
        let own: Vec<&str> = own.iter().map(String::as_str).collect();
        desk.ok(&[&["set"][..], &own, &["--state", "done", "--assignee", name]].concat());
    }
    anna.ok(&["set", "48", "49", "50", "51", "--state", "backlog"]);
    anna.ok(&["set", "55", "56", "57", "--blocked-by", "54"]);
    anna.ok(&["set", "59", "60", "--blocked-by", "58"]);
    claude.ok(&["next", "54"]);
    claude.ok(&["ask", "54", "Up or down?", "--blocking"]);
    claude.ok(&["next", "61"]);
    claude.ok(&["next", "62"]);
    claude.ok(&["finish", "62", "One row for each refund"]);
    let begun = |n: u64| (made - n) * 15 * HOUR + 2 * HOUR;
    let ended = |n: u64| (finished - n).pow(2) * 22 * DAY / finished.pow(2) + (n % 5) * 7 * HOUR;
    let aged_one = |path: &str, mut record: Value| {
        let Some(n) = path.strip_prefix("issues/").and_then(|n| n.parse().ok()) else { return record };
        let end = if n <= finished { ended(n).min(begun(n) - HOUR) } else { begun(n) * 2 / 3 };
        for (name, value) in record.as_object_mut().unwrap() {
            let back = if name == "created" { begun(n) } else { end };
            *value = older(value.take(), back);
        }
        record
    };
    aged(&world, aged_one, |desk, now| {
        let mut app = App::of("here".into());
        app.update(Message::Fetched(Ok(String::new())));
        app.update(loaded(desk, now, Vec::new()));
        super::screen::deciding::press(&mut app, keys![View(Figures)]);
        let mut terminal = Terminal::new(TestBackend::new(SIZE.0, 41)).unwrap();
        terminal.draw(|frame| draw(frame, &mut app, Theme { color: true })).unwrap();
        keep("stats.svg", terminal.backend().buffer(), "Created and finished");
    });
}

fn keep(name: &str, buffer: &Buffer, says: &str) {
    let picture = svg(buffer);
    assert!(picture.contains(says) && picture.len() < 40_000, "{} bytes", picture.len());
    fs::write(Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/media").join(name), picture).unwrap();
}

/// Every time in the record that much earlier.
fn older(record: Value, seconds: u64) -> Value {
    match record {
        Value::String(text) => text.parse::<Time>().map_or(Value::String(text), |time| Time(time.0 - seconds).to_string().into()),
        Value::Array(all) => all.into_iter().map(|one| older(one, seconds)).collect(),
        Value::Object(all) => Value::Object(all.into_iter().map(|(name, one)| (name, older(one, seconds))).collect()),
        other => other,
    }
}

fn svg(screen: &Buffer) -> String {
    let (columns, rows) = (screen.area.width, screen.area.height);
    let (width, height) = (f32::from(columns) * CELL.0 + 2.0 * EDGE.0, f32::from(rows) * CELL.1 + EDGE.1 + 12.0);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" font-family=\"ui-monospace,SFMono-Regular,Menlo,Consolas,'Liberation Mono',monospace\" font-size=\"14\">\n\
         <rect x=\".5\" y=\".5\" width=\"{:.0}\" height=\"{:.0}\" rx=\"9\" fill=\"{PAPER}\" stroke=\"#30363d\"/>\n\
         <circle cx=\"20\" cy=\"18\" r=\"5.5\" fill=\"#ff5f57\"/><circle cx=\"38\" cy=\"18\" r=\"5.5\" fill=\"#febc2e\"/><circle cx=\"56\" cy=\"18\" r=\"5.5\" fill=\"#28c840\"/>\n\
         <text x=\"{:.0}\" y=\"23\" fill=\"#8b949e\" text-anchor=\"middle\">trk tui</text>\n",
        width - 1.0,
        height - 1.0,
        width / 2.0
    );
    for row in 0..rows {
        let mut from = 0;
        while from < columns {
            let look = look(&screen[(from, row)]);
            let mut to = from + 1;
            while to < columns && self::look(&screen[(to, row)]) == look {
                to += 1;
            }
            run(&mut out, screen, row, from..to, look);
            from = to;
        }
    }
    out + "</svg>\n"
}

#[derive(Clone, Copy, PartialEq)]
struct Look {
    ink: &'static str,
    bold: bool,
    reversed: bool,
    /// Lines are of one look only if they have the same direction.
    line: Option<bool>,
}

const LINES: &str = "─━│┃╭╮╰╯";

fn look(cell: &Cell) -> Look {
    let (dim, reversed) = (cell.modifier.contains(Modifier::DIM), cell.modifier.contains(Modifier::REVERSED));
    let ink = match cell.fg {
        Color::Cyan if reversed => {
            if dim {
                "#2f7f86"
            } else {
                "#56d4dd"
            }
        }
        _ if reversed && dim => "#7d8590",
        _ if reversed => "#e6edf3",
        Color::Cyan if dim => "#2f7f86",
        Color::Cyan => "#56d4dd",
        Color::Red if dim => "#9c5550",
        Color::Red => "#ff7b72",
        Color::Green if dim => "#3a8546",
        Color::Green => "#56d364",
        Color::Yellow if dim => "#8a6f25",
        Color::Yellow => "#e3b341",
        Color::LightBlue if dim => "#4a739b",
        Color::LightBlue => "#79c0ff",
        Color::Magenta if dim => "#8264a5",
        Color::Magenta => "#d2a8ff",
        _ if dim => "#7d8590",
        _ => "#e6edf3",
    };
    let line = LINES.contains(cell.symbol()).then(|| matches!(cell.symbol(), "─" | "━"));
    Look { ink, bold: cell.modifier.contains(Modifier::BOLD), reversed, line }
}

/// Characters of one look. Lines are drawn, because the fonts of a browser leave gaps between them.
/// Few fonts have the dots of a curve, and those that step in have another width. Here each row of dots is a dashed line.
fn dots(words: &str, left: f32, top: f32) -> String {
    let mut path = String::new();
    for (down, sides) in [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]].into_iter().enumerate() {
        let row: Vec<bool> = words.chars().flat_map(|sign| sides.map(|dot| u32::from(sign).wrapping_sub(0x2800) & dot != 0)).collect();
        let at = |index: usize| left + 1.0 + index as f32 * CELL.0 / 2.0;
        let mut index = 0;
        for dots in row.chunk_by(|one, other| one == other) {
            if dots[0] {
                write!(path, "M{:.1} {:.1}H{:.1}", at(index), top + 2.4 + down as f32 * CELL.1 / 4.0, at(index + dots.len()) - 2.2).unwrap();
            }
            index += dots.len();
        }
    }
    path
}

fn run(out: &mut String, screen: &Buffer, row: u16, columns: std::ops::Range<u16>, look: Look) {
    let left = |column: u16| EDGE.0 + f32::from(column) * CELL.0;
    let (top, end) = (EDGE.1 + f32::from(row) * CELL.1, columns.end);
    if look.reversed {
        let wide = f32::from(end - columns.start) * CELL.0;
        writeln!(out, "<rect x=\"{:.1}\" y=\"{top:.1}\" width=\"{wide:.1}\" height=\"{}\" fill=\"{}\"/>", left(columns.start), CELL.1, look.ink).unwrap();
    }
    let symbol = |column: u16| screen[(column, row)].symbol();
    if let Some(along) = look.line {
        // A frame is there to be seen past, unless it has the keys.
        let ink = if look.ink == "#56d4dd" { look.ink } else { "#3d444d" };
        let (middle, bottom) = (top + CELL.1 / 2.0, top + CELL.1);
        let path: String = if along {
            format!("M{:.1} {middle:.1}H{:.1}", left(columns.start), left(end))
        } else {
            let of = |column: u16| {
                let (from, half, to) = (left(column), left(column) + CELL.0 / 2.0, left(column + 1));
                match symbol(column) {
                    "╭" => format!("M{half:.1} {bottom:.1}Q{half:.1} {middle:.1} {to:.1} {middle:.1}"),
                    "╮" => format!("M{from:.1} {middle:.1}Q{half:.1} {middle:.1} {half:.1} {bottom:.1}"),
                    "╰" => format!("M{half:.1} {top:.1}Q{half:.1} {middle:.1} {to:.1} {middle:.1}"),
                    "╯" => format!("M{from:.1} {middle:.1}Q{half:.1} {middle:.1} {half:.1} {top:.1}"),
                    _ => format!("M{half:.1} {top:.1}V{bottom:.1}"),
                }
            };
            columns.map(of).collect()
        };
        writeln!(out, "<path d=\"{path}\" stroke=\"{ink}\" fill=\"none\"/>").unwrap();
        return;
    }
    // Words that stand together are one text of a fixed length, so that columns stay columns in every font.
    let mut from = columns.start;
    while from < end {
        if symbol(from) == " " {
            from += 1;
            continue;
        }
        let mut to = from + 1;
        while to < end && !(symbol(to) == " " && (to + 1 == end || symbol(to + 1) == " ")) {
            to += 1;
        }
        let words: String = (from..to).map(symbol).collect();
        if words.starts_with(|c| ('\u{2801}'..='\u{28ff}').contains(&c)) {
            writeln!(out, "<path d=\"{}\" stroke=\"{}\" stroke-width=\"1.9\" stroke-dasharray=\"1.9 2.3\"/>", dots(&words, left(from), top), look.ink).unwrap();
            from = to;
            continue;
        }
        let words = words.trim_end().replace('&', "&amp;").replace('<', "&lt;");
        let length = f32::from(to - from) * CELL.0;
        let bold = if look.bold { " font-weight=\"bold\"" } else { "" };
        writeln!(
            out,
            "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"{}\"{bold} textLength=\"{length:.1}\" lengthAdjust=\"spacingAndGlyphs\">{words}</text>",
            left(from),
            top + 14.0,
            if look.reversed { PAPER } else { look.ink }
        )
        .unwrap();
        from = to;
    }
}
