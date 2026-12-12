//! `assay.toml`: what only a person can say about a codebase. People write it
//! and assay reads it.
use crate::names::Names;
use alloy_graph::{DomainModel, model::NamedNode};
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
};

/// The file, at the root of the codebase.
pub const FILE: &str = "assay.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    ecosystems: Option<Vec<String>>,
    #[serde(default)]
    check: BTreeMap<String, toml::Table>,
}

/// The settings of a codebase.
#[derive(Debug, Default)]
pub struct Settings {
    /// The ecosystems, when the person named them.
    pub ecosystems: Option<Vec<String>>,
    /// What each check is given, by intent.
    checks: HashMap<NamedNode, Map<String, Value>>,
}

impl Settings {
    /// Read the settings of a codebase, which need not have any.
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
        Ok(Self {
            ecosystems: written.ecosystems,
            checks,
        })
    }

    /// What the check of an intent is given. Empty when nothing is written.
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

/// Refuse an ecosystem no one knows.
pub fn known(named: &[String], known: &[&str]) -> Result<()> {
    if let Some(unknown) = named.iter().find(|name| !known.contains(&name.as_str())) {
        bail!(
            "{FILE} names the ecosystem '{unknown}', which the catalogue does not have. It has: {}",
            known.join(", ")
        );
    }
    Ok(())
}
