//! What the add-on for Codex CLI in `integrations/codex` calls. Codex hands an event over as JSON, and `trk` reads it itself, so that the
//! add-on needs neither a script nor a program to run one.
use super::{Exit, issues};
use clap::Subcommand;
use serde::Deserialize;
use std::io::Read;

#[derive(Subcommand)]
pub enum Codex {
    /// Counts the tokens of the request that a hook of Codex reports
    Tokens,
}

#[derive(Deserialize)]
struct Event {
    /// That of the parent in a subagent, which works for the same claims.
    session_id: String,
    token_usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    /// With those from the cache.
    input_tokens: u64,
    cached_input_tokens: u64,
    output_tokens: u64,
}

impl Codex {
    pub fn run(&self) -> Result<String, Exit> {
        let Self::Tokens = self;
        let mut event = String::new();
        // It runs beside each request in every folder. An error would stand in the conversation again and again, and nobody could mend it there.
        if std::io::stdin().read_to_string(&mut event).is_ok()
            && let Ok(event) = serde_json::from_str::<Event>(&event)
        {
            // The start of a session has none. It says that all of them are counted from here on.
            let tokens = event
                .token_usage
                .map_or([0; 3], |used| [used.input_tokens.saturating_sub(used.cached_input_tokens), used.cached_input_tokens, used.output_tokens]);
            let _ = issues::spent(Some(event.session_id), tokens);
        }
        Ok(String::new())
    }
}
