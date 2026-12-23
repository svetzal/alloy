//! Which projects a codebase has, and the ecosystems each is written in.
//!
//! The catalogue says how to recognize each ecosystem, in `ecosystems.toml` at
//! its root. An ecosystem is in a folder when any of its signatures is, and then
//! so is every ecosystem it implies. Every folder of the codebase is tried, apart
//! from hidden folders, what git ignores, other people's code and what a person
//! left out.
//!
//! The outermost folder with an ecosystem stands for that ecosystem in
//! everything below it, because a check reads the whole tree it is given. So a
//! folder inside a project is a project of its own only when it adds an
//! ecosystem.
//!
//! When a person named the ecosystems in the codebase's settings file, the whole
//! codebase is one project of those, and nothing is looked for. An empty list is
//! an answer too: the codebase is one project with no ecosystems, so only the
//! general intents are for it, and no check is.
//!
//! This only reads. It is here so that a page and a command line agree about
//! which intents are for a codebase.
use crate::{
    catalogue::{Fault, plain, way_back},
    domain::DomainModel,
    error::Error,
    files::FileGateway,
};
use files::Files;
use glob::Pattern;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

mod files;

/// The file in the catalogue that declares the ecosystems.
pub const FILE: &str = "ecosystems.toml";

/// The file at the root of a codebase where people write what only a person
/// can say about it. Only `ecosystems` and `leave_out` are read here.
pub const SETTINGS: &str = "assay.toml";

/// A folder of a codebase that is written in something the folders around it
/// are not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The folder, by its path from the root of the codebase. Empty for the
    /// root.
    pub folder: PathBuf,
    /// Every ecosystem it is written in.
    pub ecosystems: BTreeSet<String>,
    /// Those of its ecosystems that no project around it has. Checks for these
    /// run on this folder. Checks for the others run on a folder around it, and
    /// see this one too.
    pub checked: BTreeSet<String>,
}

impl Project {
    /// A codebase that is one project, at its root.
    ///
    /// ```
    /// use alloy_graph::ecosystems::Project;
    /// use std::collections::BTreeSet;
    ///
    /// let project = Project::at_root(BTreeSet::from(["rust".to_owned()]));
    /// // No project is around it, so checks for all its ecosystems run on it.
    /// assert_eq!(project.checked, project.ecosystems);
    /// ```
    pub fn at_root(ecosystems: BTreeSet<String>) -> Self {
        Self {
            folder: PathBuf::new(),
            checked: ecosystems.clone(),
            ecosystems,
        }
    }

    /// True when its folder is the root of the codebase.
    ///
    /// ```
    /// use alloy_graph::ecosystems::Project;
    /// use std::collections::BTreeSet;
    ///
    /// let whole = Project::at_root(BTreeSet::from(["rust".to_owned()]));
    /// let page = Project { folder: "apps/page".into(), ..whole.clone() };
    /// assert!(whole.is_root());
    /// assert!(!page.is_root());
    /// ```
    pub fn is_root(&self) -> bool {
        self.folder.as_os_str().is_empty()
    }

    /// The path of its folder from the root, with "." for the root.
    ///
    /// ```
    /// use alloy_graph::ecosystems::Project;
    /// use std::{collections::BTreeSet, path::Path};
    ///
    /// let whole = Project::at_root(BTreeSet::from(["rust".to_owned()]));
    /// assert_eq!(whole.place(), ".");
    ///
    /// // It has "/" between folders on every system, so a report is the same on each.
    /// let page = Project { folder: Path::new("apps").join("page"), ..whole };
    /// assert_eq!(page.place(), "apps/page");
    /// ```
    pub fn place(&self) -> String {
        if self.is_root() {
            return ".".into();
        }
        let parts: Vec<_> = self.folder.iter().map(|part| part.to_string_lossy()).collect();
        parts.join("/")
    }
}

/// The ecosystems of a whole codebase: those of all its projects.
///
/// ```
/// use alloy_graph::ecosystems::{Project, of_all};
/// use std::collections::BTreeSet;
///
/// let named = |names: &[&str]| -> BTreeSet<String> {
///     names.iter().map(|name| (*name).to_owned()).collect()
/// };
/// let projects = [
///     Project::at_root(named(&["rust"])),
///     Project {
///         folder: "apps/page".into(),
///         ecosystems: named(&["rust", "typescript"]),
///         checked: named(&["typescript"]),
///     },
/// ];
/// // One that several projects have is there once.
/// assert_eq!(of_all(&projects), named(&["rust", "typescript"]));
/// ```
pub fn of_all(projects: &[Project]) -> BTreeSet<String> {
    projects.iter().flat_map(|project| &project.ecosystems).cloned().collect()
}

