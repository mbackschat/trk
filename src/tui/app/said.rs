//! The sentence in the last line. It stays until the next key.

/// Seen before the words are read, by sign and color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Done,
    /// The key has changed nothing, and the words say why.
    No,
    /// Something did not work that should have.
    Failed,
    /// Nobody has to do anything about it.
    Told,
}

impl Tone {
    pub fn sign(self) -> &'static str {
        match self {
            Self::Done => "✔",
            Self::No => "!",
            Self::Failed => "✘",
            Self::Told => "·",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub tone: Tone,
    pub words: String,
}

impl Said {
    pub fn done(words: String) -> Self {
        Self { tone: Tone::Done, words }
    }

    pub fn no(words: String) -> Self {
        Self { tone: Tone::No, words }
    }

    pub fn failed(words: String) -> Self {
        Self { tone: Tone::Failed, words }
    }

    pub fn told(words: String) -> Self {
        Self { tone: Tone::Told, words }
    }
}

impl std::ops::Deref for Said {
    type Target = str;

    fn deref(&self) -> &str {
        &self.words
    }
}
