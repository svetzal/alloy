//! Reading an arrangement of threats and laying it over the model.
//!
//! An arrangement is a TOML file that a person writes while sorting threats.
//! It names broader threats, the threats that are a case of them, and threats
//! that only reword another. The file speaks of intents by their record key
//! and means the threat each one rests on, so nobody has to write an
//! identifier.
//!
//! [`stage`] makes every change through [`super::commands`], so a person who
//! did the same by hand would get the same statements. It checks the whole
//! file first and says everything that is wrong with it. What the model holds
//! already is left alone, so the same file laid over its own result changes
//! nothing.
use super::{
    ClaimKind, DomainModel, T,
    commands::{self, Command},
};
use crate::{
    edit::Draft,
    env::IdSource,
    error::Error,
    vocab::{self, Kind},
};
use oxigraph::model::NamedNode;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// A broader threat, as the file gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BroaderThreat {
    /// What the rest of the file calls it. It is recorded nowhere.
    pub name: String,
    /// Its statement.
    pub text: String,
    /// The broader threats it is itself a case of, by name.
    #[serde(default)]
    pub case_of: Vec<String>,
    /// The records whose own threat is a case of it, by record key.
    #[serde(default)]
    pub cases: Vec<String>,
}

/// Records whose threats say the same thing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rewordings {
    /// The record whose threat stays, by record key.
    pub into: String,
    /// The records whose threats are merged into it.
    pub from: Vec<String>,
}

/// An arrangement of threats.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrangement {
    /// The broader threats.
    #[serde(default, rename = "threat")]
    pub threats: Vec<BroaderThreat>,
    /// The threats to merge.
    #[serde(default, rename = "merge")]
    pub merges: Vec<Rewordings>,
}

/// What an arrangement changed, and what was there already.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Broader threats created.
    pub created: usize,
    /// Broader threats the model held already, with the same text.
    pub reused: usize,
    /// Threats merged into another.
    pub merged: usize,
    /// Merges the file asks for that were made already.
    pub merged_already: usize,
    /// Threats marked as a case of a broader one.
    pub linked: usize,
    /// Cases the file asks for that were marked already.
    pub linked_already: usize,
}

impl Arrangement {
    /// Read an arrangement from TOML.
    pub fn parse(text: &str) -> Result<Self, Error> {
        toml::from_str(text).map_err(|error| {
            Error::Command(format!("This is not an arrangement of threats.\n{error}"))
        })
    }

    /// Everything wrong with the arrangement, in words, in the order of the
    /// file. Each says which name or record key it is about.
    fn problems(&self, model: &DomainModel) -> Vec<String> {
        let mut problems = vec![];
        let mut names: BTreeSet<&str> = BTreeSet::new();
        for threat in &self.threats {
            if !names.insert(&threat.name) {
                problems.push(format!("Two threats are named '{}'.", threat.name));
            }
            if threat.text.trim().is_empty() {
                problems.push(format!("The threat '{}' has no text.", threat.name));
            }
        }
        for threat in &self.threats {
            for broader in threat.case_of.iter().filter(|name| !names.contains(name.as_str())) {
                problems.push(format!(
                    "'{}' is a case of '{broader}', and no threat in the file has that name.",
                    threat.name
                ));
            }
        }
        let mut merged: BTreeMap<&str, &str> = BTreeMap::new();
        for merge in &self.merges {
            for from in &merge.from {
                if let Some(other) = merged.insert(from, &merge.into)
                    && other != merge.into
                {
                    problems.push(format!(
                        "The threat of '{from}' is merged into that of '{other}' and into that of '{}'. It can go into one.",
                        merge.into
                    ));
                }
            }
        }
        let keys = self.threats.iter().flat_map(|threat| &threat.cases).chain(
            self.merges
                .iter()
                .flat_map(|merge| std::iter::once(&merge.into).chain(&merge.from)),
        );
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for key in keys {
            if seen.insert(key)
                && let Err(Error::Command(problem)) = threat_of(model, key)
            {
                problems.push(problem);
            }
        }
        problems
    }
}

/// The one threat the intent of a record rests on.
fn threat_of(model: &DomainModel, key: &str) -> Result<NamedNode, Error> {
    let refuse = |message: String| Err(Error::Command(message));
    let Some(intent) =
        vocab::mint(Kind::Intent, &[key]).ok().filter(|intent| model.is_intent(intent))
    else {
        return refuse(format!("No record has the key '{key}'."));
    };
    let mut threats = model
        .reasons_of(&intent)
        .filter(|claim| model.claim_kind(claim) == Some(ClaimKind::Threat));
    match (threats.next(), threats.count()) {
        (Some(threat), 0) => Ok(threat.clone()),
        (None, _) => refuse(format!("The record '{key}' rests on no threat.")),
        (Some(_), more) => refuse(format!(
            "The record '{key}' rests on {} threats, so it does not say which one is meant.",
            more + 1
        )),
    }
}

