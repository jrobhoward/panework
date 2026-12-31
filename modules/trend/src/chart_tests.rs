#![allow(non_snake_case)]

use proptest::prelude::*;
use rstest::rstest;

use super::*;

fn chart(tags: &[&str]) -> Chart {
    let mut chart = Chart::new(10_000 * SECOND);
    assert_eq!(chart.add(tags.iter().copied()), 0);
    chart
}

fn series(unit: &str, values: &[(f64, f64)]) -> Series {
    Series {
        unit: unit.to_owned(),
        is_reduced: false,
        times: (10..).step_by(10).take(values.len()).collect(),
        low: values.iter().map(|(low, _)| *low).collect(),
        high: values.iter().map(|(_, high)| *high).collect(),
    }
}

fn answer(chart: &mut Chart, series: Vec<Option<Series>>) {
    let tags = chart.wanted(1).unwrap().tags;
    chart.show(tags, Ok(Values { series }));
}

fn colors(chart: &Chart) -> Vec<(&str, usize)> {
    let tags = chart.setup().tags.iter();
    tags.map(|tag| (tag.name.as_str(), tag.color)).collect()
}

#[test]
fn add____after_one_was_removed____others_keep_their_colours() {
    let mut chart = chart(&["a", "b", "c"]);

    chart.remove("b");
    chart.add(["c", "d"]);

    assert_eq!(colors(&chart), [("a", 0), ("c", 2), ("d", 1)]);
}

#[test]
fn add____more_than_there_are_colours____says_how_many_are_missing() {
    let names: Vec<String> = (0..10).map(|number| number.to_string()).collect();
    let mut chart = chart(&[]);

    let left_out = chart.add(names.iter().map(String::as_str));

    assert_eq!(left_out, 2);
    assert_eq!(chart.setup().tags.len(), MAX_LINES);
}

#[test]
fn follow____time_goes_on____moves_only_by_whole_steps() {
    const NOW: Time = 1_000_000 * SECOND;
    let mut chart = chart(&["a"]);
    chart.set_follows(true, NOW);
    assert_eq!(chart.setup().to, NOW);

    // An hour with 1200 points: one of them is 3 seconds.
    assert_eq!(chart.follow(NOW + SECOND, 1200), Some(2 * SECOND));
    assert_eq!(chart.setup().to, NOW);
    assert_eq!(chart.follow(NOW + 4 * SECOND, 1200), Some(3 * SECOND));
    assert_eq!(chart.setup().to, NOW + 4 * SECOND);
    assert_eq!(chart.length(), DEFAULT_LENGTH);

    // The limits. A clock that was set back is followed at once.
    assert_eq!(chart.follow(NOW, 50_000), Some(SECOND));
    assert_eq!(chart.follow(NOW, 1), Some(5 * SECOND));
    assert_eq!(chart.setup().to, NOW);
}

#[test]
fn zoom____follows_the_time____still_ends_now_and_pan_stops_that() {
    const NOW: Time = 1_000_000 * SECOND;
    let mut chart = chart(&["a"]);
    chart.set_follows(true, NOW);

    chart.zoom(0.5, 0.0);
    // The user has only pressed the button of the mouse.
    chart.pan(0.0);
    assert!(chart.setup().follows);
    assert_eq!(
        (chart.setup().to, chart.length()),
        (NOW, DEFAULT_LENGTH / 2)
    );
    chart.pan(-0.1);

    assert!(!chart.setup().follows);
    assert_eq!(chart.follow(NOW + SECOND, 1), None);
}

