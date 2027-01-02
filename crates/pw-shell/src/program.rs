//! What the program is called and what it looks like, from a file. So a program built on the shell consists of the shell,
//! this file and modules, and needs no change in the code.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context as _, Result, ensure};
use eframe::icon_data;
use egui::IconData;
use serde::Deserialize;

/// Name of the file beside the program.
pub(crate) const FILE: &str = "program.json";
/// Longest ID, name and version, in bytes.
const MAX_TEXT: usize = 100;
/// Longest text about the program, in bytes.
const MAX_ABOUT: usize = 10_000;
/// Largest width and height of the icon, in pixels.
const MAX_ICON: u32 = 1024;

/// What the program is called and what it looks like.
#[derive(Clone)]
pub(crate) struct Program {
    /// Names the directory for the user's data and, on Linux, the `.desktop` file with the icon.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: Option<String>,
    /// A text for the user, with line breaks.
    pub(crate) about: Option<String>,
    pub(crate) icon: Option<Arc<IconData>>,
    /// The IDs of modules that are off until the user turns them on.
    pub(crate) off: BTreeSet<String>,
}

/// What is in the file. Unknown fields are ignored.
#[derive(Deserialize)]
struct File {
    id: String,
    name: String,
    version: Option<String>,
    about: Option<String>,
    /// Path of a PNG file, from the directory of this file.
    icon: Option<String>,
    /// The IDs of modules that are off until the user turns them on. They don't have to be there.
    #[serde(default)]
    off: BTreeSet<String>,
}

impl Default for Program {
    fn default() -> Self {
        Self {
            id: "panework".to_owned(),
            name: "panework".to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
            about: Some("A desktop shell that gains its features from modules.".to_owned()),
            icon: None,
            // It fails on purpose, which only helps those who work on the shell.
            off: BTreeSet::from(["pw.crashy".to_owned()]),
        }
    }
}

impl Program {
    /// Reads the file. A mistake in it is an error, so that whoever writes it notices.
    pub(crate) fn read(path: &Path) -> Result<Self> {
        let describe = || format!("could not use {}", path.display());
        let json = fs::read(path).with_context(describe)?;
        let file: File = serde_json::from_slice(&json).with_context(describe)?;
        file.check().with_context(describe)?;
        let icon = file.icon.as_ref().map(|icon| {
            let icon = path.with_file_name(icon);
            read_icon(&icon).with_context(|| format!("could not use the icon {}", icon.display()))
        });
        Ok(Self {
            id: file.id,
            name: file.name,
            version: file.version,
            about: file.about,
            icon: icon.transpose()?.map(Arc::new),
            off: file.off,
        })
    }
}

impl File {
    fn check(&self) -> Result<()> {
        // It becomes the name of a directory.
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        ensure!(
            self.id.chars().all(is_allowed)
                && self.id.starts_with(|c: char| c.is_ascii_alphanumeric()),
            "the id {:?} must have only letters, digits, dots, hyphens and underscores, and start with a letter or digit",
            self.id
        );
        let version = self.version.iter().map(|version| ("version", version));
        for (kind, text) in [("id", &self.id), ("name", &self.name)]
            .into_iter()
            .chain(version)
        {
            ensure!(
                !text.trim().is_empty()
                    && text.len() <= MAX_TEXT
                    && !text.contains(char::is_control),
                "the {kind} {text:?} must have 1 to {MAX_TEXT} bytes, and no line breaks"
            );
        }
        let about = self.about.as_ref().map_or(0, String::len);
        ensure!(
            about <= MAX_ABOUT,
            "the text about the program is longer than {MAX_ABOUT} bytes"
        );
        Ok(())
    }
}

fn read_icon(path: &Path) -> Result<IconData> {
    let icon = icon_data::from_png_bytes(&fs::read(path)?)?;
    ensure!(
        (1..=MAX_ICON).contains(&icon.width) && icon.width == icon.height,
        "it must be a square with sides of at most {MAX_ICON} pixels"
    );
    Ok(icon)
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod program_tests;
