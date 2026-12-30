use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use egui::Context;
use modshell_abi::message::{DragStart, Selection, ServiceRequest};
use modshell_abi::{Canvas, decode, encode, status};
use modshell_manifest::{Command, ModuleManifest};
use tracing::{debug, warn};

use crate::canvas::Canvases;
use crate::drag::Drags;
use crate::host_api::Caller;
use crate::{HostError, Module, Problem, StateDir, Trust};

/// Largest selection, in bytes, since it is copied to every loaded module. Also the limit for a drag.
const MAX_SELECTION_SIZE: usize = 1024 * 1024;

/// The modules and what goes on between them.
///
/// Modules call into it while the shell is calling them. So nothing here stays borrowed while a module
/// is called or something is logged.
pub(crate) struct Registry {
    pub(crate) id: u64,
    pub(crate) ctx: Context,
    pub(crate) trust: Trust,
    pub(crate) state: Option<StateDir>,
    pub(crate) entries: Vec<Entry>,
    problems: RefCell<Vec<Problem>>,
    /// Panels that commands want to be shown.
    to_show: RefCell<Vec<String>>,
    /// Services that changed, and whose users don't know it yet.
    changed: RefCell<BTreeSet<String>>,
    /// What is selected, and the index of the module that said so last.
    selection: RefCell<(Selection, Option<usize>)>,
    /// Whether the modules don't know the selection yet.
    selection_changed: Cell<bool>,
    pub(crate) drags: Drags,
    pub(crate) canvases: Canvases,
}

/// A usable module.
pub(crate) struct Entry {
    pub(crate) manifest: ModuleManifest,
    bundle: PathBuf,
    slot: RefCell<Slot>,
    /// Whether the saved state may be replaced. Not if it could be neither used nor moved away.
    may_save: Cell<bool>,
    /// Whether the users of its services were told that it failed.
    failure_told: Cell<bool>,
}

#[derive(Clone)]
enum Slot {
    /// Nothing has needed the module yet.
    Idle,
    Loading,
    /// A failure is final, like that of a panel.
    Done(Result<Module, HostError>),
}

impl Entry {
    pub(crate) fn new(manifest: ModuleManifest, bundle: PathBuf) -> Self {
        Self {
            manifest,
            bundle,
            slot: RefCell::new(Slot::Idle),
            may_save: Cell::new(true),
            failure_told: Cell::new(false),
        }
    }

    pub(crate) fn loaded(&self) -> Option<Module> {
        match &*self.slot.borrow() {
            Slot::Done(Ok(module)) => Some(module.clone()),
            _ => None,
        }
    }

    /// Name of the file with the module's state. The prefix avoids names that Windows reserves.
    fn state_file(&self) -> String {
        format!("module-{}.state", self.manifest.id)
    }
}

