use std::mem;

use egui::containers::menu::menu_style;
use egui::{Align, Context, Id, LayerId, Layout, Popup, PopupAnchor, PopupKind, Pos2};
use pw_host::ContextMenu;

use crate::menu::{Action, Commands, Content, Item, MenuOutput, show_items};
use crate::properties;
use crate::text_command::TextCommand;

/// The menu for what is selected, or for a text field, while it is shown. Modules ask for the first, and the shell draws
/// both above all panels.
///
/// It takes the keyboard from the panel. The arrow keys then lead through its items, which egui does.
#[derive(Debug)]
pub(crate) struct SelectionMenu {
    /// The one of the menu from the modules. `None` for a text field.
    id: Option<u64>,
    items: Vec<Item>,
    /// The corner where it begins, unless there is no room.
    place: Pos2,
    was_shown: bool,
    /// Where the focus can be in it.
    stops: Vec<Id>,
}

impl SelectionMenu {
    pub(crate) fn new(menu: &ContextMenu, place: Pos2) -> Self {
        let mut items = Vec::new();
        for group in &menu.groups {
            if !items.is_empty() {
                items.push(Item::separator());
            }
            items.extend(group.iter().map(|command| Item {
                title: command.title.clone(),
                content: Content::Action(Action::RunCommand(command.id.clone())),
            }));
        }
        if menu.has_properties {
            if !items.is_empty() {
                items.push(Item::separator());
            }
            items.push(Item {
                title: properties::TITLE.to_owned(),
                content: Content::Action(Action::ShowPanel(properties::PANEL.to_owned())),
            });
        }
        Self {
            id: Some(menu.id),
            items,
            place,
            was_shown: false,
            stops: Vec::new(),
        }
    }

    /// For the text field that the user works in.
    pub(crate) fn for_text(place: Pos2) -> Self {
        let items = TextCommand::ALL.map(|command| {
            let [_, title] = command.path();
            Item {
                title: title.to_owned(),
                content: Content::Action(Action::Text(command)),
            }
        });
        Self {
            id: None,
            items: items.into(),
            place,
            was_shown: false,
            stops: Vec::new(),
        }
    }

    /// The ID of the menu from the modules. `None` for a text field.
    pub(crate) fn id(&self) -> Option<u64> {
        self.id
    }

    /// A new one each time, since egui remembers the size of a popup.
    fn popup_id(&self) -> Id {
        Id::unique(("menu for the selection", self.id))
    }

    /// Shows it. Call it after the panels. Returns what was done once it has closed, and `None` as long as it is open.
    pub(crate) fn show(&mut self, ctx: &Context, commands: &Commands<'_>) -> Option<MenuOutput> {
        let id = self.popup_id();
        let is_new = !mem::replace(&mut self.was_shown, true);
        if is_new {
            // The panel would get the keys otherwise.
            ctx.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
        }
        let anchor = PopupAnchor::Position(self.place);
        let popup = Popup::new(id, ctx.clone(), anchor, LayerId::background())
            .kind(PopupKind::Menu)
            .layout(Layout::top_down_justified(Align::Min))
            .style(menu_style)
            .gap(0.0)
            .open_memory(is_new.then_some(true.into()));
        let mut stops = Vec::new();
        let mut chosen = None;
        let shown =
            popup.show(|ui| show_items(ui, &self.items, false, commands, &mut stops, &mut chosen));
        if shown.is_some() {
            // If it was closed already, the focus can still be at one of those from before.
            self.stops = stops.iter().map(|stop| stop.id).collect();
        }
        // With F6, Tab or a press of a button elsewhere.
        let focused = ctx.memory(|memory| memory.focused());
        let is_elsewhere = focused.is_some_and(|focused| !self.stops.contains(&focused));
        if chosen.is_some() || is_elsewhere {
            self.close(ctx);
        }
        if Popup::is_id_open(ctx, id) {
            return None;
        }
        // Someone who clicks beside the menu wants to go on there.
        let by_mouse = chosen.is_none() && ctx.input(|input| input.pointer.any_click());
        let left = !is_elsewhere && !by_mouse;
        Some(MenuOutput { chosen, left })
    }

    /// Closes it. [`SelectionMenu::show`] says so afterwards.
    pub(crate) fn close(&self, ctx: &Context) {
        Popup::close_id(ctx, self.popup_id());
    }
}
