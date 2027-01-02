//! What panework modules are built with.
//!
//! A module is a `cdylib` crate that depends on this crate and on `rustbridge` (the generated entry
//! point refers to it by name). It implements [`UiModule`] and ends with [`export_module!`]:
//!
//! ```ignore
//! use panework::{Host, UiModule, egui};
//!
//! #[derive(Default)]
//! struct Hello;
//!
//! impl UiModule for Hello {
//!     fn ui(&mut self, _panel_id: &str, ui: &mut egui::Ui, _host: &Host) {
//!         egui::CentralPanel::default().show(ui, |ui| ui.label("Hello"));
//!     }
//! }
//!
//! panework::export_module!(Hello);
//! ```
//!
//! The module uses egui 0.38 by default. For egui 0.35, turn off the default features and turn on
//! `egui-035`. The shell and other modules can use other versions.
//!
//! With the feature `wgpu`, a module can draw with the GPU into a part of its panel: see `Host::canvas`.
//!
//! With the feature `markdown`, or `markdown-035` for egui 0.35, a module can show texts in Markdown, such as its
//! documentation: see `markdown::show`.
//!
//! With the feature `testing`, the module `testing` runs a module in its own tests, without the shell.
//!
//! Never build a module with `panic = "abort"`: a panic would then end the whole shell.

#[cfg(feature = "wgpu")]
mod canvas;
pub mod commands;
pub mod dialogs;
mod drag;
mod error;
mod host;
mod input;
#[cfg(any(feature = "markdown", feature = "markdown-035"))]
pub mod markdown;
mod menus;
mod output;
mod panel;
mod plugin;
mod reply;
pub mod status_line;
#[cfg(feature = "testing")]
pub mod testing;
#[cfg(feature = "egui-035")]
#[path = "v035.rs"]
mod version;
#[cfg(all(feature = "egui-038", not(feature = "egui-035")))]
#[path = "v038.rs"]
mod version;

#[cfg(all(feature = "egui-035", feature = "egui-038"))]
compile_error!(
    "turn on only one egui version; `egui-038` is a default feature, and `markdown` turns it on too"
);
#[cfg(not(any(feature = "egui-035", feature = "egui-038")))]
compile_error!("turn on the feature of one egui version");

#[cfg(feature = "wgpu")]
pub use canvas::Canvas;
pub use commands::StandardCommand;
pub use drag::DropZone;
#[cfg(feature = "egui-035")]
pub use egui_035 as egui;
#[cfg(all(feature = "egui-038", not(feature = "egui-035")))]
pub use egui_038 as egui;
pub use error::{CallError, SaveError, ServiceError, StateError};
pub use host::{Host, RequestId};
pub use plugin::ModulePlugin;
pub use pw_abi::message::{SelectionItem, kind};
pub use reply::Reply;
#[cfg(feature = "wgpu")]
pub use wgpu_31 as wgpu;

