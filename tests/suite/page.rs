//! The page for people without the tracker. IDs refer to `docs/specs/export.md`.

use crate::cli::World;
use serde_json::{Value, json};
use std::fs;

/// What the page may consist of. Everything else would act, load something or break the structure.
const TAGS: [&str; 45] = [
    "html",
    "head",
    "meta",
    "title",
    "style",
    "body",
    "header",
    "main",
    "footer",
    "section",
    "article",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "p",
    "br",
    "hr",
    "a",
    "ul",
    "ol",
    "li",
    "dl",
    "dt",
    "dd",
    "table",
    "caption",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "progress",
    "blockquote",
    "pre",
    "code",
    "strong",
    "em",
    "del",
    "b",
    "span",
    "div",
    "small",
];
const EMPTY: [&str; 3] = ["meta", "br", "hr"];

fn plain(text: &str) -> String {
    ["&lt;", "&gt;", "&quot;", "&#39;", "&amp;"].iter().zip(["<", ">", "\"", "'", "&"]).fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

/// The visible text and the targets of all links. Refuses what a browser could carry out or fetch by itself, and tags that do not match.
fn read(page: &str) -> (String, Vec<String>) {
    let (mut text, mut links, mut open) = (String::new(), Vec::new(), Vec::<String>::new());
    let rest = page.strip_prefix("<!DOCTYPE html>\n<!-- trk-export-1 -->\n").expect("the start of the page");
    for part in rest.split('<').skip(1) {
        let (tag, after) = part.split_once('>').expect("a tag that ends");
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop().as_deref(), Some(name), "before {after:.80}");
        } else {
            let (name, mut attributes) = tag.split_once(' ').unwrap_or((tag, ""));
            assert!(TAGS.contains(&name), "<{tag}>");
            while !attributes.is_empty() {
                let (key, value) = attributes.split_once("=\"").expect("a quoted value");
                let (value, more) = value.split_once('"').expect("the end of a value");
                assert!(
                    ["lang", "charset", "name", "content", "http-equiv", "id", "class", "href", "download", "scope", "colspan", "value", "max", "start"]
                        .contains(&key),
                    "{tag}"
                );
                if key == "href" {
                    assert_eq!(name, "a");
                    links.push(plain(value));
                }
                attributes = more.trim_start();
            }
            if !EMPTY.contains(&name) {
                open.push(name.into());
            }
        }
        if open.last().is_none_or(|name| name != "style") {
            text += &plain(after);
        }
    }
    assert!(open.is_empty(), "{open:?}");
    (text, links)
}

#[test]
fn pg_01_the_page_counts_whole_milestones_and_holds_only_what_was_selected() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    anna.ok(&["milestone", "Refunds work"]);
    anna.ok(&["project", "Checkout", "--description", "A guest can pay", "--milestones", "M1"]);
    for title in ["Show the currency", "Secret plan", "Third"] {
        anna.ok(&["new", title, "--milestone", "1", "--state", "todo"]);
    }
    anna.ok(&["new", "Elsewhere", "--state", "todo"]);
    anna.ok(&["new", "Hidden draft", "--milestone", "1", "--draft"]);
    anna.ok(&["set", "1", "--state", "done", "--blocked-by", "2", "--comment", "Only for us"]);
    let reply = anna.ok(&["ls", "--state", "done", "--export", "status.html"]);
    assert!(reply.starts_with("status.html: 1 issue, ") && reply.contains("left out: 1 comment, ") && reply.contains("--with comments,history"), "{reply}");
    let page = fs::read_to_string(anna.folder.join("status.html")).unwrap();
    let (text, links) = read(&page);
    for part in ["Checkout", "M1 Refunds work", "1 of 3 done", "Show the currency", "Left out: 1 comment, ", "Not in this document: PAY-2"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    for secret in ["Secret plan", "Third", "Elsewhere", "Hidden draft", "Only for us"] {
        assert!(!page.contains(secret), "{secret}");
    }
    assert!(links.contains(&"#PAY-1".into()) && !links.contains(&"#PAY-2".into()) && page.contains("id=\"PAY-1\""), "{links:?}");
    // Again, and printed instead of written.
    anna.ok(&["ls", "--state", "done", "--export", "status.html"]);
    assert_eq!(anna.ok(&["ls", "--state", "done", "--export", "html"]).trim_end(), page.trim_end());
    let (more, _) = read(&anna.ok(&["show", "1", "2", "--export", "html", "--with", "comments,questions,notes,history"]));
    assert!(more.contains("Only for us") && more.contains("Secret plan") && !more.contains("Left out"), "{more}");
    // An earlier page is replaced, and nothing else.
    anna.ok(&["set", "1", "--title", "Show the currency code"]);
    anna.fails(1, &["ls", "--state", "done", "--export", "status.html"], &["exists already"]);
    anna.ok(&["ls", "--state", "done", "--export", "status.html", "--replace"]);
    fs::write(anna.folder.join("own.html"), "<!DOCTYPE html>\n<p>mine").unwrap();
    anna.fails(1, &["show", "1", "--export", "own.html", "--replace"], &["is no earlier export"]);
}

#[test]
fn pg_01_the_page_of_a_sprint_begins_with_its_dates_and_goal() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    // It has begun, whatever the time zone of this computer is.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let first = trk::rules::Time(now - 3 * 86_400).to_string()[..10].to_owned();
    anna.ok(&["sprint", "--start", &first, "--weeks", "2"]);
    anna.ok(&["sprint", "S1", "--goal", "Refunds & <fees>"]);
    anna.ok(&["new", "One", "--state", "todo"]);
    anna.ok(&["set", "1", "--sprint", "current"]);
    let (text, _) = read(&anna.ok(&["ls", "--sprint", "current", "--export", "html"]));
    let (sprint, list) = (text.find("Sprint S").expect("the sprint"), text.find("PAY-1").expect("the issue"));
    assert!(sprint < list && text[sprint..list].contains(&format!("{first} to 20")) && text[sprint..list].contains("Refunds & <fees>"), "{text}");
    assert!(!read(&anna.ok(&["ls", "--export", "html"])).0.contains(&format!("{first} to 20")));
}

