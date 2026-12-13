//! The options that say which codebase and which catalogue.
use alloy_graph::{git, repository};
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
    pub fn codebase_with_records(&self) -> Result<Option<PathBuf>> {
        if let Some(root) = self.named_codebase()? {
            return Ok(Some(root));
        }
        let Some(root) = repository_here()? else {
            return Ok(None);
        };
        let has_records = !repository::read(&root)?.files.is_empty();
        Ok(has_records.then_some(root))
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
