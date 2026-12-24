//! Whether a catalogue can be used: every problem in its records, in its claim
//! files, in its language packs, in its `ecosystems.toml` and in the checks that
//! its records and packs name.
//!
//! This uses the types and the rules that the rest of the library reads a
//! catalogue with, so that what is found sound here is what can be used. It
//! only reads, and it runs no check.
use crate::{
    claim_files::{self, CASE_OF, ClaimFile},
    domain::{ClaimKind, Status, folders_of_key},
    ecosystems::{self, Declared},
    error::Error,
    files::{self, FileGateway, FileKind},
    pack_files::{self, Known, PackCheck},
    projection::{
        self, CLAIM, CLAIM_TARGET, CatalogueFile, Evidence, Reason, Record, SPECIALIZES, TARGET,
        THREAT_CASE_OF,
    },
    record_homes::RecordHomes,
    vocab,
};
use serde::de::DeserializeOwned;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Component, Path, PathBuf},
};

/// Something wrong in one file of a catalogue.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Problem {
    /// The file, by its path from the root of the catalogue.
    pub file: String,
    /// Where in the file, such as `evidence[2].run`. The first entry of a list
    /// is 1. `None` when it is about the file as a whole.
    pub field: Option<String>,
    /// What is wrong, in a sentence.
    pub problem: String,
    /// What to do about it, in a sentence.
    pub fix: String,
}

/// What was looked at, and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Examined {
    /// The number of record files.
    pub records: usize,
    /// The number of files that hold a claim of their own.
    pub claims: usize,
    /// The number of language packs with a `pack.toml` or a folder of records.
    pub packs: usize,
    /// The number of checks that the records and the packs name.
    pub checks: usize,
    /// The number of ecosystems that are declared.
    pub ecosystems: usize,
    /// Every problem, by file, and in one file in the order it was found.
    pub problems: Vec<Problem>,
}

/// Something wrong in a file that the reader of the fault knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fault {
    pub(crate) field: Option<String>,
    pub(crate) what: String,
    pub(crate) fix: String,
}

impl Fault {
    /// A fault in one field.
    pub(crate) fn in_field(
        field: impl Into<String>,
        what: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            field: Some(field.into()),
            what: what.into(),
            fix: fix.into(),
        }
    }

    /// A fault of a file as a whole.
    pub(crate) fn of_file(what: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            field: None,
            what: what.into(),
            fix: fix.into(),
        }
    }

    /// The text of a file is not TOML.
    pub(crate) fn not_toml(text: &str, error: &toml::de::Error) -> Self {
        let before = error.span().and_then(|span| text.get(..span.start)).unwrap_or_default();
        let line = before.matches('\n').count() + 1;
        Self::of_file(
            format!("Line {line} is not valid TOML: {}", plain(error.message())),
            "Correct that line. What else is wrong in this file cannot be seen until then.",
        )
    }
}

/// The message of a library as the end of a sentence.
pub(crate) fn plain(message: &str) -> String {
    format!("{}.", message.trim().trim_end_matches('.').replace('\n', ", "))
}

/// The shortest way from a name back to itself, with the name at both ends.
pub(crate) fn way_back(start: &str, next: impl Fn(&str) -> Vec<String>) -> Option<Vec<String>> {
    let mut came_from: BTreeMap<String, String> = BTreeMap::new();
    let mut waiting = VecDeque::from([start.to_owned()]);
    while let Some(name) = waiting.pop_front() {
        for found in next(&name) {
            if found == start {
                let mut way = vec![found, name];
                while let Some(before) = way.last().and_then(|last| came_from.get(last)) {
                    way.push(before.clone());
                }
                way.reverse();
                return Some(way);
            }
            if !came_from.contains_key(&found) {
                came_from.insert(found.clone(), name.clone());
                waiting.push_back(found);
            }
        }
    }
    None
}

/// The program that a record names as a check, which must be a file of the
/// catalogue. `catalogue` is its root, in full.
///
/// ```
/// use alloy_graph::{catalogue::check_program, files::MemoryFiles};
/// use std::path::Path;
///
/// let files = MemoryFiles::new([("/catalogue/packs/rust/checks/lints.sh", "#!/bin/sh")]);
/// // In full, because the program is compared with it after links are followed.
/// let catalogue = Path::new("/catalogue");
/// let program = check_program(&files, catalogue, "packs/rust/checks/lints.sh")?;
/// assert_eq!(program, Path::new("/catalogue/packs/rust/checks/lints.sh"));
///
/// // A path that could lead out of the catalogue is refused before anything is
/// // looked for.
/// assert_eq!(
///     check_program(&files, catalogue, "../elsewhere/lints.sh").unwrap_err(),
///     "The check ../elsewhere/lints.sh is not a path inside the catalogue"
/// );
/// # Ok::<(), String>(())
/// ```
pub fn check_program(
    files: &dyn FileGateway,
    catalogue: &Path,
    run: &str,
) -> Result<PathBuf, String> {
    let relative = Path::new(run);
    let named =
        !run.is_empty() && relative.components().all(|part| matches!(part, Component::Normal(_)));
    if !named {
        return Err(format!("The check {run} is not a path inside the catalogue"));
    }
    let program = files
        .resolve(&catalogue.join(relative))
        .map_err(|_| format!("The catalogue has no file {run}"))?;
    if !program.starts_with(catalogue) || files.kind(&program) != Some(FileKind::File) {
        return Err(format!("The check {run} is not a file inside the catalogue"));
    }
    Ok(program)
}