#[test]
fn pg_02_no_text_of_an_issue_is_carried_out_or_lost() {
    let (_world, anna) = World::new("sqlite");
    let evil = "</title></style><script>alert(1)</script><img src=x onerror=alert(2)>\"'>";
    let description = format!(
        "{evil}\n\n<iframe src=\"https://example.invalid\"></iframe>\n\n![](https://example.invalid/pixel.png)\n\n[run](javascript:alert(3)) [ok](https://example.invalid/?a=1&b=\"2\") [file](docs/a.md) [](https://example.invalid/bare)\n\n```\n</pre>{evil}\n```\n\n| a | {evil} |\n| --- | --- |\n| 1 | `{evil}` |\n\n- [x] {evil}\n\n&amp;lt;"
    );
    anna.ok(&["new", evil, "--description", &description, "--criterion", evil, "--link", "JAVASCRIPT:alert(4)", "--link", "https://example.invalid/pr/1"]);
    anna.ok(&["new", "Two", "--description", "a\u{1b}[31mc"]);
    anna.ok(&["comment", "1", evil]);
    let page = anna.ok(&["ls", "--export", "html", "--with", "comments,history", "--state", "backlog"]);
    let (text, links) = read(&page);
    assert!(text.matches(evil).count() >= 7, "{}: {text}", text.matches(evil).count());
    for part in ["<iframe src=\"https://example.invalid\"></iframe>", "javascript:alert(3)", "docs/a.md", "JAVASCRIPT:alert(4)", "&lt;"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!page.contains('\u{1b}'));
    let mut outside: Vec<_> = links.iter().filter(|link| !link.starts_with('#')).map(String::as_str).collect();
    outside.sort_unstable();
    let expected =
        ["https://example.invalid/?a=1&b=\"2\"", "https://example.invalid/bare", "https://example.invalid/pixel.png", "https://example.invalid/pr/1"];
    assert_eq!(outside, expected);
    let policy = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">";
    assert!(page.contains(policy) && page.contains("<meta name=\"robots\" content=\"noindex, nofollow\">"), "{page:.900}");
}

#[test]
fn pg_02_attachments_are_saved_and_not_opened() {
    let (_world, anna) = World::new("sqlite");
    fs::write(anna.folder.join("a b&c.html"), "<script>alert(1)</script>").unwrap();
    anna.ok(&["new", "Crash", "--attach", "a b&c.html"]);
    assert!(read(&anna.ok(&["show", "1", "--export", "html"])).0.contains("a b&c.html (not included)"));
    anna.ok(&["show", "1", "--export", "crash.html", "--with", "files"]);
    let page = fs::read_to_string(anna.folder.join("crash.html")).unwrap();
    assert!(page.contains("<a href=\"crash-files/PAY-1/A1-a%20b%26c.html\" download=\"\">A1 a b&amp;c.html</a>"), "{page}");
    read(&page);
}

#[test]
fn pg_03_everything_can_be_read_without_style_and_reached_with_the_keyboard() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    anna.ok(&["new", "Whole", "--state", "todo", "--priority", "high"]);
    anna.ok(&["new", "Part", "--state", "todo", "--parent", "1", "--criterion", "first", "--criterion", "second", "--description", "# Why\n\ntext\n\n## More"]);
    anna.ok(&["new", "Other", "--state", "todo", "--blocked-by", "1"]);
    anna.ok(&["set", "2", "--met", "1"]);
    let page = anna.ok(&["ls", "--all", "--export", "html"]);
    let (text, links) = read(&page);
    for part in ["Done: first", "Open: second", "High", "part of PAY-1 Todo", "blocked by PAY-1 Todo"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(links.iter().filter(|link| *link == "#PAY-1").count() >= 3 && links.contains(&"#PAY-2".into()), "{links:?}");
    // Headings in steps of one, tables with named columns, and nothing folded or hidden.
    let levels: Vec<u32> = page.match_indices("<h").filter_map(|(at, _)| page[at + 2..at + 3].parse().ok()).collect();
    assert!(levels[0] == 1 && levels.windows(2).all(|two| two[1] <= two[0] + 1) && levels.iter().filter(|level| **level == 1).count() == 1, "{levels:?}");
    assert!(page.contains("<h3 id=\"PAY-2\"") && page.contains("<h4>Why</h4>") && page.contains("<h5>More</h5>"), "{page}");
    assert!(page.contains("<caption>") && page.contains("<th scope=\"col\">") && page.contains("<html lang=\"en\">"));
    assert!(!page.contains("hidden") && !page.contains("display:none") && !page.contains("<details"));
}

#[test]
fn pg_04_one_call_exports_sixty_issues() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    for numbers in [1..=30, 31..=60] {
        let request = numbers.start().to_string();
        let issues: Vec<Value> =
            numbers.map(|n| json!({"ref": n.to_string(), "title": format!("Part {n}"), "state": "todo", "description": "x".repeat(400)})).collect();
        fs::write(anna.folder.join("plan.json"), json!({"request": request, "issues": issues}).to_string()).unwrap();
        anna.ok(&["create-many", "plan.json"]);
    }
    let reply = anna.ok(&["ls", "--state", "todo", "--export", "all.html"]);
    assert!(reply.starts_with("all.html: 60 issues, ") && reply.len() < 600, "{reply}");
}
