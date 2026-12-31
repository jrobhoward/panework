#![allow(non_snake_case)]

use historian_data::{Series, Values};
use modshell_sdk::egui::epaint::{Mesh, Primitive, Vertex};
use modshell_sdk::egui::{Context, Pos2, RawInput};
use proptest::prelude::*;
use rstest::rstest;

use super::*;

#[rstest]
#[case::whole_numbers((-2.0, 11.0), 100.0, &[0.0, 5.0, 10.0])]
#[case::fractions((5.95, 6.35), 120.0, &[6.0, 6.1, 6.2, 6.3])]
#[case::large_numbers((1380.0, 1520.0), 80.0, &[1400.0, 1450.0, 1500.0])]
#[case::not_at_the_edge((0.0, 10.0), 100.0, &[5.0])]
#[case::no_space((0.0, 1.0), 0.0, &[])]
#[case::impossible((0.0, f64::INFINITY), 100.0, &[])]
fn value_marks____range____are_round(
    #[case] (low, high): (f64, f64),
    #[case] height: f32,
    #[case] expected: &[f64],
) {
    let marks = value_marks(low, high, height);

    assert_eq!(marks.len(), expected.len(), "{marks:?}");
    for (mark, expected) in marks.iter().zip(expected) {
        assert!((mark.value - expected).abs() < 1e-9, "{marks:?}");
    }
}

#[rstest]
#[case(79.5, 0.5, "79.5")]
#[case(6.100_000_000_000_000_5, 0.1, "6.1")]
#[case(-0.000_000_1, 20.0, "0")]
#[case(1400.0, 50.0, "1400")]
#[case(0.002, 0.002, "0.002")]
fn mark_text____value____has_the_decimals_of_the_step(
    #[case] value: f64,
    #[case] step_size: f64,
    #[case] expected: &str,
) {
    assert_eq!(mark_text(GridMark { value, step_size }), expected);
}

#[rstest]
#[case("Line 1/Pump A/Speed", 30, "Line 1/Pump A/Speed")]
#[case("Line 1/Pump A/Speed", 15, "…/Pump A/Speed")]
#[case("Line 1/Pump A/Speed", 3, "…/Speed")]
#[case("Speed", 3, "Speed")]
fn shorten____name____keeps_the_end(
    #[case] name: &str,
    #[case] space: usize,
    #[case] expected: &str,
) {
    let short = shorten(name, |text| text.chars().count() <= space);

    assert_eq!(short, expected);
}

#[rstest]
#[case::nothing(&[], (-0.05, 1.05))]
#[case::several(&[(0.0, 10.0), (5.0, 20.0)], (-1.0, 21.0))]
#[case::all_the_same(&[(0.0, 0.0)], (-0.05, 0.05))]
#[case::large(&[(1000.0, 1000.0)], (950.0, 1050.0))]
fn scale____values____has_space_around_them(
    #[case] extremes: &[(f64, f64)],
    #[case] expected: (f64, f64),
) {
    assert_eq!(scale(extremes.iter().copied()), expected);
}

/// A database can hold anything, and the axis must have an end all the same.
#[rstest]
#[case::everything(f64::MIN, f64::MAX)]
#[case::largest(f64::MAX, f64::MAX)]
#[case::smallest(5e-324, 5e-324)]
fn scale____extreme_values____has_two_ends(#[case] low: f64, #[case] high: f64) {
    let (from, to) = scale([(low, high)].into_iter());

    assert!(
        from.is_finite() && to.is_finite() && from < to,
        "{from} {to}"
    );
    assert!((to - from).is_finite());
}

/// Draws a line of the first colour through these points, over an area of 1000 by 400 points. The range is from 0 to 100
/// seconds. Returns whether the line covers a place of the area where the values are drawn. That is given in parts of its
/// width and height, from the lower left.
fn covers(points: &[(Time, f64)], place: [f32; 2]) -> bool {
    let (times, values): (Vec<Time>, Vec<f64>) = points.iter().copied().unzip();
    let mut chart = Chart::new(100 * SECOND);
    chart.set_range(0, 100 * SECOND);
    chart.add(["a"]);
    let series = Series {
        times,
        low: values.clone(),
        high: values,
        ..Series::default()
    };
    let series = vec![Some(series)];
    chart.show(vec!["a".to_owned()], Ok(Values { series }));
    let clock = Clock::default();
    let context = Context::default();
    let mut area = Rect::NOTHING;
    let mut line_color = Color32::TRANSPARENT;
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 400.0))),
        ..RawInput::default()
    };

    let mut output = context.run_ui(input, |ui| {
        line_color = color(ui, 0);
        area = plot(ui, &chart, &clock, "", 400.0, true).1;
    });

    // Nothing is painted, so nobody needs the font.
    output.textures_delta.clear();
    let [right, up] = place;
    let place = pos2(
        area.left() + area.width() * right,
        area.bottom() - area.height() * up,
    );
    let primitives = context.tessellate(output.shapes, output.pixels_per_point);
    primitives.iter().any(|clipped| match &clipped.primitive {
        Primitive::Mesh(mesh) => is_inside(mesh, line_color, place),
        _ => false,
    })
}

