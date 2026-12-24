//! Checks that name rules of a linter, answered from the settings of a codebase.
//!
//! No linter is run and nothing is built. This says whether the settings switch
//! the rules on, and it leaves to a person what settings cannot show. It reads
//! the files, and hands their texts to the module of the linter, which decides.
//!
//! To read the settings of another linter, add a module beside [`biome`],
//! [`clippy`], [`credo`] and [`rustc`], and an arm to [`Linters::look`].
mod biome;
mod cargo;
mod clippy;
mod credo;
mod rustc;

use crate::checks::Answered;
use alloy_graph::{
    domain::check::Location,
    ecosystems::{self, Project},
    files::FileGateway,
};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// The linters whose settings can be read, by the names that intents use.
const KNOWN: [&str; 4] = [biome::NAME, clippy::NAME, credo::NAME, rustc::NAME];

/// The folder of the workflows of GitHub Actions.
const WORKFLOWS: &str = ".github/workflows";
/// The file with the gates of a maintenance run.
const GATES: &str = ".hone-gates.json";

/// What every answer that finds no fault says about itself.
const LIMITS: &str = "Only settings were read, so this cannot tell whether the code passes, or where the code switches a rule off.";
/// How many files a sentence names. The places name them all.
const NAMED: usize = 5;

/// A file of the codebase, by its path from the root.
struct File {
    path: PathBuf,
    /// What it holds, or why it cannot be read.
    text: Result<String, String>,
}

impl File {
    fn read(files: &dyn FileGateway, codebase: &Path, path: PathBuf) -> Self {
        // The message of the gateway does not have the full path in it.
        let text = files.read(&codebase.join(&path)).map_err(|error| error.to_string());
        Self { path, text }
    }
}

/// A path from the root as it is shown.
fn shown(path: &Path) -> String {
    let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
    parts.join("/")
}

/// Names in a sentence, with this word before the last of them.
fn listed(names: &[String], word: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] => format!("{} {word} {last}", all.join(", ")),
    }
}

/// The files in a sentence that is true of them all. When there are many, it
/// names the first few and counts the rest.
fn few(mut paths: Vec<String>) -> String {
    if paths.len() > NAMED {
        let more = paths.len() - NAMED;
        paths.truncate(NAMED);
        paths.push(format!("{more} more"));
    }
    listed(&paths, "and")
}

/// Why there is no telling, when a file is there and is no use.
fn cannot_be_used(path: &Path, why: &str) -> String {
    format!("{} cannot be used: {}", shown(path), why.trim().replace('\n', ", "))
}

/// The lines of the files that say what runs on every change, without what is a
/// comment. A file that is not there, or cannot be read, has none.
fn commands(files: &[File]) -> impl Iterator<Item = (Location, &str)> {
    files
        .iter()
        .filter_map(|file| Some((file, file.text.as_ref().ok()?)))
        .flat_map(|(file, text)| {
            text.lines().enumerate().map(|(index, line)| {
                let line = line.trim_start();
                let place = Location {
                    path: shown(&file.path),
                    line: Some(index as u64 + 1),
                };
                (place, line.split(" #").next().unwrap_or(line))
            })
        })
        .filter(|(_, line)| !line.starts_with('#'))
}

/// Files of some names, read when they are first asked for.
type Texts = OnceLock<Result<Vec<File>, String>>;

/// Reads the settings of linters in one codebase, each file once.
pub struct Linters<'a> {
    codebase: &'a Path,
    files: &'a dyn FileGateway,
    biome_settings: Texts,
    biome_extended: OnceLock<Vec<File>>,
    packages: Texts,
    manifests: Texts,
    credo_settings: Texts,
    mix_projects: Texts,
    gates: OnceLock<Vec<File>>,
}

impl<'a> Linters<'a> {
    /// For the codebase with this root, among these files.
    pub fn of(codebase: &'a Path, files: &'a dyn FileGateway) -> Self {
        Self {
            codebase,
            files,
            biome_settings: Texts::new(),
            biome_extended: OnceLock::new(),
            packages: Texts::new(),
            manifests: Texts::new(),
            credo_settings: Texts::new(),
            mix_projects: Texts::new(),
            gates: OnceLock::new(),
        }
    }