/// Every file with this name in the folders of a codebase that are entered to
/// look for projects, by its path from the root and in order of folder.
///
/// It is for a check that reads files of a codebase, so that it sees the folders
/// that everything else does. What `leave_out` names is entered: that keeps
/// projects from being looked for there, and hides nothing from a check.
///
/// ```
/// use alloy_graph::{ecosystems::files_named, files::MemoryFiles};
/// use std::path::{Path, PathBuf};
///
/// let files = MemoryFiles::new([
///     ("/rates/Cargo.toml", ""),
///     ("/rates/crates/tax/Cargo.toml", ""),
///     ("/rates/target/package/tax/Cargo.toml", ""),
/// ]);
/// let found = files_named(&files, Path::new("/rates"), "Cargo.toml")?;
/// // Each path is from the root of the codebase, so join it to read the file.
/// assert_eq!(found, ["Cargo.toml", "crates/tax/Cargo.toml"].map(PathBuf::from));
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn files_named(
    files: &dyn FileGateway,
    codebase: &Path,
    name: &str,
) -> Result<Vec<PathBuf>, Error> {
    let root = files.resolve(codebase).map_err(|error| Error::io(codebase, error))?;
    Ok(Files::of(files, &root, BTreeSet::new()).named(name))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ecosystem {
    #[serde(default)]
    implies: Vec<String>,
    signatures: Vec<Signature>,
}

/// One way to recognize an ecosystem in a folder.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signature {
    /// A file or folder that exists, by its path from the folder.
    file: Option<String>,
    /// Text that the file holds.
    contains: Option<String>,
    /// A pattern that the name of something in the folder matches.
    glob: Option<String>,
    /// A pattern that the name of a file in the folder or below it matches.
    holds: Option<String>,
    /// Signatures that are all there.
    all: Option<Vec<Signature>>,
}

/// What a signature looks for.
enum Predicate<'a> {
    /// A file or folder, and the text it holds when that matters.
    File(&'a str, Option<&'a str>),
    /// Something in the folder with a name that matches.
    Glob(Pattern),
    /// A file in the folder or below it with a name that matches.
    Holds(Pattern),
    /// Each of these.
    All(Vec<Predicate<'a>>),
}

const NOT_A_SIGNATURE: &str =
    "a signature is one of file, file with contains, glob, holds, and all";

impl Signature {
    /// What it looks for. Fails, and says why, when it is not a signature.
    fn predicate(&self) -> Result<Predicate<'_>, String> {
        let pattern = |kind: &str, pattern: &str| {
            Pattern::new(pattern)
                .map_err(|error| format!("the {kind} '{pattern}' is not valid: {error}"))
        };
        match (&self.file, &self.contains, &self.glob, &self.holds, &self.all) {
            (Some(file), text, None, None, None) => {
                let inside = Path::new(file)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
                if file.is_empty() || !inside {
                    return Err(format!("the file '{file}' is not a path inside a codebase"));
                }
                Ok(Predicate::File(file, text.as_deref()))
            }
            (None, None, Some(name), None, None) => pattern("glob", name).map(Predicate::Glob),
            (None, None, None, Some(name), None) if name.contains('/') => {
                Err(format!("holds is the name of a file in any folder, and '{name}' has a '/'"))
            }
            (None, None, None, Some(name), None) => pattern("holds", name).map(Predicate::Holds),
            (None, None, None, None, Some(all)) if all.is_empty() => Err("all is empty".into()),
            (None, None, None, None, Some(all)) => {
                all.iter().map(Self::predicate).collect::<Result<_, _>>().map(Predicate::All)
            }
            _ => Err(NOT_A_SIGNATURE.into()),
        }
    }
}

impl Predicate<'_> {
    /// True when a folder has what this looks for.
    fn is_in(&self, files: &Files<'_>, folder: &Path) -> bool {
        match self {
            Self::File(file, None) => files.find(folder, file).is_some(),
            Self::File(file, Some(text)) => {
                files.text(folder, file).is_some_and(|content| content.contains(text))
            }
            Self::Glob(name) => files.has(folder, name),
            Self::Holds(name) => files.holds(folder, name),
            Self::All(all) => all.iter().all(|one| one.is_in(files, folder)),
        }
    }
}