/// Why a check that a record names cannot be run, and what to do.
fn check_fault(files: &dyn FileGateway, catalogue: &Path, run: &str) -> Option<(String, String)> {
    match check_program(files, catalogue, run) {
        Err(why) => Some((
            plain(&why),
            "Name a file of the catalogue by its path from the root, such as packs/rust/checks/name.sh."
                .into(),
        )),
        Ok(program) if !files.is_executable(&program) => Some((
            format!("The file {run} is not executable, so the check cannot be run."),
            format!("Run: chmod +x {run}"),
        )),
        Ok(_) => None,
    }
}

/// True when the folder is the root of a catalogue. That of a language pack has
/// records too, and is a part of one.
///
/// Give the folder in full. A pack is known by the folders above it.
///
/// ```
/// use alloy_graph::{catalogue::is_root, files::MemoryFiles};
/// use std::path::Path;
///
/// let files = MemoryFiles::new([
///     ("/catalogue/intents/team/a.toml", ""),
///     ("/catalogue/packs/rust/intents/team/rust/b.toml", ""),
/// ]);
/// // Find the catalogue that a folder is in.
/// let here = Path::new("/catalogue/packs/rust/intents");
/// let root = here.ancestors().find(|folder| is_root(&files, folder));
/// assert_eq!(root, Some(Path::new("/catalogue")));
/// ```
pub fn is_root(files: &dyn FileGateway, folder: &Path) -> bool {
    projection::has_records(files, folder) && !projection::is_pack(files, folder)
}

/// Look at a whole catalogue. Fails when there is none, when a folder of it
/// cannot be read and when it has no record.
///
/// What is wrong in the files is not an error. It is in the answer.
///
/// ```
/// use alloy_graph::{catalogue::examine, files::MemoryFiles};
/// use std::path::Path;
///
/// let files = MemoryFiles::new([("/catalogue/intents/team/small-modules.toml", "title = ")]);
/// let examined = examine(&files, Path::new("/catalogue"))?;
/// assert_eq!(examined.records, 1);
/// let problem = &examined.problems[0];
/// assert_eq!(problem.file, "intents/team/small-modules.toml");
/// // It is about the file as a whole.
/// assert_eq!(problem.field, None);
/// assert!(problem.problem.starts_with("Line 1 is not valid TOML"));
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn examine(files: &dyn FileGateway, root: &Path) -> Result<Examined, Error> {
    let root = files.resolve(root).map_err(|error| Error::io(root, error))?;
    if !files.is_folder(&root.join("intents")) {
        return Err(Error::Reading(format!(
            "{} has no intents folder, so it is not a catalogue of intents",
            root.display()
        )));
    }
    let found = projection::catalogue_files(files, &root)?;
    let texts: Texts = found
        .used
        .into_iter()
        .map(|(file, path)| (file, files.read(&path).map_err(|error| error.to_string())))
        .collect();
    if !texts.keys().any(|file| matches!(file, CatalogueFile::Intent { .. })) {
        return Err(Error::Reading(format!(
            "the catalogue in {} has no records. They are the TOML files in its intents folder and in those of its packs",
            root.display()
        )));
    }
    let layout = Layout {
        // Those with a pack are among the files.
        bare_packs: found
            .packs
            .into_iter()
            .filter(|pack| !texts.contains_key(&CatalogueFile::Pack(pack.clone())))
            .collect(),
        record_packs: found.homes.packs().cloned().collect(),
        unused: found.unused,
    };
    Ok(look_at(&texts, layout, declaration(files, &root), &|run| {
        check_fault(files, &root, run)
    }))
}

/// The declaration of ecosystems as it is on disk, when there is one.
pub(crate) fn declaration(files: &dyn FileGateway, root: &Path) -> Option<Text> {
    files::text_if_there(files, &root.join(ecosystems::FILE))
        .map_err(|error| error.to_string())
        .transpose()
}

/// The problems that a catalogue has with the files of `after` and not with
/// those of `before`. One that only moved to another entry of its list is not
/// new.
pub(crate) fn new_problems(
    files: &dyn FileGateway,
    root: &Path,
    before: &Texts,
    after: &Texts,
) -> Result<Vec<Problem>, Error> {
    let root = files.resolve(root).map_err(|error| Error::io(root, error))?;
    let declared = declaration(files, &root);
    let problems = |texts: &Texts| {
        look_at(texts, Layout::default(), declared.clone(), &|run| {
            check_fault(files, &root, run)
        })
        .problems
    };
    let same = |one: &Problem, other: &Problem| {
        let unnumbered = |problem: &Problem| {
            problem
                .field
                .as_ref()
                .map(|field| field.replace(|c: char| c.is_ascii_digit(), ""))
        };
        one.file == other.file
            && one.problem == other.problem
            && unnumbered(one) == unnumbered(other)
    };
    let mut had = problems(before);
    let mut new = problems(after);
    new.retain(|problem| match had.iter().position(|old| same(old, problem)) {
        Some(index) => {
            had.remove(index);
            false
        }
        None => true,
    });
    Ok(new)
}

/// A text, or why it cannot be read.
pub(crate) type Text = Result<String, String>;

/// The text of each file of a catalogue as it was read, or why it was not.
pub(crate) type Texts = BTreeMap<CatalogueFile, Text>;

fn unreadable(why: &str) -> Fault {
    Fault::of_file(
        format!("It cannot be read: {}", plain(why)),
        "Make it a text file that you can read.",
    )
}

