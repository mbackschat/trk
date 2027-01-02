//! The lines about `trk` for `CLAUDE.md` or `AGENTS.md`, and whether a file has them as they are now (AI-03).
use super::{Exit, session::here};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs};

const TEXT: &str = include_str!("guide-agents.md");

/// What only this repository needs. A queue or a tracker of one person is not in it, because the lines are versioned.
fn own() -> Vec<String> {
    let trackers = here().map(|project| project.for_everybody()).unwrap_or_default();
    let mut lines = Vec::new();
    if let Some((_, Some(queue))) = trackers.first() {
        lines.push(format!(
            "- `trk next` gives only the work of this repository, the queue `{queue}`. Other work: `trk next ID --view none`. Work for several repositories is one issue with the label of each."
        ));
    }
    if let [(usual, _), others @ ..] = trackers.as_slice()
        && let Some((other, _)) = others.first()
    {
        let names = others.iter().map(|(name, _)| format!("`{name}`")).collect::<Vec<_>>().join(", ");
        lines.push(format!("- The usual tracker is `{usual}`. There are also {names}: `TRK_TRACKER={other} trk ls`."));
    }
    lines
}

pub fn text() -> String {
    own().into_iter().fold(TEXT.to_owned(), |text, line| text + &line + "\n")
}

/// The first 12 digits of each text that an earlier version printed. Whoever changes the text adds the digest of the one before.
const EARLIER: [&str; 12] = [
    "3e1aa639c48e",
    "ed763a5d911b",
    "a704689f86fe",
    "c5d5c459c1e3",
    "eeaba424dd64",
    "8b60cdef75eb",
    "ac0406d217bb",
    "1df04aed57c4",
    "a6c743db1159",
    "b6610605450e",
    "fdb0b6d08c15",
    "c2f080f91300",
];

fn digest(text: &str) -> String {
    Sha256::digest(text.trim_end()).iter().take(6).map(|byte| format!("{byte:02x}")).collect()
}

/// The part of a file that begins with our heading and is about `trk`, up to the next heading of the same rank.
fn part(file: &str) -> Option<String> {
    // The second one is that of all texts until 2026-12-31.
    let headings = [TEXT.lines().next().unwrap_or_default(), "## Tasks"];
    let lines: Vec<_> = file.lines().map(str::trim_end).collect();
    let ends = |line: &&&str| !(line.starts_with("# ") || line.starts_with("## "));
    let starts = lines.iter().enumerate().filter(|(_, line)| headings.contains(line)).map(|(at, _)| at);
    let parts = starts.map(|at| std::iter::once(&lines[at]).chain(lines[at + 1..].iter().take_while(ends)).copied().collect::<Vec<_>>().join("\n"));
    parts.into_iter().find(|part| part.contains("`trk "))
}

/// Says what to do in one line, and which lines differ. It writes nothing, because the file belongs to the project.
pub fn check(path: &str) -> Result<String, Exit> {
    let text = fs::read_to_string(path).map_err(|e| Exit::usage(format!("{path}: {e}")))?;
    let Some(found) = part(&text) else {
        // Claude Code and Gemini CLI include another file by such a line, so the lines are there.
        let beside = |name: &str| std::path::Path::new(path).with_file_name(name.trim_start_matches("./")).display().to_string();
        let mut included = text.lines().filter_map(|line| line.trim().strip_prefix('@')).map(beside);
        if let Some(other) = included.find(|other| other != path && fs::read_to_string(other).is_ok_and(|text| part(&text).is_some())) {
            return check(&other);
        }
        let own = if text.contains("trk next") { "has lines of its own about trk. Compare them" } else { "has no lines about trk. Add them" };
        return Err(format!("{path} {own}: trk guide agents").into());
    };
    let own = own();
    let common = found.lines().filter(|line| !own.iter().any(|one| one == line)).collect::<Vec<_>>().join("\n");
    if EARLIER.contains(&digest(&common).as_str()) {
        return Err(format!("{path} has the lines of an earlier version. Replace them: trk guide agents").into());
    }
    let lines = |text: &str| text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect::<BTreeSet<_>>();
    let (theirs, ours) = (lines(&found), lines(&(TEXT.to_owned() + &own.join("\n"))));
    // Their order and the space between them are up to the project.
    if theirs == ours {
        return Ok(format!("{path} has the current lines\n"));
    }
    let list = |sign: &str, lines: Vec<&String>| lines.iter().map(|line| format!("\n{sign} {line}")).collect::<String>();
    // In the order of the texts, not of the alphabet.
    let missing = list("-", ours.difference(&theirs).collect());
    let more = list("+", theirs.difference(&ours).collect());
    Err(format!("{path} has been changed. Take over what is missing (-) if it is not on purpose:{missing}{more}").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If this fails, add the digest that is expected here to EARLIER, and then put the new one here.
    #[test]
    fn ai_03_an_earlier_text_stays_known() {
        assert_eq!(digest(TEXT), "148df2e70a25");
    }
}
