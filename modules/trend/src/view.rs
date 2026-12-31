//! Draws a chart: a legend, and below it a plot for each unit. All plots have the same time axis.

use egui_plot::{GridMark, Line as PlotLine, Plot, PlotPoints};
use historian_data::MAX_POINTS;
use modshell_sdk::egui::{
    Align, Button, Color32, Label, Layout, Response, RichText, Sense, Stroke, TextStyle, Ui, Vec2,
    pos2, vec2,
};

use crate::chart::{Chart, ChartTag, Line, MAX_LINES};
use crate::time::{Clock, Step};

/// In points, as all lengths here.
const LINE_WIDTH: f32 = 2.0;
/// At least this much from one mark of the time axis to the next, so that the labels fit.
const MARK_DISTANCE: f32 = 90.0;
/// The same for a value axis.
const VALUE_DISTANCE: f32 = 24.0;
/// What the labels of a value axis get at least, so that the plots start at the same place.
const VALUE_AXIS_WIDTH: f32 = 48.0;
/// What the labels of the time axis need.
const TIME_AXIS_HEIGHT: f32 = 20.0;
const MIN_PLOT_HEIGHT: f32 = 40.0;
/// The lines behind the values are weaker than these.
const GRID_STRENGTH: f32 = 0.15;
/// The space for a value in the legend, so that nothing moves when it changes.
const VALUE_WIDTH: f32 = 120.0;
const KEY_WIDTH: f32 = 16.0;
const BUTTON_WIDTH: f32 = 18.0;

/// Colours that also people who are colour-blind can tell apart, as long as neighbours stay neighbours. The first ones
/// are for a light background, the others for a dark one.
const COLORS: [[Color32; MAX_LINES]; 2] = [
    [
        Color32::from_rgb(0x25, 0x7d, 0xe0),
        Color32::from_rgb(0xf4, 0x72, 0x30),
        Color32::from_rgb(0x00, 0xb8, 0x94),
        Color32::from_rgb(0xf2, 0xa6, 0x00),
        Color32::from_rgb(0xee, 0x7f, 0xac),
        Color32::from_rgb(0x00, 0x8a, 0x17),
        Color32::from_rgb(0x6a, 0x4c, 0xe2),
        Color32::from_rgb(0xec, 0x46, 0x47),
    ],
    [
        Color32::from_rgb(0x33, 0x8c, 0xed),
        Color32::from_rgb(0xe7, 0x66, 0x24),
        Color32::from_rgb(0x00, 0xa8, 0x88),
        Color32::from_rgb(0xd2, 0x8e, 0x05),
        Color32::from_rgb(0xe2, 0x4d, 0x8b),
        Color32::from_rgb(0x0a, 0xac, 0x23),
        Color32::from_rgb(0x98, 0x87, 0xef),
        Color32::from_rgb(0xeb, 0x62, 0x63),
    ],
];

fn color(ui: &Ui, number: usize) -> Color32 {
    let colors = &COLORS[usize::from(ui.visuals().dark_mode)];
    colors.get(number).copied().unwrap_or(Color32::GRAY)
}

/// How many values make sense for this width: one for each pixel.
pub(crate) fn points(ui: &Ui) -> u32 {
    let width = (ui.available_width() - VALUE_AXIS_WIDTH).max(1.0);
    let pixels = f64::from(width * ui.pixels_per_point()).round();
    // Between the limits, both of which fit.
    let points = pixels.clamp(1.0, f64::from(MAX_POINTS));
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "limited above"
    )]
    let points = points as u32;
    points
}

/// Shows the tags with their colours and last values, in columns. Returns the tag that the user wants to remove.
pub(crate) fn legend(ui: &mut Ui, chart: &Chart) -> Option<String> {
    let mut removed = None;
    let tags = &chart.setup().tags;
    let font = TextStyle::Body.resolve(ui.style());
    let width = |tag: &ChartTag| {
        let text = tag.name.clone();
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), Color32::WHITE);
        galley.size().x.ceil()
    };
    let name_width = tags.iter().map(width).fold(0.0, f32::max);
    let space = ui.spacing().item_spacing.x;
    let others = KEY_WIDTH + VALUE_WIDTH + BUTTON_WIDTH + 4.0 * space;
    let available = ui.available_width();
    // At least one column. A long name is cut off then.
    let name_width = name_width.min(available - others).max(0.0);
    let mut columns = tags.chunks(1);
    for count in 2..=MAX_LINES {
        if f32::from(u8::try_from(count).unwrap_or(u8::MAX)) * (name_width + others) <= available {
            columns = tags.chunks(count);
        }
    }
    for row in columns {
        ui.horizontal(|ui| {
            for tag in row {
                if entry(ui, chart, tag, name_width) {
                    removed = Some(tag.name.clone());
                }
            }
        });
    }
    removed
}

/// Returns whether the user wants to remove the tag.
fn entry(ui: &mut Ui, chart: &Chart, tag: &ChartTag, name_width: f32) -> bool {
    let line = chart.line(&tag.name);
    let value = line.map(|line| value_text(line, chart)).unwrap_or_default();
    line_key(ui, color(ui, tag.color));
    cell(ui, name_width, Label::new(&tag.name));
    cell(ui, VALUE_WIDTH, Label::new(RichText::new(value).strong()));
    let button = Button::new("×").small();
    let button = ui.add_sized([BUTTON_WIDTH, ui.available_height()], button);
    button.on_hover_text("Remove from the chart").clicked()
}

/// A text that takes this width, however long it is.
fn cell(ui: &mut Ui, width: f32, text: Label) {
    let size = vec2(width, ui.available_height());
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(width);
        ui.add(text.truncate());
    });
}

