//! What can be seen in a panel.

use std::collections::HashMap;

use crate::egui::accesskit::{Node, NodeId, Role, Toggled};
use crate::egui::epaint::ClippedShape;
use crate::egui::{FullOutput, Rect, Shape, pos2};

/// Something in a panel that has a name, such as a button.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Widget {
    /// What it is called: the text on it, that of its label, or the hint in an empty field.
    pub name: String,
    /// The text in a field. Empty for most others.
    pub value: String,
    /// Where it is in the panel, in points.
    pub rect: Rect,
    /// Whether it reacts to the user.
    pub enabled: bool,
    /// Whether it is checked or selected. `None` if that is not possible, or not known.
    pub on: Option<bool>,
    /// Whether it is only a text.
    is_label: bool,
}

/// Something that was painted.
#[derive(Debug, Clone)]
struct Painted {
    /// Empty if it is not a text.
    text: String,
    rect: Rect,
    /// The part of the panel where it could be painted.
    clip: Rect,
}

/// The last frame of a panel.
#[derive(Debug, Clone, Default)]
pub(super) struct Screen {
    widgets: Vec<Widget>,
    painted: Vec<Painted>,
}

impl Screen {
    pub(super) fn new(output: &FullOutput) -> Self {
        let mut painted = Vec::new();
        for ClippedShape {
            clip_rect, shape, ..
        } in &output.shapes
        {
            collect(shape, *clip_rect, &mut painted);
        }
        let update = output.platform_output.accesskit_update.as_ref();
        let nodes = update.map(|update| widgets(&update.nodes));
        Self {
            widgets: nodes.unwrap_or_default(),
            painted,
        }
    }

    /// The texts whose middle can be seen.
    fn texts(&self) -> impl Iterator<Item = &Painted> {
        let texts = self.painted.iter().filter(|shape| !shape.text.is_empty());
        texts.filter(|text| text.clip.contains(text.rect.center()))
    }

    /// Whether the texts and widgets are the same.
    pub(super) fn shows_the_same(&self, other: &Self) -> bool {
        let texts = self.texts().map(|text| (&text.text, text.rect));
        let others = other.texts().map(|text| (&text.text, text.rect));
        self.widgets == other.widgets && texts.eq(others)
    }

    /// All that can be read, in the order in which it was painted.
    pub(super) fn text(&self) -> String {
        let texts: Vec<&str> = self.texts().map(|text| text.text.as_str()).collect();
        texts.join("\n")
    }

    pub(super) fn shows(&self, text: &str) -> bool {
        self.texts().any(|visible| visible.text.contains(text))
    }

    /// The only thing with this name. If a label has the same one as a button or field, it is not the label. A text
    /// that was only painted counts if there is no widget.
    pub(super) fn find(&self, name: &str) -> Result<Widget, String> {
        let named: Vec<&Widget> = self.widgets.iter().filter(|w| w.name == name).collect();
        let others: Vec<&Widget> = named.iter().copied().filter(|w| !w.is_label).collect();
        let named = if others.is_empty() { named } else { others };
        let visible = named.iter().filter(|widget| self.is_visible(widget));
        let mut found: Vec<Widget> = visible.map(|widget| (*widget).clone()).collect();
        if named.is_empty() {
            let painted = self.texts().filter(|text| text.text == name);
            found.extend(painted.map(Widget::from));
        }
        match (found.pop(), found.len()) {
            (Some(widget), 0) => Ok(widget),
            (Some(_), others) => Err(format!("{} things are called {name:?}", others + 1)),
            (None, _) if named.is_empty() => Err(format!("nothing is called {name:?}")),
            (None, _) => Err(format!(
                "{name:?} can't be seen, perhaps it is scrolled away,"
            )),
        }
    }

    /// Whether the middle of a widget can be seen. egui describes widgets that are scrolled away too, but paints
    /// nothing of them, or only what is cut off.
    fn is_visible(&self, widget: &Widget) -> bool {
        let area = widget.rect.expand(2.0);
        self.painted.iter().any(|shape| {
            area.contains_rect(shape.rect) && shape.clip.contains(widget.rect.center())
        })
    }
}

impl From<&Painted> for Widget {
    fn from(text: &Painted) -> Self {
        Self {
            name: text.text.clone(),
            value: String::new(),
            rect: text.rect,
            enabled: true,
            on: None,
            is_label: true,
        }
    }
}

fn collect(shape: &Shape, clip: Rect, painted: &mut Vec<Painted>) {
    if let Shape::Vec(shapes) = shape {
        for shape in shapes {
            collect(shape, clip, painted);
        }
        return;
    }
    let text = match shape {
        Shape::Text(text) => text.galley.text().to_owned(),
        _ => String::new(),
    };
    let rect = shape.visual_bounding_rect();
    if rect.is_positive() {
        painted.push(Painted { text, rect, clip });
    }
}

/// egui describes its widgets for screen readers.
fn widgets(nodes: &[(NodeId, Node)]) -> Vec<Widget> {
    let labels: HashMap<NodeId, &Node> = nodes.iter().map(|(id, node)| (*id, node)).collect();
    // The rows of a text are nodes too.
    let nodes = nodes.iter().map(|(_, node)| node);
    let nodes = nodes.filter(|node| node.role() != Role::TextRun);
    let widgets = nodes.filter_map(|node| {
        let bounds = node.bounds()?;
        let is_label = node.role() == Role::Label;
        let value = node.value().unwrap_or_default();
        let labelled_by = node.labelled_by().iter().filter_map(|id| labels.get(id));
        let labelled_by: Vec<&str> = labelled_by.filter_map(|label| label.value()).collect();
        let name = if is_label {
            value.to_owned()
        } else if let Some(label) = node.label() {
            label.to_owned()
        } else if labelled_by.is_empty() {
            node.placeholder().unwrap_or_default().to_owned()
        } else {
            labelled_by.join(" ")
        };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "egui has made these from f32"
        )]
        let corner = |x: f64, y: f64| pos2(x as f32, y as f32);
        Some(Widget {
            name,
            value: if is_label { "" } else { value }.to_owned(),
            rect: Rect::from_min_max(corner(bounds.x0, bounds.y0), corner(bounds.x1, bounds.y1)),
            enabled: !node.is_disabled(),
            on: match node.toggled() {
                Some(Toggled::True) => Some(true),
                Some(Toggled::False) => Some(false),
                _ => None,
            },
            is_label,
        })
    });
    widgets.filter(|widget| !widget.name.is_empty()).collect()
}
