use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui::Context;
use egui_wgpu::RenderState;
use pw_manifest::{FileKind, ModuleManifest, PanelInfo, PropertiesPage};
use pw_rules::shell_services;
use rustbridge_bundle::BUNDLE_EXTENSION;
use tracing::{info, warn};

use crate::bundle::{read_document, read_manifest};
use crate::choices::{Choices, FoundModule, Usage, arrange};
use crate::registry::{Entry, Registry};
use crate::{
    ContextMenu, Dialog, DialogChoice, HostError, Notice, NoticeLevel, Panel, StandardCommand,
    StateDir, Task, Trust,
};

/// The modules that were found, and the ones of them that are loaded.
///
/// A module is loaded when one of its panels, commands or services is first used. Until then, only its
/// manifest has been read. The exception is a module whose manifest has `"start": true`, see
/// [`Catalogue::start_next`].
pub struct Catalogue {
    // Shared with the functions that modules call.
    registry: Rc<Registry>,
    /// All bundles that are there, also those that are not used.
    found: Vec<FoundModule>,
    /// What becomes of each of them.
    usages: Vec<Usage>,
}

/// Something that the user should know about a module.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Problem {
    /// File name of the bundle, or the module's ID.
    pub source: String,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.source, self.message)
    }
}

impl fmt::Debug for Catalogue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids = self.manifests().map(|manifest| &manifest.id);
        f.debug_struct("Catalogue")
            .field("trust", &self.registry.trust)
            .field("modules", &ids.collect::<Vec<_>>())
            .field("problems", &self.problems())
            .finish_non_exhaustive()
    }
}

impl Catalogue {
    /// Reads the manifests of the bundles (`*.rbp`) in `dir`, without loading a module.
    ///
    /// Bundles that can't be used are left out and listed in [`Catalogue::problems`]. If a module is there in several
    /// versions, the newest is used. When two modules want the same ID otherwise, the one whose file name comes first gets
    /// it.
    ///
    /// Modules keep their state in `state`. Without it, they start afresh each time.
    #[must_use]
    pub fn scan(ctx: &Context, dir: &Path, trust: Trust, state: Option<StateDir>) -> Self {
        Self::scan_chosen(ctx, dir, trust, state, &Choices::default())
    }

    /// Like [`Catalogue::scan`], without the modules that the user has turned off. Those that need one of them are left
    /// out too. Neither is a problem.
    #[must_use]
    pub fn scan_chosen(
        ctx: &Context,
        dir: &Path,
        trust: Trust,
        state: Option<StateDir>,
        choices: &Choices,
    ) -> Self {
        if trust == Trust::Anyone {
            warn!("no trusted key is set, so the signatures of modules are not checked");
        }
        let mut problems = Vec::new();
        let mut report = |source: String, message: String| {
            let problem = Problem { source, message };
            warn!("{problem}");
            problems.push(problem);
        };
        let bundles = bundles(dir).unwrap_or_else(|error| {
            let message = format!("the modules directory can't be read: {error}");
            report(dir.display().to_string(), message);
            Vec::new()
        });
        let found: Vec<FoundModule> = bundles
            .iter()
            .map(|bundle| FoundModule {
                file: file_name(bundle),
                manifest: read_manifest(bundle, &trust),
            })
            .collect();
        let (usages, order) = arrange(&found, choices, &shell_services());
        for (module, usage) in found.iter().zip(&usages) {
            match (&module.manifest, usage) {
                (Err(message), _) => report(module.file.clone(), message.clone()),
                (_, Usage::Rejected(reason)) => report(module.file.clone(), reason.to_string()),
                (Ok(manifest), Usage::Off) => info!(module = %manifest.id, "is turned off"),
                (Ok(manifest), Usage::OtherFile { file }) => {
                    let (module, version) = (&manifest.id, &manifest.version);
                    info!(%module, %version, %file, "is not used, but the one in another file");
                }
                _ => {}
            }
        }
        let entries = order.into_iter().filter_map(|index| {
            let manifest = found[index].manifest.clone().ok()?;
            info!(module = %manifest.id, version = %manifest.version, "found module, not loaded yet");
            Some(Entry::new(manifest, bundles[index].clone()))
        });
        let entries = entries.collect();
        Self {
            registry: Registry::new(ctx.clone(), trust, state, entries, problems),
            found,
            usages,
        }
    }

