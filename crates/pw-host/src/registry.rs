use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf, absolute};
use std::rc::{Rc, Weak};

use egui::Context;
use pw_abi::commands::{
    AvailableCommands, CLOSE_PANEL, ClosePanel, SET_AVAILABLE, StandardCommand,
};
use pw_abi::message::{Answer, PanelState, Request, ServiceCall, ServiceRequest};
use pw_abi::status_line::{NewNotice, NoticeLevel};
use pw_abi::{Canvas, commands, decode, dialogs, encode, menus, status, status_line};
use pw_manifest::{Command, ModuleManifest, PanelInfo, PropertiesPage};
use pw_rules::{
    ContextMenus, DialogChoice, Dialogs, Drawing, Outcome, PanelStates, Provider, Refusal,
    Requests, Selected, StatusLine, one_line, over, properties_pages, read_drag, shell_services,
};
use tracing::{debug, warn};

use crate::canvas::Canvases;
use crate::drag::Drags;
use crate::host_api::Caller;
use crate::{HostError, Module, Problem, StateDir, Trust};

/// Longest reason of a module that is shown, in characters.
const MAX_REASON: usize = 500;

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
    /// Panels and pages that commands or modules want to be shown.
    to_show: RefCell<Vec<String>>,
    /// Panels that modules want to close.
    to_close: RefCell<Vec<String>>,
    /// Services that changed, and whose users don't know it yet.
    changed: RefCell<BTreeSet<String>>,
    selected: Selected,
    pub(crate) drags: Drags,
    /// Whether the user has clicked in the panel that is being drawn.
    pub(crate) was_clicked: Cell<bool>,
    pub(crate) context_menus: ContextMenus,
    pub(crate) canvases: Canvases,
    pub(crate) panel_states: PanelStates,
    requests: Requests,
    pub(crate) dialogs: Dialogs,
    pub(crate) status_line: StatusLine,
}

/// A usable module.
pub(crate) struct Entry {
    pub(crate) manifest: ModuleManifest,
    pub(crate) bundle: PathBuf,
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

    /// Whether it could not be loaded, or has failed since.
    pub(crate) fn has_failed(&self) -> bool {
        match &*self.slot.borrow() {
            Slot::Done(Ok(module)) => module.has_failed(),
            Slot::Done(Err(_)) => true,
            Slot::Idle | Slot::Loading => false,
        }
    }

    /// The manifest entry of a panel, which can be a copy.
    pub(crate) fn panel(&self, panel_id: &str) -> Option<&PanelInfo> {
        let mut panels = self.manifest.contributes.panels.iter();
        panels.find(|panel| panel.describes(panel_id))
    }

