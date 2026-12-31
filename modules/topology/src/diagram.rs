//! The nodes as boxes, with a line between those that hear each other.

use cluster_data::{Cluster, Link, Node, Role};
use jiff::tz::TimeZone;
use modshell_sdk::egui::{
    CornerRadius, Label, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2,
    vec2,
};

use crate::text::time_text;

const BOX: Vec2 = vec2(210.0, 88.0);
/// The least space between two boxes. A line and its text have to fit.
const GAP: Vec2 = vec2(90.0, 56.0);
const MARGIN: f32 = 8.0;
const DASH: f32 = 5.0;

/// Draws all nodes. Those that decide between the others stand below them.
pub(crate) fn show(ui: &mut Ui, cluster: &Cluster, zone: &TimeZone) {
    let (below, above): (Vec<&Node>, Vec<&Node>) =
        cluster.nodes.iter().partition(|node| node.is_witness());
    let rows: Vec<Vec<&Node>> = [above, below]
        .into_iter()
        .filter(|row| !row.is_empty())
        .collect();
    let widest = rows.iter().map(Vec::len).max().unwrap_or_default();
    let size = |count: usize, size: f32, gap: f32| {
        // There are 32 nodes at most.
        #[allow(clippy::cast_precision_loss, reason = "small numbers")]
        let count = count as f32;
        (count * (size + gap) - gap).max(0.0)
    };
    let width = size(widest, BOX.x, GAP.x) + 2.0 * MARGIN;
    let height = size(rows.len(), BOX.y, GAP.y) + 2.0 * MARGIN;
    let area = vec2(width.max(ui.available_width()), height);
    let (area, _) = ui.allocate_exact_size(area, Sense::hover());
    let mut places = Vec::new();
    let mut top = area.top() + MARGIN;
    for row in &rows {
        let mut left = area.center().x - size(row.len(), BOX.x, GAP.x) / 2.0;
        for node in row {
            places.push((*node, Rect::from_min_size(pos2(left, top), BOX)));
            left += BOX.x + GAP.x;
        }
        top += BOX.y + GAP.y;
    }
    // First, so that the boxes cover them.
    for (index, (a, from)) in places.iter().enumerate() {
        for (b, to) in &places[index + 1..] {
            line(ui, cluster, (a, *from), (b, *to));
        }
    }
    for (node, place) in places {
        node_box(ui, cluster, node, place, zone);
    }
}

fn line(ui: &Ui, cluster: &Cluster, (a, from): (&Node, Rect), (b, to): (&Node, Rect)) {
    let said = [cluster.hears(a, b), cluster.hears(b, a)];
    let ends = if (from.center().y - to.center().y).abs() < 1.0 {
        [from.center(), to.center()]
    } else {
        // Down from the lower edge, so that the line is not only behind boxes.
        let x = |rect: Rect, other: Rect| {
            let toward = (other.center().x - rect.center().x) / 3.0;
            rect.center().x + toward.clamp(-BOX.x / 3.0, BOX.x / 3.0)
        };
        [
            pos2(x(from, to), from.bottom()),
            pos2(x(to, from), to.top()),
        ]
    };
    let visuals = ui.visuals();
    let painter = ui.painter();
    if said.contains(&Some(false)) {
        let stroke = Stroke::new(2.0, visuals.error_fg_color);
        painter.extend(Shape::dashed_line(&ends, stroke, DASH, DASH));
        cross(ui, ends[0].lerp(ends[1], 0.5), stroke);
    } else if said.contains(&Some(true)) {
        painter.line_segment(ends, Stroke::new(2.0, visuals.weak_text_color()));
    } else {
        // Neither of them says anything.
        let stroke = Stroke::new(1.0, visuals.weak_text_color());
        painter.extend(Shape::dotted_line(&ends, stroke.color, 2.0 * DASH, 1.0));
    }
}