/// What is known of the folders of a catalogue, beside its files.
#[derive(Default)]
struct Layout {
    /// The folders for a pack that have no `pack.toml`.
    bare_packs: Vec<String>,
    /// The packs with a folder of records.
    record_packs: BTreeSet<String>,
    /// The records that are not used, with the reason.
    unused: Vec<(CatalogueFile, Fault)>,
}

/// What is wrong with these files, in these folders and with this declaration
/// of ecosystems.
fn look_at(
    files: &Texts,
    layout: Layout,
    ecosystems: Option<Text>,
    check_fault: &dyn Fn(&str) -> Option<(String, String)>,
) -> Examined {
    let mut found: Found =
        layout.unused.into_iter().map(|(file, fault)| (file.path(), fault)).collect();
    let (contents, faults) = Contents::read(files, layout.record_packs);
    found.extend(faults);
    let (declared, faults) = contents.declared(ecosystems);
    found.extend(faults);
    if let Some(declared) = &declared {
        found.extend(contents.undeclared(declared, &layout.bare_packs));
    }
    found.extend(contents.faults_of_packs(declared.as_ref(), check_fault));
    found.extend(contents.faults_of_claims());
    found.extend(contents.faults_of_records(declared.as_ref(), check_fault));

    // Stable, so the problems of one file stay in the order they were found.
    found.sort_by(|(one, _), (other, _)| one.cmp(other));
    Examined {
        records: contents.keys.len(),
        claims: contents.claims.files.len(),
        packs: contents.packs_in_use(),
        checks: contents.checks(),
        ecosystems: declared.map_or(0, |declared| declared.names.len()),
        problems: found
            .into_iter()
            .map(|(file, fault)| Problem {
                file,
                field: fault.field,
                problem: fault.what,
                fix: fault.fix,
            })
            .collect(),
    }
}

/// Faults, each with the path of the file it is in.
type Found = Vec<(String, Fault)>;

/// What the files of a catalogue say, as far as they can be read.
struct Contents<'a> {
    homes: RecordHomes,
    /// The key of every record, also of those that cannot be read.
    keys: BTreeSet<&'a str>,
    records: Vec<(&'a str, Record)>,
    claims: Claims<'a>,
    packs: BTreeMap<&'a str, Vec<PackCheck>>,
}

impl<'a> Contents<'a> {
    /// Read every file, with what is wrong in each of them alone and with
    /// where it is.
    fn read(files: &'a Texts, record_packs: BTreeSet<String>) -> (Self, Found) {
        let mut found = vec![];
        let mut homes = RecordHomes::new(record_packs);
        for file in files.keys().filter(|file| matches!(file, CatalogueFile::Intent { .. })) {
            // No two of these have one key.
            found.extend(homes.take(file).err().map(|fault| (file.path(), fault)));
        }
        let mut contents = Self {
            homes,
            keys: BTreeSet::new(),
            records: vec![],
            claims: Claims::default(),
            packs: BTreeMap::new(),
        };
        for (file, text) in files {
            let faults = match file {
                CatalogueFile::Intent { key, .. } => {
                    contents.keys.insert(key);
                    found.extend(contents.homes.fault(file).map(|fault| (file.path(), fault)));
                    let (record, faults) = match text {
                        Ok(text) => read_record(text),
                        Err(why) => (None, vec![unreadable(why)]),
                    };
                    contents.records.extend(record.map(|record| (key.as_str(), record)));
                    faults
                }
                CatalogueFile::Claim(key) => {
                    let (claim, faults) = match text {
                        Ok(text) => read_claim(key, text),
                        Err(why) => (None, vec![unreadable(why)]),
                    };
                    contents.claims.files.insert(key, claim);
                    faults
                }
                CatalogueFile::Pack(pack) => {
                    let read = match text {
                        Ok(text) => pack_files::read(pack, text),
                        Err(why) => Err(unreadable(why)),
                    };
                    let (checks, faults) = read.unwrap_or_else(|fault| (vec![], vec![fault]));
                    contents.packs.insert(pack, checks);
                    faults
                }
            };
            found.extend(faults.into_iter().map(|fault| (file.path(), fault)));
        }
        (contents, found)
    }

    /// The path of the file that the record of this key is in.
    fn path_of(&self, key: &str) -> String {
        self.homes.file(key).path()
    }

    /// The ecosystems that the catalogue declares, with what is wrong in the
    /// declaration and with how the files use it.
    fn declared(&self, declaration: Option<Text>) -> (Option<Declared>, Found) {
        let Self {
            keys,
            records,
            packs,
            ..
        } = self;
        let (declared, faults) = match declaration {
            None => (None, no_declaration(keys, records, packs).into_iter().collect()),
            Some(text) => match text
                .map_err(|why| unreadable(&why))
                .and_then(|text| ecosystems::examine(&text))
            {
                Ok((declared, mut faults)) => {
                    faults.extend(use_of_ecosystems(&declared, keys, records, packs));
                    (Some(declared), faults)
                }
                Err(fault) => (None, vec![fault]),
            },
        };
        let in_declaration = |fault| (ecosystems::FILE.to_owned(), fault);
        (declared, faults.into_iter().map(in_declaration).collect())
    }

