//! The checks of the language packs, and the fixtures that prove them, as the files of
//! a catalogue have them.
//!
//! `packs/<language>/checks/` has the programs. A fixture set is a folder
//! `packs/<language>/fixtures/<set>/` with an `expected.json`, which says what each check
//! has to find in each arm. An arm is a folder of the set, with code to look at.
use alloy_graph::files::{FileGateway, FileKind};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// The folder of a catalogue that holds its language packs.
const PACKS: &str = "packs";
/// The file that makes a folder a fixture set.
const EXPECTED: &str = "expected.json";

/// A language pack that has checks or fixtures.
#[derive(Debug)]
pub struct Pack {
    /// The name of its folder.
    pub language: String,
    /// Its programs, by path.
    pub programs: Vec<EntryPoint>,
    /// Its fixture sets, by name.
    pub sets: Vec<FixtureSet>,
}

/// A program that is a check.
#[derive(Debug)]
pub struct EntryPoint {
    /// The name of its file, without the extension. Fixtures name it so.
    pub name: String,
    /// Its path in the catalogue.
    pub run: String,
}

/// Code to try checks on.
#[derive(Debug)]
pub struct FixtureSet {
    /// The name of its folder.
    pub name: String,
    /// Its folder, in full.
    pub folder: PathBuf,
    /// The path of its `expected.json` in the catalogue.
    pub file: String,
    /// What that says, or why it cannot be read.
    pub expected: Result<Expected, String>,
}

/// What an `expected.json` says.
#[derive(Debug, Deserialize)]
pub struct Expected {
    /// The settings that every check of the set is given.
    #[serde(default)]
    pub check_config: Map<String, Value>,
    /// What each check has to answer, by its name and then by arm.
    #[serde(default)]
    pub validators: BTreeMap<String, BTreeMap<String, Expectation>>,
}

/// What a check has to answer for one arm.
#[derive(Debug, Deserialize)]
#[serde(try_from = "Map<String, Value>")]
pub enum Expectation {
    /// A verdict with these fields. It can have others.
    Verdict(Map<String, Value>),
    /// No verdict, with this as the first line on standard error.
    Refusal(String),
}

impl TryFrom<Map<String, Value>> for Expectation {
    type Error = &'static str;

    fn try_from(mut fields: Map<String, Value>) -> Result<Self, Self::Error> {
        match fields.remove("unchecked") {
            Some(Value::String(line)) => Ok(Self::Refusal(line)),
            Some(_) => Err("\"unchecked\" is not a text"),
            None => Ok(Self::Verdict(fields)),
        }
    }
}

/// Every language pack with checks or fixtures, by name. It is an error when a folder
/// cannot be read. An `expected.json` that cannot be read is not: the pack says so.
pub fn read(files: &dyn FileGateway, catalogue: &Path) -> Result<Vec<Pack>> {
    let mut packs = vec![];
    for (language, folder) in listed(files, &catalogue.join(PACKS))? {
        let pack = Pack {
            programs: entry_points(files, &language, &folder.join("checks"))?,
            sets: fixture_sets(files, &language, &folder.join("fixtures"))?,
            language,
        };
        if !pack.programs.is_empty() || !pack.sets.is_empty() {
            packs.push(pack);
        }
    }
    Ok(packs)
}

/// What is directly in a folder, by name. Nothing when there is no such folder.
fn listed(files: &dyn FileGateway, folder: &Path) -> Result<Vec<(String, PathBuf)>> {
    if !files.is_folder(folder) {
        return Ok(vec![]);
    }
    let found = files
        .list(folder)
        .with_context(|| format!("the folder {} cannot be read", folder.display()))?;
    let mut named: Vec<_> = found
        .into_iter()
        .filter_map(|path| Some((path.file_name()?.to_string_lossy().into_owned(), path)))
        .collect();
    named.sort();
    Ok(named)
}

fn entry_points(files: &dyn FileGateway, language: &str, folder: &Path) -> Result<Vec<EntryPoint>> {
    let programs = listed(files, folder)?
        .into_iter()
        .filter(|(_, path)| files.kind(path) == Some(FileKind::File) && files.is_executable(path));
    Ok(programs
        .map(|(file, path)| EntryPoint {
            name: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            run: format!("{PACKS}/{language}/checks/{file}"),
        })
        .collect())
}

fn fixture_sets(files: &dyn FileGateway, language: &str, folder: &Path) -> Result<Vec<FixtureSet>> {
    let sets = listed(files, folder)?.into_iter().filter_map(|(name, folder)| {
        let path = folder.join(EXPECTED);
        (files.kind(&path) == Some(FileKind::File)).then(|| FixtureSet {
            file: format!("{PACKS}/{language}/fixtures/{name}/{EXPECTED}"),
            name,
            folder,
            expected: files
                .read(&path)
                .map_err(|error| error.to_string())
                .and_then(|text| serde_json::from_str(&text).map_err(|error| error.to_string())),
        })
    });
    Ok(sets.collect())
}
