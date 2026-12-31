//! The Markdown of descriptions and comments as blocks, so that no screen has to parse it again. HTML is shown as it was written and never interpreted.
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    /// The language may be empty.
    Code(String, String),
    /// The number of the first entry, if they are numbered.
    List(Option<u64>, Vec<Entry>),
    Quote(Vec<Block>),
    /// The first row is the head.
    Table(Vec<Vec<Vec<Span>>>),
    Rule,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// For a checklist.
    pub done: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// Where it leads.
    pub link: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Style {
    pub strong: bool,
    pub emphasis: bool,
    pub struck: bool,
    pub code: bool,
}

pub fn blocks(text: &str) -> Vec<Block> {
    let mut reader = Reader { events: Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH) };
    reader.blocks().0
}

struct Reader<'a> {
    events: Parser<'a>,
}

impl Reader<'_> {
    /// Up to the end of what surrounds them, and whether that is a point of a checklist. Words directly in an entry of a list are a paragraph.
    fn blocks(&mut self) -> (Vec<Block>, Option<bool>) {
        let (mut blocks, mut loose, mut done) = (Vec::new(), Line::default(), None);
        while let Some(event) = self.events.next() {
            let block = match event {
                Event::TaskListMarker(checked) => {
                    done = Some(checked);
                    continue;
                }
                Event::Rule => Block::Rule,
                Event::Start(Tag::Paragraph) => Block::Paragraph(self.line()),
                Event::Start(Tag::Heading { level, .. }) => Block::Heading(level as u8, self.line()),
                Event::Start(Tag::BlockQuote(_)) => Block::Quote(self.blocks().0),
                Event::Start(Tag::HtmlBlock) => Block::Code("html".into(), self.plain()),
                Event::Start(Tag::CodeBlock(kind)) => {
                    let language = match kind {
                        CodeBlockKind::Fenced(language) => language.into_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    Block::Code(language, self.plain())
                }
                Event::Start(Tag::List(first)) => Block::List(first, self.entries()),
                Event::Start(Tag::Table(_)) => Block::Table(self.table()),
                Event::End(end) if !is_inline(end) => break,
                other => {
                    loose.take(other);
                    continue;
                }
            };
            loose.end(&mut blocks);
            blocks.push(block);
        }
        loose.end(&mut blocks);
        (blocks, done)
    }

    fn entries(&mut self) -> Vec<Entry> {
        let mut entries = Vec::new();
        while let Some(Event::Start(_)) = self.events.next() {
            let (blocks, done) = self.blocks();
            entries.push(Entry { done, blocks });
        }
        entries
    }

    fn table(&mut self) -> Vec<Vec<Vec<Span>>> {
        let (mut rows, mut cell): (Vec<Vec<Vec<Span>>>, Line) = Default::default();
        for event in self.events.by_ref() {
            match event {
                Event::Start(Tag::TableHead | Tag::TableRow) => rows.push(Vec::new()),
                Event::End(TagEnd::TableCell) => rows.last_mut().expect("a cell is in a row").push(std::mem::take(&mut cell).spans),
                Event::End(TagEnd::Table) => break,
                Event::Start(Tag::TableCell) | Event::End(TagEnd::TableHead | TagEnd::TableRow) => {}
                other => cell.take(other),
            }
        }
        rows
    }

    fn line(&mut self) -> Vec<Span> {
        let mut line = Line::default();
        for event in self.events.by_ref() {
            if matches!(event, Event::End(TagEnd::Paragraph | TagEnd::Heading(_))) {
                break;
            }
            line.take(event);
        }
        line.spans
    }

    fn plain(&mut self) -> String {
        let mut text = String::new();
        for event in self.events.by_ref() {
            match event {
                Event::End(_) => break,
                Event::Text(part) | Event::Html(part) => text += &part,
                _ => {}
            }
        }
        text
    }
}

/// The words of a tight list stand directly in their entry, and so does the end of what is bold there.
fn is_inline(end: TagEnd) -> bool {
    matches!(end, TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image)
}

#[derive(Default)]
struct Line {
    spans: Vec<Span>,
    style: Style,
    link: Option<String>,
}

impl Line {
    fn take(&mut self, event: Event) {
        match event {
            Event::Start(Tag::Strong) => self.style.strong = true,
            Event::End(TagEnd::Strong) => self.style.strong = false,
            Event::Start(Tag::Emphasis) => self.style.emphasis = true,
            Event::End(TagEnd::Emphasis) => self.style.emphasis = false,
            Event::Start(Tag::Strikethrough) => self.style.struck = true,
            Event::End(TagEnd::Strikethrough) => self.style.struck = false,
            Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) => self.link = Some(dest_url.into_string()),
            Event::End(TagEnd::Link | TagEnd::Image) => {
                // Without words, as with a picture that nobody has described, the reader would not know that it is there.
                if let Some(url) = self.link.clone().filter(|_| self.spans.last().is_none_or(|last| last.link != self.link)) {
                    self.add(&url, false);
                }
                self.link = None;
            }
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => self.add(&text, false),
            Event::Code(text) => self.add(&text, true),
            Event::SoftBreak => self.add(" ", false),
            Event::HardBreak => self.add("\n", false),
            _ => {}
        }
    }

    fn add(&mut self, text: &str, code: bool) {
        let style = Style { code, ..self.style };
        match self.spans.last_mut().filter(|last| last.style == style && last.link == self.link) {
            Some(last) => last.text += text,
            None => self.spans.push(Span { text: text.into(), style, link: self.link.clone() }),
        }
    }

    fn end(&mut self, blocks: &mut Vec<Block>) {
        let spans = std::mem::take(&mut self.spans);
        if !spans.is_empty() {
            blocks.push(Block::Paragraph(spans));
        }
    }
}
