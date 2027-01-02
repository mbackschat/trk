//! The help of a command for a person at a terminal: options in sections, and lines that fit. An agent or a pipe gets one line for each option,
//! because headings and broken lines cost tokens and it searches for the name.
use clap::{Command, CommandFactory};

/// The commands with so many options that nobody finds one in a single list. Each section names the options as they are typed.
const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "set",
        &[
            ("Texts", "title description description-file comment"),
            ("State and people", "state priority assignee lead snooze despite"),
            ("Done when", "criterion criteria not-criterion met not-met exempt"),
            ("Planning", "estimate due milestone project sprint before after within"),
            ("Labels", "label not-label labels"),
            ("Other issues", "parent blocks blocked-by relates not-blocks not-blocked-by not-relates duplicate-of batch"),
            ("Links and files", "link not-link attach changed pr"),
            ("Safety", "was"),
        ],
    ),
    (
        "new batch draft",
        &[
            ("Texts", "title description description-file criterion"),
            ("State and people", "state claim priority assignee lead label"),
            ("Planning", "estimate due every milestone project sprint before after within"),
            ("Other issues", "parent children blocks blocked-by relates"),
            ("Links and files", "link attach"),
            ("Begin from something", "template answer from-comment draft from"),
            ("What happens to the draft", "edit editor check publish keep comment-on discard restore"),
            ("Drafts there are", "all json"),
        ],
    ),
    (
        "milestone project",
        &[
            ("See", "all state steps markdown json"),
            ("Change", "title rename description description-file lead due milestones project before"),
            ("End it or bring it back", "propose close evidence reopen archive restore remove issues"),
        ],
    ),
    (
        "ls",
        &[
            ("What waits and what can start", "ready waiting for steps together"),
            ("Search", "any in like not has no link"),
            ("State and people", "all state priority assignee lead followed session since"),
            ("Labels", "label any-label unlabeled"),
            ("Planning", "milestone project sprint due"),
            ("Other issues", "blocks blocked-by related parent under tree"),
            ("Order and amount", "sort limit after before count"),
            ("Form", "brief markdown json export with replace"),
            ("How recent", "fresh offline"),
        ],
    ),
];

/// All commands, with the options of the large ones in sections.
pub fn in_sections() -> Command {
    let mut program = super::Arguments::command();
    for (name, sections) in SECTIONS.iter().flat_map(|(names, sections)| names.split(' ').map(move |name| (name, sections))) {
        program = program.mut_subcommand(name, |command| {
            command.mut_args(|option| {
                let long = option.get_long().unwrap_or_default().to_owned();
                match sections.iter().find(|(_, names)| names.split(' ').any(|name| name == long)) {
                    Some((title, _)) => option.help_heading(*title),
                    None => option,
                }
            })
        });
    }
    program
}

/// Breaks what is longer than a line between two words and goes on below its beginning.
pub fn fitted(text: &str, width: usize) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let length = |text: &str| text.chars().count();
        let start = line.trim_start();
        // Behind the name of an option the text begins after at least two spaces.
        let column = start.find("  ").map_or(length(line) - length(start), |gap| length(line) - length(start[gap..].trim_start()));
        if length(line) <= width || column + 20 > width {
            out += line;
            out.push('\n');
            continue;
        }
        let mut used = 0;
        for word in line.split_inclusive(' ') {
            if used > column && used + length(word.trim_end()) > width {
                out.truncate(out.trim_end().len());
                out += &format!("\n{}", " ".repeat(column));
                used = column;
            }
            out += word;
            used += length(word);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new option of a large command must not end up below "Options" by accident.
    #[test]
    fn cl_75_every_option_of_a_large_command_has_a_section() {
        let program = super::super::Arguments::command();
        for command in program.get_subcommands().filter(|command| !command.is_hide_set()) {
            let sections = SECTIONS.iter().find(|(names, _)| names.split(' ').any(|name| name == command.get_name()));
            let there: Vec<_> = command.get_arguments().filter(|option| !option.is_hide_set()).filter_map(|option| option.get_long()).collect();
            let Some((_, sections)) = sections else {
                assert!(there.len() <= 13, "trk {} has {} options in one list", command.get_name(), there.len());
                continue;
            };
            for option in there {
                let found = sections.iter().flat_map(|(_, names)| names.split(' ')).filter(|name| *name == option).count();
                assert_eq!(found, 1, "trk {} --{option}", command.get_name());
            }
        }
    }

    #[test]
    fn cl_75_every_option_says_what_it_does() {
        let program = super::super::Arguments::command();
        let silent: Vec<_> = program
            .get_subcommands()
            .filter(|command| !command.is_hide_set())
            .flat_map(|command| command.get_arguments().map(move |option| (command.get_name(), option)))
            .filter(|(_, option)| !option.is_hide_set() && option.get_help().is_none())
            .map(|(command, option)| (command, option.get_id().as_str()))
            .collect();
        assert!(silent.is_empty(), "{silent:?}");
    }

    /// The pages of the commands are made by the parser and the two overviews by hand, so they could drift apart.
    #[test]
    fn cl_75_every_heading_ends_with_a_colon() {
        for page in [super::super::HELP, include_str!("help.txt")] {
            let (_, rows) = page.split_once("Work on an issue").unwrap();
            let rows = rows.split("\n\nInstead of").next().unwrap();
            let headings: Vec<_> =
                rows.lines().skip(1).filter(|line| !line.is_empty() && !line.starts_with(' ') && !line.starts_with("All commands")).collect();
            assert!(headings.len() > 1 && headings.iter().all(|line| line.ends_with(':')), "{headings:?}");
        }
    }

    #[test]
    fn cl_75_a_long_line_goes_on_below_its_text() {
        let line = "      --due <DATE>  The last day, like 2026-12-31, or none of them at all";
        assert_eq!(fitted(line, 50), "      --due <DATE>  The last day, like 2026-12-31,\n                    or none of them at all\n");
        assert_eq!(fitted("short", 50), "short\n");
    }
}
