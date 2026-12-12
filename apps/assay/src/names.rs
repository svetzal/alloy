//! Finding an intent by what a person typed.
use alloy_graph::{
    DomainModel,
    model::NamedNode,
    vocab::{self, Kind},
};
use anyhow::{Result, bail};
use std::collections::BTreeMap;

/// How alike a name must be to be suggested, from 0 to 1.
const ALIKE: f64 = 0.8;
const SUGGESTED: usize = 3;

/// The key of an intent, such as `craftsperson/rust/prefer-fakes`.
pub fn key(intent: &NamedNode) -> String {
    vocab::key(intent, Kind::Intent).unwrap_or_else(|| intent.as_str().to_owned())
}

/// Every intent of the catalogue and of the codebase's records, by key.
#[derive(Debug)]
pub struct Names(BTreeMap<String, NamedNode>);

impl Names {
    /// The intents a model knows.
    pub fn of(model: &DomainModel) -> Self {
        let shared = model.intent_rows().iter().map(|row| &row.iri);
        let here = model
            .codebase()
            .into_iter()
            .flat_map(|codebase| codebase.standings.iter().map(|standing| &standing.intent));
        Self(shared.chain(here).map(|intent| (key(intent), intent.clone())).collect())
    }

    /// The intent with this key, or the only one whose key ends with it.
    pub fn find(&self, typed: &str) -> Result<NamedNode> {
        let typed = typed.trim().trim_matches('/');
        if let Some(intent) = self.0.get(typed) {
            return Ok(intent.clone());
        }
        let ending = format!("/{typed}");
        let matching: Vec<(&String, &NamedNode)> =
            self.0.iter().filter(|(key, _)| key.ends_with(&ending)).collect();
        match matching.as_slice() {
            [(_, intent)] => Ok((*intent).clone()),
            [] => bail!("no intent is called '{typed}'.{}", self.suggest(typed)),
            several => bail!(
                "'{typed}' is the end of more than one intent. Name one in full:{}",
                list(several.iter().map(|(key, _)| key.as_str()))
            ),
        }
    }

    /// The intents for several names, each once, in the order given.
    pub fn find_all(&self, typed: &[String]) -> Result<Vec<NamedNode>> {
        let mut found = vec![];
        for name in typed {
            let intent = self.find(name)?;
            if !found.contains(&intent) {
                found.push(intent);
            }
        }
        Ok(found)
    }

    fn suggest(&self, typed: &str) -> String {
        let last = |key: &str| key.rsplit('/').next().unwrap_or(key).to_owned();
        let mut near: Vec<(f64, &str)> = self
            .0
            .keys()
            .map(|key| {
                let alike = strsim::jaro_winkler(key, typed)
                    .max(strsim::jaro_winkler(&last(key), &last(typed)));
                (alike, key.as_str())
            })
            .filter(|(alike, _)| *alike >= ALIKE)
            .collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        near.truncate(SUGGESTED);
        if near.is_empty() {
            return " To see the intents with a record here, run: assay status".into();
        }
        format!(" Did you mean:{}", list(near.into_iter().map(|(_, key)| key)))
    }
}

fn list<'a>(keys: impl Iterator<Item = &'a str>) -> String {
    keys.map(|key| format!("\n  {key}")).collect()
}