/// A short piece of the line.
fn line_key(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(KEY_WIDTH, 8.0), Sense::hover());
    let stroke = Stroke::new(LINE_WIDTH, color);
    ui.painter().hline(rect.x_range(), rect.center().y, stroke);
}

fn value_text(line: &Line, chart: &Chart) -> String {
    let Some(series) = &line.series else {
        return "does not exist".to_owned();
    };
    // The end is not part of the range.
    match line.at(chart.setup().to - 1) {
        Some((low, high)) if low < high => {
            format!("{} – {} {}", number(low), number(high), series.unit)
        }
        Some((value, _)) => format!("{} {}", number(value), series.unit),
        None => "no value".to_owned(),
    }
}

/// With five digits at most, unless there are more in front of the point.
pub(crate) fn number(value: f64) -> String {
    let digits = value.abs().max(1.0).log10().floor();
    let decimals = [4, 3, 2, 1].into_iter().zip([0.0, 1.0, 2.0, 3.0]);
    let decimals = decimals.clone().find(|(_, before)| digits <= *before);
    let decimals = decimals.map_or(0, |(decimals, _)| decimals);
    let text = format!("{value:.decimals$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Shows the lines, in all the space that is left.
pub(crate) fn plots(ui: &mut Ui, chart: &Chart, clock: &Clock) {
    let units = chart.units();
    let count = f32::from(u8::try_from(units.len()).unwrap_or(u8::MAX));
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let height = (ui.available_height() - TIME_AXIS_HEIGHT) / count.max(1.0);
    let height = height.max(MIN_PLOT_HEIGHT);
    for (index, unit) in units.iter().enumerate() {
        let is_last = index + 1 == units.len();
        let height = height + if is_last { TIME_AXIS_HEIGHT } else { 0.0 };
        plot(ui, chart, clock, unit, height, is_last);
    }
}

fn plot(
    ui: &mut Ui,
    chart: &Chart,
    clock: &Clock,
    unit: &str,
    height: f32,
    has_time_axis: bool,
) -> Response {
    let setup = chart.setup();
    let (from, to) = (setup.from as f64, setup.to as f64);
    let step = Step::at_least((to - from) * f64::from(MARK_DISTANCE / ui.available_width()));
    let marks = clock.marks(setup.from, setup.to, step);
    let marks = marks.into_iter().map(|time| GridMark {
        value: time as f64,
        step_size: step.length() as f64,
    });
    let marks: Vec<GridMark> = marks.collect();
    let (low, high) = scale(chart.lines_with(unit).filter_map(|(_, line)| line.extremes));
    let colors: Vec<Color32> = (0..MAX_LINES).map(|number| color(ui, number)).collect();
    let plot = Plot::new(("plot", unit))
        .height(height)
        // What the user does here is up to this module.
        .allow_drag(false)
        .allow_zoom(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .allow_axis_zoom_drag(false)
        .show_x(false)
        .show_y(false)
        .show_axes([has_time_axis, true])
        .y_axis_min_width(VALUE_AXIS_WIDTH)
        .grid_color(ui.visuals().text_color().gamma_multiply(GRID_STRENGTH))
        .grid_fade(0.0)
        .x_grid_spacer(move |_| marks.clone())
        .y_grid_spacer(move |_| value_marks(low, high, height))
        // The label is in the middle of a mark, and not wider than the distance to the next.
        .x_axis_formatter(|mark, _| {
            #[allow(clippy::cast_possible_truncation, reason = "it was a time before")]
            let time = mark.value as i64;
            clock.mark(time, step)
        });
    let response = plot.show(ui, |plot| {
        plot.set_plot_bounds_x(from..=to);
        plot.set_plot_bounds_y(low..=high);
        for (color, line) in chart.lines_with(unit) {
            let color = colors.get(color).copied().unwrap_or(Color32::GRAY);
            for piece in &line.pieces {
                let line = PlotLine::new("", PlotPoints::Borrowed(piece))
                    .color(color)
                    .width(LINE_WIDTH)
                    // Looking for the nearest point takes long.
                    .allow_hover(false);
                plot.line(line);
            }
        }
    });
    let frame = *response.transform.frame();
    let font = TextStyle::Small.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let galley = ui
        .painter()
        .layout_no_wrap(unit.to_owned(), font, text_color);
    let place = pos2(frame.left() + 6.0, frame.top() + 4.0);
    let background = ui.visuals().extreme_bg_color;
    let behind = galley.rect.translate(place.to_vec2()).expand(2.0);
    ui.painter().rect_filled(behind, 2.0, background);
    ui.painter().galley(place, galley, text_color);
    response.response
}

/// The value axis for lines with these lowest and highest values.
fn scale(extremes: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    let all = extremes.reduce(|(low, high), (lower, higher)| (low.min(lower), high.max(higher)));
    let (low, high) = all.unwrap_or((0.0, 1.0));
    // Some space on both sides, also if all values are the same.
    let margin = (high - low) * 0.05;
    let margin = if margin > 0.0 {
        margin
    } else {
        low.abs().max(1.0) * 0.05
    };
    (low - margin, high + margin)
}

/// Round values from `low` to `high`, for the lines of a value axis that is this high.
fn value_marks(low: f64, high: f64, height: f32) -> Vec<GridMark> {
    let least = (high - low) * f64::from(VALUE_DISTANCE / height.max(1.0));
    let power = 10_f64.powf(least.log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|digit| digit * power);
    let step = steps.into_iter().find(|step| *step >= least);
    let step = step.unwrap_or(10.0 * power);
    let first = (low / step).ceil();
    let marks = (0_u8..=u8::MAX).map(|number| (first + f64::from(number)) * step);
    marks
        .take_while(|value| *value <= high)
        .map(|value| GridMark {
            value,
            step_size: step,
        })
        .collect()
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod view_tests;
