//! Token counts of runs, as an outside program reports them and `trk stats` adds them up (BU-27).
use serde::{Deserialize, Serialize};
use std::{fmt, ops::Add};

/// Keep each ordinary count numeric. Overflow in one dimension cannot invalidate the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Count {
    #[serde(rename = "overflow")]
    Overflow,
    #[serde(untagged)]
    Exact(u64),
}

impl Default for Count {
    fn default() -> Self {
        Self::Exact(0)
    }
}

impl Add for Count {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => a.checked_add(b).map_or(Self::Overflow, Self::Exact),
            _ => Self::Overflow,
        }
    }
}

/// Cached input is counted separately from new input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub input: Count,
    pub cached: Count,
    pub output: Count,
}

impl Add for Tokens {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self { input: self.input + other.input, cached: self.cached + other.cached, output: self.output + other.output }
    }
}

/// Rounded to three or four signs each.
impl fmt::Display for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let short = |count: Count| {
            let Count::Exact(n) = count else { return String::from("overflow") };
            match n {
                0..1_000 => n.to_string(),
                1_000..1_000_000 => format!("{}k", (n + 500) / 1_000),
                _ => format!("{}.{}M", n / 1_000_000, n / 100_000 % 10),
            }
        };
        write!(f, "{} input, {} cached input, {} output", short(self.input), short(self.cached), short(self.output))
    }
}
