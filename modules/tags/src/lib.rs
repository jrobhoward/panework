//! The tags of the data historian, as a tree.
//!
//! The tags come from the service `historian.source`. The selected ones are the shell's selection, as items of the kind
//! `historian.tag`, and can be dragged to a chart. A folder stands for all tags in it. A drag also holds the names as
//! text. A double click on a tag runs the command `trend.new`, which opens a chart with it. A right click opens the
//! menu with the commands that other modules have for tags.
#![forbid(unsafe_code)]

mod tree;

use egui_ltreeview::{Action, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState};
use historian_data::{MAX_TAGS, Message, SERVICE, TAG, TAGS, Tag, TagList};
use modshell_sdk::egui::{CentralPanel, Panel, ScrollArea, TextEdit, Ui};
use modshell_sdk::{
    CallError, Host, RequestId, SelectionItem, ServiceError, StandardCommand, UiModule,
    export_module, kind,
};

use crate::tree::{Branch, Node};

#[derive(Default)]
struct Tags {
    tags: Loading,
    query: String,
    /// Whether the search field should take the focus when it is drawn next.
    focus_field: bool,
    /// Names of the tags that are selected here.
    selected: Vec<String>,
    /// Whether the shell was told of the drag that goes on.
    is_dragging: bool,
    /// Why the last drag did not begin, or the last selection was not passed on.
    problem: Option<String>,
}

/// The tags, on their way from the source.
#[derive(Default)]
enum Loading {
    /// Nobody has asked yet, or they have changed.
    #[default]
    Wanted,
    Asked(RequestId),
    Here(Vec<Tag>),
    Failed(String),
}

impl UiModule for Tags {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, host: &Host) {
        if matches!(self.tags, Loading::Wanted) {
            self.tags = match host.request_service(SERVICE, TAGS, b"") {
                Ok(id) => Loading::Asked(id),
                Err(error) => Loading::Failed(error.to_string()),
            };
        }
        // The shell does not say that a drag has ended if it had refused it.
        self.is_dragging &= ui.input(|input| input.pointer.any_down());
        // Without it, only the menu item is missing.
        let _ = host.set_available_commands("tags.main", &[StandardCommand::Find]);
        Panel::bottom("about").show(ui, |ui| self.about(ui));
        CentralPanel::default().show(ui, |ui| self.contents(ui, host));
    }

    fn standard_command(&mut self, _panel_id: &str, command: StandardCommand, _host: &Host) {
        self.focus_field |= command == StandardCommand::Find;
    }

    fn answered(&mut self, id: RequestId, answer: Result<Vec<u8>, ServiceError>, _host: &Host) {
        // Otherwise the tags have changed since that request.
        if !matches!(self.tags, Loading::Asked(asked) if asked == id) {
            return;
        }
        self.tags = match answer.map(|answer| TagList::decode(&answer)) {
            Ok(Ok(list)) => Loading::Here(list.tags),
            Ok(Err(error)) => Loading::Failed(error.to_string()),
            Err(error) => Loading::Failed(error.to_string()),
        };
    }

    fn service_changed(&mut self, _service: &str, _host: &Host) {
        self.tags = Loading::Wanted;
    }

    fn drag_ended(&mut self, _accepted: bool, _host: &Host) {
        self.is_dragging = false;
    }
}

