//! Lines without gaps in the Terminal of macOS. With more space between its rows it stretches only the lines of its own set of characters, and
//! not those of the font (seen on 2027-01-02, idea from Backlog.md, whose library always uses that set).
use std::io::{self, Write};

/// The set of a VT100 for lines, and back to letters.
const ON: &str = "\x1b(0";
const OFF: &str = "\x1b(B";
/// That set has no round corners, and the square ones join what they stand between.
const SET: [(char, char); 15] = [
    ('│', 'x'),
    ('─', 'q'),
    ('╭', 'l'),
    ('╮', 'k'),
    ('╰', 'm'),
    ('╯', 'j'),
    ('┌', 'l'),
    ('┐', 'k'),
    ('└', 'm'),
    ('┘', 'j'),
    ('├', 't'),
    ('┤', 'u'),
    ('┬', 'w'),
    ('┴', 'v'),
    ('┼', 'n'),
];

/// Writes to the terminal, and lines in its own set if it is that Terminal. Others get the characters as they are, because they draw them without
/// gaps and not all of them know the set.
pub struct Lines<W> {
    to: W,
    own: bool,
    /// Whether the set for lines is on.
    on: bool,
}

impl<W: Write> Lines<W> {
    pub fn new(to: W) -> Self {
        Self::of(to, std::env::var_os("TERM_PROGRAM").is_some_and(|name| name == "Apple_Terminal"))
    }

    fn of(to: W, own: bool) -> Self {
        Self { to, own, on: false }
    }
}

impl<W: Write> Write for Lines<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let Some(text) = std::str::from_utf8(bytes).ok().filter(|_| self.own) else { return self.to.write(bytes) };
        let mut out = String::with_capacity(text.len());
        for letter in text.chars() {
            let line = SET.iter().find(|(line, _)| *line == letter).map(|(_, own)| *own);
            if line.is_some() != self.on {
                self.on = line.is_some();
                out.push_str(if self.on { ON } else { OFF });
            }
            out.push(line.unwrap_or(letter));
        }
        self.to.write_all(out.as_bytes())?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        // What others write then, such as the shell, is letters again.
        if std::mem::take(&mut self.on) {
            self.to.write_all(OFF.as_bytes())?;
        }
        self.to.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI-59
    #[test]
    fn lines_are_in_the_own_set_only_where_that_joins_them() {
        for (own, expected) in [(true, "a\x1b(0lqqk\x1b(Bb\x1b[2mx\x1b(0x\x1b(B"), (false, "a╭──╮b\x1b[2mx│")] {
            let mut lines = Lines::of(Vec::new(), own);
            for part in ["a", "╭", "──", "╮", "b", "\x1b[2m", "x", "│"] {
                lines.write_all(part.as_bytes()).unwrap();
            }
            lines.flush().unwrap();
            lines.flush().unwrap();
            assert_eq!(String::from_utf8(lines.to).unwrap(), expected);
        }
    }
}