    /// The folders that are named after an ecosystem nobody declared: those of
    /// records, and those for a pack that have no `pack.toml`.
    fn undeclared(&self, declared: &Declared, bare_packs: &[String]) -> Found {
        let mut found = vec![];
        for key in &self.keys {
            let faults = undeclared_folders(key, declared);
            found.extend(faults.map(|fault| (self.path_of(key), fault)));
        }
        let undeclared = bare_packs.iter().filter(|pack| !declared.names.contains(*pack));
        found
            .extend(undeclared.map(|pack| (format!("packs/{pack}"), pack_files::undeclared(pack))));
        found
    }

    /// What is wrong with the checks of the packs.
    fn faults_of_packs(
        &self,
        declared: Option<&Declared>,
        check_fault: &dyn Fn(&str) -> Option<(String, String)>,
    ) -> Found {
        let known = Known {
            homes: self.homes.clone(),
            ecosystems: declared.map(|declared| declared.names.clone()),
        };
        let mut found = vec![];
        for (pack, checks) in &self.packs {
            let projected = pack_files::project(pack, checks, &known);
            let faults = projected
                .refused
                .into_iter()
                .chain(projected.skipped)
                .chain(checks.iter().flat_map(|check| pack_check_faults(check, check_fault)));
            let path = CatalogueFile::Pack((*pack).into()).path();
            found.extend(faults.map(|fault| (path.clone(), fault)));
        }
        found
    }

    /// What is wrong with the links between claim files, and between them and
    /// the intents that they say had other words.
    fn faults_of_claims(&self) -> Found {
        let users: BTreeMap<&str, &Record> =
            self.records.iter().map(|(key, record)| (*key, record)).collect();
        let mut found = vec![];
        for (key, claim) in &self.claims.files {
            let Some(claim) = claim else { continue };
            let faults = self
                .claims
                .faults_of_links(key, claim)
                .into_iter()
                .chain(faults_of_rewording(key, claim, &self.keys, &users));
            let path = CatalogueFile::Claim((*key).into()).path();
            found.extend(faults.map(|fault| (path.clone(), fault)));
        }
        found
    }

    /// What is wrong with each record that can be read, beside what kept a
    /// field from being read.
    fn faults_of_records(
        &self,
        declared: Option<&Declared>,
        check_fault: &dyn Fn(&str) -> Option<(String, String)>,
    ) -> Found {
        let all = Together::of(&self.keys, &self.homes, &self.records);
        let mut found = vec![];
        for (key, record) in &self.records {
            let projected = projection::project(key, &self.path_of(key), record);
            let faults = projected
                .refused
                .into_iter()
                .chain(projected.skipped)
                .chain(self.claims.faults_of_use(record))
                .chain(all.faults(key, record))
                .chain(status_fault(record))
                .chain(evidence_faults(key, record, declared, check_fault))
                .chain(declared.iter().flat_map(|declared| example_faults(record, declared)));
            found.extend(faults.map(|fault| (self.path_of(key), fault)));
        }
        found
    }

    /// The number of packs with a `pack.toml` or a folder of records.
    fn packs_in_use(&self) -> usize {
        self.packs
            .keys()
            .copied()
            .chain(self.homes.packs().map(String::as_str))
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// The number of checks that the records and the packs name.
    fn checks(&self) -> usize {
        self.records
            .iter()
            .flat_map(|(_, record)| &record.evidence)
            .chain(self.packs.values().flatten().map(|check| &check.evidence))
            .filter(|entry| entry.check().is_some())
            .count()
    }
}

// --- One record -------------------------------------------------------------

/// The fields of a file that can be read, with a fault for each that has the
/// wrong shape. There is nothing when the text is not TOML.
fn read_fields<T: DeserializeOwned>(text: &str) -> (Option<(T, toml::Table)>, Vec<Fault>) {
    let fields: toml::Table = match toml::from_str(text) {
        Ok(fields) => fields,
        Err(error) => return (None, vec![Fault::not_toml(text, &error)]),
    };
    let mut faults = vec![];
    let mut kept = toml::Table::new();
    for (name, value) in &fields {
        match alone::<T>(name, value.clone()) {
            Ok(_) => {
                kept.insert(name.clone(), value.clone());
            }
            Err(error) => faults.extend(wrong_shape::<T>(name, value, &error)),
        }
    }
    // Each field was read alone, so all of them can be read together.
    let read = kept.try_into::<T>().ok().map(|read| (read, fields));
    (read, faults)
}

/// Read a record, with every field that has the wrong shape or is missing. A
/// field that cannot be read is left out of the record. There is no record
/// when the text is not TOML.
fn read_record(text: &str) -> (Option<Record>, Vec<Fault>) {
    let (read, mut faults) = read_fields::<Record>(text);
    let Some((record, fields)) = read else {
        return (None, faults);
    };
    // A claim that has a file of its own has its words there.
    let reason = |kind| match record.reason(kind) {
        Some(Reason::Own(text)) => Some(text),
        Some(Reason::Shared(key)) => Some(key),
        None => None,
    };
    for (name, text) in [
        ("id", record.id.as_ref()),
        ("title", record.title.as_ref()),
        ("category", record.category.as_ref()),
        ("status", record.status.as_ref()),
        ("capability", record.capability.as_ref()),
        ("threat", reason(ClaimKind::Threat)),
        ("expectation", reason(ClaimKind::Expectation)),
        ("strategy", record.strategy.as_ref()),
        ("tradeoff", reason(ClaimKind::Cost)),
    ] {
        let of_wrong_shape = fields.contains_key(name) && text.is_none();
        if is_blank(text) && !of_wrong_shape {
            faults.push(missing(name, format!("Add {name} = \"TEXT\".")));
        }
    }
    let of_wrong_shape = faults
        .iter()
        .any(|fault| fault.field.as_ref().is_some_and(|field| field.starts_with("evidence")));
    if record.evidence.is_empty() && !of_wrong_shape {
        faults.push(missing(
            "evidence",
            "Add evidence = [{ type = \"review\", description = \"TEXT\", required = true }].",
        ));
    }
    (Some(record), faults)
}

/// Read a claim file in the same way, with everything that is wrong in the
/// file alone.
fn read_claim(key: &str, text: &str) -> (Option<ClaimFile>, Vec<Fault>) {
    let (read, mut faults) = read_fields::<ClaimFile>(text);
    let Some((claim, fields)) = read else {
        return (None, faults);
    };
    let known = |faults: &[Fault], field: &Option<String>| {
        field.is_some() && faults.iter().any(|fault| fault.field == *field)
    };
    let projected = claim_files::project(key, &claim);
    for fault in projected.refused.into_iter().chain(projected.skipped) {
        if !known(&faults, &fault.field) {
            faults.push(fault);
        }
    }
    if is_blank(claim.text.as_ref()) && (claim.text.is_some() || !fields.contains_key("text")) {
        faults.push(missing("text", "Add text = \"TEXT\"."));
    }
    (Some(claim), faults)
}

/// What a file says with one field and nothing else.
fn alone<T: DeserializeOwned>(name: &str, value: toml::Value) -> Result<T, toml::de::Error> {
    toml::Table::from_iter([(name.to_owned(), value)]).try_into()
}

/// Why a field cannot be read: each entry at fault when it is a list, and the
/// field when it is not.
fn wrong_shape<T: DeserializeOwned>(
    name: &str,
    value: &toml::Value,
    error: &toml::de::Error,
) -> Vec<Fault> {
    let fault = |field: String, error: &toml::de::Error| {
        Fault::in_field(
            field,
            format!("It cannot be read: {}", plain(error.message())),
            "Give it the kind of value that this field has in other records.",
        )
    };
    let entries: Vec<Fault> = value
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, entry)| {
            let error = alone::<T>(name, toml::Value::Array(vec![entry.clone()])).err()?;
            Some(fault(format!("{name}[{}]", index + 1), &error))
        })
        .collect();
    if entries.is_empty() {
        vec![fault(name.to_owned(), error)]
    } else {
        entries
    }
}

