//! Values that nobody has measured. They are calculated from the time alone, so the same question always gets the same
//! answer, and nothing has to be stored.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use historian_data::{SECOND, Series, Tag, Time};

use crate::reduce::{Reducer, Sample};

const MINUTE: Time = 60 * SECOND;
const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;
/// There are no values before this: the start of 2020 in UTC.
pub(crate) const START: Time = 1_577_836_800 * SECOND;
/// Values that are calculated for one tag and request, at most. For a long range, some in between are left out.
const MAX_SAMPLES: i64 = 500_000;

/// A made-up plant.
#[derive(Debug)]
pub(crate) struct Simulation {
    signals: BTreeMap<String, Signal>,
}

#[derive(Debug)]
struct Signal {
    unit: &'static str,
    description: &'static str,
    /// The time from one value to the next.
    interval: Time,
    /// Makes signals of the same shape differ.
    seed: u64,
    shape: Shape,
}

/// How the values go up and down.
#[derive(Debug, Clone, Copy)]
enum Shape {
    /// Around `middle`, with a daily swing and slower and faster changes.
    Swing { middle: f64, day: f64, noise: f64 },
    /// `full` while a pump runs, and zero otherwise.
    Pump { full: f64 },
    /// From 20 to 90 and back, again and again.
    Tank,
    /// Like `Swing`, but the station fails now and then for an hour.
    Weather { middle: f64, day: f64, noise: f64 },
}

impl Simulation {
    pub(crate) fn new() -> Self {
        let mut signals = BTreeMap::new();
        let mut add = |name: String, unit, description, interval, seed, shape| {
            let signal = Signal {
                unit,
                description,
                interval,
                seed,
                shape,
            };
            signals.insert(name, signal);
        };
        let swing = |middle, day, noise| Shape::Swing { middle, day, noise };
        for line in 1..=2 {
            let plant = format!("Line {line}");
            // Far enough apart for a few signals each.
            let seed = line * 100;
            let boiler = format!("{plant}/Boiler");
            let shape = swing(82.0, 3.0, 4.0);
            add(
                format!("{boiler}/Temperature"),
                "°C",
                "Water at the outlet",
                SECOND,
                seed,
                shape,
            );
            let shape = swing(6.2, 0.2, 0.5);
            add(
                format!("{boiler}/Pressure"),
                "bar",
                "Steam drum",
                SECOND,
                seed + 1,
                shape,
            );
            let shape = swing(55.0, 2.0, 12.0);
            add(
                format!("{boiler}/Water level"),
                "%",
                "Steam drum",
                10 * SECOND,
                seed + 2,
                shape,
            );
            for (number, pump) in (0..).zip(["Pump A", "Pump B"]) {
                // The same seed, since all of it stops together.
                let seed = seed + 10 + number;
                let pump = format!("{plant}/{pump}");
                let shape = |full| Shape::Pump { full };
                add(
                    format!("{pump}/Speed"),
                    "rpm",
                    "Motor shaft",
                    SECOND,
                    seed,
                    shape(1450.0),
                );
                add(
                    format!("{pump}/Current"),
                    "A",
                    "All three phases",
                    SECOND,
                    seed,
                    shape(11.5),
                );
            }
            let tank = format!("{plant}/Tank");
            add(
                format!("{tank}/Level"),
                "%",
                "",
                10 * SECOND,
                seed + 20,
                Shape::Tank,
            );
            let shape = swing(38.0, 1.0, 6.0);
            add(
                format!("{tank}/Temperature"),
                "°C",
                "In the middle",
                10 * SECOND,
                seed + 21,
                shape,
            );
        }
        // The same seed, since the whole station fails.
        let weather = |middle, day, noise| Shape::Weather { middle, day, noise };
        add(
            "Weather/Temperature".to_owned(),
            "°C",
            "On the roof",
            MINUTE,
            1,
            weather(11.0, 6.0, 9.0),
        );
        add(
            "Weather/Humidity".to_owned(),
            "%",
            "On the roof",
            MINUTE,
            1,
            weather(65.0, -12.0, 18.0),
        );
        Self { signals }
    }

    pub(crate) fn tags(&self) -> Vec<Tag> {
        let tags = self.signals.iter().map(|(name, signal)| Tag {
            name: name.clone(),
            unit: signal.unit.to_owned(),
            description: signal.description.to_owned(),
        });
        tags.collect()
    }

