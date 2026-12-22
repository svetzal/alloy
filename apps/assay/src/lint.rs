//! Checks that name rules of a linter, answered from the settings of a codebase.
//!
//! No linter is run and nothing is built. This says whether the settings switch
//! the rules on, and it leaves to a person what settings cannot show. It reads
//! the files, and hands their texts to the module of the linter, which decides.
//!
//! To read the settings of another linter, add a module beside [`clippy`] and an
//! arm to [`Linters::look`].
mod clippy;

use crate::checks::Answered;
use alloy_graph::ecosystems::{self, Project};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// The linters whose settings can be read, by the names that intents use.
const KNOWN: [&str; 1] = [clippy::NAME];

/// The folder of the workflows of GitHub Actions.
const WORKFLOWS: &str = ".github/workflows";
/// The file with the gates of a maintenance run.
const GATES: &str = ".hone-gates.json";

/// A file of the codebase, by its path from the root.
struct File {
    path: PathBuf,
    /// What it holds, or why it cannot be read.
    text: Result<String, String>,
}

impl File {
    fn read(codebase: &Path, path: PathBuf) -> Self {
        // The message of the system does not have the full path in it.
        let text = fs::read_to_string(codebase.join(&path)).map_err(|error| error.to_string());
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

/// Reads the settings of linters in one codebase, each file once.
pub struct Linters<'a> {
    codebase: &'a Path,
    manifests: OnceLock<Result<Vec<File>, String>>,
    gates: OnceLock<Vec<File>>,
}

impl<'a> Linters<'a> {
    /// For the codebase with this root.
    pub fn of(codebase: &'a Path) -> Self {
        Self {
            codebase,
            manifests: OnceLock::new(),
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
            clippy::NAME => {
                let manifests = self
                    .manifests
                    .get_or_init(|| self.every(clippy::MANIFEST))
                    .as_ref()
                    .map_err(Clone::clone)?;
                clippy::look(rules, &project.folder, manifests, self.gates())
            }
            other => Err(format!(
                "assay cannot read the settings of '{other}'. It can read those of: {}",
                KNOWN.join(", ")
            )),
        }
    }

    /// Every file of this name in the codebase.
    fn every(&self, name: &str) -> Result<Vec<File>, String> {
        let paths = ecosystems::files_named(self.codebase, name)
            .map_err(|_| "The folders of the codebase cannot be read".to_owned())?;
        Ok(paths.into_iter().map(|path| File::read(self.codebase, path)).collect())
    }

    /// The files that say what runs on every change.
    fn gates(&self) -> &[File] {
        self.gates.get_or_init(|| {
            let mut paths: Vec<PathBuf> = fs::read_dir(self.codebase.join(WORKFLOWS))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| Path::new(WORKFLOWS).join(entry.file_name()))
                .filter(|path| path.extension().is_some_and(|kind| kind == "yml" || kind == "yaml"))
                .collect();
            paths.sort();
            paths.push(GATES.into());
            paths.into_iter().map(|path| File::read(self.codebase, path)).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn reason(tool: &str, rule: &str) -> String {
        Linters::of(Path::new("/nowhere"))
            .look(tool, &[rule.to_owned()], &Project::at_root(BTreeSet::new()))
            .unwrap_err()
    }

    #[test]
    fn a_linter_that_cannot_be_read_is_named_beside_those_that_can() {
        assert_eq!(
            reason("credo", "Credo.Check.Warning.IoInspect"),
            "assay cannot read the settings of 'credo'. It can read those of: clippy"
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
