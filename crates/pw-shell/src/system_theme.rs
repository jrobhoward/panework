//! Whether the desktop is light or dark. winit says so on macOS and Windows, so this is only for Linux. The desktop is
//! asked through D-Bus, by way of the XDG desktop portal.

use std::sync::mpsc::{self, Receiver};
use std::thread;

use ashpd::desktop::settings::{ColorScheme, Settings};
use egui::{Context, Theme};
use futures_util::StreamExt as _;
use tracing::info;

/// Follows what the desktop says.
#[derive(Debug)]
pub(crate) struct SystemTheme {
    changes: Receiver<Option<Theme>>,
    last: Option<Theme>,
}

impl SystemTheme {
    pub(crate) fn new(changes: Receiver<Option<Theme>>) -> Self {
        Self {
            changes,
            last: None,
        }
    }

    /// `None` until the desktop has answered, and if the user has no preference.
    pub(crate) fn get(&mut self) -> Option<Theme> {
        self.last = self.changes.try_iter().last().unwrap_or(self.last);
        self.last
    }

    /// Asks the desktop, and wakes the shell when it answers and at each change. That happens on a thread, which goes on
    /// until the program ends.
    pub(crate) fn follow(ctx: &Context) -> Self {
        let (sender, changes) = mpsc::channel();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let result = pollster::block_on(listen(|theme| {
                let is_wanted = sender.send(theme).is_ok();
                ctx.request_repaint();
                is_wanted
            }));
            if let Err(error) = result {
                info!("the desktop does not say whether it is light or dark: {error}");
            }
        });
        Self::new(changes)
    }
}

/// Passes on what the desktop prefers, now and later, until `tell` returns false.
async fn listen(tell: impl Fn(Option<Theme>) -> bool) -> ashpd::Result<()> {
    let theme = |scheme| match scheme {
        ColorScheme::PreferDark => Some(Theme::Dark),
        ColorScheme::PreferLight => Some(Theme::Light),
        ColorScheme::NoPreference => None,
    };
    let settings = Settings::new().await?;
    // Before the question, so that no change is missed.
    let mut changes = settings.receive_color_scheme_changed().await?;
    let mut scheme = settings.color_scheme().await?;
    while tell(theme(scheme)) {
        let Some(changed) = changes.next().await else {
            break;
        };
        scheme = changed;
    }
    Ok(())
}

#[cfg(test)]
#[path = "system_theme_tests.rs"]
mod system_theme_tests;