/// So that a broken line can be told apart without its color.
fn cross(ui: &Ui, center: Pos2, stroke: Stroke) {
    let arm = vec2(DASH, DASH);
    let other = vec2(DASH, -DASH);
    let background = ui.visuals().panel_fill;
    ui.painter().circle_filled(center, 2.0 * DASH, background);
    ui.painter()
        .line_segment([center - arm, center + arm], stroke);
    ui.painter()
        .line_segment([center - other, center + other], stroke);
}

fn node_box(ui: &mut Ui, cluster: &Cluster, node: &Node, place: Rect, zone: &TimeZone) {
    let visuals = ui.visuals();
    let is_lost = matches!(node.link, Link::Lost { .. });
    let role = node.role();
    let stroke = if is_lost {
        Stroke::new(2.0, visuals.error_fg_color)
    } else if role == Some(Role::Primary) {
        Stroke::new(2.0, visuals.hyperlink_color)
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    let fill = visuals.faint_bg_color;
    let background = visuals.panel_fill;
    let corners = CornerRadius::same(4);
    // The usual fill can be seen through.
    ui.painter().rect_filled(place, corners, background);
    ui.painter()
        .rect(place, corners, fill, stroke, StrokeKind::Inside);
    let inside = UiBuilder::new()
        .max_rect(place.shrink(MARGIN))
        .id_salt(&node.name);
    // Without allocating space, since the diagram already has it. Otherwise the rest of the panel would follow the last
    // box, and not the diagram.
    let ui = &mut ui.new_child(inside);
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.horizontal(|ui| {
        ui.strong(&node.name);
        ui.label(what(node));
    });
    for text in details(cluster, node) {
        ui.add(Label::new(text).truncate());
    }
    let error = ui.visuals().error_fg_color;
    match &node.link {
        Link::Connecting => ui.weak("Connecting…"),
        Link::Connected => ui.weak("Connected"),
        Link::Lost { since, .. } => {
            // Both together are wider than the box.
            ui.colored_label(error, "No connection since");
            ui.colored_label(error, time_text(*since, zone))
        }
    };
}

/// What the node is, in a word or two. Without a connection, that is only what it was.
fn what(node: &Node) -> &'static str {
    let is_now = node.is_connected();
    match node.standing.as_ref().map(|standing| standing.role) {
        Some(Role::Primary) if is_now => "Primary",
        Some(Role::Primary) => "was the primary",
        Some(Role::Standby) if is_now => "Standby",
        Some(Role::Standby) => "was the standby",
        Some(Role::Down) if is_now => "Neither primary nor standby",
        Some(Role::Down) => "",
        None if node.is_witness() => "Witness",
        None => "",
    }
}

fn details(cluster: &Cluster, node: &Node) -> Vec<String> {
    let mut details = Vec::new();
    if !node.is_connected() {
        return details;
    }
    if let Some(standing) = &node.standing {
        let apps = match node.apps.len() {
            1 => "1 app".to_owned(),
            count => format!("{count} apps"),
        };
        details.push(format!("Epoch {}, {apps}", standing.epoch));
        if standing.awaits_confirmation {
            details.push("Waits for a confirmation to take over".to_owned());
        } else if standing.is_alone {
            details.push("New data is only here".to_owned());
        } else if let Some(behind) = behind(cluster, node) {
            details.push(match behind {
                0 => "Has all replicated data".to_owned(),
                1 => "1 entry behind".to_owned(),
                count => format!("{count} entries behind"),
            });
        }
    } else if node.is_witness() {
        details.push("Decides between the others".to_owned());
    }
    details
}

/// How far a standby is behind. Only its primary knows.
fn behind(cluster: &Cluster, node: &Node) -> Option<u64> {
    if node.role() != Some(Role::Standby) {
        return None;
    }
    let primaries = cluster.primaries();
    let standing = primaries.first()?.standing.as_ref()?;
    (Some(standing.partner) == node.id).then_some(standing.behind)?
}
