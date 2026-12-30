use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui::Context;
use egui_wgpu::RenderState;
use modshell_manifest::{ModuleManifest, PanelInfo, Resolution, resolve};
use rustbridge_bundle::BUNDLE_EXTENSION;
use tracing::{info, warn};

use crate::bundle::read_manifest;
use crate::registry::{Entry, Registry};
use crate::{HostError, Panel, StateDir, Trust};

/// The modules that were found, and the ones of them that are loaded.
///
/// A module is loaded when one of its panels, commands or services is first used. Until then, only its
/// manifest has been read.
pub struct Catalogue {
    // Shared with the functions that modules call.
    registry: Rc<Registry>,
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
    /// Bundles that can't be used are left out and listed in [`Catalogue::problems`]. When two modules
    /// want the same ID, the one whose file name comes first gets it.
    ///
    /// Modules keep their state in `state`. Without it, they start afresh each time.
    #[must_use]
    pub fn scan(ctx: &Context, dir: &Path, trust: Trust, state: Option<StateDir>) -> Self {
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
        let mut found = Vec::new();
        for bundle in bundles {
            match read_manifest(&bundle, &trust) {
                Ok(manifest) => found.push((manifest, bundle)),
                Err(message) => report(file_name(&bundle), message),
            }
        }
        let Resolution {
            accepted, rejected, ..
        } = resolve(found);
        for module in rejected {
            report(file_name(&module.tag), module.reason.to_string());
        }
        let entries = accepted.into_iter().map(|(manifest, bundle)| {
            info!(module = %manifest.id, version = %manifest.version, "found module, not loaded yet");
            Entry::new(manifest, bundle)
        });
        let entries = entries.collect();
        Self {
            registry: Registry::new(ctx.clone(), trust, state, entries, problems),
        }
    }

    /// Lets modules draw with the GPU that the shell uses. Without it, they get no canvases.
    pub fn set_renderer(&self, state: &RenderState) {
        self.registry.canvases.set_renderer(state);
    }

    /// The manifests of all usable modules, loaded or not.
    pub fn manifests(&self) -> impl Iterator<Item = &ModuleManifest> {
        self.registry.entries.iter().map(|entry| &entry.manifest)
    }

    /// The manifest entry of a panel.
    #[must_use]
    pub fn panel_info(&self, panel_id: &str) -> Option<&PanelInfo> {
        let mut panels = self.manifests().flat_map(|m| &m.contributes.panels);
        panels.find(|panel| panel.id == panel_id)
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

    /// Creates a panel, and loads its module if needed. Call it once for each panel.
    ///
    /// # Errors
    ///
    /// Returns [`HostError`] if there is no such panel, or if the module can't be loaded.
    pub fn create_panel(&self, panel_id: &str) -> Result<Panel, HostError> {
        let index = self.registry.entries.iter().position(|entry| {
            let mut panels = entry.manifest.contributes.panels.iter();
            panels.any(|panel| panel.id == panel_id)
        });
        let index = index.ok_or_else(|| HostError::UnknownPanel(panel_id.to_owned()))?;
        Ok(Panel::new(self.registry.activate(index)?, panel_id))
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

    /// The panels that should be shown because of commands, which modules can run too. Each request is
    /// returned once. Ask after every frame.
    #[must_use]
    pub fn take_panels_to_show(&self) -> Vec<String> {
        self.registry.take_panels_to_show()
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
    /// if that changed. A module that fails in response is listed as a problem. Call it after every frame,
    /// before [`Catalogue::take_panels_to_show`].
    pub fn deliver_changes(&self) {
        self.registry.deliver_changes();
    }

    /// Saves the state of all loaded modules. A failure is listed as a problem.
    pub fn save(&self) {
        self.registry.save();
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