    /// Reads a text that comes with a module, in Markdown. That does not load the module.
    ///
    /// # Errors
    ///
    /// If no usable module lists it in its manifest, or if it can't be read: it is not in the bundle, is too large, is not
    /// in UTF-8, or does not have the checksum and signature that it should have.
    pub fn document(&self, module_id: &str, file: &str) -> Result<String, HostError> {
        let mut entries = self.registry.entries.iter();
        let entry = entries.find(|entry| {
            let mut docs = entry.manifest.contributes.docs.iter();
            entry.manifest.id == module_id && docs.any(|document| document.file == file)
        });
        let text = entry.map_or_else(
            || Err("the module does not have it".to_owned()),
            |entry| read_document(&entry.bundle, &self.registry.trust, file),
        );
        text.map_err(|reason| HostError::Document {
            module: module_id.to_owned(),
            file: file.to_owned(),
            reason,
        })
    }

    /// All bundles that are there, sorted by file name, and what becomes of each module.
    pub fn found(&self) -> impl Iterator<Item = (&FoundModule, &Usage)> {
        self.found.iter().zip(&self.usages)
    }

    /// What would become of each of [`Catalogue::found`] with other choices. They count when the shell starts again.
    #[must_use]
    pub fn usages_with(&self, choices: &Choices) -> Vec<Usage> {
        arrange(&self.found, choices, &shell_services()).0
    }

    /// Like [`Catalogue::panel_info`], for a panel of a module that is there but not used, for example because it is turned
    /// off.
    #[must_use]
    pub fn unused_panel_info(&self, panel_id: &str) -> Option<&PanelInfo> {
        if self.panel_info(panel_id).is_some() {
            return None;
        }
        let manifests = self
            .found
            .iter()
            .filter_map(|module| module.manifest.as_ref().ok());
        let mut panels = manifests.flat_map(|manifest| &manifest.contributes.panels);
        panels.find(|panel| panel.describes(panel_id))
    }

    /// Lets modules draw with the GPU that the shell uses. Without it, they get no canvases.
    pub fn set_renderer(&self, state: &RenderState) {
        self.registry.canvases.set_renderer(state);
    }

    /// The manifests of all usable modules, loaded or not.
    pub fn manifests(&self) -> impl Iterator<Item = &ModuleManifest> {
        self.registry.entries.iter().map(|entry| &entry.manifest)
    }

    /// The manifest entry of a panel. All copies of a panel have the same one.
    #[must_use]
    pub fn panel_info(&self, panel_id: &str) -> Option<&PanelInfo> {
        Some(self.registry.find_panel(panel_id)?.1)
    }

    /// The title of a panel: the one that its module has set, or else the one in the manifest.
    #[must_use]
    pub fn panel_title(&self, panel_id: &str) -> String {
        self.own_title(panel_id).unwrap_or_else(|| {
            let info = self.panel_info(panel_id);
            info.map_or(panel_id, |panel| &panel.title).to_owned()
        })
    }

    /// The title that a module has set for its panel, if it did.
    #[must_use]
    pub fn own_title(&self, panel_id: &str) -> Option<String> {
        self.registry.panel_states.title(panel_id)
    }

    /// Notes a panel that is open since an earlier run of the shell, with the title that it had. Call it before
    /// any module is loaded, for each copy of a panel. A module could get the same ID for a new copy otherwise.
    pub fn restore_panel(&self, panel_id: &str, title: &str) {
        self.registry.panel_states.restore(panel_id, title);
    }

    /// The panels with changes that are not saved. A module that failed has none.
    #[must_use]
    pub fn modified_panels(&self) -> Vec<String> {
        self.registry.modified_panels()
    }

    /// Whether a panel has changes that are not saved.
    #[must_use]
    pub fn is_modified(&self, panel_id: &str) -> bool {
        self.registry.is_modified(panel_id)
    }

    /// Whether a panel had changes that are lost, because its module failed.
    #[must_use]
    pub fn has_lost_changes(&self, panel_id: &str) -> bool {
        self.registry.has_lost_changes(panel_id)
    }

    /// Has a module save the changes in a panel. It can take longer than this call. The panel is one of
    /// [`Catalogue::modified_panels`] until it is done.
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if there is no such panel, or if the module could not save it.
    pub fn save_panel(&self, panel_id: &str) -> Result<(), HostError> {
        self.registry.save_panel(panel_id)
    }

    /// The kinds of files that modules open.
    pub fn file_kinds(&self) -> impl Iterator<Item = &FileKind> {
        self.manifests()
            .flat_map(|manifest| &manifest.contributes.files)
    }

    /// Has a module open a file, and loads that module if needed. If several open files of this kind, one that names the
    /// kind in its manifest goes before one that opens all files.
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if no module opens such files, or if the module could not do it. The text is for the user.
    pub fn open_file(&self, path: &Path) -> Result<(), HostError> {
        self.registry.open_file(path)
    }

