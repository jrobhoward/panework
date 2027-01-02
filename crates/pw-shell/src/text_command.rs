use egui::{Context, Event, Key, KeyboardShortcut, Modifiers, ViewportCommand};

/// Something that every text field can do. The keys for it go to the panel like all others, so this is only for menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextCommand {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

impl TextCommand {
    pub(crate) const ALL: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::SelectAll];

    /// The menu and the item.
    pub(crate) fn path(self) -> [&'static str; 2] {
        let title = match self {
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::SelectAll => "Select all",
        };
        ["Edit", title]
    }

    pub(crate) fn keys(self) -> KeyboardShortcut {
        let key = match self {
            Self::Cut => Key::X,
            Self::Copy => Key::C,
            Self::Paste => Key::V,
            Self::SelectAll => Key::A,
        };
        KeyboardShortcut::new(Modifiers::COMMAND, key)
    }

    /// Does it in the panel that has the keyboard focus. Call it before the panels are drawn.
    pub(crate) fn send(self, ctx: &Context) {
        let mut events = match self {
            Self::Cut => vec![Event::Cut],
            Self::Copy => vec![Event::Copy],
            Self::Paste => {
                // Only the window can read the clipboard. What is there comes with the next frame.
                ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
                return;
            }
            Self::SelectAll => {
                let KeyboardShortcut {
                    modifiers,
                    logical_key: key,
                } = self.keys();
                let event = |pressed| Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                };
                vec![event(true), event(false)]
            }
        };
        ctx.input_mut(|input| input.events.append(&mut events));
    }
}