    /// Whether it has this page, with settings or with properties.
    pub(crate) fn has_page(&self, page_id: &str) -> bool {
        let contributes = &self.manifest.contributes;
        let settings = contributes.settings.iter().map(|page| &page.id);
        let mut pages = settings.chain(contributes.properties.iter().map(|page| &page.id));
        pages.any(|id| id == page_id)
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
            to_close: RefCell::default(),
            changed: RefCell::default(),
            selected: Selected::default(),
            drags: Drags::default(),
            was_clicked: Cell::new(false),
            context_menus: ContextMenus::default(),
            canvases: Canvases::default(),
            panel_states: PanelStates::default(),
            requests: Requests::default(),
            dialogs: Dialogs::default(),
            status_line: StatusLine::default(),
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

    pub(crate) fn take_panels_to_close(&self) -> Vec<String> {
        self.to_close.take()
    }

    /// A module that is to be loaded without being used, and that nothing has loaded yet.
    pub(crate) fn next_to_start(&self) -> Option<usize> {
        let is_next =
            |entry: &Entry| entry.manifest.start && matches!(*entry.slot.borrow(), Slot::Idle);
        self.entries.iter().position(is_next)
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
                if entry.manifest.start {
                    // Nothing else may ever call it, and it needs a call to get its host.
                    module.wake();
                }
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
        if let Some(kind) = &command.needs
            && !self.selected.has(kind)
        {
            return Err(HostError::NotSelected {
                command: command_id.to_owned(),
                kind: kind.clone(),
            });
        }
        Ok((index, command))
    }

    /// Runs a command, and asks the shell to show the panel that belongs to it.
    pub(crate) fn run_command(&self, command_id: &str) -> Result<(), HostError> {
        let (index, command) = self.runnable(command_id)?;
        let result = self.activate(index).and_then(|module| {
            // Otherwise the command could act on what was selected before.
            if command.needs.is_some() && self.selected.has_changed() {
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
            self.show_soon(panel_id.clone());
        }
        result
    }

    /// Has the shell show a panel after the frame.
    fn show_soon(&self, panel_id: String) {
        self.to_show.borrow_mut().push(panel_id);
        self.ctx.request_repaint();
    }

    /// The module that a panel belongs to, by index, and the entry in its manifest. The panel can be a copy.
    pub(crate) fn find_panel(&self, panel_id: &str) -> Option<(usize, &PanelInfo)> {
        let mut entries = self.entries.iter().enumerate();
        entries.find_map(|(index, entry)| Some((index, entry.panel(panel_id)?)))
    }

    /// The module that a page with settings or properties belongs to, by index.
    pub(crate) fn find_page(&self, page_id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.has_page(page_id))
    }

    /// Opens another copy of a panel of the calling module, and returns its ID. The error is a code from
    /// [`status`].
    pub(crate) fn open_panel(&self, caller: usize, id: &str) -> Result<String, i32> {
        let manifest = &self.entries[caller].manifest;
        let mut panels = manifest.contributes.panels.iter();
        let panel = panels.find(|panel| panel.many && panel.id == id);
        let panel = panel.ok_or(status::NOT_FOUND)?;
        let Some(copy) = self.panel_states.open(panel) else {
            warn!(module = %manifest.id, panel = id, "opened too many copies of a panel");
            return Err(status::INTERNAL);
        };
        self.show_soon(copy.clone());
        Ok(copy)
    }

    /// Whether the panel belongs to the calling module, and is open if it is a copy.
    fn is_own_panel(&self, caller: usize, panel_id: &str) -> bool {
        let panel = self.entries[caller].panel(panel_id);
        panel.is_some_and(|panel| !panel.many || self.panel_states.contains(panel_id))
    }

    /// Shows a panel or a page of the calling module. Returns a code from [`status`].
    pub(crate) fn show_panel(&self, caller: usize, panel_id: &str) -> i32 {
        if !self.is_own_panel(caller, panel_id) && !self.entries[caller].has_page(panel_id) {
            return status::NOT_FOUND;
        }
        self.show_soon(panel_id.to_owned());
        status::OK
    }

    /// Notes the title of a panel of the calling module, and whether it was modified. Returns a code from
    /// [`status`].
    pub(crate) fn set_panel(&self, caller: usize, state: &[u8]) -> i32 {
        let state: PanelState = match decode(state) {
            Ok(state) => state,
            Err(error) => {
                let id = &self.entries[caller].manifest.id;
                warn!(module = %id, "described a panel in a way that can't be read: {error}");
                return status::INTERNAL;
            }
        };
        let PanelState {
            panel_id,
            title,
            modified,
        } = state;
        if !self.is_own_panel(caller, &panel_id) {
            return status::NOT_FOUND;
        }
        if self.panel_states.set(&panel_id, &title, modified) {
            // The shell shows both on the tab.
            self.ctx.request_repaint();
        }
        status::OK
    }

    /// The panels with changes that are not saved. Those of a module that failed are lost, so they don't count.
    pub(crate) fn modified_panels(&self) -> Vec<String> {
        let mut modified = self.panel_states.modified();
        modified.retain(|panel_id| self.is_modified(panel_id));
        modified
    }

    /// Whether the panel is one of [`Registry::modified_panels`].
    pub(crate) fn is_modified(&self, panel_id: &str) -> bool {
        self.panel_states.is_modified(panel_id) && self.works(panel_id)
    }

    /// Whether the module of a panel is loaded and did not fail.
    fn works(&self, panel_id: &str) -> bool {
        let module = self.find_panel(panel_id);
        let module = module.and_then(|(index, _)| self.entries[index].loaded());
        module.is_some_and(|module| !module.has_failed())
    }

    /// Whether the panel had changes that are lost, because its module failed.
    pub(crate) fn has_lost_changes(&self, panel_id: &str) -> bool {
        self.panel_states.is_modified(panel_id) && !self.is_modified(panel_id)
    }

    /// Has the module save the changes in a panel. If it needs longer, the panel stays modified for now.
    pub(crate) fn save_panel(&self, panel_id: &str) -> Result<(), HostError> {
        let found = self.find_panel(panel_id);
        let (index, _) = found.ok_or_else(|| HostError::UnknownPanel(panel_id.to_owned()))?;
        let module = self.activate(index)?;
        let result = module.save_panel(panel_id);
        self.report_failure(&module, &result);
        result
    }

    /// Has the module that fits best open a file.
    pub(crate) fn open_file(&self, path: &Path) -> Result<(), HostError> {
        let refuse = |reason: &str| HostError::NotOpened {
            reason: one_line(reason, MAX_REASON),
        };
        // The module can have another idea of the current directory.
        let path = absolute(path).map_err(|error| refuse(&error.to_string()))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let entries = self.entries.iter().enumerate().rev();
        let fits = entries.filter_map(|(index, entry)| Some((entry.manifest.opens(&name)?, index)));
        // The last of several that are equal, which is the first one in the usual order.
        let best = fits.max_by_key(|(fit, _)| *fit);
        let (_, index) = best.ok_or(HostError::NoModuleForFile)?;
        let path = path.into_os_string().into_string();
        let path = path.map_err(|_| refuse("its path is not Unicode"))?;
        let module = self.activate(index)?;
        let result = module.open_file(path);
        match result {
            Ok(None) => Ok(()),
            Ok(Some(reason)) => Err(refuse(&reason)),
            Err(error) => {
                let result = Err(error);
                self.report_failure(&module, &result);
                result
            }
        }
    }

    /// Forgets a copy of a panel, and tells its module. That loads the module if needed, since its saved state
    /// can say something about the copy. Other panels stay as they are.
    pub(crate) fn close_panel(&self, panel_id: &str) {
        let Some((index, panel)) = self.find_panel(panel_id) else {
            return;
        };
        if !panel.many {
            return;
        }
        if let Ok(module) = self.activate(index) {
            self.tell(&module, |module| module.panel_closed(panel_id));
        }
        self.canvases.close(index, panel_id);
        self.panel_states.close(panel_id);
    }

    /// Tells all loaded modules that the shell closes.
    pub(crate) fn close(&self) {
        for entry in &self.entries {
            if let Some(module) = entry.loaded() {
                self.tell(&module, Module::closing);
            }
        }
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
        match self.selected.set(caller, selection) {
            Ok(true) => {
                // Its commands would be for something else now.
                self.context_menus.close();
                self.ctx.request_repaint();
            }
            Ok(false) => {}
            Err(reason) => {
                let id = &self.entries[caller].manifest.id;
                warn!(module = %id, "made a selection that is not possible: {reason}");
                return status::INTERNAL;
            }
        }
        status::OK
    }

    /// A canvas for the panel that is being drawn. The error is a code from [`status`].
    pub(crate) fn canvas(&self, caller: usize, id: u64, size: [u32; 2]) -> Result<Canvas, i32> {
        let panel_id = self.drags.drawing(caller).ok_or(status::NOT_FOUND)?;
        self.canvases.get(caller, &panel_id, id, size)
    }

    /// Starts to drag something from the panel that is being drawn. Returns a code from [`status`].
    pub(crate) fn start_drag(&self, caller: usize, drag: &[u8]) -> i32 {
        let drag = match read_drag(drag) {
            Ok(drag) => drag,
            Err(reason) => {
                let id = &self.entries[caller].manifest.id;
                warn!(module = %id, "started a drag that is not possible: {reason}");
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

    pub(crate) fn has_open_requests(&self) -> bool {
        self.requests.are_open()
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
                self.selected.module_failed(index);
                let reason = failure(&entry.manifest.id);
                self.requests.module_failed(index, &reason);
                let had_dialogs = self.dialogs.module_failed(index);
                let had_menu = self.context_menus.module_failed(index);
                if self.status_line.module_failed(index) || had_dialogs || had_menu {
                    self.ctx.request_repaint();
                }
            }
        }
        // Before the rest, since a module that was waiting for a thread can have something to tell others now.
        for entry in &self.entries {
            if let Some(module) = entry.loaded()
                && module.take_woken()
            {
                self.tell(&module, Module::woken);
            }
        }
        // What modules change in response is left for the next time, so that this always ends.
        let changed = self.changed.take();
        let selection_changed = self.selected.take_changed();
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
        for (provider, request) in self.requests.take_new() {
            self.send_request(provider, &request);
        }
        // Includes what was answered at once.
        for (caller, answer) in self.requests.take_answers() {
            if let Some(module) = self.entries[caller].loaded() {
                self.tell(&module, |module| module.answer(&answer));
            }
        }
    }

    /// Notes a dialog or a task, which the shell then shows. If that is not possible, the module gets an error.
    fn ask_shell(&self, caller: usize, request: &Request) {
        let id = &self.entries[caller].manifest.id;
        let result = match request.call.service.as_str() {
            dialogs::SERVICE => self.dialogs.open(caller, id, request),
            status_line::SERVICE => self.status_line.start(caller, id, request),
            service => Err(format!("{service} has no method that answers later")),
        };
        if let Err(reason) = result {
            let service = &request.call.service;
            warn!(module = %id, service, "asked the shell for something that is not possible: {reason}");
            self.requests.fail(request.id, reason);
        }
    }

    /// Answers a call to a service of the shell. The error is a code from [`status`].
    fn call_shell(&self, caller: usize, call: &ServiceCall) -> Result<Vec<u8>, i32> {
        let id = &self.entries[caller].manifest.id;
        let service = &call.service;
        if service == dialogs::SERVICE {
            warn!(module = %id, service, "called a service that only answers later");
            return Err(status::PROVIDER_FAILED);
        }
        if service == commands::SERVICE {
            return self.call_commands(caller, call).map(|()| Vec::new());
        }
        let refused = |refusal: Refusal| {
            let reason = refusal.reason;
            warn!(module = %id, service, "called the shell in a way that is not possible: {reason}");
            refusal.code
        };
        if service == menus::SERVICE {
            let drawing = self.drags.drawing(caller).map(|panel_id| Drawing {
                panel_id,
                was_clicked: self.was_clicked.get(),
            });
            let manifests = self.entries.iter().map(|entry| &entry.manifest);
            let menus = &self.context_menus;
            let result = menus.call(caller, call, drawing, &self.selected, manifests);
            if result.map_err(refused)? {
                self.ctx.request_repaint();
            }
            return Ok(Vec::new());
        }
        let result = self
            .status_line
            .call(caller, id, &call.method, &call.payload);
        match result {
            Ok(Outcome::Unchanged) => return Ok(Vec::new()),
            Ok(Outcome::Changed) => {}
            // It has the answer already if the user has cancelled the task.
            Ok(Outcome::Ended(task)) => self.requests.finish(over(task, false)),
            Err(refusal) => return Err(refused(refusal)),
        }
        self.ctx.request_repaint();
        Ok(Vec::new())
    }

    /// Notes which standard commands a panel can do, or that it is to be closed. The error is a code from [`status`].
    fn call_commands(&self, caller: usize, call: &ServiceCall) -> Result<(), i32> {
        let id = &self.entries[caller].manifest.id;
        if call.method == CLOSE_PANEL {
            let close = decode(&call.payload).map_err(|error| {
                warn!(module = %id, "asked to close a panel in a way that can't be read: {error}");
                status::PROVIDER_FAILED
            })?;
            let ClosePanel { panel_id } = close;
            if !self.is_own_panel(caller, &panel_id) {
                return Err(status::NOT_FOUND);
            }
            let mut to_close = self.to_close.borrow_mut();
            if !to_close.contains(&panel_id) {
                to_close.push(panel_id);
                self.ctx.request_repaint();
            }
            return Ok(());
        }
        if call.method != SET_AVAILABLE {
            warn!(module = %id, method = call.method, "called a method that {} does not have", call.service);
            return Err(status::PROVIDER_FAILED);
        }
        let available = decode(&call.payload).map_err(|error| {
            warn!(module = %id, "offered commands in a way that can't be read: {error}");
            status::PROVIDER_FAILED
        })?;
        let AvailableCommands { panel_id, commands } = available;
        if !self.is_own_panel(caller, &panel_id) {
            return Err(status::NOT_FOUND);
        }
        if self.panel_states.set_commands(&panel_id, &commands) {
            // The menus show it.
            self.ctx.request_repaint();
        }
        Ok(())
    }

    /// Whether a panel can do a standard command at the moment. One of a module that failed can do nothing.
    pub(crate) fn can_run_in_panel(&self, panel_id: &str, command: StandardCommand) -> bool {
        self.panel_states.can_run(panel_id, command) && self.works(panel_id)
    }

    /// Has a panel do a standard command, if it can.
    pub(crate) fn run_in_panel(
        &self,
        panel_id: &str,
        command: StandardCommand,
    ) -> Result<(), HostError> {
        if !self.can_run_in_panel(panel_id, command) {
            return Ok(());
        }
        let found = self.find_panel(panel_id);
        let (index, _) = found.ok_or_else(|| HostError::UnknownPanel(panel_id.to_owned()))?;
        let module = self.activate(index)?;
        let result = module.standard_command(panel_id, command);
        self.report_failure(&module, &result);
        result
    }

    pub(crate) fn has_selection(&self) -> bool {
        !self.selected.is_empty()
    }

    /// The pages with properties of what is selected.
    pub(crate) fn properties_pages(&self) -> Vec<&PropertiesPage> {
        let manifests = self.entries.iter().map(|entry| &entry.manifest);
        properties_pages(&self.selected, manifests)
    }

    /// Opens the menu for what is selected in a panel or page, since the user wants that. Returns whether there is one.
    pub(crate) fn open_context_menu(&self, panel_id: &str) -> bool {
        let module = self.find_panel(panel_id).map(|(index, _)| index);
        let Some(module) = module.or_else(|| self.find_page(panel_id)) else {
            return false;
        };
        let manifests = self.entries.iter().map(|entry| &entry.manifest);
        let menus = &self.context_menus;
        // An error means that nothing is selected there.
        let _ = menus.open(module, panel_id, &self.selected, manifests);
        menus.get().is_some()
    }

    /// Lists an error as a problem if the module does not work any more.
    fn report_failure(&self, module: &Module, result: &Result<(), HostError>) {
        if let Err(error) = result
            && module.has_failed()
        {
            self.report(module.name(), error);
        }
    }

    /// Shows a notification of the module that a panel belongs to.
    pub(crate) fn notify(&self, panel_id: &str, level: NoticeLevel, text: String) {
        let Some((index, _)) = self.find_panel(panel_id) else {
            return;
        };
        self.notify_from(&self.entries[index].manifest.id, level, text);
    }

    /// Shows a notification of the module with this ID. An empty one stands for the shell.
    pub(crate) fn notify_from(&self, module: &str, level: NoticeLevel, text: String) {
        let notified = self.status_line.notify(module, &NewNotice { level, text });
        if let Err(refusal) = notified {
            warn!(%module, "a notification was not shown: {}", refusal.reason);
        }
        self.ctx.request_repaint();
    }

    /// Tells a module that the user wants one of its tasks to stop. It hears that after the frame.
    pub(crate) fn cancel_task(&self, id: u64) {
        if let Some(answer) = self.status_line.cancel(id) {
            self.requests.finish(answer);
            self.ctx.request_repaint();
        }
    }

    /// Passes on what the user chose. The module gets it after the frame.
    pub(crate) fn answer_dialog(&self, id: u64, choice: DialogChoice) {
        if let Some(answer) = self.dialogs.answer(id, choice) {
            self.requests.finish(answer);
            self.ctx.request_repaint();
        }
    }

    fn send_request(&self, provider: usize, request: &Request) {
        let id = &self.entries[provider].manifest.id;
        let reason = match self.activate(provider) {
            Ok(module) if module.has_failed() => failure(id),
            Ok(module) => match module.request(request) {
                Ok(()) => return,
                Err(error) if module.has_failed() => {
                    self.report(id, error);
                    failure(id)
                }
                // For example a module that was built before it could answer later.
                Err(error) => error.to_string(),
            },
            Err(error) => error.to_string(),
        };
        self.requests.fail(request.id, reason);
    }

    /// Tells a module that was just loaded what is selected, if anything is.
    fn tell_selection(&self, index: usize, module: &Module) {
        if !self.selected.is_empty() {
            self.send_selection(index, module);
        }
    }

    /// Sends the selection to a module, unless it comes from there.
    fn send_selection(&self, index: usize, module: &Module) {
        let (selection, from) = self.selected.get();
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
        let (provider, call) = self.find_service(caller, request)?;
        let Provider::Module(provider) = provider else {
            return self.call_shell(caller, &call);
        };
        let result = self
            .activate(provider)
            .and_then(|module| module.service(&call));
        match result {
            Ok(response) => Ok(response),
            Err(HostError::Busy(_)) => Err(status::BUSY),
            Err(error) => {
                let entry = &self.entries[provider];
                if entry.loaded().is_some_and(|module| module.has_failed()) {
                    self.report(&entry.manifest.id, &error);
                } else {
                    // The service only refused this request.
                    let ServiceCall {
                        caller,
                        service,
                        method,
                        ..
                    } = call;
                    debug!(module = caller, service, method, "{error}");
                }
                Err(status::PROVIDER_FAILED)
            }
        }
    }

    /// Notes a request to a service that can answer later, and returns its ID. The error is a code from
    /// [`status`].
    pub(crate) fn request_service(&self, caller: usize, request: &[u8]) -> Result<u64, i32> {
        let (provider, call) = self.find_service(caller, request)?;
        let Some(id) = self.requests.add(caller, provider) else {
            let id = &self.entries[caller].manifest.id;
            warn!(module = %id, "made too many requests that were not answered yet");
            return Err(status::INTERNAL);
        };
        let request = Request { id, call };
        match provider {
            // At once, so that the module can already say how far a task is.
            Provider::Shell => self.ask_shell(caller, &request),
            Provider::Module(provider) => self.requests.pass_on(provider, request),
        }
        // The rest happens after a frame, and there may be none under way.
        self.ctx.request_repaint();
        Ok(id)
    }

    /// Notes the answer of a module to a request. Returns a code from [`status`].
    pub(crate) fn answer(&self, provider: usize, answer: &[u8]) -> i32 {
        let answer: Answer = match decode(answer) {
            Ok(answer) => answer,
            Err(error) => {
                let id = &self.entries[provider].manifest.id;
                warn!(module = %id, "gave an answer that can't be read: {error}");
                return status::INTERNAL;
            }
        };
        if !self.requests.answer(provider, answer) {
            // Perhaps the caller has failed.
            return status::NOT_FOUND;
        }
        self.ctx.request_repaint();
        status::OK
    }

    /// Reads a request, and finds out who provides the service. The error is a code from [`status`].
    fn find_service(&self, caller: usize, request: &[u8]) -> Result<(Provider, ServiceCall), i32> {
        let caller = &self.entries[caller].manifest;
        let request: ServiceRequest = decode(request).map_err(|error| {
            warn!(module = %caller.id, "sent a service request that can't be read: {error}");
            status::INTERNAL
        })?;
        let call = request.from_module(&caller.id);
        let service = &call.service;
        // Only then is it certain that there is a provider, in a version that fits.
        if !caller.requires.iter().any(|r| r.service == *service) {
            warn!(module = %caller.id, service, "called a service that its manifest does not require");
            return Err(status::NOT_FOUND);
        }
        if shell_services().iter().any(|own| own.service == *service) {
            return Ok((Provider::Shell, call));
        }
        let provider = self.entries.iter().position(|entry| {
            let mut provides = entry.manifest.provides.iter();
            provides.any(|provided| provided.service == *service)
        });
        let provider = provider.ok_or(status::NOT_FOUND)?;
        Ok((Provider::Module(provider), call))
    }
}

/// What callers hear if a module failed before it could answer.
fn failure(module_id: &str) -> String {
    format!("the module {module_id} has failed")
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod registry_tests;