    /// Whether a panel can do a standard command, such as Undo, at the moment.
    #[must_use]
    pub fn can_run_in_panel(&self, panel_id: &str, command: StandardCommand) -> bool {
        self.registry.can_run_in_panel(panel_id, command)
    }

    /// Has a panel do a standard command. Does nothing if the panel can't do it at the moment.
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if the module fails. That is also listed as a problem.
    pub fn run_in_panel(&self, panel_id: &str, command: StandardCommand) -> Result<(), HostError> {
        self.registry.run_in_panel(panel_id, command)
    }

    /// Shows a notification in the name of the module that a panel belongs to.
    pub fn notify(&self, panel_id: &str, level: NoticeLevel, text: impl Into<String>) {
        self.registry.notify(panel_id, level, text.into());
    }

    /// Shows a notification of the shell itself.
    pub fn notify_from_shell(&self, level: NoticeLevel, text: impl Into<String>) {
        self.registry.notify_from("", level, text.into());
    }

    /// Forgets a copy of a panel for good, with all changes in it. This loads its module if needed. Drop the
    /// [`Panel`] as well. Does nothing for a panel that exists only once, since that can be shown again.
    pub fn close_panel(&self, panel_id: &str) {
        self.registry.close_panel(panel_id);
    }

    /// What went wrong so far, in the order it happened.
    #[must_use]
    pub fn problems(&self) -> Vec<Problem> {
        self.registry.problems()
    }

    /// Whether a module's code has been loaded.
    #[must_use]
    pub fn is_loaded(&self, module_id: &str) -> bool {
        let mut entries = self.registry.entries.iter();
        entries.any(|entry| entry.manifest.id == module_id && entry.loaded().is_some())
    }

    /// Whether a module was needed, and could not be loaded or has failed since.
    #[must_use]
    pub fn has_failed(&self, module_id: &str) -> bool {
        let mut entries = self.registry.entries.iter();
        entries.any(|entry| entry.manifest.id == module_id && entry.has_failed())
    }

    /// Whether [`Catalogue::start_next`] has a module to load.
    #[must_use]
    pub fn has_module_to_start(&self) -> bool {
        self.registry.next_to_start().is_some()
    }

    /// Loads one of the modules that want to be loaded when the shell starts, and returns whether there was one. Loading
    /// takes a while, so call it once for each frame, after the window can be seen. A module that can't be loaded is
    /// listed as a problem, and not tried again.
    pub fn start_next(&self) -> bool {
        let Some(index) = self.registry.next_to_start() else {
            return false;
        };
        // A failure has been reported there.
        let _ = self.registry.activate(index);
        true
    }

    /// Creates a panel, and loads its module if needed. Call it once for each panel and each copy of one.
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if there is no such panel, or if the module can't be loaded.
    pub fn create_panel(&self, panel_id: &str) -> Result<Panel, HostError> {
        let found = self.registry.find_panel(panel_id);
        let (index, _) = found.ok_or_else(|| HostError::UnknownPanel(panel_id.to_owned()))?;
        Ok(Panel::new(self.registry.activate(index)?, panel_id))
    }

    /// Creates a page with settings or properties, and loads its module if needed. Call it once for each page that a
    /// manifest lists. The module draws it like a panel, but it has no title of its own, no unsaved changes and no
    /// standard commands.
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if there is no such page, or if the module can't be loaded.
    pub fn create_page(&self, page_id: &str) -> Result<Panel, HostError> {
        let index = self.registry.find_page(page_id);
        let index = index.ok_or_else(|| HostError::UnknownPanel(page_id.to_owned()))?;
        Ok(Panel::new(self.registry.activate(index)?, page_id))
    }

    /// The pages with properties of what is selected now. Those of the module that it is selected in come first. This
    /// loads nothing.
    #[must_use]
    pub fn properties_pages(&self) -> Vec<&PropertiesPage> {
        self.registry.properties_pages()
    }

    /// Whether anything is selected, in any module.
    #[must_use]
    pub fn has_selection(&self) -> bool {
        self.registry.has_selection()
    }

    /// Whether a command exists, and what it needs is selected. This loads nothing.
    #[must_use]
    pub fn can_run_command(&self, command_id: &str) -> bool {
        self.registry.runnable(command_id).is_ok()
    }

    /// Runs a command, and loads its module if needed. A failure is also listed as a problem. The panel
    /// that belongs to the command is added to [`Catalogue::take_panels_to_show`].
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if there is no such command, if what it needs is not selected, if the
    /// module can't be loaded, or if it fails.
    pub fn run_command(&self, command_id: &str) -> Result<(), HostError> {
        self.registry.run_command(command_id)
    }

