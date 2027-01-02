//! Helpers for tests that load real modules without a window.
#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "only tests use this crate, and a failure should fail them"
)]

use std::collections::HashMap;
use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use egui::mutex::RwLock;
use egui::{
    DroppedFile, DroppedFileHandle, Event, FullOutput, HoveredFile, Key, Modifiers,
    MouseWheelSource, MouseWheelUnit, OutputCommand, PointerButton, Pos2, Shape, TouchPhase, vec2,
};
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use egui_wgpu::{RenderState, Renderer, RendererOptions, wgpu};
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
use pollster::block_on;
use rustbridge_bundle::{BundleBuilder, Manifest, Platform};
#[cfg(unix)]
use rustix::process::{Resource, getrlimit, setrlimit};
use tempfile::TempDir;

/// A module library that only one test uses.
///
/// The system loads a file only once per process, so tests can't share one.
#[derive(Debug)]
pub struct ModuleLibrary {
    path: PathBuf,
    _dir: TempDir,
}

impl ModuleLibrary {
    /// Builds the module in `modules/<name>` if needed, and copies its library. Modules are in other workspaces than the
    /// tests, with target directories of their own, so cargo can run inside cargo.
    ///
    /// # Panics
    ///
    /// If the module can't be built or copied.
    #[must_use]
    pub fn build(name: &str) -> Self {
        Self::build_with(name, "target", &[])
    }

    /// Like [`ModuleLibrary::build`], for the module `crashy`, but with egui 0.35.
    ///
    /// # Panics
    ///
    /// If the module can't be built or copied.
    #[must_use]
    pub fn build_crashy_on_egui_035() -> Self {
        let features = ["--no-default-features", "--features=egui-035"];
        // In a place of its own, since other tests may copy the usual library at the same time.
        Self::build_with("crashy", "target/egui-035", &features)
    }

    fn build_with(name: &str, target: &str, features: &[&str]) -> Self {
        #[cfg(unix)]
        allow_many_files();
        let module = modules().join(name);
        // Seen from the module, since that is where cargo runs.
        let target = workspace(&module).join(target);
        let file = format!("{DLL_PREFIX}{name}{DLL_SUFFIX}");
        let built = target.join("debug").join(&file);
        build_once(&built, || {
            // Debug information is most of a library, and each test would bundle, check and unpack it.
            let strip = r#"profile.dev.strip="debuginfo""#;
            let status = Command::new(env!("CARGO"))
                .args(["build", "--quiet", "--locked", "--config", strip])
                .arg("--target-dir")
                .arg(&target)
                .args(features)
                .current_dir(&module)
                .status()
                .expect("cargo should run");
            assert!(status.success(), "the module {name} should build");
        });
        let dir = TempDir::new().unwrap();
        let path = dir.path().join(&file);
        fs::copy(built, &path).unwrap();
        Self { path, _dir: dir }
    }

    /// The copied library. Deleted with `self`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Calls `build` if this process has not built the library yet. Cargo would find out that there is nothing to do, but most
/// modules share a target directory, so the tests would wait for each other.
fn build_once(library: &Path, build: impl FnOnce()) {
    static BUILT: Mutex<Option<HashMap<PathBuf, Arc<OnceLock<()>>>>> = Mutex::new(None);
    let built = {
        let mut all = BUILT.lock().unwrap();
        let all = all.get_or_insert_default();
        Arc::clone(all.entry(library.to_owned()).or_default())
    };
    // Others that need the same library wait here. If it can't be built, the next one tries again.
    built.get_or_init(build);
}

/// Raises the limit on open files, which is only 256 in a macOS terminal. Each instance of a module has 4
/// open until the process exits, and all tests of a crate share one process.
#[cfg(unix)]
fn allow_many_files() {
    const ENOUGH: u64 = 4096;
    let mut limit = getrlimit(Resource::Nofile);
    let wanted = limit.maximum.map_or(ENOUGH, |maximum| maximum.min(ENOUGH));
    // No limit is `None`.
    if limit.current.is_some_and(|current| current < wanted) {
        limit.current = Some(wanted);
        setrlimit(Resource::Nofile, limit).expect("the limit on open files should be raised");
    }
}

/// A modules directory that only one test uses.
#[derive(Debug)]
pub struct ModulesDir {
    dir: TempDir,
}

impl ModulesDir {
    /// An empty directory.
    ///
    /// # Panics
    ///
    /// If it can't be created.
    #[must_use]
    pub fn new() -> Self {
        let dir = TempDir::new().unwrap();
        Self { dir }
    }

    /// Adds the bundle `<name>.rbp` of the module in `modules/<name>`, which is built if needed.
    ///
    /// # Panics
    ///
    /// If the module can't be built or bundled.
    #[must_use]
    pub fn with_module(self, name: &str) -> Self {
        let library = ModuleLibrary::build(name);
        let module = modules().join(name);
        let manifest = fs::read_to_string(module.join("module.json")).unwrap();
        let mut builder = bundle_builder(name, &manifest, library.path());
        for document in documents(&module.join("docs")) {
            let file = document.file_name().unwrap().to_str().unwrap();
            builder = builder.add_schema_file(&document, file).unwrap();
        }
        builder.write(self.bundle(name)).unwrap();
        self
    }

    /// Adds the bundle `<name>.rbp` with the library of the module in `modules/<module>`, but with
    /// another manifest. The bundles of one module are separate instances of it.
    ///
    /// # Panics
    ///
    /// If the module can't be built or bundled.
    #[must_use]
    pub fn with_module_as(self, name: &str, module: &str, manifest: &str) -> Self {
        let library = ModuleLibrary::build(module);
        self.with_bundle(name, manifest, library.path())
    }

