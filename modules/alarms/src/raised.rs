//! Which alarms the user has to hear of, wherever they look.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use historian_data::Alarm;

/// The usual time from one notification to the next.
const PAUSE: Duration = Duration::from_secs(5);
/// Alarms that a notification names. Of others, it has only the number.
const MAX_NAMES: usize = 5;

/// Remembers which alarms the user has heard of.
///
/// An alarm is told once, until somebody acknowledges it. So one that comes and goes all the time does not fill the
/// window.
#[derive(Debug)]
pub(crate) struct Raised {
    /// The time from one notification to the next, at least. What happens in between is told together.
    pause: Duration,
    /// Those that nobody has acknowledged since they were told.
    told: BTreeSet<String>,
    /// What was measured, for those that have to be told, by name.
    waiting: BTreeMap<String, String>,
    /// When something was told last.
    last: Option<Instant>,
}

/// What to do now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Due {
    Nothing,
    /// Look again after this time.
    Later(Duration),
    /// Tell the user this, and then call [`Raised::was_told`].
    Now(String),
}

impl Default for Raised {
    fn default() -> Self {
        Self::new(PAUSE)
    }
}

impl Raised {
    pub(crate) fn new(pause: Duration) -> Self {
        Self {
            pause,
            told: BTreeSet::new(),
            waiting: BTreeMap::new(),
            last: None,
        }
    }

    /// Notes how all alarms are now.
    pub(crate) fn hear(&mut self, alarms: &[Alarm]) {
        let new = || alarms.iter().filter(|alarm| alarm.state.is_new());
        let names: BTreeSet<&str> = new().map(|alarm| alarm.name.as_str()).collect();
        self.told.retain(|name| names.contains(name.as_str()));
        // If somebody was faster, there is nothing to tell any more.
        self.waiting.retain(|name, _| names.contains(name.as_str()));
        for alarm in new().filter(|alarm| !self.told.contains(&alarm.name)) {
            self.waiting.insert(alarm.name.clone(), alarm.value.clone());
        }
    }

    pub(crate) fn due(&self, now: Instant) -> Due {
        if self.waiting.is_empty() {
            return Due::Nothing;
        }
        let since = self.last.map(|last| now.saturating_duration_since(last));
        match since.and_then(|since| self.pause.checked_sub(since)) {
            Some(rest) if !rest.is_zero() => Due::Later(rest),
            _ => Due::Now(self.text()),
        }
    }

    /// Notes that the user was told, or that this was tried. If it did not work, it is due again after a pause.
    pub(crate) fn was_told(&mut self, now: Instant, has_worked: bool) {
        self.last = Some(now);
        if has_worked {
            self.told
                .extend(std::mem::take(&mut self.waiting).into_keys());
        }
    }

    fn text(&self) -> String {
        let count = self.waiting.len();
        let mut lines = self.waiting.iter().map(|(name, value)| {
            if value.is_empty() {
                name.clone()
            } else {
                format!("{name}: {value}")
            }
        });
        if count == 1 {
            return format!("Alarm: {}", lines.next().unwrap_or_default());
        }
        let mut text = format!("{count} alarms:");
        for line in lines.by_ref().take(MAX_NAMES) {
            text.push('\n');
            text.push_str(&line);
        }
        if count > MAX_NAMES {
            text.push_str(&format!("\nand {} more", count - MAX_NAMES));
        }
        text
    }
}

#[cfg(test)]
#[path = "raised_tests.rs"]
mod raised_tests;
