//! The intents for a codebase that nothing is recorded about: nobody decided
//! about them, and nothing found says whether the code holds them.
//!
//! A list of how intents stand has only those with a record. Without this one,
//! an intent that nothing checks and nobody decided about would not be seen.
//! It is worked out from the model and the projects of the codebase, and
//! never stored.
use super::{DomainModel, EvidenceView, IntentRow, T, intent_key};
use crate::ecosystems::{self, Project};
use oxigraph::model::NamedNode;
use std::collections::{BTreeSet, HashSet};

/// Why nothing is recorded about an intent that nobody decided about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoRecordReason {
    /// The catalogue has no check of it for the codebase's ecosystems.
    NoCheck,
    /// The catalogue has one, and no result of it is recorded here.
    NoResult,
}

/// An intent for a codebase that nothing is recorded about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithoutRecord {
    /// Identifies the intent. Never shown.
    pub intent: NamedNode,
    /// Its title.
    pub title: String,
    /// Its category, as the catalogue spells it.
    pub category: Option<String>,
    /// Why nothing is recorded.
    pub why: NoRecordReason,
}

/// The folders between a record's collection and its file, outermost first.
/// Each names an ecosystem. There is none for a general intent.
pub(crate) fn folders_of_key(key: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = key.split('/').skip(1).collect();
    parts.pop();
    parts
}

impl EvidenceView {
    /// True when this is a check for one of these ecosystems.
    pub fn runs_in(&self, ecosystems: &BTreeSet<String>) -> bool {
        self.check().is_some()
            && self.language.as_ref().is_some_and(|language| ecosystems.contains(language))
    }
}

impl DomainModel {
    /// The languages that the catalogue has a check for.
    pub fn checked_languages(&self) -> BTreeSet<String> {
        self.intent_rows
            .iter()
            .flat_map(|row| self.evidence(&row.iri))
            .filter(|evidence| evidence.check().is_some())
            .filter_map(|evidence| evidence.language)
            .collect()
    }

    /// True when the record of an intent sits in no ecosystem, or only in
    /// ecosystems of this project. One in a nested ecosystem needs each
    /// ecosystem it is nested in.
    pub(super) fn is_for(&self, intent: &NamedNode, project: &Project) -> bool {
        let key = intent_key(intent).unwrap_or_default();
        folders_of_key(&key).iter().all(|folder| project.ecosystems.contains(*folder))
    }

    /// The shared intents for a codebase with these projects: those for any of
    /// them. For one project, they are the general intents and those of its
    /// ecosystems. A general intent that one of those specializes is left out,
    /// because that one stands for it there. Nothing stands for it in a project
    /// of another ecosystem, so there it is listed.
    pub fn intents_for(&self, projects: &[Project]) -> Vec<&IntentRow> {
        let mut found: HashSet<&NamedNode> = HashSet::new();
        for project in projects {
            let (general, specific): (Vec<_>, Vec<_>) = self
                .intent_rows
                .iter()
                .map(|row| &row.iri)
                .filter(|intent| self.is_for(intent, project))
                .partition(|intent| {
                    folders_of_key(&intent_key(intent).unwrap_or_default()).is_empty()
                });
            let specialized: HashSet<&NamedNode> =
                specific.iter().flat_map(|intent| self.nodes(intent, &T.specializes)).collect();
            found.extend(specific);
            found.extend(general.into_iter().filter(|intent| !specialized.contains(intent)));
        }
        self.intent_rows.iter().filter(|row| found.contains(&row.iri)).collect()
    }

    /// Every intent for a codebase with these projects that has no decision and
    /// nothing found here, by reason, then category, then title. An intent
    /// with a check for one of the ecosystems is listed wherever its record
    /// sits, because a run of every check runs that check too.
    pub fn without_record(&self, projects: &[Project]) -> Vec<WithoutRecord> {
        let ecosystems = ecosystems::of_all(projects);
        let recorded: HashSet<&NamedNode> = self
            .codebase()
            .into_iter()
            .flat_map(|codebase| codebase.standings.iter().map(|standing| &standing.intent))
            .collect();
        let for_it: HashSet<&NamedNode> =
            self.intents_for(projects).into_iter().map(|row| &row.iri).collect();
        let mut found: Vec<WithoutRecord> = self
            .intent_rows
            .iter()
            .filter(|row| !recorded.contains(&row.iri))
            .filter_map(|row| {
                let checked =
                    self.evidence(&row.iri).iter().any(|evidence| evidence.runs_in(&ecosystems));
                let why = if checked {
                    NoRecordReason::NoResult
                } else if for_it.contains(&row.iri) {
                    NoRecordReason::NoCheck
                } else {
                    return None;
                };
                Some(WithoutRecord {
                    intent: row.iri.clone(),
                    title: row.title.clone(),
                    category: row.category.clone(),
                    why,
                })
            })
            .collect();
        // Those with no category come last.
        found.sort_by_cached_key(|one| {
            (
                one.why,
                one.category.is_none(),
                one.category.clone(),
                one.title.to_lowercase(),
                one.intent.as_str().to_owned(),
            )
        });
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_folder_between_the_collection_and_the_record_is_an_ecosystem() {
        for (key, folders) in [
            ("lonely", &[][..]),
            ("craftsperson/isolate", &[]),
            ("craftsperson/rust/isolate", &["rust"]),
            ("craftsperson/elixir/phoenix/streams", &["elixir", "phoenix"]),
        ] {
            assert_eq!(folders_of_key(key), folders, "{key}");
        }
    }
}
