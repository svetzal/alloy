//! The files on disk.
use super::{Closed, Entry, FileGateway, FileKind};
use ignore::WalkBuilder;
use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

/// The file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct DiskFiles;

impl FileGateway for DiskFiles {
    fn read(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect()
    }

    fn kind(&self, path: &Path) -> Option<FileKind> {
        let about = fs::metadata(path).ok()?;
        Some(if about.is_dir() {
            FileKind::Folder
        } else if about.is_file() {
            FileKind::File
        } else {
            FileKind::Other
        })
    }

    fn is_there(&self, path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(path)
    }

    #[cfg(unix)]
    fn is_executable(&self, path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path).is_ok_and(|about| about.permissions().mode() & 0o111 != 0)
    }

    /// There is no such mark on a file here.
    #[cfg(not(unix))]
    fn is_executable(&self, _: &Path) -> bool {
        true
    }

    fn replace(&self, path: &Path, text: &str) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut name = path.file_name().unwrap_or_default().to_owned();
        name.push(".writing");
        let scratch = path.with_file_name(name);
        // One that an earlier run left behind.
        match fs::remove_file(&scratch) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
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
        written.inspect_err(|_| {
            // The file itself is as it was. What is left of this is in the way.
            let _ = fs::remove_file(&scratch);
        })
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        fs::remove_file(path)
    }

    /// The answer is the same for everyone who has the same files: nothing that
    /// a person set for themselves counts, and git need not be there.
    fn walk(&self, root: &Path, closed: Closed) -> Vec<Entry> {
        WalkBuilder::new(root)
            .standard_filters(false)
            .git_ignore(true)
            .require_git(false)
            // This keeps out what is in a closed folder, and not the folder.
            .filter_entry(move |entry| {
                entry.depth() < 2
                    || !entry
                        .path()
                        .parent()
                        .is_some_and(|folder| closed(folder, folder.join(".git").exists()))
            })
            .build()
            .flatten()
            .filter(|entry| entry.depth() > 0)
            .map(|entry| Entry {
                is_folder: entry.file_type().is_some_and(|kind| kind.is_dir()),
                path: entry.into_path(),
            })
            .collect()
    }
}