fn is_blank(text: Option<&String>) -> bool {
    text.is_none_or(|text| text.trim().is_empty())
}

/// The problem of a field that a record needs and does not have.
pub(crate) const MISSING: &str = "It is missing or empty.";

fn missing(field: impl Into<String>, fix: impl Into<String>) -> Fault {
    Fault::in_field(field, MISSING, fix)
}

fn status_fault(record: &Record) -> Option<Fault> {
    let status = record.status.as_ref().filter(|status| !status.trim().is_empty())?;
    Status::from_word(status).is_none().then(|| {
        Fault::in_field(
            "status",
            format!("'{status}' is not a status."),
            format!("Use one of these: {}.", Status::ALL.map(Status::word).join(", ")),
        )
    })
}

/// What an entry of evidence does not say. `field` gives the full name of a
/// field of the entry.
fn undescribed(entry: &Evidence, field: impl Fn(&str) -> String) -> Vec<Fault> {
    [("type", &entry.kind), ("description", &entry.description)]
        .into_iter()
        .filter(|(_, text)| is_blank(text.as_ref()))
        .map(|(name, _)| missing(field(name), format!("Add {name} = \"TEXT\" to the entry.")))
        .collect()
}

/// What is wrong with an entry of a pack beside what leaves it out.
fn pack_check_faults(
    check: &PackCheck,
    check_fault: &dyn Fn(&str) -> Option<(String, String)>,
) -> Vec<Fault> {
    let entry = &check.evidence;
    let mut faults = undescribed(entry, |name| check.field(name));
    if !check.names_check() {
        return faults;
    }
    if entry.tool.is_some() || entry.rules.is_some() {
        faults.extend(lint_faults(entry, |name| check.field(name)));
    }
    if let Some(run) = &entry.run {
        faults.extend(
            check_fault(run).map(|(what, fix)| Fault::in_field(check.field("run"), what, fix)),
        );
    }
    faults
}

