//! Draws a chart: a legend, and below it a plot for each unit. All plots have the same time axis.

use egui_plot::{GridMark, Line as PlotLine, Plot, PlotPoint, PlotPoints};
use historian_data::{MAX_POINTS, SECOND, Time, number};
use panework::egui::{
    Align, Button, Color32, Label, Layout, PointerButton, Rect, Response, RichText, Sense, Stroke,
    TextStyle, Ui, Vec2, pos2, vec2,
};

use crate::chart::{Chart, ChartTag, Line, MAX_LINES};
use crate::time::{Clock, Step};

/// In points, as all lengths here.
const LINE_WIDTH: f32 = 2.0;
/// At least this much from one mark of the time axis to the next, so that the labels fit.
const MARK_DISTANCE: f32 = 90.0;
/// The same for a value axis.
const VALUE_DISTANCE: f32 = 24.0;
/// No mark of a value axis is closer to the edge of the plot than this.
const EDGE: f32 = 7.0;
/// What the labels of a value axis get at least, so that the plots start at the same place.
const VALUE_AXIS_WIDTH: f32 = 48.0;
/// What the labels of the time axis need.
const TIME_AXIS_HEIGHT: f32 = 20.0;
const MIN_PLOT_HEIGHT: f32 = 40.0;
/// Points of a line that are at most this far apart can be drawn as an area. The parts of reduced values are closer: up to
/// 2.5 pixels.
const NEAR: f64 = 3.0;
/// With fewer of them in a row, an area is not worth it.
const MIN_DENSE: usize = 8;
/// A value axis ends here, so that its length is still a number.
const LARGEST: f64 = 1e300;
/// The lines behind the values are weaker than these.
const GRID_STRENGTH: f32 = 0.15;
/// The space for a value in the legend, so that nothing moves when it changes.
const VALUE_WIDTH: f32 = 120.0;
/// How much more or less a click on a button shows.
const BUTTON_ZOOM: f64 = 2.0;
/// The same for a wheel that turns by one point. A notch is about 50 of them.
const WHEEL_ZOOM: f64 = 1.005;
const HOUR: Time = 3600 * SECOND;
/// Lengths of time that have a button.
const LENGTHS: [(&str, Time); 5] = [
    ("Hour", HOUR),
    ("8 hours", 8 * HOUR),
    ("Day", 24 * HOUR),
    ("Week", 7 * 24 * HOUR),
    ("30 days", 30 * 24 * HOUR),
];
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

/// Shows the tags with their colours and values, in columns. The values are those at the pointer, or the last ones.
/// Returns the tag that the user wants to remove.
pub(crate) fn legend(ui: &mut Ui, chart: &Chart) -> Option<String> {
    let mut removed = None;
    let tags = &chart.setup().tags;
    let font = TextStyle::Body.resolve(ui.style());
    let width = |text: &str| {
        let text = text.to_owned();
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), Color32::WHITE);
        galley.size().x.ceil()
    };
    let name_width = tags.iter().map(|tag| width(&tag.name));
    let name_width = name_width.fold(0.0, f32::max);
    let space = ui.spacing().item_spacing.x;
    let others = KEY_WIDTH + VALUE_WIDTH + BUTTON_WIDTH + 4.0 * space;
    let available = ui.available_width();
    // At least one column. Long names are shortened then.
    let name_width = name_width.min(available - others).max(0.0);
    let names: Vec<String> = tags
        .iter()
        .map(|tag| shorten(&tag.name, |text| width(text) <= name_width))
        .collect();
    let entries: Vec<(&ChartTag, &String)> = tags.iter().zip(&names).collect();
    let mut columns = entries.chunks(1);
    for count in 2..=MAX_LINES {
        if f32::from(u8::try_from(count).unwrap_or(u8::MAX)) * (name_width + others) <= available {
            columns = entries.chunks(count);
        }
    }
    for row in columns {
        ui.horizontal(|ui| {
            for (tag, name) in row {
                if entry(ui, chart, tag, name, name_width) {
                    removed = Some(tag.name.clone());
                }
            }
        });
    }
    removed
}

/// Leaves out folders at the beginning of a name until the rest fits. The last part always stays.
fn shorten(name: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(name) {
        return name.to_owned();
    }
    let mut short = name.to_owned();
    for (index, _) in name.match_indices('/') {
        short = format!("…{}", &name[index..]);
        if fits(&short) {
            break;
        }
    }
    short
}