/// A module that draws panels.
///
/// One value is created with [`Default`] when the shell attaches the module, so [`export_module!`] needs that too. All
/// methods run on the shell's UI thread.
pub trait UiModule: 'static {
    /// Draws one frame of a panel, or of a page with settings or properties. The module's manifest has the IDs of all.
    ///
    /// The shell shows settings pages in its window with options. There is no OK or Cancel for them: use a change at
    /// once, and keep it with [`UiModule::save_state`]. If something has to be confirmed, such as a connection, give the
    /// page a button for it. A page can't be marked as modified, and offers no standard commands.
    ///
    /// The shell shows a page with properties in its panel with properties, while an item of its kind is selected. The
    /// module knows that item from [`UiModule::selection_changed`], or has selected it itself. Otherwise, the
    /// same holds as for settings.
    ///
    /// `ui` covers the whole panel and has no background or margin: wrap the content in an
    /// [`egui::CentralPanel`]. Each panel has its own [`egui::Context`].
    ///
    /// The shell shows the last frame again until there is a reason to draw: input for one of the module's
    /// panels, a repaint that egui asked for, or a call of another method of this trait. If something else
    /// changes what the panel shows, such as a thread that finishes or a file on disk, call
    /// [`Host::request_repaint`]. A repaint requested through a clone of the egui context, outside this
    /// method, does not reach the shell.
    fn ui(&mut self, panel_id: &str, ui: &mut egui::Ui, host: &Host);

    /// Runs a command from the module's manifest. By default, nothing happens.
    ///
    /// If the manifest names a panel for the command, the shell shows it. The panel can be drawn for
    /// the first time after this call.
    ///
    /// If the manifest says that the command `needs` a kind of item, one is selected when this is called.
    /// If another module selected it, [`UiModule::selection_changed`] was called before.
    fn command(&mut self, _command_id: &str, _host: &Host) {}

    /// Answers a call from another module to a service that this one provides. The service defines the
    /// format of the request and the response.
    ///
    /// # Errors
    ///
    /// After [`Host::call_service`], the caller only learns that the call failed. The shell logs the reason at
    /// the debug level. After [`Host::request_service`], the caller gets the reason.
    fn service(
        &mut self,
        service: &str,
        method: &str,
        _request: &[u8],
        _host: &Host,
    ) -> Result<Vec<u8>, ServiceError> {
        Err(ServiceError::new(format!("no method {service}/{method}")))
    }

    /// Answers a request that another module made with [`Host::request_service`]. Unlike in
    /// [`UiModule::service`], the answer can come later: keep `reply` until it is there, for example while a
    /// thread is working on it. When the thread is done, it calls [`Host::request_repaint`], and
    /// [`UiModule::woken`] is the place to send the answer.
    ///
    /// By default, [`UiModule::service`] answers at once.
    fn request(&mut self, service: &str, method: &str, request: &[u8], reply: Reply, host: &Host) {
        reply.send(self.service(service, method, request, host));
    }

    /// The answer to a request that this module made with [`Host::request_service`]. It is an error if the
    /// service refused the request, or if its module failed. By default, nothing happens.
    ///
    /// The answers of the shell's dialogs and tasks come here too. The modules [`dialogs`] and [`status_line`] read
    /// them.
    fn answered(&mut self, _id: RequestId, _answer: Result<Vec<u8>, ServiceError>, _host: &Host) {}

    /// Something in this module has called [`Host::request_repaint`], for example a thread that is done. This
    /// comes even if none of the module's panels can be seen. By default, nothing happens.
    ///
    /// It also comes once after the module was loaded, if its manifest has `"start": true`. That is the place to start
    /// what the module watches, since nobody may ever use one of its panels.
    ///
    /// Several calls can lead to only one of this. Calling [`Host::request_repaint`] in here leads to the next
    /// one, so don't do that each time.
    fn woken(&mut self, _host: &Host) {}

    /// A service in this module's `requires` would answer differently now, or the module that provides it
    /// has failed. By default, nothing happens.
    ///
    /// This comes after the frame in which it changed. The panels are drawn again afterwards, so it is
    /// enough to forget what was fetched before.
    fn service_changed(&mut self, _service: &str, _host: &Host) {}

    /// The user selected something in another module, or nothing is selected any more. By default, nothing
    /// happens.
    ///
    /// The selection can hold items of any kind, so look for those that this module knows. Their data comes
    /// from another module: check it. A module that is loaded later is told what is selected at that time.
    /// The same selection can arrive twice.
    fn selection_changed(&mut self, _items: &[SelectionItem], _host: &Host) {}

    /// The drag that this module began with [`Host::start_drag`] has ended. `accepted` tells whether a panel
    /// took the items. By default, nothing happens.
    fn drag_ended(&mut self, _accepted: bool, _host: &Host) {}

    /// Saves the changes in a panel that [`Host::set_panel`] marked as modified, because the user wants that, for
    /// example before the panel or the shell closes. Once they are saved, take the mark away with
    /// [`Host::set_panel`]. That can be later, for example when a thread is done: the shell waits for it.
    ///
    /// # Errors
    ///
    /// The shell shows the reason to the user, who can try again or give up the changes.
    fn save_panel(&mut self, _panel_id: &str, _host: &Host) -> Result<(), SaveError> {
        Err(SaveError::new("this module can't save changes"))
    }

    /// Does a standard command, such as Undo, in a panel that offered it with [`Host::set_available_commands`]. By
    /// default, nothing happens.
    ///
    /// The panel is drawn afterwards. For a text field of egui, keep the command until then, and pass it to
    /// [`commands::undo_in_text_field`].
    fn standard_command(&mut self, _panel_id: &str, _command: StandardCommand, _host: &Host) {}

    /// The user closed a copy of a panel for good. Forget what belongs to it, also changes that are not
    /// saved: the user was asked about them. A later copy can get the same ID. By default, nothing happens.
    ///
    /// Panels that exist only once can be shown again after they were closed, so this is not called for them.
    fn panel_closed(&mut self, _panel_id: &str, _host: &Host) {}

    /// The shell closes. Its state was saved already. End what should not be cut off, such as a connection, and
    /// be quick, since the window waits. By default, nothing happens.
    fn closing(&mut self, _host: &Host) {}

    /// The state to keep until the shell runs again. It is asked for now and then, and when the shell
    /// closes. An empty result leaves the state that was saved before as it is.
    ///
    /// Leave out changes in panels that are marked as modified: the user can still decide not to save them.
    fn save_state(&mut self) -> Vec<u8> {
        Vec::new()
    }

    /// Takes back what [`UiModule::save_state`] returned, maybe in an older version of the module. It is
    /// called before anything else, and only if there is a saved state.
    ///
    /// # Errors
    ///
    /// The shell then tells the user, and moves the state away instead of replacing it. The module goes
    /// on, so it has to be usable.
    fn restore_state(&mut self, _state: &[u8]) -> Result<(), StateError> {
        Ok(())
    }
}

/// Makes a [`UiModule`] type the module of this library. Use it once, in the crate root.
#[macro_export]
macro_rules! export_module {
    ($module:ty) => {
        type PaneworkPlugin = $crate::ModulePlugin<$module>;
        ::rustbridge::rustbridge_entry!(PaneworkPlugin::default);
        pub use ::rustbridge::ffi_exports::*;
    };
}
