//! The panework shell: a window with docked panels, all of which come from modules.
//!
//! The modules are bundles in a directory. Their manifests say what the menus and panels are.
#![forbid(unsafe_code)]

mod about;
mod appearance;
mod area;
mod away;
mod command_search;
mod context_menu;
mod dialogs;
mod documentation;
mod file_dialog;
mod files;
mod fonts;
mod layout;
mod layouts;
mod layouts_window;
mod main_window;
mod menu;
mod modules;
mod notices;
mod options;
mod pointer;
mod program;
mod properties;
mod question;
mod shell;
mod shortcuts;
mod shortcuts_window;
mod standard;
mod status_bar;
mod strip;
#[cfg(target_os = "linux")]
mod system_theme;
mod text_command;

use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context as _, Result, anyhow, bail};
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup};
use eframe::wgpu::Backends;
use eframe::{NativeOptions, Renderer};
use egui::ViewportBuilder;
use pw_host::{Catalogue, StateDir, Trust};
use tracing::Level;

use crate::program::Program;
use crate::shell::Shell;
#[cfg(target_os = "linux")]
use crate::system_theme::SystemTheme;

const USAGE: &str = "usage: pw-shell [--trusted-key <public key file>] [--state <directory>]
                [--renderer wgpu|opengl] [--program <file>] [<modules directory>]

Without a trusted key, the signatures of modules are not checked. Without a directory, the modules are
taken from the directory `modules` beside the program. The layout and the modules' data are kept in the
state directory, which is by default the usual place for the user's application data.

The program's name and icon come from the file given with --program, or else from `program.json` beside the
program, if that is there.

The window is drawn with wgpu by default. Modules can only draw with the GPU if it is, and on macOS, on
Windows with Direct3D 12, or on Linux with Vulkan 1.3.";

fn main() -> Result<()> {
    tracing_subscriber::fmt().with_max_level(Level::INFO).init();
    let args = Args::parse(env::args_os().skip(1))?;
    let (modules, trust) = (args.modules()?, args.trust()?);
    let program = args.program()?;
    let state = StateDir::new(args.state(&program.id)?);
    let viewport = ViewportBuilder::default()
        .with_title(&program.name)
        .with_app_id(&program.id);
    let mut viewport = shell::window_size(&state).apply(viewport);
    if let Some(icon) = &program.icon {
        viewport = viewport.with_icon(Arc::clone(icon));
    }
    let choices = shell::module_choices(&state, &program);
    let app_name = program.id.clone();
    let options = NativeOptions {
        viewport,
        // It needs eframe's `system_fonts` feature, which is off.
        system_font_fallback: false,
        renderer: args.renderer.unwrap_or(Renderer::Wgpu),
        wgpu_options: wgpu_options(Backends::from_env()),
        ..NativeOptions::default()
    };
    eframe::run_native(
        &app_name,
        options,
        Box::new(move |cc| {
            let state = Some(state);
            let catalogue =
                Catalogue::scan_chosen(&cc.egui_ctx, &modules, trust, state.clone(), &choices);
            if let Some(gpu) = &cc.wgpu_render_state {
                catalogue.set_renderer(gpu);
            }
            let shell = Shell::new(&cc.egui_ctx, catalogue, state, program);
            #[cfg(target_os = "linux")]
            let shell = shell.follow_system_theme(SystemTheme::follow(&cc.egui_ctx));
            Ok(Box::new(shell))
        }),
    )
    // Not `?`: eframe's error is not `Send`, which anyhow requires.
    .map_err(|error| anyhow!("could not run the shell window: {error}"))
}

/// How wgpu is set up. `chosen` comes from the environment variable `WGPU_BACKEND`.
///
/// On Windows, wgpu could also choose Vulkan, but modules can only draw with Direct3D 12 there.
fn wgpu_options(chosen: Option<Backends>) -> WgpuConfiguration {
    let mut options = WgpuConfiguration::default();
    if cfg!(windows)
        && chosen.is_none()
        && let WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup
    {
        setup.instance_descriptor.backends = Backends::DX12;
    }
    options
}

/// What was given on the command line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    /// `None` stands for the directory `modules` beside the program.
    modules: Option<PathBuf>,
    trusted_key: Option<PathBuf>,
    /// `None` stands for the usual place on this system.
    state: Option<PathBuf>,
    renderer: Option<Renderer>,
    /// `None` stands for the file beside the program, if there is one.
    program: Option<PathBuf>,
}

impl Args {
    fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut parsed = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--trusted-key" && parsed.trusted_key.is_none() {
                parsed.trusted_key = Some(args.next().context(USAGE)?.into());
            } else if arg == "--state" && parsed.state.is_none() {
                parsed.state = Some(args.next().context(USAGE)?.into());
            } else if arg == "--program" && parsed.program.is_none() {
                parsed.program = Some(args.next().context(USAGE)?.into());
            } else if arg == "--renderer" && parsed.renderer.is_none() {
                parsed.renderer = Some(match args.next().context(USAGE)?.to_str() {
                    Some("wgpu") => Renderer::Wgpu,
                    Some("opengl") => Renderer::Glow,
                    _ => bail!("{USAGE}"),
                });
            } else if !arg.to_string_lossy().starts_with('-') && parsed.modules.is_none() {
                parsed.modules = Some(arg.into());
            } else {
                bail!("{USAGE}");
            }
        }
        Ok(parsed)
    }

    fn modules(&self) -> Result<PathBuf> {
        if let Some(modules) = &self.modules {
            return Ok(modules.clone());
        }
        let program = env::current_exe().context("could not find the program's directory")?;
        Ok(program.with_file_name("modules"))
    }

    fn program(&self) -> Result<Program> {
        if let Some(path) = &self.program {
            return Program::read(path);
        }
        let program = env::current_exe().context("could not find the program's directory")?;
        let path = program.with_file_name(program::FILE);
        if path.exists() {
            Program::read(&path)
        } else {
            Ok(Program::default())
        }
    }

    /// `program_id` names the usual place, so that programs built on the shell don't share their data.
    fn state(&self, program_id: &str) -> Result<PathBuf> {
        let state = self.state.clone().or_else(|| default_state(program_id));
        state.context("could not find a place for the state; choose one with --state")
    }

    /// A key that can't be read is an error, not a reason to trust everyone.
    fn trust(&self) -> Result<Trust> {
        let Some(path) = &self.trusted_key else {
            return Ok(Trust::Anyone);
        };
        let contents = fs::read_to_string(path)
            .with_context(|| format!("could not read the key {}", path.display()))?;
        Trust::from_key_file(&contents)
            .with_context(|| format!("there is no key in {}", path.display()))
    }
}

/// Where applications keep data of the user on this system.
fn default_state(program_id: &str) -> Option<PathBuf> {
    let parent = if cfg!(target_os = "macos") {
        env::home_dir()?.join("Library/Application Support")
    } else if cfg!(windows) {
        env::var_os("LOCALAPPDATA")?.into()
    } else {
        let state = env::var_os("XDG_STATE_HOME").map(PathBuf::from);
        // The XDG rules say to ignore relative paths.
        let state = state.filter(|state| state.is_absolute());
        state.or_else(|| Some(env::home_dir()?.join(".local/state")))?
    };
    Some(parent.join(program_id))
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod main_tests;
