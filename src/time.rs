use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::{
    fmt,
    mem::MaybeUninit,
    str::FromStr,
    sync::Once,
    time::{SystemTime, UNIX_EPOCH},
};

/// A UTC instant in whole seconds, written like `2026-12-27T19:20:00Z`, so that records stay readable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time(pub u64);

impl Time {
    /// The last instant the four-digit year in the stored timestamp can represent.
    pub(crate) const MAX: Self = Self(253_402_300_799);

    pub(crate) fn now() -> Result<Self, String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| "this machine's clock is before 1970")?;
        let instant = Self(now.as_secs());
        if instant > Self::MAX {
            return Err("this machine's clock is after 9999".into());
        }
        Ok(instant)
    }

    pub(crate) fn deadline(self, amount: u64, seconds_per_unit: u64) -> Option<Self> {
        let at = Self(self.0.checked_add(amount.checked_mul(seconds_per_unit)?)?);
        (at <= Self::MAX).then_some(at)
    }

    /// The instant a period begins that ends now, given as a length or a date.
    pub fn since(self, text: &str) -> Result<Self, String> {
        let length = text.char_indices().next_back().and_then(|(end, unit)| {
            let seconds = [('h', 3_600), ('d', 86_400), ('w', 604_800)].iter().find(|(name, _)| *name == unit)?.1;
            text[..end].parse::<u64>().ok()?.checked_mul(seconds)
        });
        let date = || format!("{text}T00:00:00Z").parse().ok();
        length
            .map(|seconds| Self(self.0.saturating_sub(seconds)))
            .or_else(date)
            .ok_or_else(|| format!("\"{text}\" is no period. Use 12h, 7d, 4w or a date such as 2026-12-01"))
    }

    /// The instant until which something is put off, given in the same way. The inner `None` ends that.
    pub fn until(self, text: &str) -> Result<Option<Self>, String> {
        if text.eq_ignore_ascii_case("none") {
            return Ok(None);
        }
        if let Ok(instant) = text.parse() {
            return Ok(Some(instant));
        }
        if let Some(minutes) = text.strip_suffix('m').and_then(|count| count.parse::<u64>().ok()) {
            return self.deadline(minutes, 60).map(Some).ok_or_else(|| format!("\"{text}\" is too long"));
        }
        let at = self.since(text)?;
        // A length counts from now on, a date is what it says.
        Ok(Some(if text.ends_with(['h', 'd', 'w']) { self.plus(self.0.saturating_sub(at.0)) } else { at }))
    }

    pub fn plus(self, seconds: u64) -> Self {
        Self(self.0 + seconds)
    }

    /// The instant as a person reads it, in the zone of this computer or of `TZ`, with the offset that held then: `2027-01-01 14:05`.
    /// Without an offset `(UTC)` follows, because for a zone that it does not know the system silently takes UTC.
    pub(crate) fn local(self) -> String {
        // POSIX does not make localtime_r read TZ, so tzset comes first. The libc crate declares it only for Windows (0.2.191).
        unsafe extern "C" {
            fn tzset();
        }
        static ZONE: Once = Once::new();
        // The type comes from localtime_r, because the libc crate marks the name time_t as deprecated for musl.
        let Ok(seconds) = self.0.try_into() else { return self.utc() };
        let mut parts = MaybeUninit::<libc::tm>::zeroed();
        // SAFETY: tzset takes nothing, and localtime_r fills the structure or returns null, which is checked. The program never changes its
        // environment, which both read.
        let parts = unsafe {
            ZONE.call_once(|| tzset());
            if libc::localtime_r(&raw const seconds, parts.as_mut_ptr()).is_null() {
                return self.utc();
            }
            parts.assume_init()
        };
        if parts.tm_gmtoff == 0 {
            return self.utc();
        }
        let (year, month) = (parts.tm_year + 1900, parts.tm_mon + 1);
        format!("{year:04}-{month:02}-{:02} {:02}:{:02}", parts.tm_mday, parts.tm_hour, parts.tm_min)
    }

    /// The same for a file that is read anywhere: `2027-01-01 13:05 (UTC)`.
    pub(crate) fn utc(self) -> String {
        self.to_string()[..16].replace('T', " ") + " (UTC)"
    }

    /// When a day such as `2027-01-31` begins for the person at this computer. None if the text is no day.
    pub(crate) fn local_day(day: &str) -> Option<Self> {
        let midnight: Self = format!("{day}T00:00:00Z").parse().ok()?;
        // No zone is a whole day away from UTC. Searching for the first instant of the day also finds it where the clocks skip midnight.
        let (mut before, mut at) = (midnight.0.saturating_sub(86_400), midnight.0 + 86_400);
        while before < at {
            let middle = before.midpoint(at);
            if &Self(middle).local()[..10] < day { before = middle + 1 } else { at = middle }
        }
        Some(Self(at))
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        // Days to a date, after Howard Hinnant's "chrono-compatible low-level date algorithms". Years start in March there, so leap days come last.
        let (days, seconds) = (self.0 / 86_400 + 719_468, self.0 % 86_400);
        let (era, day) = (days / 146_097, days % 146_097);
        let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let day = day - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = era * 400 + year + u64::from(month <= 2);
        write!(f, "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", seconds / 3_600, seconds / 60 % 60, seconds % 60)
    }
}

impl FromStr for Time {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || format!("\"{text}\" is not a time like 2026-12-27T19:20:00Z");
        let part = |range: std::ops::Range<usize>| text.get(range).and_then(|t| t.parse::<u64>().ok()).ok_or_else(invalid);
        let (year, month, day) = (part(0..4)?, part(5..7)?, part(8..10)?);
        if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(invalid());
        }
        let shifted = if month <= 2 { year - 1 } else { year };
        let of_era = shifted % 400;
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let days = shifted / 400 * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
        let time = Self(days * 86_400 + part(11..13)? * 3_600 + part(14..16)? * 60 + part(17..19)?);
        // Writing it again also catches wrong separators and dates such as February 30.
        if time.to_string() == text { Ok(time) } else { Err(invalid()) }
    }
}

impl Serialize for Time {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Time {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(D::Error::custom)
    }
}