impl Tags {
    fn contents(&mut self, ui: &mut Ui, host: &Host) {
        let field = TextEdit::singleline(&mut self.query)
            .hint_text("Find a tag")
            .desired_width(f32::INFINITY);
        let field = ui.add(field);
        if std::mem::take(&mut self.focus_field) {
            field.request_focus();
        }
        let tags = match &self.tags {
            Loading::Wanted | Loading::Asked(_) => {
                ui.weak("Waiting for the tags…");
                return;
            }
            Loading::Failed(reason) => {
                ui.label(format!("There are no tags: {reason}."));
                if ui.button("Try again").clicked() {
                    self.tags = Loading::Wanted;
                }
                return;
            }
            Loading::Here(tags) => tags,
        };
        let found = tree::find(tags, &self.query);
        if found.is_empty() {
            ui.weak("No tag has this name.");
            return;
        }
        let branches = tree::branches(&found);
        // While the user searches, it is another tree, in which every folder is open at first.
        let id = ui.make_persistent_id(("tags", !self.query.trim().is_empty()));
        let area = ScrollArea::both().auto_shrink(false);
        let mut right_clicked = None;
        let actions = area.show(ui, |ui| {
            let view = TreeView::new(id).fill_available_width(true);
            // The tree would show a menu in the panel. It closes before it can be seen, and only tells what it is for:
            // the node under the pointer, or all selected ones if that is one of them.
            let view = view.fallback_context_menu(|ui, nodes| {
                right_clicked = Some(nodes.clone());
                ui.close();
            });
            view.show(ui, |builder| add(builder, &branches)).1
        });
        let mut actions = actions.inner;
        let wants_menu = right_clicked
            .as_ref()
            .is_some_and(|nodes| !nodes.is_empty());
        if let Some(nodes) = right_clicked.filter(|_| wants_menu) {
            let mut state = TreeViewState::load(ui, id).unwrap_or_default();
            state.set_selected(nodes.clone());
            state.store(ui, id);
            // It was drawn with what was selected before.
            ui.ctx().request_repaint();
            actions.push(Action::SetSelected(nodes));
        }
        for action in actions {
            let result = match action {
                Action::SetSelected(nodes) => {
                    let names = tree::names(&found, &nodes);
                    let result = host.set_selection(&items(&names));
                    self.selected = names.into_iter().map(str::to_owned).collect();
                    result
                }
                // The tree goes on with these until the button is up.
                Action::Drag(drag) if !self.is_dragging => {
                    self.is_dragging = true;
                    drag.remove_drop_marker(ui);
                    start_drag(&tree::names(&found, &drag.source), host)
                }
                Action::Drag(drag) => {
                    drag.remove_drop_marker(ui);
                    continue;
                }
                // Enter, or a double click. The tags are selected by then.
                Action::Activate(_) => host.run_command("trend.new"),
                Action::DragExternal(drag) if !self.is_dragging => {
                    self.is_dragging = true;
                    start_drag(&tree::names(&found, &drag.source), host)
                }
                _ => continue,
            };
            self.problem = result.err().map(|error| error.to_string());
        }
        if wants_menu && self.problem.is_none() {
            let shown = host.show_context_menu();
            self.problem = shown.err().map(|error| error.to_string());
        }
    }

    /// Says something about what is selected.
    fn about(&self, ui: &mut Ui) {
        if let Some(problem) = &self.problem {
            ui.label(format!("That did not work: {problem}."));
        }
        let Loading::Here(tags) = &self.tags else {
            return;
        };
        match &self.selected[..] {
            [] => {
                ui.weak(format!("{} tags", tags.len()));
            }
            [name] => {
                if let Some(tag) = tags.iter().find(|tag| tag.name == *name) {
                    let text = [tag.description.as_str(), tag.unit.as_str()];
                    let text = text.into_iter().filter(|text| !text.is_empty());
                    ui.weak(text.collect::<Vec<_>>().join(", "));
                }
            }
            names => {
                ui.weak(format!("{} of {} tags", names.len(), tags.len()));
            }
        }
    }
}

fn add(builder: &mut TreeViewBuilder<'_, Node>, branches: &[Branch<'_>]) {
    for branch in branches {
        match branch {
            Branch::Folder {
                path,
                title,
                branches,
            } => {
                let folder = NodeBuilder::dir(Node::Folder((*path).to_owned()));
                if builder.node(folder.label(*title)) {
                    add(builder, branches);
                }
                builder.close_dir();
            }
            Branch::Tag { title, tag } => {
                builder.leaf(Node::Tag(tag.name.clone()), *title);
            }
        }
    }
}

fn items(names: &[&str]) -> Vec<SelectionItem> {
    let items = names.iter().take(MAX_TAGS).map(|name| SelectionItem {
        kind: TAG.to_owned(),
        data: name.as_bytes().to_vec(),
    });
    items.collect()
}

fn start_drag(names: &[&str], host: &Host) -> Result<(), CallError> {
    let names = &names[..names.len().min(MAX_TAGS)];
    let label = match names {
        [name] => (*name).to_owned(),
        names => format!("{} tags", names.len()),
    };
    let mut items = items(names);
    items.push(SelectionItem {
        kind: kind::TEXT.to_owned(),
        data: names.join("\n").into_bytes(),
    });
    host.start_drag(&label, &items)
}

export_module!(Tags);

#[cfg(test)]
#[path = "panel_tests.rs"]
mod panel_tests;