    /// Whether the settings of a project switch these rules on, or why there is
    /// no telling.
    pub fn look(
        &self,
        tool: &str,
        rules: &[String],
        project: &Project,
    ) -> Result<Answered, String> {
        if rules.iter().any(|rule| rule.trim().is_empty()) {
            return Err(format!("The catalogue names a rule of {tool} that has no name"));
        }
        match tool {
            biome::NAME => {
                let settings = self.every(&self.biome_settings, &biome::SETTINGS)?;
                let packages = self.every(&self.packages, &[biome::PACKAGE])?;
                // These can have any name, so they are read by their paths.
                let extended = self.biome_extended.get_or_init(|| {
                    let paths = biome::extended(settings).into_iter();
                    paths.map(|path| self.read(path)).collect()
                });
                biome::look(rules, &project.folder, settings, extended, packages, self.gates())
            }
            clippy::NAME => {
                let manifests = self.every(&self.manifests, &[cargo::MANIFEST])?;
                clippy::look(rules, &project.folder, manifests, self.gates())
            }
            rustc::NAME => {
                let manifests = self.every(&self.manifests, &[cargo::MANIFEST])?;
                rustc::look(rules, &project.folder, manifests, self.gates())
            }
            credo::NAME => {
                let settings = self.every(&self.credo_settings, &[credo::SETTINGS])?;
                let mixes = self.every(&self.mix_projects, &[credo::PROJECT])?;
                credo::look(rules, &project.folder, settings, mixes, self.gates())
            }
            other => Err(format!(
                "assay cannot read the settings of '{other}'. It can read those of: {}",
                KNOWN.join(", ")
            )),
        }
    }

    fn read(&self, path: PathBuf) -> File {
        File::read(self.files, self.codebase, path)
    }

    /// Every file with one of these names in the codebase.
    fn every<'t>(&self, texts: &'t Texts, names: &[&str]) -> Result<&'t [File], String> {
        texts
            .get_or_init(|| {
                let mut files = vec![];
                for name in names {
                    let paths = ecosystems::files_named(self.files, self.codebase, name)
                        .map_err(|_| "The folders of the codebase cannot be read".to_owned())?;
                    files.extend(paths.into_iter().map(|path| self.read(path)));
                }
                Ok(files)
            })
            .as_deref()
            .map_err(Clone::clone)
    }

    /// The files that say what runs on every change.
    fn gates(&self) -> &[File] {
        self.gates.get_or_init(|| {
            let mut paths: Vec<PathBuf> = self
                .files
                .list(&self.codebase.join(WORKFLOWS))
                .unwrap_or_default()
                .iter()
                .filter_map(|path| Some(Path::new(WORKFLOWS).join(path.file_name()?)))
                .filter(|path| path.extension().is_some_and(|kind| kind == "yml" || kind == "yaml"))
                .collect();
            paths.sort();
            paths.push(GATES.into());
            paths.into_iter().map(|path| self.read(path)).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy_graph::files::MemoryFiles;
    use std::collections::BTreeSet;

    fn reason(tool: &str, rule: &str) -> String {
        Linters::of(Path::new("/nowhere"), &MemoryFiles::default())
            .look(tool, &[rule.to_owned()], &Project::at_root(BTreeSet::new()))
            .unwrap_err()
    }

    #[test]
    fn a_linter_that_cannot_be_read_is_named_beside_those_that_can() {
        assert_eq!(
            reason("rubocop", "Lint/Debugger"),
            "assay cannot read the settings of 'rubocop'. It can read those of: biome, clippy, credo, rustc"
        );
    }

    #[test]
    fn a_rule_with_no_name_gives_no_verdict() {
        assert_eq!(reason("clippy", " "), "The catalogue names a rule of clippy that has no name");
    }

    #[test]
    fn names_are_listed_as_in_a_sentence() {
        for (names, sentence) in [
            (&[][..], ""),
            (&["a"], "a"),
            (&["a", "b"], "a and b"),
            (&["a", "b", "c"], "a, b and c"),
        ] {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            assert_eq!(listed(&names, "and"), sentence);
        }
    }
}
