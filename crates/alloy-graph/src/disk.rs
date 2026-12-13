//! Files on disk, read and replaced whole.
use crate::error::Error;
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};

/// What a file holds now. `None` when there is no such file.
pub(crate) fn text(path: &Path) -> Result<Option<String>, Error> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io(path, error)),
    }
}

/// Remove a file. Its folder stays.
pub(crate) fn remove(path: &Path) -> Result<(), Error> {
    fs::remove_file(path).map_err(|e| Error::io(path, e))
}

/// Write a file in one step: whoever reads it finds the old text or the new
/// one. Its folder is created when needed, and it keeps its permissions.
pub(crate) fn replace(path: &Path, text: &str) -> Result<(), Error> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".writing");
    let scratch = path.with_file_name(name);
    let failed = |e| Error::io(&scratch, e);
    // One that an earlier run left behind.
    match fs::remove_file(&scratch) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(failed(error)),
        _ => {}
    }
    let written = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&scratch)?;
        file.write_all(text.as_bytes())?;
        if let Ok(old) = fs::metadata(path) {
            file.set_permissions(old.permissions())?;
        }
        drop(file);
        fs::rename(&scratch, path)
    })();
    written.map_err(|error| {
        // The file itself is as it was. What is left of this is in the way.
        let _ = fs::remove_file(&scratch);
        Error::io(path, error)
    })
}
