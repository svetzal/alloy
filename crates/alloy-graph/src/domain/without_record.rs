//! The intents for a codebase that nothing is recorded about: nobody decided
//! about them, and nothing found says whether the code holds them.
//!
//! A list of how intents stand has only those with a record. Without this one,
//! an intent that nothing checks and nobody decided about would not be seen.
//! It is worked out from the model and the ecosystems of the codebase, and
//! never stored.
use super::{DomainModel, EvidenceView, IntentRow, T, intent_key};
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
pub(super) fn folders_of_key(key: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = key.split('/').skip(1).collect();
    parts.pop();
    parts
}

impl EvidenceView {
    /// True when this is a check for one of these ecosystems.
    pub fn runs_in(&self, ecosystems: &BTreeSet<String>) -> bool {
        self.run.is_some()
            && self.language.as_ref().is_some_and(|language| ecosystems.contains(language))
    }
}

impl DomainModel {
    /// The languages that the catalogue has a check for.
    pub fn checked_languages(&self) -> BTreeSet<String> {
        self.intent_rows
            .iter()
            .flat_map(|row| self.evidence(&row.iri))
            .filter(|evidence| evidence.run.is_some())
            .filter_map(|evidence| evidence.language)
            .collect()
    }

    /// The shared intents for a codebase of these ecosystems: the general ones
    /// and those of the ecosystems. An intent in a nested ecosystem needs each
    /// ecosystem it is nested in. A general intent that one for the ecosystems
    /// specializes is left out, because that one stands for it.
    pub fn intents_for(&self, ecosystems: &BTreeSet<String>) -> Vec<&IntentRow> {
        let in_place: Vec<(&IntentRow, bool)> = self
            .intent_rows
            .iter()
            .filter_map(|row| {
                let key = intent_key(&row.iri).unwrap_or_default();
                let folders = folders_of_key(&key);
                folders
                    .iter()
                    .all(|folder| ecosystems.contains(*folder))
                    .then_some((row, folders.is_empty()))
            })
            .collect();
        let specialized: HashSet<&NamedNode> = in_place
            .iter()
            .filter(|(_, general)| !general)
            .flat_map(|(row, _)| self.nodes(&row.iri, &T.specializes))
            .collect();
        in_place
            .into_iter()
            .filter(|(row, general)| !general || !specialized.contains(&row.iri))
            .map(|(row, _)| row)
            .collect()
    }

    /// Every intent for a codebase of these ecosystems that has no decision and
    /// nothing found here, by reason, then category, then title. An intent
    /// with a check for the ecosystems is listed wherever its record sits,
    /// because a run of every check runs that check too.
    pub fn without_record(&self, ecosystems: &BTreeSet<String>) -> Vec<WithoutRecord> {
        let recorded: HashSet<&NamedNode> = self
            .codebase()
            .into_iter()
            .flat_map(|codebase| codebase.standings.iter().map(|standing| &standing.intent))
            .collect();
        let for_it: HashSet<&NamedNode> =
            self.intents_for(ecosystems).into_iter().map(|row| &row.iri).collect();
        let mut found: Vec<WithoutRecord> = self
            .intent_rows
            .iter()
            .filter(|row| !recorded.contains(&row.iri))
            .filter_map(|row| {
                let checked =
                    self.evidence(&row.iri).iter().any(|evidence| evidence.runs_in(ecosystems));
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
