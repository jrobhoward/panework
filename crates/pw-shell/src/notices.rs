use std::collections::HashMap;
use std::time::Duration;

use egui::{Align, Align2, Area, Context, Frame, Id, Layout, Order, RichText, Ui, vec2};
use pw_host::{Notice, NoticeLevel};

use crate::status_bar;

/// How long a notification stays if it does not have to be closed, in seconds.
const TIME: f64 = 8.0;
/// Most notifications that are shown at once. The others follow when these are gone.
const MAX_SHOWN: usize = 4;
/// Width of the text, in points.
const WIDTH: f32 = 280.0;
/// Space around the notifications, in points.
const SPACE: f32 = 8.0;

/// Shows notifications above the right end of the status bar.
#[derive(Debug, Default)]
pub(crate) struct Notices {
    /// Since when each one is shown, by ID, in egui's time.
    since: HashMap<u64, f64>,
}

/// The notifications that are over.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Over {
    /// The one that the user has closed, by ID.
    pub(crate) closed: Option<u64>,
    /// Those that were shown for long enough, by ID.
    pub(crate) expired: Vec<u64>,
}

impl Notices {
    /// Call it in every frame, with all that are open.
    pub(crate) fn show(&mut self, ctx: &Context, notices: &[Notice]) -> Over {
        self.since
            .retain(|id, _| notices.iter().any(|notice| notice.id == *id));
        if notices.is_empty() {
            return Over::default();
        }
        let now = ctx.input(|input| input.time);
        let shown = &notices[..notices.len().min(MAX_SHOWN)];
        let area = Area::new(Id::unique("panework notifications"))
            .order(Order::Foreground)
            .anchor(
                Align2::RIGHT_BOTTOM,
                vec2(-SPACE, -SPACE - status_bar::HEIGHT),
            );
        let area = area.show(ctx, |ui| {
            let mut closed = None;
            if notices.len() > MAX_SHOWN {
                ui.weak(format!("and {} more", notices.len() - MAX_SHOWN));
            }
            for notice in shown {
                ui.push_id(notice.id, |ui| {
                    if entry(ui, notice) {
                        closed = Some(notice.id);
                    }
                });
            }
            closed
        });
        // Someone may be reading.
        let is_read = area.response.contains_pointer();
        let mut over = Over {
            closed: area.inner,
            expired: Vec::new(),
        };
        for notice in shown {
            let since = self.since.entry(notice.id).or_insert_with(|| {
                // egui needs a frame to find out how large the area is.
                ctx.request_repaint();
                now
            });
            if is_read {
                *since = now;
            }
            let left = *since + TIME - now;
            if notice.level != NoticeLevel::Info {
                continue;
            }
            if left > 0.0 {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            } else {
                over.expired.push(notice.id);
            }
        }
        over
    }
}

/// Returns whether the user has closed it.
fn entry(ui: &mut Ui, notice: &Notice) -> bool {
    let frame = Frame::popup(ui.style()).show(ui, |ui| {
        ui.set_width(WIDTH);
        ui.horizontal_top(|ui| {
            // From right to left, so that the text gets what is left.
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                let close = ui.small_button("×").on_hover_text("Close");
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    let mut text = RichText::new(&notice.text);
                    if notice.level == NoticeLevel::Warning {
                        text = text.color(ui.visuals().warn_fg_color);
                    }
                    ui.label(text);
                    if !notice.module.is_empty() {
                        ui.weak(format!("From the module {}", notice.module));
                    }
                });
                close.clicked()
            })
            .inner
        })
        .inner
    });
    frame.inner
}
