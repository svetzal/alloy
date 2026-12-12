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
use crate::{
    catalogue::{Fault, plain, way_back},
    domain::DomainModel,
    error::Error,
};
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

/// What a signature looks for.
enum Predicate<'a> {
    /// A file or folder, and the text it holds when that matters.
    File(&'a str, Option<&'a str>),
    /// Something at the root with a name that matches.
    Glob(Pattern),
}

impl Signature {
    /// What it looks for. Fails, and says why, when it is not a signature.
    fn predicate(&self) -> Result<Predicate<'_>, String> {
        match (&self.file, &self.contains, &self.glob) {
            (Some(file), text, None) => {
                let inside = Path::new(file)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
                if file.is_empty() || !inside {
                    return Err(format!("the file '{file}' is not a path inside a codebase"));
                }
                Ok(Predicate::File(file, text.as_deref()))
            }
            (None, None, Some(pattern)) => Pattern::new(pattern)
                .map(Predicate::Glob)
                .map_err(|error| format!("the glob '{pattern}' is not valid: {error}")),
            _ => Err("a signature is a file, a file with contains, or a glob".into()),
        }
    }

    /// True when the codebase has it. Fails, and says why, when it is not a
    /// signature.
    fn is_there(&self, root: &Path) -> Result<bool, String> {
        Ok(match self.predicate()? {
            Predicate::File(file, None) => root.join(file).exists(),
            Predicate::File(file, Some(text)) => {
                fs::read_to_string(root.join(file)).is_ok_and(|content| content.contains(text))
            }
            Predicate::Glob(pattern) => fs::read_dir(root)
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| pattern.matches(&entry.file_name().to_string_lossy())),
        })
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

/// What the file of a catalogue declares, as far as it can be read.
pub(crate) struct Declared {
    /// The name of every table, also of one that cannot be read.
    pub(crate) names: BTreeSet<String>,
    /// Those that can be read, without their signatures.
    readable: Ecosystems,
}

impl Declared {
    /// True when an ecosystem implies another, directly or through others, and
    /// when one of the two cannot be read, because then nobody can tell.
    pub(crate) fn implies(&self, inner: &str, outer: &str) -> bool {
        let known = |name: &str| self.readable.0.contains_key(name);
        !known(inner)
            || !known(outer)
            || self.readable.with_implied(vec![inner.to_owned()]).contains(outer)
    }
}

/// Read the text of the file, with everything in it that is wrong. Fails when
/// it is not TOML, because then nothing in it can be read.
pub(crate) fn examine(text: &str) -> Result<(Declared, Vec<Fault>), Fault> {
    let tables: toml::Table =
        toml::from_str(text).map_err(|error| Fault::not_toml(text, &error))?;
    let names: BTreeSet<String> = tables.keys().cloned().collect();
    let mut faults = vec![];
    let mut readable = BTreeMap::new();
    for (name, mut value) in tables {
        // Each signature is read alone, so that one at fault hides no other.
        if let Some(signatures) = value.get_mut("signatures").and_then(toml::Value::as_array_mut) {
            faults.extend(signature_faults(&name, std::mem::take(signatures)));
        }
        match value.try_into::<Ecosystem>() {
            Ok(ecosystem) => {
                readable.insert(name, ecosystem);
            }
            Err(error) => faults.push(Fault::in_field(
                name,
                format!("It cannot be used: {}", plain(error.message())),
                "Write it as a table with signatures, and with implies when it needs another ecosystem.",
            )),
        }
    }
    let readable = Ecosystems(readable);
    for (name, ecosystem) in &readable.0 {
        for unknown in ecosystem.implies.iter().filter(|implied| !names.contains(*implied)) {
            faults.push(Fault::in_field(
                format!("{name}.implies"),
                format!("It implies '{unknown}', which is not declared."),
                format!("Add a table [{unknown}], or take the name out."),
            ));
        }
        let implied = |name: &str| {
            readable.0.get(name).into_iter().flat_map(|one| one.implies.clone()).collect()
        };
        if let Some(circle) = way_back(name, implied) {
            faults.push(Fault::in_field(
                format!("{name}.implies"),
                format!("It implies itself: {}.", circle.join(", then ")),
                "Let the narrower ecosystem imply the broader one, and not the other way.",
            ));
        }
    }
    Ok((Declared { names, readable }, faults))
}

const SIGNATURE: &str = "Give at least one of { file = \"NAME\" }, { file = \"NAME\", contains = \"TEXT\" } and { glob = \"PATTERN\" }.";

fn signature_faults(name: &str, signatures: Vec<toml::Value>) -> Vec<Fault> {
    if signatures.is_empty() {
        return vec![Fault::in_field(
            format!("{name}.signatures"),
            "It is empty, so no codebase is recognized by it.",
            SIGNATURE,
        )];
    }
    let check = |value: toml::Value| -> Result<(), String> {
        let signature: Signature =
            value.try_into().map_err(|error: toml::de::Error| plain(error.message()))?;
        signature.predicate().map_err(|why| plain(&why))?;
        if [&signature.contains, &signature.glob]
            .iter()
            .any(|text| text.as_deref() == Some(""))
        {
            return Err("it looks for an empty text.".into());
        }
        Ok(())
    };
    signatures
        .into_iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let why = check(value).err()?;
            let field = format!("{name}.signatures[{}]", index + 1);
            Some(Fault::in_field(field, format!("It cannot be used: {why}"), SIGNATURE))
        })
        .collect()
}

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
            "the catalogue does not recognize what this codebase is written in, so there is no telling which intents and checks are for it. To name it, write a line such as ecosystems = [\"rust\"] in {SETTINGS} at the root of the codebase"
        )));
    }
    Ok(found)
}
