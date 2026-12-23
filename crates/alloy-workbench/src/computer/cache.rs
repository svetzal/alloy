//! The copies of commits in a cache folder on disk.
use super::listing::{Files, Sort};
use anyhow::{Context, Result, anyhow};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// The folder in the cache that holds the copies. It has the name of the first
/// command line that wrote there. A copy is named for what it holds, so every
/// command line can read the same one.
pub(super) const COPIES: &str = "assay/catalogues";

/// The folder of the user's cache, from the variables of the environment.
pub(super) fn of_the_user(variable: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf> {
    let folder =
        |name: &str| variable(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
    folder("XDG_CACHE_HOME")
        .or_else(|| folder("LOCALAPPDATA"))
        .or_else(|| folder("HOME").map(|home| home.join(".cache")))
        .ok_or_else(|| {
            anyhow!(
                "there is no cache folder to write the catalogue to. Set XDG_CACHE_HOME to a folder, in full"
            )
        })
}

/// The folder `name` under `parent` with exactly these files in it.
pub(super) fn write_once(parent: &Path, name: &str, files: &Files) -> Result<PathBuf> {
    let problem =
        || format!("the catalogue cannot be written to the cache in {}", parent.display());
    fs::create_dir_all(parent).with_context(problem)?;
    // In full, so it is the same path wherever it is named.
    let folder = parent.canonicalize().with_context(problem)?.join(name);
    if holds(&folder, files) {
        return Ok(folder);
    }
    // Written beside its place and then moved there, so a run that is stopped
    // never leaves half a catalogue.
    let staging = tempfile::tempdir_in(parent).with_context(problem)?;
    let staged = staging.path().join(name);
    for (path, (sort, content)) in files {
        let path = staged.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(problem)?;
        }
        write(&path, *sort, content).with_context(problem)?;
    }
    // Another run can have put it there since, and be using it.
    if holds(&folder, files) {
        return Ok(folder);
    }
    if folder.exists() {
        fs::remove_dir_all(&folder).with_context(problem)?;
    }
    match fs::rename(&staged, &folder) {
        // Another run can have put it there first.
        Err(_) if holds(&folder, files) => Ok(folder),
        done => done.map(|()| folder).with_context(problem),
    }
}

#[cfg(unix)]
fn write(path: &Path, sort: Sort, content: &[u8]) -> std::io::Result<()> {
    use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt, fs::symlink};
    if sort == Sort::Link {
        return symlink(std::ffi::OsStr::from_bytes(content), path);
    }
    fs::write(path, content)?;
    let mode = if sort == Sort::Program { 0o755 } else { 0o644 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn write(path: &Path, _: Sort, content: &[u8]) -> std::io::Result<()> {
    fs::write(path, content)
}

/// What is at a path, when it is a file or a link.
#[cfg(unix)]
fn read(path: &Path) -> Option<(Sort, Vec<u8>)> {
    use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt};
    let about = fs::symlink_metadata(path).ok()?;
    if about.is_symlink() {
        return Some((Sort::Link, fs::read_link(path).ok()?.as_os_str().as_bytes().to_vec()));
    }
    let sort = if about.permissions().mode() & 0o100 == 0 {
        Sort::Plain
    } else {
        Sort::Program
    };
    Some((sort, fs::read(path).ok()?))
}

/// True when a folder holds these files and nothing else.
#[cfg(unix)]
fn holds(folder: &Path, files: &Files) -> bool {
    let mut found = 0;
    let mut folders = vec![folder.to_owned()];
    while let Some(inside) = folders.pop() {
        let Ok(entries) = fs::read_dir(inside) else {
            return false;
        };
        for entry in entries {
            let Ok((path, kind)) = entry.and_then(|entry| Ok((entry.path(), entry.file_type()?)))
            else {
                return false;
            };
            if kind.is_dir() {
                folders.push(path);
                continue;
            }
            let wanted = path.strip_prefix(folder).ok().and_then(|path| files.get(path));
            if wanted.is_none() || read(&path).as_ref() != wanted {
                return false;
            }
            found += 1;
        }
    }
    found == files.len()
}

/// Modes and links are not kept here, so what is there cannot be compared
/// with the commit, and it is written again.
#[cfg(not(unix))]
fn holds(_: &Path, _: &Files) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_is_the_first_folder_that_is_named_in_full() {
        let cache = |set: &[(&str, &str)]| {
            of_the_user(|variable| {
                set.iter().find(|(name, _)| *name == variable).map(|(_, value)| value.into())
            })
        };
        let home = ("HOME", "/home/sample");
        for (set, expected) in [
            (vec![home], "/home/sample/.cache"),
            (vec![home, ("LOCALAPPDATA", "/local")], "/local"),
            (
                vec![
                    home,
                    ("LOCALAPPDATA", "/local"),
                    ("XDG_CACHE_HOME", "/cache"),
                ],
                "/cache",
            ),
            (vec![home, ("XDG_CACHE_HOME", "cache")], "/home/sample/.cache"),
            (vec![home, ("XDG_CACHE_HOME", "")], "/home/sample/.cache"),
        ] {
            assert_eq!(cache(&set).unwrap(), Path::new(expected), "{set:?}");
        }
        let error = cache(&[("HOME", "sample")]).unwrap_err().to_string();
        assert!(error.contains("Set XDG_CACHE_HOME"), "{error}");
    }
}
