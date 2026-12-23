//! The options that say which codebase and which catalogue.
use alloy_graph::{files::DiskFiles, git, repository};
use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use std::path::{Path, PathBuf};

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
    pub(crate) fn at(path: &Path) -> Self {
        let full = path
            .canonicalize()
            .or_else(|_| std::path::absolute(path))
            .unwrap_or_else(|_| path.to_owned());
        let home = std::env::home_dir().and_then(|home| home.canonicalize().ok());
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
    /// ```no_run
    /// use alloy_workbench::Places;
    ///
    /// let named = Places {
    ///     repo: Some("services/rates".into()),
    ///     catalogue: None,
    /// };
    /// // In full, with links followed. A folder that is not there is an error.
    /// assert!(named.codebase()?.is_absolute());
    ///
    /// // With no name, the current folder can be anywhere in the repository.
    /// let here = Places { repo: None, catalogue: None };
    /// println!("{}", here.codebase()?.display());
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn codebase(&self) -> Result<PathBuf> {
        match self.named_codebase()? {
            Some(root) => Ok(root),
            None => repository_here()?.ok_or_else(|| {
                anyhow!("this folder is not in a git repository. Name the codebase with --repo DIR")
            }),
        }
    }

    /// The root of the codebase, for a front end that can do without one. A
    /// codebase that is named is opened whatever it holds. One that is not
    /// named is the git repository of the current folder, when it has records.
    pub(crate) fn codebase_with_records(&self) -> Result<Option<PathBuf>> {
        if let Some(root) = self.named_codebase()? {
            return Ok(Some(root));
        }
        let Some(root) = repository_here()? else {
            return Ok(None);
        };
        let has_records = !repository::read(&DiskFiles, &root)?.files.is_empty();
        Ok(has_records.then_some(root))
    }

    /// Where a reading that failed had looked.
    pub(crate) fn tried(&self, no_repo: bool) -> Folders {
        let codebase = match &self.repo {
            _ if no_repo => None,
            Some(named) => Some(named.clone()),
            None => self
                .codebase_with_records()
                .unwrap_or_else(|_| repository_here().ok().flatten()),
        };
        Folders {
            catalogue: self.catalogue.as_deref().map(Folder::at),
            codebase: codebase.as_deref().map(Folder::at),
        }
    }

    fn named_codebase(&self) -> Result<Option<PathBuf>> {
        let Some(named) = &self.repo else {
            return Ok(None);
        };
        let root = named
            .canonicalize()
            .with_context(|| format!("the folder {} cannot be read", named.display()))?;
        if !root.is_dir() {
            bail!("{} is not a folder", named.display());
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
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn checkout(&self) -> Result<&Path> {
        self.catalogue.as_deref().ok_or_else(|| {
            anyhow!(
                "no catalogue is named. Give a git checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one"
            )
        })
    }
}

/// The root of the git repository that the current folder is in.
fn repository_here() -> Result<Option<PathBuf>> {
    let here = std::env::current_dir().context("the current folder cannot be read")?;
    let top = git::read(&here, &["rev-parse", "--show-toplevel"], b"")
        .and_then(|top| String::from_utf8(top).ok());
    let Some(top) = top else {
        return Ok(None);
    };
    let top = top.trim_end_matches(['\n', '\r']);
    Path::new(top)
        .canonicalize()
        .with_context(|| format!("the folder {top} cannot be read"))
        .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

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
