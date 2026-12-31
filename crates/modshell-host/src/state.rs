use std::fs::{self, DirBuilder};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The directory where the shell keeps its own state and that of modules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDir {
    path: PathBuf,
}

impl StateDir {
    /// Uses `path`. It is created when something is saved.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The path of the directory. It may not exist yet.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads what was saved under a name, if anything was.
    ///
    /// # Errors
    ///
    /// Returns the error if there is a file, but it can't be read.
    pub fn read(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.path.join(name)) {
            Ok(contents) => Ok(Some(contents)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Saves `contents` under a name. The old contents are there until the new ones are complete.
    ///
    /// # Errors
    ///
    /// Returns the error if the file can't be written.
    pub fn write(&self, name: &str, contents: &[u8]) -> io::Result<()> {
        let path = self.path.join(name);
        if fs::read(&path).is_ok_and(|old| old == contents) {
            return Ok(());
        }
        create_private(&self.path)?;
        let new = self.path.join(format!("{name}.{}.tmp", std::process::id()));
        let result = fs::write(&new, contents).and_then(|()| fs::rename(&new, &path));
        if result.is_err() {
            let _ = fs::remove_file(&new);
        }
        result
    }

    /// Renames a file that can't be used, so that nothing overwrites it. Returns its new path.
    ///
    /// # Errors
    ///
    /// Returns the error if the file can't be renamed.
    pub fn set_aside(&self, name: &str) -> io::Result<PathBuf> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let seconds = now.unwrap_or_default().as_secs();
        let new = self.path.join(format!("{name}.unusable-{seconds}"));
        fs::rename(self.path.join(name), &new)?;
        Ok(new)
    }
}

/// Creates a directory that other users can't open, since the state can be personal.
fn create_private(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(path)
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod state_tests;