thread_local! {
    /// The registries of this thread, by ID. Modules outlive them, so they only get the ID.
    static REGISTRIES: RefCell<HashMap<u64, Weak<Registry>>> = RefCell::default();
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

/// Looks up the registry of a calling module.
pub(crate) fn find(id: u64) -> Option<Rc<Registry>> {
    REGISTRIES.with(|registries| registries.borrow().get(&id)?.upgrade())
}

impl Drop for Registry {
    fn drop(&mut self) {
        // Fails when the thread is ending, and then the map goes too.
        let _ = REGISTRIES.try_with(|registries| registries.borrow_mut().remove(&self.id));
    }
}

impl Registry {
    pub(crate) fn new(
        ctx: Context,
        trust: Trust,
        state: Option<StateDir>,
        entries: Vec<Entry>,
        problems: Vec<Problem>,
    ) -> Rc<Self> {
        let id = NEXT_ID.with(|next| next.replace(next.get() + 1));
        let registry = Rc::new(Self {
            id,
            ctx,
            trust,
            state,
            entries,
            problems: RefCell::new(problems),
            to_show: RefCell::default(),
            changed: RefCell::default(),
            selection: RefCell::default(),
            selection_changed: Cell::new(false),
            drags: Drags::default(),
            canvases: Canvases::default(),
        });
        REGISTRIES.with(|registries| {
            registries.borrow_mut().insert(id, Rc::downgrade(&registry));
        });
        registry
    }

    pub(crate) fn problems(&self) -> Vec<Problem> {
        self.problems.borrow().clone()
    }

    pub(crate) fn report(&self, source: &str, message: impl ToString) {
        let problem = Problem {
            source: source.to_owned(),
            message: message.to_string(),
        };
        // The same call can fail many times.
        if self.problems.borrow().contains(&problem) {
            return;
        }
        self.problems.borrow_mut().push(problem.clone());
        warn!("{problem}");
    }

    pub(crate) fn take_panels_to_show(&self) -> Vec<String> {
        self.to_show.take()
    }

    /// The module, loaded now if this is the first use.
    pub(crate) fn activate(&self, index: usize) -> Result<Module, HostError> {
        let entry = &self.entries[index];
        let id = &entry.manifest.id;
        let slot = entry.slot.borrow().clone();
        match slot {
            Slot::Done(module) => return module,
            Slot::Loading => return Err(HostError::Busy(id.clone())),
            Slot::Idle => {}
        }
        entry.slot.replace(Slot::Loading);
        let caller = Caller {
            registry: self.id,
            module: index,
        };
        let module = Module::load_bundle(&entry.bundle, id, &self.trust, &self.ctx, caller);
        match &module {
            Ok(module) => {
                self.restore(entry, module);
                self.tell_selection(index, module);
            }
            Err(error) => self.report(id, error),
        }
        entry.slot.replace(Slot::Done(module.clone()));
        module
    }

    /// Gives the module the state it had when it was saved last. State that it can't use is moved
    /// away: it could make the module fail each time, and saving must not replace it.
    fn restore(&self, entry: &Entry, module: &Module) {
        let Some(state) = &self.state else {
            return;
        };
        let id = &entry.manifest.id;
        let file = entry.state_file();
        let result = match state.read(&file) {
            Ok(None) => return,
            Ok(Some(saved)) => module.restore_state(&saved).map_err(|e| e.to_string()),
            Err(error) => Err(error.to_string()),
        };
        let Err(error) = result else {
            return;
        };
        let kept = match state.set_aside(&file) {
            Ok(path) => format!("It is kept in {}.", path.display()),
            Err(error) => {
                entry.may_save.set(false);
                format!("Nothing will be saved, since it can't be moved away: {error}")
            }
        };
        self.report(
            id,
            format!("its saved state can't be used: {error}. {kept}"),
        );
    }

    /// Saves the state of each loaded module. One that failed keeps the state it saved before.
    pub(crate) fn save(&self) {
        let Some(state) = &self.state else {
            return;
        };
        for entry in &self.entries {
            let Some(module) = entry.loaded() else {
                continue;
            };
            if module.has_failed() || !entry.may_save.get() {
                continue;
            }
            let result = module.save_state().map_err(|error| error.to_string());
            let result = result.and_then(|saved| {
                // Empty means that the module has nothing to save.
                if saved.is_empty() {
                    return Ok(());
                }
                let written = state.write(&entry.state_file(), &saved);
                written.map_err(|error| error.to_string())
            });
            if let Err(error) = result {
                let message = format!("its state could not be saved: {error}");
                self.report(&entry.manifest.id, message);
            }
        }
    }

    /// A command, with the index of its module. An error if there is none, or if what it needs is not
    /// selected.
    pub(crate) fn runnable(&self, command_id: &str) -> Result<(usize, &Command), HostError> {
        let found = self.entries.iter().enumerate().find_map(|(index, entry)| {
            let mut commands = entry.manifest.contributes.commands.iter();
            Some((index, commands.find(|command| command.id == command_id)?))
        });
        let (index, command) =
            found.ok_or_else(|| HostError::UnknownCommand(command_id.to_owned()))?;
        if let Some(kind) = &command.needs {
            let selection = self.selection.borrow();
            if !selection.0.items.iter().any(|item| item.kind == *kind) {
                return Err(HostError::NotSelected {
                    command: command_id.to_owned(),
                    kind: kind.clone(),
                });
            }
        }
        Ok((index, command))
    }

    /// Runs a command, and asks the shell to show the panel that belongs to it.
    pub(crate) fn run_command(&self, command_id: &str) -> Result<(), HostError> {
        let (index, command) = self.runnable(command_id)?;
        let result = self.activate(index).and_then(|module| {
            // Otherwise the command could act on what was selected before.
            if command.needs.is_some() && self.selection_changed.get() {
                self.send_selection(index, &module);
            }
            module.command(command_id)
        });
        match &result {
            // The caller made a mistake. The module goes on.
            Err(HostError::Busy(_)) => return result,
            Err(error @ HostError::Call { module, .. }) => self.report(module, error),
            _ => {}
        }
        // Also after a failure, since the panel then says why.
        if let Some(panel_id) = &command.panel {
            self.to_show.borrow_mut().push(panel_id.clone());
            self.ctx.request_repaint();
        }
        result
    }

    /// Notes that a service of the calling module changed. Returns a code from [`status`].
    pub(crate) fn service_changed(&self, caller: usize, service: &str) -> i32 {
        let caller = &self.entries[caller].manifest;
        if !caller.provides.iter().any(|p| p.service == service) {
            warn!(module = %caller.id, service, "reported a change of a service that it does not provide");
            return status::NOT_FOUND;
        }
        self.changed.borrow_mut().insert(service.to_owned());
        // The change is passed on at the end of a frame, and there may be none under way.
        self.ctx.request_repaint();
        status::OK
    }

    /// Replaces the selection. Returns a code from [`status`].
    pub(crate) fn set_selection(&self, caller: usize, selection: &[u8]) -> i32 {
        let id = &self.entries[caller].manifest.id;
        if selection.len() > MAX_SELECTION_SIZE {
            warn!(module = %id, size = selection.len(), "made a selection that is too large");
            return status::INTERNAL;
        }
        let selection: Selection = match decode(selection) {
            Ok(selection) => selection,
            Err(error) => {
                warn!(module = %id, "made a selection that can't be read: {error}");
                return status::INTERNAL;
            }
        };
        {
            let mut current = self.selection.borrow_mut();
            let is_own = current.1 == Some(caller);
            // Modules may say in every frame what is selected in them, or that nothing is.
            if (is_own && current.0 == selection) || (!is_own && selection.items.is_empty()) {
                return status::OK;
            }
            *current = (selection, Some(caller));
        }
        self.selection_changed.set(true);
        self.ctx.request_repaint();
        status::OK
    }

    /// A canvas for the panel that is being drawn. The error is a code from [`status`].
    pub(crate) fn canvas(&self, caller: usize, id: u64, size: [u32; 2]) -> Result<Canvas, i32> {
        let panel_id = self.drags.drawing(caller).ok_or(status::NOT_FOUND)?;
        self.canvases.get(caller, &panel_id, id, size)
    }

    /// Starts to drag something from the panel that is being drawn. Returns a code from [`status`].
    pub(crate) fn start_drag(&self, caller: usize, drag: &[u8]) -> i32 {
        let id = &self.entries[caller].manifest.id;
        if drag.len() > MAX_SELECTION_SIZE {
            warn!(module = %id, size = drag.len(), "started a drag that is too large");
            return status::INTERNAL;
        }
        let drag: DragStart = match decode(drag) {
            Ok(drag) => drag,
            Err(error) => {
                warn!(module = %id, "started a drag that can't be read: {error}");
                return status::INTERNAL;
            }
        };
        let code = self.drags.start(caller, drag);
        self.ctx.request_repaint();
        code
    }

    /// Moves a drag on after all panels were shown, and tells the module that started it when it ends.
    pub(crate) fn show_drag(&self) {
        let Some(ended) = self.drags.advance(&self.ctx) else {
            return;
        };
        // Nobody is told about files from the desktop.
        let module = ended.module.and_then(|index| self.entries[index].loaded());
        if let Some(module) = module {
            self.tell(&module, |module| module.drag_ended(ended.accepted));
        }
    }

    /// Tells the loaded modules what has changed: services that they use, and the selection. Not while a
    /// module runs.
    pub(crate) fn deliver_changes(&self) {
        for (index, entry) in self.entries.iter().enumerate() {
            let has_failed = entry.loaded().is_some_and(|module| module.has_failed());
            if has_failed && !entry.failure_told.replace(true) {
                let services = entry.manifest.provides.iter();
                let services = services.map(|provided| provided.service.clone());
                self.changed.borrow_mut().extend(services);
                let mut selection = self.selection.borrow_mut();
                if selection.1 == Some(index) && !selection.0.items.is_empty() {
                    selection.0.items.clear();
                    self.selection_changed.set(true);
                }
            }
        }
        // What modules change in response is left for the next time, so that this always ends.
        let changed = self.changed.take();
        let selection_changed = self.selection_changed.take();
        for service in &changed {
            for entry in &self.entries {
                let mut requires = entry.manifest.requires.iter();
                if requires.any(|required| required.service == *service)
                    && let Some(module) = entry.loaded()
                {
                    self.tell(&module, |module| module.service_changed(service));
                }
            }
        }
        if selection_changed {
            for (index, entry) in self.entries.iter().enumerate() {
                if let Some(module) = entry.loaded() {
                    self.send_selection(index, &module);
                }
            }
        }
    }

    /// Tells a module that was just loaded what is selected, if anything is.
    fn tell_selection(&self, index: usize, module: &Module) {
        if !self.selection.borrow().0.items.is_empty() {
            self.send_selection(index, module);
        }
    }

    /// Sends the selection to a module, unless it comes from there.
    fn send_selection(&self, index: usize, module: &Module) {
        let (selection, from) = self.selection.borrow().clone();
        if from == Some(index) {
            return;
        }
        match encode(&selection) {
            Ok(selection) => self.tell(module, |module| module.selection_changed(&selection)),
            Err(error) => warn!("the selection can't be passed on: {error}"),
        }
    }

    /// Sends a module something that it needs no answer to.
    fn tell(&self, module: &Module, send: impl FnOnce(&Module) -> Result<(), HostError>) {
        if module.has_failed() {
            return;
        }
        if let Err(error) = send(module) {
            if module.has_failed() {
                self.report(module.name(), error);
            } else {
                // Modules built before such a message existed don't know it.
                debug!(
                    module = module.name(),
                    "was not told about a change: {error}"
                );
            }
        }
    }

    /// Passes a request from one module to the one that provides the service. The error is a code from
    /// [`status`].
    pub(crate) fn call_service(&self, caller: usize, request: &[u8]) -> Result<Vec<u8>, i32> {
        let caller = &self.entries[caller].manifest;
        let header: ServiceRequest = decode(request).map_err(|error| {
            warn!(module = %caller.id, "sent a service request that can't be read: {error}");
            status::INTERNAL
        })?;
        let service = &header.service;
        // Only then is it certain that there is a provider, in a version that fits.
        if !caller.requires.iter().any(|r| r.service == *service) {
            warn!(module = %caller.id, service, "called a service that its manifest does not require");
            return Err(status::NOT_FOUND);
        }
        let provider = self.entries.iter().position(|entry| {
            let mut provides = entry.manifest.provides.iter();
            provides.any(|provided| provided.service == *service)
        });
        let provider = provider.ok_or(status::NOT_FOUND)?;
        let result = self
            .activate(provider)
            .and_then(|module| module.service(request));
        match result {
            Ok(response) => Ok(response),
            Err(HostError::Busy(_)) => Err(status::BUSY),
            Err(error) => {
                let entry = &self.entries[provider];
                if entry.loaded().is_some_and(|module| module.has_failed()) {
                    self.report(&entry.manifest.id, &error);
                } else {
                    // The service only refused this request.
                    debug!(module = %caller.id, service, method = header.method, "{error}");
                }
                Err(status::PROVIDER_FAILED)
            }
        }
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod registry_tests;
