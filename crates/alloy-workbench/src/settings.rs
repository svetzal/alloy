//! `assay.toml`: what only a person can say about a codebase. People write it
//! and the command lines read it. What it says about the projects of the codebase
//! is read by [`alloy_graph::ecosystems`].
use crate::{Error, SettingsProblem, names::Names};
use alloy_graph::{DomainModel, files::FileGateway, model::NamedNode};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

/// The file, at the root of the codebase.
pub const FILE: &str = alloy_graph::ecosystems::SETTINGS;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    // These two are named here so that they are not refused as words the file
    // does not have.
    #[serde(rename = "ecosystems")]
    _ecosystems: Option<Vec<String>>,
    #[serde(rename = "leave_out")]
    _leave_out: Option<Vec<String>>,
    #[serde(default)]
    check: BTreeMap<String, toml::Table>,
}

/// The settings of a codebase.
#[derive(Debug, Default)]
pub struct Settings {
    /// What each check is given, by intent.
    checks: HashMap<NamedNode, Map<String, Value>>,
}

impl Settings {
    /// Read the settings of a codebase, which need not have any.
    ///
    /// It is an error when a table is for a name that no intent has, so that a
    /// misspelled name is not passed over.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, files::MemoryFiles, vocab::{self, Kind}};
    /// use alloy_workbench::Settings;
    /// use std::path::Path;
    ///
    /// // A front end gives the model of its session. This one has one intent.
    /// let intent = vocab::instance(Kind::Intent, &["team/rust/prefer-fakes"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // It gives the files of its computer too. These are in memory.
    /// let files = MemoryFiles::new([(
    ///     "/rates/assay.toml",
    ///     "[check.\"team/rust/prefer-fakes\"]\nminimum_matches = 3\n",
    /// )]);
    /// let settings = Settings::read(&files, Path::new("/rates"), &model)?;
    /// assert_eq!(settings.of(&intent)["minimum_matches"], 3);
    ///
    /// files.put("/rates/assay.toml", "[check.\"team/rust/prefer-fake\"]\n");
    /// assert!(Settings::read(&files, Path::new("/rates"), &model).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn read(files: &dyn FileGateway, root: &Path, model: &DomainModel) -> Result<Self, Error> {
        Self::written(files, root, model).map_err(Error::Settings)
    }

    fn written(
        files: &dyn FileGateway,
        root: &Path,
        model: &DomainModel,
    ) -> Result<Self, SettingsProblem> {
        let path = root.join(FILE);
        if files.kind(&path).is_none() {
            return Ok(Self::default());
        }
        let text = files.read(&path)?;
        let written: Written = toml::from_str(&text)?;
        let names = Names::of(model);
        let mut checks = HashMap::new();
        for (name, table) in written.check {
            let intent = names.find(&name)?;
            let table = table.into_iter().map(|(key, value)| (key, json(value))).collect();
            if checks.insert(intent, table).is_some() {
                return Err(SettingsProblem::Repeated { name });
            }
        }
        Ok(Self { checks })
    }

    /// What the check of an intent is given. Empty when nothing is written.
    ///
    /// ```
    /// use alloy_graph::vocab::{self, Kind};
    /// use alloy_workbench::Settings;
    /// use serde_json::Value;
    ///
    /// // These are the settings of a codebase that has no assay.toml.
    /// let settings = Settings::default();
    /// let intent = vocab::instance(Kind::Intent, &["team/rust/prefer-fakes"]);
    ///
    /// // A check always gets an object, so it need not ask whether there is one.
    /// assert_eq!(Value::Object(settings.of(&intent)).to_string(), "{}");
    /// ```
    pub fn of(&self, intent: &NamedNode) -> Map<String, Value> {
        self.checks.get(intent).cloned().unwrap_or_default()
    }
}

/// A value as the check reads it. A day or a time has no JSON of its own, so
/// it is given as text.
fn json(value: toml::Value) -> Value {
    match value {
        toml::Value::String(text) => text.into(),
        toml::Value::Integer(number) => number.into(),
        toml::Value::Float(number) => number.into(),
        toml::Value::Boolean(flag) => flag.into(),
        toml::Value::Datetime(time) => time.to_string().into(),
        toml::Value::Array(items) => items.into_iter().map(json).collect(),
        toml::Value::Table(table) => {
            Value::Object(table.into_iter().map(|(key, value)| (key, json(value))).collect())
        }
    }
}
