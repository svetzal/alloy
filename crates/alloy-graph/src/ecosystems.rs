//! Which ecosystems a codebase belongs to.
//!
//! The catalogue says how to recognize each ecosystem, in `ecosystems.toml` at
//! its root. An ecosystem is there when any of its signatures is, and then so
//! is every ecosystem it implies. Only the root of the codebase is looked at.
//! When a person named the ecosystems in the codebase's settings file, those
//! stand in place of what the catalogue recognizes.
//!
//! This only reads. It is here so that a page and a command line agree about
//! which intents are for a codebase.
use crate::{domain::DomainModel, error::Error};
use glob::Pattern;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path},
};

/// The file in the catalogue that declares the ecosystems.
pub const FILE: &str = "ecosystems.toml";

/// The file at the root of a codebase where people write what only a person
/// can say about it. Only its `ecosystems` are read here.
pub const SETTINGS: &str = "assay.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ecosystem {
    #[serde(default)]
    implies: Vec<String>,
    signatures: Vec<Signature>,
}

/// One way to recognize an ecosystem.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signature {
    /// A file or folder that exists, by its path from the root.
    file: Option<String>,
    /// Text that the file holds.
    contains: Option<String>,
    /// A pattern that the name of something at the root matches.
    glob: Option<String>,
}

impl Signature {
    /// True when the codebase has it. Fails, and says why, when it is not a
    /// signature.
    fn is_there(&self, root: &Path) -> Result<bool, String> {
        match (&self.file, &self.contains, &self.glob) {
            (Some(file), text, None) => {
                let inside = Path::new(file)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
                if file.is_empty() || !inside {
                    return Err(format!("the file '{file}' is not a path inside a codebase"));
                }
                let path = root.join(file);
                Ok(match text {
                    None => path.exists(),
                    Some(text) => {
                        fs::read_to_string(path).is_ok_and(|content| content.contains(text))
                    }
                })
            }
            (None, None, Some(pattern)) => {
                let pattern = Pattern::new(pattern)
                    .map_err(|error| format!("the glob '{pattern}' is not valid: {error}"))?;
                Ok(fs::read_dir(root)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|entry| pattern.matches(&entry.file_name().to_string_lossy())))
            }
            _ => Err("a signature is a file, a file with contains, or a glob".into()),
        }
    }
}

/// What the settings file says about ecosystems. What else it holds is for
/// whoever runs the checks.
#[derive(Debug, Default, Deserialize)]
struct Settings {
    ecosystems: Option<Vec<String>>,
}

fn unusable(file: &str, why: impl std::fmt::Display) -> Error {
    Error::Reading(format!("{file} cannot be used: {why}"))
}

fn unusable_declaration(why: impl std::fmt::Display) -> Error {
    unusable(&format!("{FILE} of the catalogue"), why)
}

/// A TOML file, or the default when there is none.
fn read<T: Default + DeserializeOwned>(
    path: &Path,
    problem: impl Fn(String) -> Error,
) -> Result<T, Error> {
    if !path.exists() {
        return Ok(T::default());
    }
    let text = fs::read_to_string(path).map_err(|error| problem(error.to_string()))?;
    toml::from_str(&text).map_err(|error| problem(error.to_string()))
}

/// The ecosystems a catalogue declares.
struct Ecosystems(BTreeMap<String, Ecosystem>);

impl Ecosystems {
    /// Read what a catalogue declares. One that declares none recognizes none.
    fn read(catalogue: &Path) -> Result<Self, Error> {
        let declared: BTreeMap<String, Ecosystem> =
            read(&catalogue.join(FILE), unusable_declaration)?;
        for (name, ecosystem) in &declared {
            if let Some(unknown) =
                ecosystem.implies.iter().find(|name| !declared.contains_key(*name))
            {
                return Err(unusable_declaration(format!(
                    "{name} implies {unknown}, which is not declared"
                )));
            }
        }
        Ok(Self(declared))
    }

    /// The ecosystems whose signatures a codebase has, with all they imply.
    fn detect(&self, root: &Path) -> Result<BTreeSet<String>, Error> {
        let mut found = vec![];
        for (name, ecosystem) in &self.0 {
            for signature in &ecosystem.signatures {
                if signature
                    .is_there(root)
                    .map_err(|why| unusable_declaration(format!("{name}: {why}")))?
                {
                    found.push(name.clone());
                    break;
                }
            }
        }
        Ok(self.with_implied(found))
    }

    /// These ecosystems and every one they imply.
    fn with_implied(&self, mut names: Vec<String>) -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        while let Some(name) = names.pop() {
            if let Some(ecosystem) = self.0.get(&name) {
                names.extend(ecosystem.implies.iter().filter(|name| !all.contains(*name)).cloned());
            }
            all.insert(name);
        }
        all
    }
}

/// The ecosystems of a codebase: those a person named in its settings, or
/// those the catalogue recognizes, with every one they imply. The model is of
/// the catalogue.
///
/// It fails, with what to do next, when nothing is recognized, when a person
/// named an ecosystem that the catalogue does not have, and when either file
/// cannot be used.
pub fn of_codebase(
    catalogue: &Path,
    codebase: &Path,
    model: &DomainModel,
) -> Result<BTreeSet<String>, Error> {
    let declared = Ecosystems::read(catalogue)?;
    let settings: Settings =
        read(&codebase.join(SETTINGS), |error: String| unusable(SETTINGS, error))?;
    if let Some(named) = settings.ecosystems {
        let mut known = model.checked_languages();
        known.extend(declared.0.keys().cloned());
        if let Some(unknown) = named.iter().find(|name| !known.contains(*name)) {
            let known: Vec<String> = known.into_iter().collect();
            return Err(Error::Reading(format!(
                "{SETTINGS} names the ecosystem '{unknown}', which the catalogue does not have. It has: {}",
                known.join(", ")
            )));
        }
        return Ok(declared.with_implied(named));
    }
    let found = declared.detect(codebase)?;
    if found.is_empty() {
        return Err(Error::Reading(format!(
            "the catalogue does not recognize what this codebase is written in, so there is no telling which intents and checks are for it. Name it in {SETTINGS} at the root of the codebase, such as: ecosystems = [\"rust\"]"
        )));
    }
    Ok(found)
}