    /// The panels that should be shown because of commands, or because a module wants that. A module can also ask for
    /// one of its pages. Each request is returned once. Ask after every frame.
    #[must_use]
    pub fn take_panels_to_show(&self) -> Vec<String> {
        self.registry.take_panels_to_show()
    }

    /// The panels that modules want to close. Each request is returned once. Ask the user first if one is modified, see
    /// [`Catalogue::is_modified`].
    #[must_use]
    pub fn take_panels_to_close(&self) -> Vec<String> {
        self.registry.take_panels_to_close()
    }

    /// Finds out whether files are dragged to the window from outside. Call it in every frame, before the
    /// panels. egui has to know where the pointer is, which the system may not say during such a drag.
    pub fn find_dragged_files(&self) {
        self.registry.drags.find_files(&self.registry.ctx);
    }

    /// Shows what is dragged from one panel to another at the pointer, and finds out where it goes. Call it in
    /// every frame, after the panels.
    pub fn show_drag(&self) {
        self.registry.show_drag();
    }

    /// Tells modules which of the services they use have changed since the last time, and what is selected
    /// if that changed. Passes on requests to services, and their answers. A module that fails in response is
    /// listed as a problem.
    ///
    /// Call it after every frame, before [`Catalogue::take_panels_to_show`]. Call it before a frame too, and
    /// when nothing is drawn since the window can't be seen: modules may be waiting for each other.
    pub fn deliver_changes(&self) {
        self.registry.deliver_changes();
    }

    /// Whether a module waits for the answer of another one. Tests go on until that is over, however slow the computer is.
    #[must_use]
    pub fn has_open_requests(&self) -> bool {
        self.registry.has_open_requests()
    }

    /// The dialogs that modules want, at most one of each module. Ask after [`Catalogue::deliver_changes`]. One
    /// that is no longer listed has to vanish, since its module has failed.
    #[must_use]
    pub fn dialogs(&self) -> Vec<Rc<Dialog>> {
        self.registry.dialogs.shown()
    }

    /// Closes a dialog, and passes on what the user did. Does nothing if the dialog is gone.
    pub fn answer_dialog(&self, id: u64, choice: DialogChoice) {
        self.registry.answer_dialog(id, choice);
    }

    /// The menu for what is selected, if it is open. Ask after the panels were shown. One with another ID takes the
    /// place of the one before. If there is none any more, it has to vanish: its module has failed, or something else
    /// is selected now.
    #[must_use]
    pub fn context_menu(&self) -> Option<Rc<ContextMenu>> {
        self.registry.context_menus.get()
    }

    /// Opens the menu for what is selected, as [`Catalogue::context_menu`], because the user wants that without the
    /// mouse. Returns whether there is one. Nothing may be selected in this panel or page, or no module may have a
    /// command or a page for it.
    pub fn open_context_menu(&self, panel_id: &str) -> bool {
        self.registry.open_context_menu(panel_id)
    }

    /// Closes the menu. Call [`Catalogue::run_command`] if the user has chosen something in it.
    pub fn close_context_menu(&self) {
        self.registry.context_menus.close();
    }

    /// The text that a module has set for the status line, if one did.
    #[must_use]
    pub fn status_text(&self) -> Option<String> {
        self.registry.status_line.text()
    }

    /// The tasks that modules work on. The oldest one comes first.
    #[must_use]
    pub fn tasks(&self) -> Vec<Task> {
        self.registry.status_line.tasks()
    }

    /// Tells a module that the user wants a task to stop. The task stays until the module has done that.
    pub fn cancel_task(&self, id: u64) {
        self.registry.cancel_task(id);
    }

    /// The notifications of modules that were not closed yet. The oldest one comes first.
    #[must_use]
    pub fn notices(&self) -> Vec<Notice> {
        self.registry.status_line.notices()
    }

    /// Closes a notification, since the user did that or since it was shown for long enough.
    pub fn close_notice(&self, id: u64) {
        self.registry.status_line.close_notice(id);
    }

    /// Saves the state of all loaded modules. A failure is listed as a problem.
    pub fn save(&self) {
        self.registry.save();
    }

    /// Tells all loaded modules that the shell closes. Call it last, after [`Catalogue::save`].
    pub fn close(&self) {
        self.registry.close();
    }
}

/// The bundles in a directory, sorted by name so that the result is always the same.
fn bundles(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut bundles = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == BUNDLE_EXTENSION) {
            bundles.push(path);
        }
    }
    bundles.sort();
    Ok(bundles)
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}
