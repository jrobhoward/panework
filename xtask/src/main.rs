//! Development tasks, run with `cargo xtask <task>`.
#![forbid(unsafe_code)]

use std::env;
use std::env::consts::{ARCH, DLL_PREFIX, DLL_SUFFIX, OS};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use pw_manifest::ModuleManifest;

const USAGE: &str = "usage: cargo xtask <task>

bundle  Build the modules in release mode and bundle them into target/modules. Needs rustbridge-cli.
        Options that follow are passed on, such as `--sign-key <path>`.
run     Do the same, then open the shell with these modules.
measure Do the same, then print frame times, memory and startup times. Takes about a minute.
        With the name of a Postgres database, print only how long charts wait for its values.
check   Run formatting, lints, tests, documentation, dependency policy and the MSRV check, in the
        workspace, in what modules share, and in the modules. Needs cargo-deny, and the toolchain of each
        Rust version that a manifest names.";

/// Arguments for `cargo`, one line per check. `CONFIG` stands for the path of `deny.toml`, and `MSRV` for the oldest Rust
/// version that will do. A module can need a newer one than the shell.
const CHECKS: &[&[&str]] = &[
    &["fmt", "--all", "--", "--check"],
    &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-Dwarnings",
    ],
    &["test", "--workspace", "--locked"],
    &["doc", "--workspace", "--no-deps", "--locked"],
    &["deny", "check", "--config", CONFIG],
    &[MSRV, "check", "--workspace", "--all-targets", "--locked"],
];
const CONFIG: &str = "CONFIG";
const MSRV: &str = "MSRV";

/// More checks for the shell's workspace. The SDK's features exclude each other, so `--all-features`
/// can't be used, and the version that is not the default needs its own runs.
const SDK_CHECKS: &[&[&str]] = &[
    &[
        "clippy",
        "-p",
        "panework",
        "--no-default-features",
        "--features=egui-035,markdown-035,testing",
        "--all-targets",
        "--locked",
        "--",
        "-Dwarnings",
    ],
    &[
        "test",
        "-p",
        "panework",
        "--no-default-features",
        "--features=egui-035,markdown-035,testing",
        "--locked",
    ],
    &[
        "clippy",
        "-p",
        "panework",
        "--features=wgpu,markdown,testing",
        "--all-targets",
        "--locked",
        "--",
        "-Dwarnings",
    ],
    &[
        "test",
        "-p",
        "panework",
        "--features=wgpu,markdown,testing",
        "--locked",
    ],
    &[
        "doc",
        "-p",
        "panework",
        "--features=wgpu,markdown,testing",
        "--no-deps",
        "--locked",
    ],
];

/// More checks for the module `crashy`, which tests also build with egui 0.35.
const CRASHY_CHECKS: &[&[&str]] = &[&[
    "clippy",
    "-p",
    "crashy",
    "--no-default-features",
    "--features=egui-035",
    "--all-targets",
    "--locked",
    "--",
    "-Dwarnings",
]];

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["bundle", ref options @ ..] => bundle(options).map(|_| ()),
        ["run"] => run(),
        ["measure"] => measure(&[]),
        ["measure", database] => measure(&["database", database]),
        ["check"] => check(),
        _ => bail!("{USAGE}"),
    }
}

/// Bundles every module and returns the directory with the bundles.
fn bundle(options: &[&str]) -> Result<PathBuf> {
    let root = root()?;
    let output = root.join("target/modules");
    fs::create_dir_all(&output)?;
    for workspace in module_workspaces(&root)? {
        // The target directory is set because the user's configuration could move it.
        let build = ["build", "--release", "--workspace", "--locked"];
        let build = build.into_iter().chain(["--target-dir", "target"]);
        let name = workspace.display();
        ensure!(cargo(&workspace, build)?, "could not build {name}");
    }
    for module in modules(&root)? {
        let name = module.file_name().context("a module has no name")?;
        let name = name.to_string_lossy();
        let manifest = module.join("module.json");
        let json = fs::read(&manifest)
            .with_context(|| format!("could not read {}", manifest.display()))?;
        let parsed = ModuleManifest::parse(&json)
            .with_context(|| format!("could not use {}", manifest.display()))?;
        let docs = parsed.contributes.docs.iter().flat_map(|document| {
            let path = module.join("docs").join(&document.file);
            let schema = format!("{}:{}", path.display(), document.file);
            ["--schema".to_owned(), schema]
        });
        let library = format!("target/release/{DLL_PREFIX}{name}{DLL_SUFFIX}");
        let library = workspace(&module)?.join(library);
        let status = Command::new("rustbridge")
            .args(["bundle", "create", "--name", &name])
            .args(["--version", &parsed.version.to_string()])
            .args(["--lib", &format!("{}:{}", platform(), library.display())])
            .args(["--schema", &format!("{}:module.json", manifest.display())])
            .args(docs)
            .arg("--output")
            .arg(output.join(format!("{name}.rbp")))
            .args(options)
            .status()
            .context("could not run rustbridge; `cargo install rustbridge-cli` installs it")?;
        ensure!(status.success(), "could not bundle the module {name}");
    }
    Ok(output)
}