    /// Adds a bundle whose library is not one, so that loading it fails.
    ///
    /// # Panics
    ///
    /// If it can't be bundled.
    #[must_use]
    pub fn with_broken_library(self, name: &str, manifest: &str) -> Self {
        let library = self.dir.path().join("not-a-library");
        fs::write(&library, "not a library").unwrap();
        self.with_bundle(name, manifest, &library)
    }

    /// Adds the bundle `<name>.rbp` with this manifest and library.
    ///
    /// # Panics
    ///
    /// If it can't be bundled.
    #[must_use]
    pub fn with_bundle(self, name: &str, manifest: &str, library: &Path) -> Self {
        bundle_builder(name, manifest, library)
            .write(self.bundle(name))
            .unwrap();
        self
    }

    /// The path of a bundle in the directory.
    #[must_use]
    pub fn bundle(&self, name: &str) -> PathBuf {
        self.path().join(format!("{name}.rbp"))
    }

    /// The directory. Deleted with `self`.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
}

impl Default for ModulesDir {
    fn default() -> Self {
        Self::new()
    }
}

/// A bundle for this system, with `manifest` as its `module.json`.
///
/// # Panics
///
/// If the library can't be read, or this system is not one that bundles support.
#[must_use]
pub fn bundle_builder(name: &str, manifest: &str, library: &Path) -> BundleBuilder {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("module.json");
    fs::write(&file, manifest).unwrap();
    let platform = Platform::current().expect("bundles should support this system");
    BundleBuilder::new(Manifest::new(name, "0.1.0"))
        .add_library(platform, library)
        .unwrap()
        .add_schema_file(&file, "module.json")
        .unwrap()
}

/// The texts for the user in a directory, which does not have to be there.
fn documents(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten();
    entries.map(|entry| entry.unwrap().path()).collect()
}

fn modules() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modules")
}

/// The directory of the workspace that a module belongs to: its own, or the one that most modules share.
fn workspace(module: &Path) -> PathBuf {
    let manifest = fs::read_to_string(module.join("Cargo.toml")).unwrap();
    if manifest.lines().any(|line| line.trim() == "[workspace]") {
        module.to_owned()
    } else {
        modules()
    }
}

/// A press or release of the primary button.
#[must_use]
pub fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// A press or release of the button that opens menus.
#[must_use]
pub fn secondary_button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The events of a click, one for each frame. egui finds the widget under the pointer from the frame
/// before, so the pointer moves there first.
#[must_use]
pub fn click(pos: Pos2) -> [Event; 4] {
    [
        Event::PointerMoved(pos),
        Event::PointerMoved(pos),
        button(pos, true),
        button(pos, false),
    ]
}

/// A press or release of a key.
#[must_use]
pub fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

/// Vertical scrolling. Negative moves further down in the content.
#[must_use]
pub fn wheel(points: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, points),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    }
}

/// The text put on the clipboard in this frame.
#[must_use]
pub fn copied(output: &FullOutput) -> Option<String> {
    let commands = &output.platform_output.commands;
    commands.iter().find_map(|command| match command {
        OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}

/// The meshes painted in this frame, which is how the output of modules is painted.
#[must_use]
pub fn meshes(output: &FullOutput) -> Vec<Shape> {
    let shapes = output.shapes.iter().map(|clipped| &clipped.shape);
    shapes
        .filter(|shape| matches!(shape, Shape::Mesh(_)))
        .cloned()
        .collect()
}

#[derive(Debug)]
struct TestFile(PathBuf);

impl DroppedFile for TestFile {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(&self.0).map_err(|error| error.to_string())
    }
}

/// What canvases work with on this system.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const GPU_BACKENDS: wgpu::Backends = wgpu::Backends::METAL.union(wgpu::Backends::VULKAN);
#[cfg(windows)]
const GPU_BACKENDS: wgpu::Backends = wgpu::Backends::DX12;

/// What the shell has when it draws with wgpu, but without a window. Every Mac has a GPU. On Linux, Mesa's
/// llvmpipe is enough, which draws with the processor.
///
/// Each call opens a device of its own, but they share one instance, as in the shell. With several, Vulkan's loader
/// sometimes crashed: it can unload a driver for one instance while another thread uses a second one. On Windows, a
/// second one would turn on Direct3D's debug layer again, which removes the devices that are there.
///
/// # Panics
///
/// If there is nothing to draw with.
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[must_use]
pub fn gpu() -> RenderState {
    use std::sync::OnceLock;

    static SHARED: OnceLock<(wgpu::Instance, wgpu::Adapter)> = OnceLock::new();
    let shared = SHARED.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: GPU_BACKENDS,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()));
        let adapter = adapter.expect("this test needs a driver for Metal, Vulkan or Direct3D 12");
        (instance, adapter)
    });
    let (instance, adapter) = shared.clone();
    let (device, queue) =
        block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let target_format = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = Renderer::new(&device, target_format, RendererOptions::default());
    RenderState {
        adapter,
        available_adapters: Vec::new(),
        instance,
        device,
        queue,
        target_format,
        renderer: Arc::new(RwLock::new(renderer)),
    }
}

/// A file that the user holds over the window.
#[must_use]
pub fn hovered_file(path: &Path) -> HoveredFile {
    HoveredFile {
        path: Some(path.to_owned()),
        ..HoveredFile::default()
    }
}

/// A file that the user drops on the window.
#[must_use]
pub fn dropped_file(path: &Path) -> DroppedFileHandle {
    Arc::new(TestFile(path.to_owned()))
}
