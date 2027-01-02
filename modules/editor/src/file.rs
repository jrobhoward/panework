//! Reading and writing text files.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::time::SystemTime;

use tempfile::{Builder, NamedTempFile};

/// Largest file that is opened, in bytes. The shell waits meanwhile, and a text takes several times as much memory.
pub(crate) const MAX_SIZE: u64 = 64 * 1024 * 1024;
/// Some programs on Windows put this at the start of a file, to say that it is in UTF-8.
const MARK: &str = "\u{feff}";

/// What belongs to a file, but not to its text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Format {
    /// Whether all lines end as on Windows. If only some do, the sign for that stays in the text.
    pub(crate) has_crlf: bool,
    pub(crate) has_mark: bool,
}

/// Says whether a file is still the same, without reading it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    size: u64,
}

impl Stamp {
    /// `None` if the file is not there.
    pub(crate) fn of(path: &Path) -> Option<Self> {
        fs::metadata(path).ok().map(|metadata| Self::new(&metadata))
    }

    fn new(metadata: &Metadata) -> Self {
        Self {
            modified: metadata.modified().ok(),
            size: metadata.len(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Loaded {
    /// With `\n` at the end of each line.
    pub(crate) text: String,
    pub(crate) format: Format,
    pub(crate) stamp: Stamp,
}

/// Reads a text file. The error is for the user.
pub(crate) fn read(path: &Path) -> Result<Loaded, String> {
    let text = |error: io::Error| error.to_string();
    let metadata = fs::metadata(path).map_err(text)?;
    // Reading something else, such as a pipe, could take forever.
    if !metadata.is_file() {
        return Err("it is not a file".to_owned());
    }
    // From before, so that a change while it is read is noticed.
    let stamp = Stamp::new(&metadata);
    let mut bytes = Vec::new();
    let file = File::open(path).map_err(text)?;
    file.take(MAX_SIZE + 1)
        .read_to_end(&mut bytes)
        .map_err(text)?;
    if bytes.len() as u64 > MAX_SIZE {
        let limit = MAX_SIZE / 1024 / 1024;
        return Err(format!("it is larger than {limit} MiB"));
    }
    let contents = String::from_utf8(bytes).ok();
    let contents = contents.filter(|contents| !contents.contains('\0'));
    let contents = contents.ok_or("it is not a text in UTF-8")?;
    let (text, format) = decode(&contents);
    Ok(Loaded {
        text,
        format,
        stamp,
    })
}

fn decode(contents: &str) -> (String, Format) {
    let text = contents.strip_prefix(MARK);
    let has_mark = text.is_some();
    let text = text.unwrap_or(contents);
    let ends = text.matches('\n').count();
    let has_crlf = ends > 0 && text.matches("\r\n").count() == ends;
    let text = if has_crlf {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    };
    (text, Format { has_crlf, has_mark })
}

fn encode(text: &str, format: Format) -> String {
    let mut contents = String::with_capacity(text.len() + MARK.len());
    if format.has_mark {
        contents.push_str(MARK);
    }
    if format.has_crlf {
        contents.push_str(&text.replace('\n', "\r\n"));
    } else {
        contents.push_str(text);
    }
    contents
}

/// Writes a file completely or not at all: the text goes to another file, which then takes its place. The error is for
/// the user.
pub(crate) fn write(path: &Path, text: &str, format: Format) -> Result<Stamp, String> {
    let for_user = |error: io::Error| error.to_string();
    // A link stays one, and leads to the new text.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let before = match fs::metadata(&target) {
        Ok(metadata) => Some(metadata),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(for_user(error)),
    };
    if let Some(before) = &before {
        if !before.is_file() {
            return Err("it is not a file".to_owned());
        }
        // Another file could take its place all the same, but that is not what the user expects.
        OpenOptions::new()
            .append(true)
            .open(&target)
            .map_err(for_user)?;
    }
    let directory = target.parent().filter(|path| !path.as_os_str().is_empty());
    let directory = directory.unwrap_or(Path::new("."));
    let mut file = new_file(directory).map_err(for_user)?;
    file.write_all(encode(text, format).as_bytes())
        .map_err(for_user)?;
    if let Some(before) = before {
        file.as_file()
            .set_permissions(before.permissions())
            .map_err(for_user)?;
    }
    file.as_file().sync_all().map_err(for_user)?;
    let file = file
        .persist(&target)
        .map_err(|error| for_user(error.error))?;
    let metadata = file.metadata().map_err(for_user)?;
    Ok(Stamp::new(&metadata))
}

/// An empty file with the permissions that new files usually have.
fn new_file(directory: &Path) -> io::Result<NamedTempFile> {
    let mut builder = Builder::new();
    builder.prefix(".").suffix(".saving");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // The system takes away what the user does not want.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    builder.tempfile_in(directory)
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;
