//! `assay.toml`: what only a person can say about a codebase. People write it
//! and the command lines read it. What it says about the projects of the codebase
//! is read by [`alloy_graph::ecosystems`].
use crate::names::Names;
use alloy_graph::{DomainModel, model::NamedNode};
use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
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
    /// ```no_run
    /// # use alloy_workbench::{Names, Session, Settings};
    /// # fn show(session: &Session) -> anyhow::Result<()> {
    /// // assay.toml has:
    /// //   [check."team/rust/prefer-fakes"]
    /// //   minimum_matches = 3
    /// let settings = Settings::read(session.root()?, &session.model)?;
    /// let intent = Names::of(&session.model).find("team/rust/prefer-fakes")?;
    /// assert_eq!(settings.of(&intent)["minimum_matches"], 3);
    /// # Ok(())
    /// # }
    /// ```
    pub fn read(root: &Path, model: &DomainModel) -> Result<Self> {
        let path = root.join(FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let problem = || format!("{FILE} cannot be used");
        let text = fs::read_to_string(&path).with_context(problem)?;
        let written: Written = toml::from_str(&text).with_context(problem)?;
        let names = Names::of(model);
        let mut checks = HashMap::new();
        for (name, table) in written.check {
            let intent = names.find(&name).with_context(problem)?;
            let table = table.into_iter().map(|(key, value)| (key, json(value))).collect();
            if checks.insert(intent, table).is_some() {
                return Err(anyhow!("[check.\"{name}\"] is for an intent that has another table"))
                    .with_context(problem);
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