fn evidence_faults(
    key: &str,
    record: &Record,
    declared: Option<&Declared>,
    check_fault: &dyn Fn(&str) -> Option<(String, String)>,
) -> Vec<Fault> {
    let general = folders_of_key(key).is_empty();
    let mut faults = vec![];
    for (index, entry) in record.evidence.iter().enumerate() {
        let field = |name: &str| format!("evidence[{}].{name}", index + 1);
        faults.extend(undescribed(entry, field));
        let Evidence {
            language,
            run,
            tool,
            rules,
            ..
        } = entry;
        let names_lint = tool.is_some() || rules.is_some();
        if language.is_none() && run.is_none() && !names_lint {
            continue;
        }
        if names_lint {
            faults.extend(lint_faults(entry, field));
        }
        match run {
            Some(run) if !run.trim().is_empty() => {
                faults.extend(
                    check_fault(run).map(|(what, fix)| Fault::in_field(field("run"), what, fix)),
                );
            }
            None if names_lint => {}
            _ => faults.push(Fault::in_field(
                field("run"),
                "The entry has a language and names no check to run.",
                "Add run = \"packs/LANGUAGE/checks/NAME\", or add tool = \"LINTER\" and rules = [\"RULE\"], or take the language out.",
            )),
        }
        match (language, declared) {
            (Some(language), Some(declared)) if !language.trim().is_empty() => {
                if !declared.names.contains(language) {
                    faults.push(Fault::in_field(
                        field("language"),
                        format!("No ecosystem is called '{language}', so the check never runs."),
                        use_a_declared_name(declared),
                    ));
                } else if general {
                    faults.push(Fault::in_field(
                        field("language"),
                        "The intent is general, and how a language is checked for it is said in the pack of that language.",
                        format!(
                            "Move the entry to {}, under [[checks]], with intent = \"{key}\" and without language.",
                            CatalogueFile::Pack(language.clone()).path()
                        ),
                    ));
                }
            }
            (Some(language), None) if !language.trim().is_empty() => {}
            _ => faults.push(Fault::in_field(
                field("language"),
                "The entry names a check and no language, so the check never runs.",
                if general && declared.is_some() {
                    format!(
                        "Move the entry to {}, under [[checks]], with intent = \"{key}\".",
                        CatalogueFile::Pack("LANGUAGE".into()).path()
                    )
                } else {
                    "Add language = \"NAME\", with the name of an ecosystem.".into()
                },
            )),
        }
    }
    faults
}

/// What is wrong with the linter and the rules that an entry names. `field`
/// gives the full name of a field of the entry.
pub(crate) fn lint_faults(entry: &Evidence, field: impl Fn(&str) -> String) -> Vec<Fault> {
    let mut faults = vec![];
    if entry.run.is_some() {
        faults.push(Fault::in_field(
            field("run"),
            "The entry names a check to run and a linter too, and an entry is one check.",
            "Keep run here, and put tool and rules in an entry of their own.",
        ));
    }
    if is_blank(entry.tool.as_ref()) {
        faults.push(Fault::in_field(
            field("tool"),
            "The entry has rules and does not name the linter that has them.",
            "Add tool = \"LINTER\", such as clippy, or take the rules out.",
        ));
    }
    let rules = entry.rules.as_deref().unwrap_or_default();
    if rules.is_empty() {
        faults.push(Fault::in_field(
            field("rules"),
            "The entry names a linter and none of its rules.",
            "Add rules = [\"RULE\"], with the rules that look for what the entry says, or take the tool out.",
        ));
    }
    for (index, _) in rules.iter().enumerate().filter(|(_, rule)| rule.trim().is_empty()) {
        faults.push(Fault::in_field(
            format!("{}[{}]", field("rules"), index + 1),
            "The rule has no name.",
            "Write the name of a rule, or take the entry of the list out.",
        ));
    }
    faults
}

fn example_faults(record: &Record, declared: &Declared) -> Vec<Fault> {
    record
        .examples
        .keys()
        .filter(|name| !declared.names.contains(*name))
        .map(|name| {
            Fault::in_field(
                format!("examples.{name}"),
                format!("No ecosystem is called '{name}', so no codebase is given this example."),
                use_a_declared_name(declared),
            )
        })
        .collect()
}

fn use_a_declared_name(declared: &Declared) -> String {
    let names: Vec<&str> = declared.names.iter().map(String::as_str).collect();
    format!("Use a name that {} declares: {}.", ecosystems::FILE, names.join(", "))
}

// --- Claims with a file of their own ----------------------------------------

/// Every claim file, with what it says when it can be read.
#[derive(Default)]
struct Claims<'a> {
    files: BTreeMap<&'a str, Option<ClaimFile>>,
}

impl Claims<'_> {
    fn kind(&self, key: &str) -> Option<ClaimKind> {
        claim_files::kind_of_word(self.files.get(key)?.as_ref()?.kind.as_deref()?.trim())
    }

    /// Why a file cannot name the claim of this key as one of this kind. A
    /// name that cannot be a key is reported where it is read.
    fn fault_of_name(&self, field: String, key: &str, wanted: ClaimKind) -> Option<Fault> {
        vocab::shared_claim(key).ok()?;
        if !self.files.contains_key(key) {
            return Some(Fault::in_field(
                field,
                format!("The catalogue has no claim '{key}'."),
                CLAIM_TARGET,
            ));
        }
        let path = CatalogueFile::Claim(key.into()).path();
        match self.kind(key) {
            None => Some(Fault::in_field(
                field,
                format!("It names {path}, which cannot be used."),
                "Correct that file.",
            )),
            Some(kind) if kind != wanted => Some(Fault::in_field(
                field,
                format!("'{key}' is {}, and this has to be {}.", kind.noun(), wanted.noun()),
                format!("Name a claim file with kind = \"{}\".", projection::slot(wanted)),
            )),
            Some(_) => None,
        }
    }

    /// What is wrong with the claims that a record names.
    fn faults_of_use(&self, record: &Record) -> Vec<Fault> {
        let named = ClaimKind::ALL.into_iter().filter_map(|kind| match record.reason(kind)? {
            Reason::Shared(key) => {
                self.fault_of_name(format!("{}.{CLAIM}", projection::slot(kind)), key, kind)
            }
            Reason::Own(_) => None,
        });
        let broader = matches!(record.threat, Some(Reason::Own(_)))
            .then_some(record.threat_case_of.as_slice())
            .unwrap_or_default();
        named.chain(self.faults_of_broader(THREAT_CASE_OF, broader)).collect()
    }

    fn faults_of_broader<'b>(
        &'b self,
        field: &'b str,
        keys: &'b [String],
    ) -> impl Iterator<Item = Fault> + 'b {
        keys.iter().enumerate().filter_map(move |(index, key)| {
            self.fault_of_name(format!("{field}[{}]", index + 1), key, ClaimKind::Threat)
        })
    }

    /// What is wrong with the links of a claim file to broader threats.
    fn faults_of_links(&self, key: &str, claim: &ClaimFile) -> Vec<Fault> {
        if self.kind(key) != Some(ClaimKind::Threat) {
            return vec![];
        }
        let mut faults: Vec<Fault> = self.faults_of_broader(CASE_OF, &claim.case_of).collect();
        for (index, broader) in claim.case_of.iter().enumerate() {
            let field = format!("{CASE_OF}[{}]", index + 1);
            if broader == key {
                faults.push(Fault::in_field(
                    field,
                    "The threat is a case of itself.",
                    "Name the broader threat, or take this out.",
                ));
                continue;
            }
            // The way round that starts with this link.
            let next = |name: &str| {
                if name == key {
                    return vec![broader.clone()];
                }
                let claim = self.files.get(name).and_then(Option::as_ref);
                claim.map(|claim| claim.case_of.clone()).unwrap_or_default()
            };
            if let Some(circle) = way_back(key, next) {
                faults.push(Fault::in_field(
                    field,
                    format!("The threat is a case of itself: {}.", circle.join(", then ")),
                    "Take out the link that goes from the broader threat to the narrower one.",
                ));
            }
        }
        faults
    }
}

