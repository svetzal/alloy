//! The options that say which codebase and which catalogue.
use crate::{Error, computer::Computer, error::NAME_THE_CODEBASE};
use alloy_graph::repository;
use clap::Args;
use std::{
    io,
    path::{Path, PathBuf},
};

/// Options that every front end takes.
#[derive(Debug, Clone, Args)]
pub struct Places {
    /// The codebase [default: the git repository of the current folder]
    #[arg(long, global = true, value_name = "DIR", help_heading = "Where")]
    pub repo: Option<PathBuf>,
    /// A git checkout of the catalogue of intents and their checks
    #[arg(
        long,
        global = true,
        value_name = "DIR",
        env = "ALLOY_CATALOGUE_DIR",
        hide_env_values = true,
        help_heading = "Where"
    )]
    pub catalogue: Option<PathBuf>,
}

/// A folder, as a window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// The path in full, with links followed when the folder is there.
    pub full: PathBuf,
    /// The path with the person's home folder as `~`.
    pub short: String,
}

impl Folder {
    /// The folder at a path, whether it can be read or not.
    pub(crate) fn at(path: &Path, computer: &dyn Computer) -> Self {
        let full = computer
            .files()
            .resolve(path)
            .or_else(|_| std::path::absolute(computer.current_folder()?.join(path)))
            .unwrap_or_else(|_| path.to_owned());
        let home = computer.home_folder().and_then(|home| computer.files().resolve(&home).ok());
        Self {
            short: shorten(&full, home.as_deref()),
            full,
        }
    }
}

fn shorten(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".into(),
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// Where one reading looked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folders {
    /// The checkout of the catalogue. `None` when none is named.
    pub catalogue: Option<Folder>,
    /// The codebase. `None` when none is open.
    pub codebase: Option<Folder>,
}

/// Options that every command of a command line takes.
#[derive(Debug, Args)]
pub struct Common {
    #[command(flatten)]
    pub places: Places,
    /// The commit of the catalogue to read [default: HEAD, unless the command says otherwise]
    #[arg(
        long,
        global = true,
        value_name = "REV",
        conflicts_with = "working_files",
        help_heading = "Where"
    )]
    pub catalogue_revision: Option<String>,
    /// Read the catalogue's files as they are on disk, for people who write checks
    #[arg(long, global = true, help_heading = "Where")]
    pub working_files: bool,
    /// Print JSON on standard output
    #[arg(long, global = true)]
    pub json: bool,
}

