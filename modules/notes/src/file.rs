use std::fs::{self, File};
use std::io::Read as _;
use std::path::Path;

/// Largest file that is read, in bytes. The shell waits meanwhile.
const MAX_SIZE: u64 = 1024 * 1024;

/// The contents of a text file. The error says why there are none.
pub(crate) fn read_text(path: &Path) -> Result<String, String> {
    let io = |error: std::io::Error| error.to_string();
    // Reading something else, such as a pipe, could take forever.
    if !fs::metadata(path).map_err(io)?.is_file() {
        return Err("it is not a file".to_owned());
    }
    let mut contents = Vec::new();
    let file = File::open(path).map_err(io)?;
    // The size can change in between, so it is not asked for.
    file.take(MAX_SIZE + 1)
        .read_to_end(&mut contents)
        .map_err(io)?;
    if contents.len() as u64 > MAX_SIZE {
        return Err("it is larger than 1 MiB".to_owned());
    }
    match String::from_utf8(contents) {
        Ok(text) if !text.contains('\0') => Ok(text.replace("\r\n", "\n")),
        _ => Err("it is not a text in UTF-8".to_owned()),
    }
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod file_tests;