/// What is wrong with the intents that a claim file says had other words. An
/// entry is about an intent that uses the claim now. When the intent has words
/// of its own again, or uses another claim, the entry says nothing that is so,
/// and it would count again without anyone looking if the intent came back.
fn faults_of_rewording(
    key: &str,
    claim: &ClaimFile,
    keys: &BTreeSet<&str>,
    records: &BTreeMap<&str, &Record>,
) -> Vec<Fault> {
    let kind = claim.kind.as_deref().map(str::trim).and_then(claim_files::kind_of_word);
    let mut faults = vec![];
    let mut seen = BTreeSet::new();
    for (index, entry) in claim.reworded.iter().enumerate() {
        let Some(intent) =
            entry.intent.as_deref().filter(|key| projection::intent_iri(key).is_ok())
        else {
            continue;
        };
        let field = format!("reworded[{}].intent", index + 1);
        if !seen.insert(intent) {
            faults.push(Fault::in_field(
                field,
                format!("There is an entry for '{intent}' already."),
                "Keep the entry with the words that the intent had last.",
            ));
        } else if !keys.contains(intent) {
            faults.push(Fault::in_field(
                field,
                format!("The catalogue has no intent '{intent}'."),
                "Take the entry out, or correct the key.",
            ));
        } else if let (Some(record), Some(kind)) = (records.get(intent), kind)
            && record.reason(kind) != Some(&Reason::Shared(key.to_owned()))
        {
            faults.push(Fault::in_field(
                field,
                format!("'{intent}' does not use this claim."),
                format!(
                    "Take the entry out, or give the intent {} = {{ {CLAIM} = \"{key}\" }}.",
                    projection::slot(kind)
                ),
            ));
        }
    }
    faults
}

// --- Records together -------------------------------------------------------

/// What only all the records together can tell.
struct Together<'a> {
    keys: &'a BTreeSet<&'a str>,
    homes: &'a RecordHomes,
    /// The intents that each record specializes.
    broader: BTreeMap<&'a str, Vec<String>>,
    /// The records with an id, by the folder they are in.
    ids: BTreeMap<(&'a str, &'a str), Vec<&'a str>>,
}

fn folder_of(key: &str) -> &str {
    key.rsplit_once('/').map_or("", |(folder, _)| folder)
}

impl<'a> Together<'a> {
    fn of(
        keys: &'a BTreeSet<&'a str>,
        homes: &'a RecordHomes,
        records: &'a [(&'a str, Record)],
    ) -> Self {
        let mut ids: BTreeMap<_, Vec<&str>> = BTreeMap::new();
        for (key, record) in records {
            if let Some(id) = record.id.as_deref().filter(|id| !id.trim().is_empty()) {
                ids.entry((folder_of(key), id)).or_default().push(key);
            }
        }
        let broader = records
            .iter()
            .map(|(key, record)| {
                let targets = record
                    .relations
                    .iter()
                    .filter(|relation| relation.kind == SPECIALIZES)
                    .map(|relation| relation.target.clone())
                    .collect();
                (*key, targets)
            })
            .collect();
        Self {
            keys,
            homes,
            broader,
            ids,
        }
    }

    fn faults(&self, key: &str, record: &Record) -> Vec<Fault> {
        let mut faults = vec![];
        let id = record.id.as_deref().unwrap_or_default();
        let same: Vec<String> = self
            .ids
            .get(&(folder_of(key), id))
            .into_iter()
            .flatten()
            .filter(|other| **other != key)
            .map(|other| self.homes.file(other).path())
            .collect();
        if !same.is_empty() {
            faults.push(Fault::in_field(
                "id",
                format!("'{id}' is also the id of {}.", same.join(" and ")),
                "Give each record in a folder its own id.",
            ));
        }
        for (index, relation) in record.relations.iter().enumerate() {
            let field = format!("relations[{}].target", index + 1);
            let target = relation.target.as_str();
            // A target that cannot be a key is reported where it is read.
            if !self.keys.contains(target) && projection::intent_iri(target).is_ok() {
                faults.push(Fault::in_field(
                    field,
                    format!("The catalogue has no intent '{target}'."),
                    TARGET,
                ));
                continue;
            }
            if relation.kind != SPECIALIZES {
                continue;
            }
            // The way round that starts with this relation.
            let next = |name: &str| {
                if name == key {
                    vec![target.to_owned()]
                } else {
                    self.broader.get(name).cloned().unwrap_or_default()
                }
            };
            if target == key {
                faults.push(Fault::in_field(
                    field,
                    "The intent specializes itself.",
                    "Name the more general intent, or take the relation out.",
                ));
            } else if let Some(circle) = way_back(key, next) {
                faults.push(Fault::in_field(
                    field,
                    format!("The intent specializes itself: {}.", circle.join(", then ")),
                    "Take out the relation that goes from the more general intent to the narrower one.",
                ));
            }
        }
        faults
    }
}