impl Places {
    /// The root of the codebase: the one named, or the git repository of the
    /// current folder.
    ///
    /// ```
    /// use alloy_workbench::{Places, computer::MemoryComputer};
    /// use std::path::Path;
    ///
    /// // A program gives a `ThisComputer`. This one is in memory.
    /// let computer = MemoryComputer::default();
    /// computer.files.put("/work/rates/src/main.rs", "");
    /// computer.files.put_link("/work/linked", "rates");
    /// let named = |folder: &str| Places {
    ///     repo: Some(folder.into()),
    ///     catalogue: None,
    /// };
    /// // In full, with links followed. A folder that is not there is an error.
    /// assert_eq!(named("/work/linked").codebase(&computer)?, Path::new("/work/rates"));
    /// assert!(named("/work/nowhere").codebase(&computer).is_err());
    ///
    /// // With no name, the current folder can be anywhere in the repository.
    /// computer.start_checkout("/work/rates");
    /// computer.go_to("/work/rates/src");
    /// let here = Places { repo: None, catalogue: None };
    /// assert_eq!(here.codebase(&computer)?, Path::new("/work/rates"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn codebase(&self, computer: &dyn Computer) -> Result<PathBuf, Error> {
        match self.named_codebase(computer)? {
            Some(root) => Ok(root),
            None => repository_here(computer)?.ok_or_else(|| {
                Error::CodebaseNotFound(
                    "this folder is not in a git repository. Name the codebase with --repo DIR"
                        .into(),
                )
            }),
        }
    }

    /// The root of the codebase, for a front end that can do without one. A
    /// codebase that is named is opened whatever it holds. One that is not
    /// named is the git repository of the current folder, when it has records.
    pub(crate) fn codebase_with_records(
        &self,
        computer: &dyn Computer,
    ) -> Result<Option<PathBuf>, Error> {
        if let Some(root) = self.named_codebase(computer)? {
            return Ok(Some(root));
        }
        let Some(root) = repository_here(computer)? else {
            return Ok(None);
        };
        let has_records = !repository::read(&*computer.files(), &root)?.files.is_empty();
        Ok(has_records.then_some(root))
    }

    /// Where a reading that failed had looked.
    pub(crate) fn tried(&self, no_repo: bool, computer: &dyn Computer) -> Folders {
        let codebase = match &self.repo {
            _ if no_repo => None,
            Some(named) => Some(named.clone()),
            None => self
                .codebase_with_records(computer)
                .unwrap_or_else(|_| repository_here(computer).ok().flatten()),
        };
        let at = |folder: &Path| Folder::at(folder, computer);
        Folders {
            catalogue: self.catalogue.as_deref().map(at),
            codebase: codebase.as_deref().map(at),
        }
    }

    fn named_codebase(&self, computer: &dyn Computer) -> Result<Option<PathBuf>, Error> {
        let Some(named) = &self.repo else {
            return Ok(None);
        };
        let files = computer.files();
        let root = files.resolve(named).map_err(|source| unreadable(named, source))?;
        if !files.is_folder(&root) {
            return Err(Error::CodebaseNotFound(format!(
                "{} is not a folder. {NAME_THE_CODEBASE}",
                named.display()
            )));
        }
        Ok(Some(root))
    }

    /// The checkout of the catalogue.
    ///
    /// It is the path as it was given. Nothing looks for the folder yet.
    ///
    /// ```
    /// use alloy_workbench::Places;
    /// use std::path::Path;
    ///
    /// let mut places = Places {
    ///     repo: None,
    ///     catalogue: Some("../catalogue".into()),
    /// };
    /// assert_eq!(places.checkout()?, Path::new("../catalogue"));
    ///
    /// // There is no default. The error says how to name one.
    /// places.catalogue = None;
    /// let error = places.checkout().unwrap_err().to_string();
    /// assert!(error.contains("--catalogue DIR"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn checkout(&self) -> Result<&Path, Error> {
        self.catalogue.as_deref().ok_or(Error::NoCatalogue)
    }
}

/// The root of the git repository that the current folder is in.
fn repository_here(computer: &dyn Computer) -> Result<Option<PathBuf>, Error> {
    let here = computer.current_folder().map_err(|source| Error::Folder {
        folder: "the current folder".into(),
        next: NAME_THE_CODEBASE,
        source,
    })?;
    let Some(top) = computer.checkout_around(&here) else {
        return Ok(None);
    };
    computer
        .files()
        .resolve(&top)
        .map(Some)
        .map_err(|source| unreadable(&top, source))
}

fn unreadable(folder: &Path, source: io::Error) -> Error {
    Error::Folder {
        folder: format!("the folder {}", folder.display()),
        next: NAME_THE_CODEBASE,
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::computer::MemoryComputer;

    #[test]
    fn a_folder_is_shown_in_full_and_from_the_home_folder() {
        let computer = MemoryComputer::default();
        computer.files.put_folder("/disk/robin/code/rates");
        computer.files.put_link("/home/robin", "/disk/robin");
        let at = |path: &str| {
            let Folder { full, short } = Folder::at(Path::new(path), &computer);
            (full.display().to_string(), short)
        };
        let full = "/disk/robin/code/rates".to_owned();
        assert_eq!(at("/home/robin/code/rates"), (full.clone(), full.clone()));
        // The home folder can be a link too.
        computer.set_user("robin", "/home/robin");
        assert_eq!(at("/home/robin/code/rates"), (full, "~/code/rates".into()));
        // A folder that is not there is looked for from the current one.
        computer.go_to("/work");
        assert_eq!(at("nowhere"), ("/work/nowhere".into(), "/work/nowhere".into()));
    }

    #[test]
    fn a_path_below_the_home_folder_is_shown_from_there() {
        let home = Path::new("/home/sample");
        for (path, shown) in [
            ("/home/sample/code/rates", "~/code/rates"),
            ("/home/sample", "~"),
            ("/home/sampler/rates", "/home/sampler/rates"),
            ("/srv/rates", "/srv/rates"),
        ] {
            assert_eq!(Path::new(&shorten(Path::new(path), Some(home))), Path::new(shown));
        }
        assert_eq!(shorten(Path::new("/srv/rates"), None), "/srv/rates");
    }
}