/// Whether a triangle with this colour covers the place.
fn is_inside(mesh: &Mesh, color: Color32, place: Pos2) -> bool {
    let (triangles, _) = mesh.indices.as_chunks::<3>();
    triangles.iter().any(|triangle| {
        let corners = [0, 1, 2].map(|corner| mesh.vertices[triangle[corner] as usize]);
        let side = |a: Vertex, b: Vertex| {
            let (along, to_place) = (b.pos - a.pos, place - a.pos);
            along.x * to_place.y - along.y * to_place.x
        };
        let sides = [(0, 1), (1, 2), (2, 0)].map(|(a, b)| side(corners[a], corners[b]));
        corners.iter().all(|corner| corner.color == color)
            && (sides.iter().all(|side| *side > 0.0) || sides.iter().all(|side| *side < 0.0))
    })
}

/// A value that stayed the same for long and then changed at once. What is below the line must stay empty.
#[rstest]
#[case::two_values(1)]
// These are drawn as an area.
#[case::many_values(200)]
fn plot____step_after_a_long_time____does_not_fill_the_time_before(#[case] count: Time) {
    let step = 80 * SECOND;
    let mut points = vec![(0, 0.0), (step, 0.0)];
    points.extend((1..=count).map(|index| (step + index * 1000, 10.0)));
    points.push((100 * SECOND, 10.0));

    let is_filled = covers(&points, [0.6, 0.3]);

    // The axis goes from -0.5 to 10.5.
    let height = 10.5 / 11.0;
    assert!(covers(&points, [0.9, height]), "the line itself");
    assert!(!is_filled);
}

#[test]
fn plot____many_values_for_each_pixel____are_an_area() {
    let value = |index: Time| f64::from(u8::from(index % 2 == 0)) * 10.0;
    let points: Vec<_> = (0..=10_000)
        .map(|index| (index * SECOND / 100, value(index)))
        .collect();

    assert!(covers(&points, [0.6, 0.3]));
}

/// The positions are the times. Each run has its first and its last position, and whether it is dense.
#[rstest]
#[case::nothing(&[], &[])]
#[case::one(&[5.0], &[(5.0, 5.0, false)])]
#[case::far_apart(&[0.0, 9.0, 18.0], &[(0.0, 18.0, false)])]
#[case::step(&[0.0, 90.0, 90.1, 180.0], &[(0.0, 180.0, false)])]
#[case::near(&[0.0, 1.0, 2.0, 3.0, 3.0, 4.0, 5.0, 8.0], &[(0.0, 8.0, true)])]
#[case::both(
    &[0.0, 50.0, 51.0, 52.0, 53.0, 54.0, 55.0, 56.0, 57.0, 90.0, 99.0],
    &[(0.0, 50.0, false), (50.0, 57.0, true), (57.0, 99.0, false)]
)]
fn runs____points____dense_only_where_many_are_near(
    #[case] times: &[f64],
    #[case] expected: &[(f64, f64, bool)],
) {
    let points: Vec<PlotPoint> = times
        .iter()
        .map(|time| PlotPoint::new(*time, 1.0))
        .collect();

    let runs = runs(&points, 3.0);

    let ends = runs.iter().map(|(run, is_dense)| {
        let (first, last) = (run.first().unwrap(), run.last().unwrap());
        (first.x, last.x, *is_dense)
    });
    assert_eq!(ends.collect::<Vec<_>>(), expected);
}

proptest! {
    #[test]
    fn runs____any_points____are_the_whole_line(steps in prop::collection::vec(0.0..6.0_f64, 1..60)) {
        let mut time = 0.0;
        let points = steps.iter().map(|step| {
            time += step;
            PlotPoint::new(time, 1.0)
        });
        let points: Vec<PlotPoint> = points.collect();

        let runs = runs(&points, 3.0);

        // Each one begins with the last point of the one before.
        let mut line: Vec<f64> = vec![points[0].x];
        for (run, _) in &runs {
            prop_assert_eq!(run[0].x.to_bits(), line[line.len() - 1].to_bits());
            line.extend(run[1..].iter().map(|point| point.x));
        }
        let times: Vec<f64> = points.iter().map(|point| point.x).collect();
        prop_assert_eq!(line, times);
        for (run, is_dense) in &runs {
            let is_near = run.windows(2).all(|pair| pair[1].x - pair[0].x <= 3.0);
            prop_assert!(!is_dense || (is_near && run.len() >= MIN_DENSE));
        }
    }

    #[test]
    fn value_marks____any_values____are_few_and_in_the_plot(a: f64, b: f64, height in 1.0..4000.0_f32) {
        prop_assume!(a.is_finite() && b.is_finite());
        let (from, to) = scale([(a.min(b), a.max(b))].into_iter());

        let marks = value_marks(from, to, height);

        prop_assert!(from < to);
        prop_assert!(marks.len() <= 256);
        prop_assert!(marks.iter().all(|mark| (from..=to).contains(&mark.value)));
    }
}