/// A draft that grows one command at a time, with the model it gives.
struct Work<'a> {
    model: DomainModel,
    draft: Draft,
    base: &'a DomainModel,
    ids: &'a dyn IdSource,
}

impl Work<'_> {
    fn stage(&mut self, command: &Command) -> Result<Option<NamedNode>, Error> {
        let made = commands::stage(command, &self.model, self.ids, &mut self.draft)?;
        self.model = self.base.with_draft(&self.draft);
        Ok(made)
    }

    /// The shared threat with exactly this text. A threat that belongs to one
    /// codebase is not one to sort the shared threats under.
    fn threat_with_text(&self, text: &str) -> Option<NamedNode> {
        self.model
            .claim_rows()
            .iter()
            .find(|row| {
                row.kind == ClaimKind::Threat
                    && row.text == text
                    && !vocab::split(&row.iri)
                        .is_some_and(|(_, name)| name.starts_with(vocab::LOCAL_PART))
            })
            .map(|row| row.iri.clone())
    }
}

/// Stage everything an arrangement asks for that the model does not hold yet.
/// Merges are made before threats are marked as cases, so a link lands on the
/// threat that stays. Returns an empty draft when nothing is left to do. Fails
/// with everything that is wrong with the file, and then stages nothing.
pub fn stage(
    arrangement: &Arrangement,
    model: &DomainModel,
    ids: &dyn IdSource,
) -> Result<(Draft, Summary), Error> {
    let problems = arrangement.problems(model);
    if !problems.is_empty() {
        return Err(Error::Command(problems.join("\n")));
    }
    let mut work = Work {
        model: model.clone(),
        draft: Draft::default(),
        base: model,
        ids,
    };
    let mut summary = Summary::default();

    let mut named: BTreeMap<&str, NamedNode> = BTreeMap::new();
    for threat in &arrangement.threats {
        let text = threat.text.trim();
        let claim = match work.threat_with_text(text) {
            Some(claim) => {
                summary.reused += 1;
                Some(claim)
            }
            None => {
                summary.created += 1;
                work.stage(&Command::CreateClaim {
                    text: text.to_owned(),
                    kind: ClaimKind::Threat,
                })?
            }
        };
        if let Some(claim) = claim {
            named.insert(&threat.name, claim);
        }
    }

    for merge in &arrangement.merges {
        for key in &merge.from {
            let from = threat_of(&work.model, key)?;
            let into = threat_of(&work.model, &merge.into)?;
            if from == into {
                summary.merged_already += 1;
                continue;
            }
            work.stage(&Command::MergeClaims { from, into }).map_err(|error| {
                Error::Command(format!(
                    "The threat of '{key}' cannot be merged into that of '{}'. {error}",
                    merge.into
                ))
            })?;
            summary.merged += 1;
        }
    }

    // After the merges two records of the file can rest on one threat. That
    // is one link, not a link and one that was there already.
    let mut asked: BTreeSet<(NamedNode, NamedNode)> = BTreeSet::new();
    for threat in &arrangement.threats {
        let Some(own) = named.get(threat.name.as_str()) else {
            continue;
        };
        let mut links: Vec<(String, NamedNode, NamedNode)> = vec![];
        for name in &threat.case_of {
            if let Some(broader) = named.get(name.as_str()) {
                links.push((format!("'{}'", threat.name), own.clone(), broader.clone()));
            }
        }
        for key in &threat.cases {
            links.push((
                format!("The threat of '{key}'"),
                threat_of(&work.model, key)?,
                own.clone(),
            ));
        }
        for (what, case, broader) in links {
            if !asked.insert((case.clone(), broader.clone())) {
                continue;
            }
            if work.model.nodes(&case, &T.case_of).any(|known| *known == broader) {
                summary.linked_already += 1;
                continue;
            }
            work.stage(&Command::MarkCaseOf {
                threat: case,
                broader,
            })
            .map_err(|error| {
                Error::Command(format!("{what} cannot be marked as a case. {error}"))
            })?;
            summary.linked += 1;
        }
    }
    Ok((work.draft, summary))
}