/// Returns whether the user wants to remove the tag.
fn entry(ui: &mut Ui, chart: &Chart, tag: &ChartTag, name: &str, name_width: f32) -> bool {
    let line = chart.line(&tag.name);
    let value = line.map(|line| value_text(line, chart)).unwrap_or_default();
    line_key(ui, color(ui, tag.color));
    cell(ui, name_width, Label::new(name));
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
    let value = match chart.pointer {
        Some(time) => line.at(time),
        None => line.last_before(chart.setup().to),
    };
    match value {
        Some((low, high)) if low < high => {
            format!("{} – {} {}", number(low), number(high), series.unit)
        }
        Some((value, _)) => format!("{} {}", number(value), series.unit),
        None => "no value".to_owned(),
    }
}

/// Buttons for the time range, and what it is.
pub(crate) fn time_range(ui: &mut Ui, chart: &mut Chart, clock: &Clock, now: Time) {
    ui.horizontal_wrapped(|ui| {
        for (title, length) in LENGTHS {
            let button = ui.selectable_label(chart.length() == length, title);
            let help = format!("Show the last {}", title.to_lowercase());
            if button.on_hover_text(help).clicked() {
                chart.set_range(now - length, now);
            }
        }
        ui.separator();
        let follows = chart.setup().follows;
        let button = ui.selectable_label(follows, "Now");
        let help = "Move to now, and on with the time";
        if button.on_hover_text(help).clicked() {
            chart.set_follows(!follows, now);
        }
        if ui.button("+").on_hover_text("Show less time").clicked() {
            chart.zoom(1.0 / BUTTON_ZOOM, 0.5);
        }
        if ui.button("−").on_hover_text("Show more time").clicked() {
            chart.zoom(BUTTON_ZOOM, 0.5);
        }
        ui.separator();
        let (from, to) = (chart.setup().from, chart.setup().to);
        ui.add(Label::new(clock.range(from, to)).extend());
    });
}

/// Moves and zooms the chart as the user drags it and turns the wheel. Returns whether anything has changed.
fn navigate(ui: &Ui, chart: &mut Chart, plot: &Response, frame: Rect) -> bool {
    let before = (chart.setup().from, chart.setup().to);
    let width = frame.width().max(1.0);
    if plot.dragged_by(PointerButton::Primary) {
        chart.pan(f64::from(-plot.drag_delta().x / width));
    }
    let pointer = plot.hover_pos().filter(|pos| frame.contains(*pos));
    let place = pointer.map(|pos| f64::from((pos.x - frame.left()) / width));
    if let Some(place) = place {
        let (scroll, zoom) = ui.input(|input| (input.smooth_scroll_delta, input.zoom_delta()));
        if zoom.to_bits() != 1.0_f32.to_bits() {
            chart.zoom(1.0 / f64::from(zoom), place);
        } else if scroll.y != 0.0 {
            chart.zoom(WHEEL_ZOOM.powf(f64::from(-scroll.y)), place);
        }
        if scroll.x != 0.0 {
            chart.pan(f64::from(-scroll.x / width));
        }
    }
    let setup = chart.setup();
    let has_moved = before != (setup.from, setup.to);
    let time = place.map(|place| {
        #[allow(clippy::cast_possible_truncation, reason = "is in the range")]
        let after_start = (chart.length() as f64 * place) as Time;
        setup.from + after_start
    });
    if plot.contains_pointer() {
        let is_new = chart.pointer != time;
        chart.pointer = time;
        return has_moved || is_new;
    }
    has_moved
}

/// Shows the lines, in all the space that is left. Returns whether a finger has been on them for a while, which stands for
/// the other button of the mouse.
pub(crate) fn plots(ui: &mut Ui, chart: &mut Chart, clock: &Clock) -> bool {
    let units: Vec<String> = chart.units().into_iter().map(str::to_owned).collect();
    let count = f32::from(u8::try_from(units.len()).unwrap_or(u8::MAX));
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let height = (ui.available_height() - TIME_AXIS_HEIGHT) / count.max(1.0);
    let height = height.max(MIN_PLOT_HEIGHT);
    let mut is_pointed_at = false;
    let mut is_touched_long = false;
    for (index, unit) in units.iter().enumerate() {
        let is_last = index + 1 == units.len();
        let height = height + if is_last { TIME_AXIS_HEIGHT } else { 0.0 };
        let (response, frame) = plot(ui, chart, clock, unit, height, is_last);
        is_pointed_at |= response.contains_pointer();
        is_touched_long |= response.long_touched();
        if navigate(ui, chart, &response, frame) {
            // What is above was drawn before this.
            ui.ctx().request_repaint();
        }
    }
    if !is_pointed_at && chart.pointer.take().is_some() {
        ui.ctx().request_repaint();
    }
    is_touched_long
}

