use std::collections::VecDeque;
use std::time::Duration;

/// How many frames are remembered.
const KEPT: usize = 64;
/// Fewer say nothing: the first ones are slow, since the module prepares its fonts then.
const ENOUGH: usize = 16;

/// How long the last frames of a panel took.
#[derive(Default)]
pub(crate) struct FrameTimes {
    last: VecDeque<Duration>,
    upper_quarter: Option<Duration>,
}

impl FrameTimes {
    pub(crate) fn add(&mut self, time: Duration) {
        if self.last.len() == KEPT {
            self.last.pop_front();
        }
        self.last.push_back(time);
        if self.last.len() >= ENOUGH {
            let mut sorted: Vec<Duration> = self.last.iter().copied().collect();
            sorted.sort_unstable();
            self.upper_quarter = sorted.get(sorted.len() * 3 / 4).copied();
        }
    }

    /// The time that a quarter of the frames took, or more.
    pub(crate) fn upper_quarter(&self) -> Option<Duration> {
        self.upper_quarter
    }
}

#[cfg(test)]
#[path = "frame_times_tests.rs"]
mod frame_times_tests;
