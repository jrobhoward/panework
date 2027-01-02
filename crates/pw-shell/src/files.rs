//! Opening files: the system's dialog, and the files that were opened last.

use std::env;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use pw_host::{Catalogue, DialogContent, FileFilter};
use serde::{Deserialize, Serialize};

use crate::file_dialog::FileDialog;

const VERSION: u32 = 1;
/// Most files that are kept.
const MAX_RECENT: usize = 10;
/// Longest name in the menu, in characters.
const MAX_LABEL: usize = 60;

/// What the user is opening.
#[derive(Debug, Default)]
pub(crate) struct Files {
    pub(crate) recent: RecentFiles,
    pub(crate) dialog: Option<FileDialog>,
    /// Whether the user wants the dialog, which opens before the next frame.
    pub(crate) wants_dialog: bool,
}

/// The files that were opened last, as they are saved. The last one comes first.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RecentFiles {
    version: u32,
    recent: Vec<PathBuf>,
}

impl Default for RecentFiles {
    fn default() -> Self {
        Self {
            version: VERSION,
            recent: Vec::new(),
        }
    }
}

impl RecentFiles {
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|error| error.to_string())
    }

    pub(crate) fn decode(json: &[u8]) -> Result<Self, String> {
        let mut files: Self = serde_json::from_slice(json).map_err(|error| error.to_string())?;
        if files.version != VERSION {
            return Err(format!("it has the unknown version {}", files.version));
        }
        files.recent.truncate(MAX_RECENT);
        Ok(files)
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = &Path> {
        self.recent.iter().map(PathBuf::as_path)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.recent.is_empty()
    }

    /// Puts a file first.
    pub(crate) fn add(&mut self, path: &Path) {
        self.remove(path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(MAX_RECENT);
    }

    pub(crate) fn remove(&mut self, path: &Path) {
        self.recent.retain(|one| one != path);
    }

    pub(crate) fn clear(&mut self) {
        self.recent.clear();
    }
}

/// What the user chooses from in the dialog. Nothing is left out if a module opens all files.
pub(crate) fn dialog(catalogue: &Catalogue) -> DialogContent {
    let mut filters: Vec<FileFilter> = Vec::new();
    if !catalogue.file_kinds().any(|kind| kind.is_any()) {
        for kind in catalogue.file_kinds() {
            filters.push(FileFilter {
                name: kind.title.clone(),
                extensions: kind.extensions.clone(),
            });
        }
        if filters.len() > 1 {
            let all = filters.iter().flat_map(|filter| filter.extensions.clone());
            let all = FileFilter {
                name: "All of these".to_owned(),
                extensions: all.collect(),
            };
            filters.insert(0, all);
        }
    }
    DialogContent::OpenFile { filters }
}

/// The path for the menu.
pub(crate) fn label(path: &Path) -> String {
    short(path, env::home_dir().as_deref())
}

/// The path with `~` for the user's own directory. If it is long, the directories at its start are left out.
fn short(path: &Path, home: Option<&Path>) -> String {
    let home = home.filter(|home| !home.as_os_str().is_empty());
    let in_home = home.and_then(|home| path.strip_prefix(home).ok());
    let text = in_home.map_or_else(
        || path.display().to_string(),
        |rest| Path::new("~").join(rest).display().to_string(),
    );
    let mut rest = text.as_str();
    // At least the name of the file stays.
    while rest.chars().count() > MAX_LABEL
        && let Some((_, shorter)) = rest.split_once(MAIN_SEPARATOR)
    {
        rest = shorter;
    }
    if rest.len() == text.len() {
        return text;
    }
    format!("…{MAIN_SEPARATOR}{rest}")
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod files_tests;
