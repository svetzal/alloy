//! `assay validate`: whether a catalogue can be used, for whoever edits it.
//!
//! What makes a catalogue sound is decided in `alloy_graph::catalogue`. This
//! finds the catalogue and prints what was found.
use super::Answer;
use crate::{json, words::count};
use alloy_graph::{
    Revision,
    catalogue::{self, Examined, Problem, examine},
    files::FileGateway,
};
use alloy_workbench::{
    Common,
    catalogue::{Catalogue, State},
    computer::Computer,
};
use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// The exit code when the catalogue has problems.
const HAS_PROBLEMS: u8 = 1;

/// Look at the files on disk, because an editor wants to know before the
/// commit. A commit is read when one is named.
pub fn run(common: &Common, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let files = computer.files();
    let checkout = match &common.places.catalogue {
        Some(named) => named.clone(),
        None => {
            let here = computer.current_folder().context("the current folder cannot be read")?;
            around(&*files, &here).ok_or_else(|| {
                anyhow!(
                    "no catalogue is named, and this folder is not in one. Name a folder with --catalogue DIR, set ALLOY_CATALOGUE_DIR to one, or run this in a checkout of the catalogue"
                )
            })?
        }
    };
    let state = common.catalogue_revision.clone().map_or(State::WorkingFiles, State::Commit);
    let catalogue = Catalogue::open(&checkout, &state, computer)?;
    catalogue.must_have_intents()?;
    let examined = examine(&*files, &catalogue.folder)?;
    let revision = catalogue.revision();
    let code = if examined.problems.is_empty() {
        0
    } else {
        HAS_PROBLEMS
    };
    let json = json::report(
        "validate",
        json!({
            "catalogue": {
                "folder": catalogue.checkout(),
                "revision": revision,
                "working_files": catalogue.is_working_files(),
            },
            "examined": counts(&examined),
            "valid": examined.problems.is_empty(),
            "problems": examined.problems,
            "exit_code": code,
        }),
    );
    let text = format!(
        "{}\n\n{}{}\n",
        what_was_read(&catalogue, revision.as_ref()),
        list(&examined.problems),
        summary(&examined)
    );
    let notices = catalogue.left_out_notice().into_iter().collect();
    let mut answer = Answer::new(common.json, text, &json, notices);
    answer.code = code;
    Ok(answer)
}

/// The nearest catalogue around this folder. It does not look outside the
/// repository that this folder is in.
fn around(files: &dyn FileGateway, here: &Path) -> Option<PathBuf> {
    for folder in here.ancestors() {
        if catalogue::is_root(files, folder) {
            return Some(folder.to_owned());
        }
        if files.kind(&folder.join(".git")).is_some() {
            return None;
        }
    }
    None
}

fn what_was_read(catalogue: &Catalogue, revision: Option<&Revision>) -> String {
    let folder = catalogue.checkout().display();
    match revision {
        Some(revision) if !catalogue.is_working_files() => {
            format!("Read commit {} of {folder}.", revision.short())
        }
        Some(revision) if revision.is_clean() => {
            format!(
                "Read the files on disk in {folder}. They are those of commit {}.",
                revision.short()
            )
        }
        Some(_) => {
            format!("Read the files on disk in {folder}, with changes that are not committed.")
        }
        None => format!("Read the files on disk in {folder}."),
    }
}

/// Every problem under its file. Files with the same problems share one list.
fn list(problems: &[Problem]) -> String {
    let mut by_file: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for problem in problems {
        let field = problem.field.as_ref().map(|field| format!("{field}: ")).unwrap_or_default();
        by_file
            .entry(&problem.file)
            .or_default()
            .push(format!("  {field}{}\n    {}\n", problem.problem, problem.fix));
    }
    let mut groups: Vec<(Vec<&str>, Vec<String>)> = vec![];
    for (file, lines) in by_file {
        match groups.iter_mut().find(|(_, others)| *others == lines) {
            Some((files, _)) => files.push(file),
            None => groups.push((vec![file], lines)),
        }
    }
    groups
        .iter()
        .map(|(files, lines)| format!("{}\n{}\n", files.join("\n"), lines.concat()))
        .collect()
}

/// What was looked at. Claim files and packs are named only when the catalogue
/// has some.
fn counts(examined: &Examined) -> Value {
    let mut counts = json!({
        "records": examined.records,
        "checks": examined.checks,
        "ecosystems": examined.ecosystems,
    });
    if examined.claims > 0 {
        counts["claims"] = examined.claims.into();
    }
    if examined.packs > 0 {
        counts["packs"] = examined.packs.into();
    }
    counts
}

fn summary(examined: &Examined) -> String {
    let when_some = |number, one, many| match number {
        0 => String::new(),
        number => format!(", {}", count(number, one, many)),
    };
    let looked_at = format!(
        "{}{}{}, {} and {}",
        count(examined.records, "record", "records"),
        when_some(examined.claims, "claim file", "claim files"),
        when_some(examined.packs, "language pack", "language packs"),
        count(examined.checks, "check", "checks"),
        count(examined.ecosystems, "ecosystem", "ecosystems")
    );
    let problems = &examined.problems;
    if problems.is_empty() {
        return format!("The catalogue can be used. It has {looked_at}.");
    }
    let mut files: Vec<&str> = problems.iter().map(|problem| problem.file.as_str()).collect();
    files.dedup();
    format!(
        "Found {} in {}. Looked at {looked_at}.",
        count(problems.len(), "problem", "problems"),
        count(files.len(), "file", "files")
    )
}