/// Charts that were saved before there was such a setting.
#[test]
fn setup____saved_without_follows____does_not_follow() {
    let setup: Setup = serde_json::from_str(r#"{"tags":[],"from":1,"to":2}"#).unwrap();

    assert!(!setup.follows && setup.is_valid());
}

#[test]
fn show____gaps____break_the_line() {
    let mut chart = chart(&["a"]);
    let gap = (f64::NAN, f64::NAN);

    let values = [gap, (1.0, 1.0), (3.0, 3.0), gap, gap, (2.0, 2.0)];
    answer(&mut chart, vec![Some(series("m", &values))]);

    let line = chart.line("a").unwrap();
    let lengths: Vec<usize> = line.pieces.iter().map(Vec::len).collect();
    assert_eq!(lengths, [2, 1]);
    assert_eq!(line.extremes, Some((1.0, 3.0)));
}

#[test]
fn show____lowest_and_highest____begin_with_the_nearer_one() {
    let mut chart = chart(&["a"]);

    answer(
        &mut chart,
        vec![Some(series("m", &[(1.0, 5.0), (2.0, 6.0), (0.0, 1.0)]))],
    );

    let piece = &chart.line("a").unwrap().pieces[0];
    let values: Vec<f64> = piece.iter().map(|point| point.y).collect();
    assert_eq!(values, [1.0, 5.0, 6.0, 2.0, 1.0, 0.0]);
}

#[test]
fn at____time____is_the_last_value_before() {
    let mut chart = chart(&["a"]);
    let gap = (f64::NAN, f64::NAN);
    answer(&mut chart, vec![Some(series("m", &[(1.0, 2.0), gap]))]);

    let line = chart.line("a").unwrap();

    let values = [9, 10, 19, 20, 99].map(|time| line.at(time));
    assert_eq!(
        values,
        [None, Some((1.0, 2.0)), Some((1.0, 2.0)), None, None]
    );
}

#[rstest]
#[case::between_two(15, Some(1.0))]
#[case::last_one(20, Some(2.0))]
#[case::as_long_as_the_one_before(30, Some(2.0))]
#[case::nothing_more_came(31, None)]
#[case::too_early(9, None)]
fn at____around_the_last_value____ends_when_the_next_one_is_missing(
    #[case] seconds: Time,
    #[case] expected: Option<f64>,
) {
    let series = Series {
        times: vec![10 * SECOND, 20 * SECOND],
        low: vec![1.0, 2.0],
        high: vec![1.0, 2.0],
        ..Series::default()
    };
    let line = Line::new("a".to_owned(), Some(series));

    let value = line.at(seconds * SECOND);

    assert_eq!(value, expected.map(|value| (value, value)));
    // Without the pointer, the chart shows the last one.
    assert_eq!(line.last_before(99 * SECOND), Some((2.0, 2.0)));
    assert_eq!(line.last_before(20 * SECOND), Some((1.0, 1.0)));
}

#[test]
fn units____several_tags____are_in_order_without_unknown_ones() {
    let mut chart = chart(&["a", "b", "c", "d"]);

    let [bar, celsius] = ["bar", "°C"].map(|unit| Some(series(unit, &[(1.0, 1.0)])));
    answer(&mut chart, vec![bar.clone(), celsius, None, bar]);

    assert_eq!(chart.units(), ["bar", "°C"]);
    let colors: Vec<usize> = chart.lines_with("bar").map(|(color, _)| color).collect();
    assert_eq!(colors, [0, 3]);
}

#[test]
fn show____tag_was_removed_meanwhile____stays_away() {
    let mut chart = chart(&["a", "b"]);
    let tags = chart.wanted(1).unwrap().tags;
    chart.remove("a");

    let one = || Some(series("m", &[(1.0, 1.0)]));
    let series = vec![one(), one()];
    chart.show(tags, Ok(Values { series }));

    assert!(chart.line("a").is_none());
    assert!(chart.line("b").is_some());
}

#[test]
fn show____error_or_nonsense____keeps_the_old_values() {
    let mut chart = chart(&["a"]);
    answer(&mut chart, vec![Some(series("m", &[(1.0, 1.0)]))]);

    answer(&mut chart, vec![]);
    assert!(chart.problem.is_some());
    chart.show(vec!["a".to_owned()], Err("no connection".to_owned()));

    assert_eq!(chart.problem.as_deref(), Some("no connection"));
    assert!(chart.line("a").is_some());
}

#[test]
fn is_valid____setups____only_possible_ones() {
    let good = chart(&["a", "b"]).setup().clone();
    let with = |change: fn(&mut Setup)| {
        let mut setup = good.clone();
        change(&mut setup);
        setup.is_valid()
    };

    assert!(good.is_valid());
    assert!(!with(|setup| setup.to = setup.from));
    assert!(!with(|setup| setup.tags[1].color = 0));
    assert!(!with(|setup| setup.tags[1].color = MAX_LINES));
    assert!(!with(|setup| setup.tags[1].name = "a".to_owned()));
}

#[test]
fn zoom____at_a_place____keeps_the_time_there() {
    let mut chart = chart(&[]);
    chart.set_range(1000 * SECOND, 2000 * SECOND);

    chart.zoom(0.5, 0.25);
    let inner = (chart.setup().from, chart.setup().to);
    chart.zoom(2.0, 0.25);

    assert_eq!(inner, (1125 * SECOND, 1625 * SECOND));
    assert_eq!(chart.setup().from, 1000 * SECOND);
    assert_eq!(chart.setup().to, 2000 * SECOND);
}

#[test]
fn pan____part____moves_by_that_much_until_the_limit() {
    let mut chart = chart(&[]);
    chart.set_range(1000 * SECOND, 2000 * SECOND);

    chart.pan(-0.5);
    assert_eq!(chart.setup().from, 500 * SECOND);
    chart.pan(-1.0);

    assert_eq!(chart.setup().from, 0);
    assert_eq!(chart.length(), 1000 * SECOND);
}

proptest! {
    #[test]
    fn set_range____anything____is_possible_afterwards(
        from: Time, to: Time, factor: f64, place in 0.0..=1.0_f64, part: f64,
    ) {
        let mut chart = Chart::default();

        chart.set_range(from, to);
        prop_assert!(chart.setup().is_valid());
        chart.zoom(factor, place);
        prop_assert!(chart.setup().is_valid());
        chart.pan(part);

        prop_assert!(chart.setup().is_valid());
    }
}

#[test]
fn title____tags____is_short() {
    let titles = [&[][..], &["Line 1/Tank/Level"], &["Tank/", "b", "c"]];

    let titles = titles.map(|tags| chart(tags).title());

    assert_eq!(titles, ["Chart", "Level", "Tank and 2 more"]);
}