// --- Records and ecosystems -------------------------------------------------

fn undeclared_folders(key: &str, declared: &Declared) -> impl Iterator<Item = Fault> {
    folders_of_key(key)
        .into_iter()
        .filter(|folder| !declared.names.contains(*folder))
        .map(|folder| {
            Fault::of_file(
                format!(
                    "It is in the folder '{folder}', and {} declares no ecosystem of that name.",
                    ecosystems::FILE
                ),
                format!("Add a table [{folder}] there, or move the record."),
            )
        })
        .collect::<Vec<_>>()
        .into_iter()
}

/// The ecosystems that are named by a folder of records, by a check, and by a
/// pack.
fn in_use<'a>(
    keys: &BTreeSet<&'a str>,
    records: &'a [(&str, Record)],
    packs: &BTreeMap<&'a str, Vec<PackCheck>>,
) -> BTreeSet<&'a str> {
    let checked = records
        .iter()
        .flat_map(|(_, record)| &record.evidence)
        .filter_map(|entry| entry.language.as_deref());
    keys.iter()
        .flat_map(|key| folders_of_key(key))
        .chain(checked)
        .chain(packs.keys().copied())
        .collect()
}

/// The catalogue has no file for ecosystems, and a record needs one.
fn no_declaration(
    keys: &BTreeSet<&str>,
    records: &[(&str, Record)],
    packs: &BTreeMap<&str, Vec<PackCheck>>,
) -> Option<Fault> {
    let examples = records.iter().flat_map(|(_, record)| record.examples.keys());
    let mut names = in_use(keys, records, packs);
    let who = if packs.is_empty() {
        "records name"
    } else {
        "records and packs name"
    };
    names.extend(examples.map(String::as_str));
    (!names.is_empty()).then(|| {
        let names: Vec<&str> = names.into_iter().collect();
        Fault::of_file(
            format!(
                "The catalogue has no such file, and its {who} ecosystems: {}.",
                names.join(", ")
            ),
            "Add the file, with a table for each ecosystem that says how to recognize it.",
        )
    })
}

/// What is wrong with the ecosystems beside the folders of the records.
fn use_of_ecosystems(
    declared: &Declared,
    keys: &BTreeSet<&str>,
    records: &[(&str, Record)],
    packs: &BTreeMap<&str, Vec<PackCheck>>,
) -> Vec<Fault> {
    let used = in_use(keys, records, packs);
    let mut faults: Vec<Fault> = declared
        .names
        .iter()
        .filter(|name| !used.contains(name.as_str()))
        .map(|name| {
            Fault::in_field(
                name,
                "No record is in a folder of this name, and no check is for it.",
                "Name it as the folder of its records, or take it out.",
            )
        })
        .collect();
    let nested: BTreeSet<(&str, &str)> = keys
        .iter()
        .flat_map(|key| {
            let folders = folders_of_key(key);
            folders.windows(2).map(|pair| (pair[1], pair[0])).collect::<Vec<_>>()
        })
        .collect();
    for (inner, outer) in nested {
        if !declared.implies(inner, outer) {
            faults.push(Fault::in_field(
                format!("{inner}.implies"),
                format!(
                    "The folder '{inner}' is inside '{outer}', and the ecosystem does not imply it."
                ),
                format!("Add \"{outer}\" to implies."),
            ));
        }
    }
    faults
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back(links: &[(&str, &[&str])], start: &str) -> Option<String> {
        let next = |name: &str| {
            links
                .iter()
                .filter(|(from, _)| *from == name)
                .flat_map(|(_, to)| to.iter().map(|to| (*to).to_owned()))
                .collect()
        };
        way_back(start, next).map(|way| way.join(" "))
    }

    #[test]
    fn the_way_back_is_the_shortest_and_is_only_for_what_is_on_the_circle() {
        let links: &[(&str, &[&str])] = &[
            ("a", &["b", "c"]),
            ("b", &["c"]),
            ("c", &["a"]),
            ("outside", &["a"]),
            ("self", &["self"]),
        ];
        assert_eq!(back(links, "a").unwrap(), "a c a");
        assert_eq!(back(links, "b").unwrap(), "b c a b");
        assert_eq!(back(links, "self").unwrap(), "self self");
        assert_eq!(back(links, "outside"), None);
        assert_eq!(back(links, "unknown"), None);
    }
}