fn plot(
    ui: &mut Ui,
    chart: &Chart,
    clock: &Clock,
    unit: &str,
    height: f32,
    has_time_axis: bool,
) -> (Response, Rect) {
    let setup = chart.setup();
    let (from, to) = (setup.from as f64, setup.to as f64);
    let point = (to - from) / f64::from(ui.available_width());
    let step = Step::at_least(point * f64::from(MARK_DISTANCE));
    let last_label = point * f64::from(MARK_DISTANCE) * 0.3;
    let near = point * NEAR;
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
        .y_axis_formatter(|mark, _| mark_text(mark))
        // The label is in the middle of a mark, and not wider than the distance to the next.
        .x_axis_formatter(|mark, range| {
            // It would be cut off at the end.
            if range.end() - mark.value < last_label {
                return String::new();
            }
            #[allow(clippy::cast_possible_truncation, reason = "it was a time before")]
            let time = mark.value as i64;
            clock.mark(time, step)
        });
    let response = plot.show(ui, |plot| {
        plot.set_plot_bounds_x(from..=to);
        plot.set_plot_bounds_y(low..=high);
        for (color, line) in chart.lines_with(unit) {
            let color = colors.get(color).copied().unwrap_or(Color32::GRAY);
            let runs = line.pieces.iter().flat_map(|piece| runs(piece, near));
            for (points, is_dense) in runs {
                let line = PlotLine::new("", PlotPoints::Borrowed(points))
                    .color(color)
                    .width(LINE_WIDTH)
                    // Looking for the nearest point takes long.
                    .allow_hover(false)
                    .allow_band(is_dense);
                plot.line(line);
            }
        }
    });
    let frame = *response.transform.frame();
    if let Some(time) = chart.pointer {
        let place = (time - setup.from) as f64 / (to - from);
        #[allow(clippy::cast_possible_truncation, reason = "from 0 to 1")]
        let x = frame.left() + frame.width() * place as f32;
        let stroke = Stroke::new(1.0, ui.visuals().text_color().gamma_multiply(0.6));
        ui.painter().vline(x, frame.y_range(), stroke);
    }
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
    (response.response, frame)
}

/// Divides a line into runs of many points that are no further apart than `near`, and what is between them. The last point
/// of a run is the first of the next.
///
/// The plot can draw many points for each pixel as one area, which is several times faster than a line. But it connects
/// areas with an area. If a value was the same for long and then changed at once, that would fill all of the time before.
fn runs(points: &[PlotPoint], near: f64) -> Vec<(&[PlotPoint], bool)> {
    let mut runs = Vec::new();
    // The first point that is not in a run yet, or the last one that is.
    let mut start = 0;
    let mut end = 0;
    for dense in points.chunk_by(|a, b| b.x - a.x <= near) {
        let first = end;
        end += dense.len();
        if dense.len() < MIN_DENSE {
            continue;
        }
        if start < first {
            runs.extend(points.get(start..=first).map(|run| (run, false)));
        }
        runs.push((dense, true));
        start = end - 1;
    }
    // A single point is drawn too.
    if start + 1 < end || end == 1 {
        runs.extend(points.get(start..).map(|run| (run, false)));
    }
    runs
}

/// The value axis for lines with these lowest and highest values.
fn scale(extremes: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    let all = extremes.reduce(|(low, high), (lower, higher)| (low.min(lower), high.max(higher)));
    let (low, high) = all.unwrap_or((0.0, 1.0));
    let [low, high] = [low, high].map(|value| value.clamp(-LARGEST, LARGEST));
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
    // Not at the edge, where the label would touch that of the next plot.
    let edge = (high - low) * f64::from(EDGE / height.max(1.0));
    let first = ((low + edge) / step).ceil();
    let marks = (0_u8..=u8::MAX).map(|number| (first + f64::from(number)) * step);
    marks
        .take_while(|value| *value <= high - edge)
        .map(|value| GridMark {
            value,
            step_size: step,
        })
        .collect()
}

/// With as many decimals as it takes to tell the marks apart.
fn mark_text(mark: GridMark) -> String {
    let decimals = (0..=9_i32).find(|decimals| 10_f64.powi(-decimals) <= mark.step_size * 1.001);
    let decimals = decimals.and_then(|decimals| usize::try_from(decimals).ok());
    // Zero can come out as a tiny number.
    let value = if mark.value.abs() < mark.step_size / 2.0 {
        0.0
    } else {
        mark.value
    };
    format!("{value:.*}", decimals.unwrap_or(9))
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod view_tests;