/// This system, as rustbridge calls it.
fn platform() -> String {
    let os = match OS {
        "macos" => "darwin",
        os => os,
    };
    format!("{os}-{ARCH}")
}

fn run() -> Result<()> {
    let modules = bundle(&[])?;
    let shell = ["run", "--release", "--locked", "-p", "pw-shell", "--"];
    let args = shell
        .map(OsStr::new)
        .into_iter()
        .chain([modules.as_os_str()]);
    ensure!(cargo(&root()?, args)?, "the shell ended with an error");
    Ok(())
}

fn measure(options: &[&str]) -> Result<()> {
    let modules = bundle(&[])?;
    let example = [
        "run",
        "--release",
        "--locked",
        "-p",
        "pw-host",
        "--example",
        "measure",
        "--",
    ];
    let args = example
        .map(OsStr::new)
        .into_iter()
        .chain([modules.as_os_str()])
        .chain(options.iter().map(OsStr::new));
    ensure!(cargo(&root()?, args)?, "the measurements failed");
    Ok(())
}

/// Runs every check, even after one fails, so that one run shows all problems.
fn check() -> Result<()> {
    let root = root()?;
    let config = root.join("deny.toml");
    let mut failed = Vec::new();
    let mut workspaces = vec![root.clone()];
    workspaces.extend(crates_in(&root.join("libs"))?);
    workspaces.extend(module_workspaces(&root)?);
    for dir in workspaces {
        let more = if dir == root {
            SDK_CHECKS
        } else if dir.ends_with("modules") {
            CRASHY_CHECKS
        } else {
            &[]
        };
        let toolchain = format!("+{}", msrv(&dir)?);
        for check in CHECKS.iter().chain(more) {
            let line = format!("cargo {} (in {})", check.join(" "), dir.display());
            let line = line.replace(MSRV, &toolchain);
            println!("\n> {line}");
            let args = check.iter().map(|arg| match *arg {
                CONFIG => config.as_os_str(),
                MSRV => OsStr::new(&toolchain),
                arg => OsStr::new(arg),
            });
            if !cargo(&dir, args)? {
                failed.push(line);
            }
        }
    }
    if !failed.is_empty() {
        bail!("failed:\n  {}", failed.join("\n  "));
    }
    println!("\nAll checks passed.");
    Ok(())
}

/// The oldest Rust version that the manifest in this directory allows.
fn msrv(dir: &Path) -> Result<String> {
    let path = dir.join("Cargo.toml");
    let manifest =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    let mut lines = manifest.lines();
    let version = lines.find_map(|line| line.strip_prefix("rust-version = "));
    let version = version.with_context(|| format!("{} names no Rust version", path.display()))?;
    Ok(version.trim_matches('"').to_owned())
}

fn root() -> Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    Ok(root.context("xtask has no parent directory")?.to_owned())
}

/// The directory of each module, sorted.
fn modules(root: &Path) -> Result<Vec<PathBuf>> {
    crates_in(&root.join("modules"))
}

/// The directory of each workspace with modules: first the one that most share, then those with a single module.
fn module_workspaces(root: &Path) -> Result<Vec<PathBuf>> {
    let mut workspaces = vec![root.join("modules")];
    for module in modules(root)? {
        if workspace(&module)? == module {
            workspaces.push(module);
        }
    }
    Ok(workspaces)
}

/// The directory of the workspace that a module belongs to: its own, or the one that most modules share.
fn workspace(module: &Path) -> Result<PathBuf> {
    let path = module.join("Cargo.toml");
    let manifest =
        fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))?;
    if manifest.lines().any(|line| line.trim() == "[workspace]") {
        return Ok(module.to_owned());
    }
    let parent = module.parent().context("a module has no directory")?;
    Ok(parent.to_owned())
}

fn crates_in(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut crates = Vec::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.join("Cargo.toml").is_file() {
            crates.push(path);
        }
    }
    crates.sort();
    Ok(crates)
}

/// Runs `cargo` and tells whether it succeeded.
fn cargo(dir: &Path, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<bool> {
    // The `cargo` on the path is rustup's, which understands `+1.95`. The one in the `CARGO` variable
    // is not. RUSTUP_TOOLCHAIN is set by the outer `cargo` and would pin the toolchain.
    let status = Command::new("cargo")
        .args(args)
        .current_dir(dir)
        .env_remove("RUSTUP_TOOLCHAIN")
        .env("RUSTDOCFLAGS", "-Dwarnings")
        .status()
        .context("could not run cargo")?;
    Ok(status.success())
}

#[cfg(test)]
#[path = "main_tests.rs"]
mod main_tests;