    /// The values of a tag until `now`, or `None` if there is no such tag. The range must not be empty.
    pub(crate) fn series(
        &self,
        tag: &str,
        (from, to): (Time, Time),
        points: usize,
        now: Time,
    ) -> Option<Series> {
        let signal = self.signals.get(tag)?;
        // The numbers of values in the range, and of all until now.
        let all = signal.first_from(now.saturating_add(1));
        let first = signal.first_from(from).min(all);
        let end = signal.first_from(to).min(all);
        // The same ones are left out when the range moves.
        let step = divide_up(end - first, MAX_SAMPLES).max(1);
        let mut reducer = Reducer::new(from, to, points);
        let mut number = divide_up(first, step) * step;
        while number < end {
            reducer.add(signal.sample(number));
            number += step;
        }
        let before = (first > 0).then(|| signal.sample(first - 1));
        let after = (end < all).then(|| signal.sample(end));
        Some(reducer.finish(signal.unit, before, after))
    }
}

impl Signal {
    /// The number of the first value that is not before `time`.
    fn first_from(&self, time: Time) -> i64 {
        divide_up(time.saturating_sub(START).max(0), self.interval)
    }

    fn sample(&self, number: i64) -> Sample {
        let time = START + number * self.interval;
        (time, self.value(time))
    }

    fn value(&self, time: Time) -> Option<f64> {
        let swing = |middle: f64, day: f64, noise: f64| {
            // The warmest time is in the afternoon.
            let daily = day * (TAU * (fraction(time, DAY) - 0.35)).sin();
            let slow = 0.6 * smooth(self.seed, time, 7 * HOUR);
            let fast = 0.3 * smooth(self.seed + 1, time, 5 * MINUTE);
            let jitter = 0.1 * random(self.seed + 2, time / self.interval);
            middle + daily + noise * (slow + fast + jitter)
        };
        let value = match self.shape {
            Shape::Swing { middle, day, noise } => swing(middle, day, noise),
            Shape::Pump { full } => {
                // It is switched twice in three hours, at most.
                let runs = random(self.seed, time.div_euclid(3 * HOUR)) > -0.4;
                if runs {
                    full * (1.0 + 0.04 * smooth(self.seed + 1, time, MINUTE))
                } else {
                    0.0
                }
            }
            Shape::Tank => {
                let place = fraction(time + HOUR * random_hours(self.seed), 9 * HOUR);
                // Filling is faster than emptying.
                let level = if place < 0.3 {
                    place / 0.3
                } else {
                    (1.0 - place) / 0.7
                };
                20.0 + 70.0 * level
            }
            Shape::Weather { middle, day, noise } => {
                if random(self.seed + 7, time.div_euclid(HOUR)) > 0.95 {
                    return None;
                }
                swing(middle, day, noise)
            }
        };
        // As an instrument would show it.
        Some((value * 100.0).round() / 100.0)
    }
}

/// Divides numbers that are not negative, and rounds up.
fn divide_up(number: i64, by: i64) -> i64 {
    number / by + i64::from(number % by > 0)
}

/// How much of a period has passed, from 0 to 1.
fn fraction(time: Time, period: Time) -> f64 {
    time.rem_euclid(period) as f64 / period as f64
}

fn random_hours(seed: u64) -> i64 {
    i64::try_from(seed % 9).unwrap_or_default()
}

/// From -1 to 1, with a smooth way from one random number to the next.
fn smooth(seed: u64, time: Time, period: Time) -> f64 {
    let number = time.div_euclid(period);
    let place = fraction(time, period);
    let (from, to) = (random(seed, number), random(seed, number + 1));
    from + (to - from) * place * place * (3.0 - 2.0 * place)
}

/// A number from -1 to 1 that looks random, and is always the same for the same arguments.
fn random(seed: u64, number: i64) -> f64 {
    // The last steps of the generator SplitMix64, which its author has put in the public domain.
    let mut bits = number.cast_unsigned() ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^= bits >> 31;
    bits as f64 / u64::MAX as f64 * 2.0 - 1.0
}

#[cfg(test)]
#[path = "simulation_tests.rs"]
mod simulation_tests;
