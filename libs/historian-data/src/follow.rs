use crate::{SECOND, Time};

/// How often a range moves. In between, it moves by one point.
const SHORTEST_STEP: Time = SECOND;
const LONGEST_STEP: Time = 5 * SECOND;

/// What [`follow`] returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Followed {
    /// The new start and end of the time range. `None` if it is too early for that.
    pub range: Option<(Time, Time)>,
    /// How long to wait until the next time.
    pub wait: Time,
}

/// Moves a time range on so that it ends now, if the last time was long enough ago. `points` is how many values of a
/// tag are shown. The range has to be a possible one, as in a [`View`](crate::View).
///
/// Each step asks the source for all values. A step by less than a point would hardly be seen. But with a range of a
/// day, the user would wait for new values for too long otherwise.
#[must_use]
pub fn follow(from: Time, to: Time, now: Time, points: u32) -> Followed {
    let length = to.saturating_sub(from);
    let step = length / Time::from(points.max(1));
    let step = step.clamp(SHORTEST_STEP, LONGEST_STEP);
    // The clock of the computer can also be set back.
    let is_time = now >= to.saturating_add(step) || now < to;
    let end = if is_time { now } else { to };
    Followed {
        range: is_time.then(|| (now.saturating_sub(length), now)),
        wait: end.saturating_add(step).saturating_sub(now).clamp(1, step),
    }
}

#[cfg(test)]
#[path = "follow_tests.rs"]
mod follow_tests;