/// What the settings file says about ecosystems. What else it holds is for
/// whoever runs the checks.
#[derive(Debug, Default, Deserialize)]
struct Settings {
    ecosystems: Option<Vec<String>>,
    #[serde(default)]
    leave_out: Vec<String>,
}

fn unusable(file: &str, why: impl std::fmt::Display) -> Error {
    Error::Reading(format!("{file} cannot be used: {why}"))
}

fn unusable_declaration(why: impl std::fmt::Display) -> Error {
    unusable(&format!("{FILE} of the catalogue"), why)
}

/// A TOML file, or the default when there is none.
fn read<T: Default + DeserializeOwned>(
    files: &dyn FileGateway,
    path: &Path,
    problem: impl Fn(String) -> Error,
) -> Result<T, Error> {
    if files.kind(path).is_none() {
        return Ok(T::default());
    }
    let text = files.read(path).map_err(|error| problem(error.to_string()))?;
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
            let field = format!("{name}.signatures");
            faults.extend(signature_faults(&field, std::mem::take(signatures)));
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

const SIGNATURE: &str = "Give at least one of { file = \"NAME\" }, { file = \"NAME\", contains = \"TEXT\" }, { glob = \"PATTERN\" }, { holds = \"PATTERN\" } and { all = [SIGNATURE, SIGNATURE] }.";

/// What is wrong in a list of signatures, which is this field.
fn signature_faults(field: &str, signatures: Vec<toml::Value>) -> Vec<Fault> {
    if signatures.is_empty() {
        return vec![Fault::in_field(
            field,
            "It is empty, so no codebase is recognized by it.",
            SIGNATURE,
        )];
    }
    let numbered = |(index, value)| signature_fault(&format!("{field}[{}]", index + 1), value);
    signatures.into_iter().enumerate().flat_map(numbered).collect()
}

fn signature_fault(field: &str, value: toml::Value) -> Vec<Fault> {
    let fault = |why: String| {
        vec![Fault::in_field(
            field,
            format!("It cannot be used: {why}"),
            SIGNATURE,
        )]
    };
    // Each signature inside another is looked at alone too.
    if let Some(toml::Value::Array(all)) = value.get("all") {
        if value.as_table().is_some_and(|table| table.len() > 1) {
            return fault(plain(NOT_A_SIGNATURE));
        }
        return signature_faults(&format!("{field}.all"), all.clone());
    }
    let signature: Signature = match value.try_into() {
        Ok(signature) => signature,
        Err(error) => return fault(plain(toml::de::Error::message(&error))),
    };
    if let Err(why) = signature.predicate() {
        return fault(plain(&why));
    }
    let texts = [&signature.contains, &signature.glob, &signature.holds];
    if texts.iter().any(|text| text.as_deref() == Some("")) {
        return fault("it looks for an empty text.".into());
    }
    vec![]
}

impl Ecosystems {
    /// Read what a catalogue declares. One that declares none recognizes none.
    fn read(files: &dyn FileGateway, catalogue: &Path) -> Result<Self, Error> {
        let declared: BTreeMap<String, Ecosystem> =
            read(files, &catalogue.join(FILE), unusable_declaration)?;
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

    /// The projects of a codebase with these files, the outer before the inner.
    fn projects(&self, files: &Files<'_>) -> Result<Vec<Project>, Error> {
        let mut signatures = vec![];
        for (name, ecosystem) in &self.0 {
            for signature in &ecosystem.signatures {
                let predicate = signature
                    .predicate()
                    .map_err(|why| unusable_declaration(format!("{name}: {why}")))?;
                signatures.push((name, predicate));
            }
        }
        let mut projects: Vec<Project> = vec![];
        for folder in files.folders() {
            let found = signatures.iter().filter(|(_, predicate)| predicate.is_in(files, folder));
            let ecosystems = self.with_implied(found.map(|(name, _)| (*name).clone()).collect());
            let mut checked = ecosystems.clone();
            for around in projects.iter().filter(|project| folder.starts_with(&project.folder)) {
                checked.retain(|name| !around.ecosystems.contains(name));
            }
            if !checked.is_empty() {
                projects.push(Project {
                    folder: folder.to_owned(),
                    ecosystems,
                    checked,
                });
            }
        }
        Ok(projects)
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

/// The folders in which a person said to look for no project, in full. `root` is
/// in full too.
fn left_out(
    files: &dyn FileGateway,
    root: &Path,
    named: &[String],
) -> Result<BTreeSet<PathBuf>, Error> {
    named
        .iter()
        .map(|name| {
            let refused = |why: &str| {
                unusable(
                    SETTINGS,
                    format!(
                        "leave_out names '{name}', {why}. Name each folder by its path from the root of the codebase, such as prototypes"
                    ),
                )
            };
            if Path::new(name).is_absolute() {
                return Err(refused("which is not a path from the root of the codebase"));
            }
            let folder =
                files.resolve(&root.join(name)).map_err(|_| refused("which does not exist"))?;
            if folder == root {
                return Err(refused("which is the root itself"));
            }
            if !folder.starts_with(root) {
                return Err(refused("which is not inside the codebase"));
            }
            if !files.is_folder(&folder) {
                return Err(refused("which is not a folder"));
            }
            Ok(folder)
        })
        .collect()
}

/// The projects of a codebase, the outer before the inner. There is one at its
/// root with the ecosystems that a person named in its settings, or there are
/// those that the catalogue recognizes. The model is of the catalogue.
///
/// `ecosystems = []` in the settings is meant. It gives one project at the root
/// with no ecosystems, for which only the general intents are, and it does not
/// fail as a codebase that is not recognized does.
///
/// It fails, with what to do next, when nothing is recognized
/// ([`Error::NotRecognized`]), when a person
/// named an ecosystem that the catalogue does not have or a folder that cannot
/// be left out, and when either file cannot be used.
///
/// ```
/// use alloy_graph::{DomainModel, Error, ecosystems::of_codebase, files::MemoryFiles};
/// use std::path::Path;
///
/// let files = MemoryFiles::new([
///     ("/catalogue/ecosystems.toml", "[rust]\nsignatures = [{ file = 'Cargo.toml' }]"),
///     ("/rates/server/Cargo.toml", "[package]"),
///     ("/notes/README.md", "Notes"),
/// ]);
/// let catalogue = Path::new("/catalogue");
/// let model = DomainModel::default();
/// let projects = of_codebase(&files, catalogue, Path::new("/rates"), &model)?;
/// assert_eq!(projects.len(), 1);
/// assert_eq!(projects[0].place(), "server");
///
/// // A caller that can go on without projects does so only for this error.
/// let unknown = of_codebase(&files, catalogue, Path::new("/notes"), &model);
/// assert!(matches!(unknown, Err(Error::NotRecognized(_))));
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn of_codebase(
    files: &dyn FileGateway,
    catalogue: &Path,
    codebase: &Path,
    model: &DomainModel,
) -> Result<Vec<Project>, Error> {
    let declared = Ecosystems::read(files, catalogue)?;
    let settings: Settings =
        read(files, &codebase.join(SETTINGS), |error: String| unusable(SETTINGS, error))?;
    if let Some(named) = settings.ecosystems {
        if !settings.leave_out.is_empty() {
            return Err(unusable(
                SETTINGS,
                "it has both ecosystems and leave_out. Where ecosystems says what the whole codebase is written in, no projects are looked for, so there is nothing to leave out. Take one of the two out",
            ));
        }
        let mut known = model.checked_languages();
        known.extend(declared.0.keys().cloned());
        if let Some(unknown) = named.iter().find(|name| !known.contains(*name)) {
            let known: Vec<String> = known.into_iter().collect();
            return Err(Error::Reading(format!(
                "{SETTINGS} names the ecosystem '{unknown}', which the catalogue does not have. It has: {}",
                known.join(", ")
            )));
        }
        return Ok(vec![Project::at_root(declared.with_implied(named))]);
    }
    let root = files.resolve(codebase).map_err(|error| Error::io(codebase, error))?;
    let left_out = left_out(files, &root, &settings.leave_out)?;
    let projects = declared.projects(&Files::of(files, &root, left_out))?;
    if projects.is_empty() {
        return Err(Error::NotRecognized(format!(
            "the catalogue does not recognize what this codebase is written in, at its root or in a folder below it, so there is no telling which intents and checks are for it. To name it, write a line such as ecosystems = [\"rust\"] in {SETTINGS} at the root of the codebase"
        )));
    }
    Ok(projects)
}
