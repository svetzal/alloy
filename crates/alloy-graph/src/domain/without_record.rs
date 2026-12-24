//! The intents for a codebase that nothing is recorded about: nobody decided
//! about them, and nothing found says whether the code holds them.
//!
//! A list of how intents stand has only those with a record. Without this one,
//! an intent that nothing checks and nobody decided about would not be seen.
//! It is worked out from the model and the projects of the codebase, and
//! never stored.
//!
//! The intents that nobody decided about are here too, whatever was found, and so
//! is which intents a run of every check leaves out.
use super::{
    Decision, DomainModel, EvidenceView, IntentRow, LeftOut, Standing, StandingKind, Status, T,
    intent_key,
};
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

/// An intent for a codebase that nobody decided about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecided {
    /// Identifies the intent. Never shown.
    pub intent: NamedNode,
    /// Its title.
    pub title: String,
    /// Its category, as the catalogue spells it.
    pub category: Option<String>,
    /// True when the catalogue has a check of it for the codebase's ecosystems.
    pub has_check: bool,
}

/// What puts an intent in its place in a list: its category, with those that
/// have none last, and then its title.
fn place(row: &IntentRow) -> impl Ord + use<> {
    (
        row.category.is_none(),
        row.category.clone(),
        row.title.to_lowercase(),
        row.iri.as_str().to_owned(),
    )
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
    ///
    /// ```
    /// use alloy_graph::{domain::EvidenceView, vocab::{self, Kind}};
    /// use std::collections::BTreeSet;
    ///
    /// let mut evidence = EvidenceView {
    ///     iri: vocab::instance(Kind::Evidence, &["team/say-why", "1"]),
    ///     description: None,
    ///     kind: None,
    ///     recorded_kind: None,
    ///     required: Some(true),
    ///     language: Some("rust".into()),
    ///     run: Some("checks/say-why.sh".into()),
    ///     tool: None,
    ///     rules: vec![],
    ///     pack: None,
    /// };
    /// assert!(evidence.runs_in(&BTreeSet::from(["rust".into(), "python".into()])));
    /// assert!(!evidence.runs_in(&BTreeSet::from(["python".into()])));
    ///
    /// // With no program and no linter, only a person can look, so nothing runs.
    /// evidence.run = None;
    /// assert!(!evidence.runs_in(&BTreeSet::from(["rust".into()])));
    /// ```
    pub fn runs_in(&self, ecosystems: &BTreeSet<String>) -> bool {
        self.check().is_some()
            && self.language.as_ref().is_some_and(|language| ecosystems.contains(language))
    }
}

impl DomainModel {
    /// The languages that the catalogue has a check for.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// use alloy_graph::model::{Literal, Term};
    ///
    /// let mut draft = Draft::default();
    /// for key in ["team/say-why", "team/python/isolate"] {
    ///     let intent = vocab::instance(Kind::Intent, &[key]);
    ///     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// }
    /// // A program of the catalogue checks team/say-why in Rust.
    /// let evidence = vocab::instance(Kind::Evidence, &["team/say-why", "1"]);
    /// for (subject, property, object) in [
    ///     (
    ///         vocab::instance(Kind::Intent, &["team/say-why"]),
    ///         "requiresEvidence",
    ///         evidence.clone().into(),
    ///     ),
    ///     (evidence.clone(), "evidenceLanguage", Literal::from("rust").into()),
    ///     (evidence, "evidenceRun", Literal::from("checks/say-why.sh").into()),
    /// ] {
    ///     let object: Term = object;
    ///     draft.stage_add(Statement::new(subject, vocab::i(property), object)?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // An intent for Python is not a check for Python.
    /// assert_eq!(model.checked_languages().into_iter().collect::<Vec<_>>(), ["rust"]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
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

    /// True when the status of an intent does not say that it should no longer
    /// guide work.
    fn guides_work(&self, intent: &NamedNode) -> bool {
        let status = self.string(intent, &T.status).and_then(|word| Status::from_word(&word));
        status.is_none_or(Status::guides_work)
    }

    /// Why a run of every check leaves an intent out, when it does.
    ///
    /// It is what was recorded here, as [`Standing::left_out`] says, or else that
    /// the status of the intent says that it should no longer guide work. An
    /// intent that this codebase adopted is checked whatever its status is.
    /// Nothing need be recorded about the intent.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// use alloy_graph::{domain::LeftOut, model::Literal};
    ///
    /// let [active, old] = ["team/say-why", "team/say-how"]
    ///     .map(|key| vocab::instance(Kind::Intent, &[key]));
    /// let mut draft = Draft::default();
    /// for (intent, status) in [(&active, "active"), (&old, "deprecated")] {
    ///     draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    ///     let status = Literal::from(status);
    ///     draft.stage_add(Statement::new(intent.clone(), vocab::i("status"), status)?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert_eq!(model.left_out(&active), None);
    /// assert_eq!(model.left_out(&old), Some(LeftOut::Retired));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn left_out(&self, intent: &NamedNode) -> Option<LeftOut> {
        let standing = self.standing(intent);
        let adopted = standing
            .as_ref()
            .is_some_and(|standing| standing.stance == Some(Decision::Adopted));
        let retired = !adopted && !self.guides_work(intent);
        standing
            .and_then(|standing| standing.left_out())
            .or_else(|| retired.then_some(LeftOut::Retired))
    }

    /// Every standing of an intent that the latest check found held and that
    /// nobody decided about, in the order of the codebase's standings. An intent
    /// whose status says that it should no longer guide work is not here, as in
    /// [`Self::undecided`]: nobody is asked to adopt it.
    ///
    /// ```
    /// # use alloy_graph::DomainModel;
    /// # fn example(model: &DomainModel) {
    /// for standing in model.held_undecided() {
    ///     println!("Held, and nobody decided about it: {}", standing.title);
    /// }
    /// # }
    /// // With no codebase open, nothing was found held.
    /// # let none = alloy_graph::DomainModel::default();
    /// # example(&none);
    /// # assert_eq!(none.held_undecided().count(), 0);
    /// ```
    pub fn held_undecided(&self) -> impl Iterator<Item = &Standing> {
        self.codebase()
            .into_iter()
            .flat_map(|codebase| &codebase.standings)
            .filter(|standing| {
                standing.kind == StandingKind::HeldUnrecorded && self.guides_work(&standing.intent)
            })
    }

    /// True when the catalogue has a check of an intent for one of these
    /// ecosystems.
    fn has_check(&self, intent: &NamedNode, ecosystems: &BTreeSet<String>) -> bool {
        self.evidence(intent).iter().any(|evidence| evidence.runs_in(ecosystems))
    }

    /// The shared intents for a codebase with these projects: those for any of
    /// them. For one project, they are the general intents and those of its
    /// ecosystems. A general intent that one of those specializes is left out,
    /// because that one stands for it there. Nothing stands for it in a project
    /// of another ecosystem, so there it is listed.
    ///
    /// An intent stands for a general one only while the codebase adopted it or
    /// has yet to decide about it. One that the codebase declined or put off, or
    /// that a person said does not apply, is still for the codebase and stands for
    /// nothing, so the general one is listed beside it. [`Self::left_out`] says
    /// which these are.
    ///
    /// An intent whose status says that it should no longer guide work is for
    /// no codebase, and stands for nothing.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// use alloy_graph::ecosystems::Project;
    /// use std::collections::BTreeSet;
    ///
    /// let [general, rust, elixir] = ["team/isolate", "team/rust/isolate", "team/elixir/supervise"]
    ///     .map(|key| vocab::instance(Kind::Intent, &[key]));
    /// let mut draft = Draft::default();
    /// for intent in [&general, &rust, &elixir] {
    ///     draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// }
    /// draft.stage_add(Statement::new(rust.clone(), vocab::i("specializes"), general.clone())?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let found = |ecosystem: &str| -> BTreeSet<_> {
    ///     let project = Project::at_root(BTreeSet::from([ecosystem.to_owned()]));
    ///     model.intents_for(&[project]).into_iter().map(|row| row.iri.clone()).collect()
    /// };
    /// // The Rust intent stands for the general one in Rust code, and nowhere else.
    /// assert_eq!(found("rust"), BTreeSet::from([rust]));
    /// assert_eq!(found("elixir"), BTreeSet::from([general, elixir]));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn intents_for(&self, projects: &[Project]) -> Vec<&IntentRow> {
        let mut found: HashSet<&NamedNode> = HashSet::new();
        for project in projects {
            let (general, specific): (Vec<_>, Vec<_>) = self
                .intent_rows
                .iter()
                .map(|row| &row.iri)
                .filter(|intent| self.is_for(intent, project) && self.guides_work(intent))
                .partition(|intent| {
                    folders_of_key(&intent_key(intent).unwrap_or_default()).is_empty()
                });
            let stood_for: HashSet<&NamedNode> = specific
                .iter()
                .filter(|intent| self.left_out(intent).is_none())
                .flat_map(|intent| self.nodes(intent, &T.specializes))
                .collect();
            found.extend(specific);
            found.extend(general.into_iter().filter(|intent| !stood_for.contains(intent)));
        }
        self.intent_rows.iter().filter(|row| found.contains(&row.iri)).collect()
    }

    /// Every intent for a codebase with these projects that has no decision and
    /// nothing found here, by reason, then category, then title. An intent
    /// with a check for one of the ecosystems is listed wherever its record
    /// sits, because a run of every check runs that check too.
    ///
    /// An intent whose status says that it should no longer guide work is not
    /// listed, also when it has a check. A run of every check leaves it out, and
    /// nothing is missing when nobody decides about it.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// use alloy_graph::model::{Literal, Term};
    /// use alloy_graph::{domain::NoRecordReason, ecosystems::Project};
    /// use std::collections::BTreeSet;
    ///
    /// # let mut draft = Draft::default();
    /// # for key in ["team/say-why", "team/isolate", "team/go/handle-errors"] {
    /// #     let intent = vocab::instance(Kind::Intent, &[key]);
    /// #     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// # }
    /// # // A program of the catalogue checks team/say-why in Rust.
    /// # let evidence = vocab::instance(Kind::Evidence, &["team/say-why", "1"]);
    /// # for (subject, property, object) in [
    /// #     (
    /// #         vocab::instance(Kind::Intent, &["team/say-why"]),
    /// #         "requiresEvidence",
    /// #         evidence.clone().into(),
    /// #     ),
    /// #     (evidence.clone(), "evidenceLanguage", Literal::from("rust").into()),
    /// #     (evidence, "evidenceRun", Literal::from("checks/say-why.sh").into()),
    /// # ] {
    /// #     let object: Term = object;
    /// #     draft.stage_add(Statement::new(subject, vocab::i(property), object)?);
    /// # }
    /// # let model = DomainModel::default().with_draft(&draft);
    /// // The catalogue has team/say-why with a check for Rust, and team/isolate and
    /// // team/go/handle-errors with none. Nothing is recorded in this codebase.
    /// let project = Project::at_root(BTreeSet::from(["rust".into()]));
    /// let found: Vec<_> = model
    ///     .without_record(&[project])
    ///     .into_iter()
    ///     .map(|one| (vocab::key(&one.intent, Kind::Intent).unwrap_or_default(), one.why))
    ///     .collect();
    /// assert_eq!(
    ///     found,
    ///     [
    ///         ("team/isolate".into(), NoRecordReason::NoCheck),
    ///         ("team/say-why".into(), NoRecordReason::NoResult),
    ///     ]
    /// );
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn without_record(&self, projects: &[Project]) -> Vec<WithoutRecord> {
        let ecosystems = ecosystems::of_all(projects);
        let recorded: HashSet<&NamedNode> = self
            .codebase()
            .into_iter()
            .flat_map(|codebase| codebase.standings.iter().map(|standing| &standing.intent))
            .collect();
        let for_it: HashSet<&NamedNode> =
            self.intents_for(projects).into_iter().map(|row| &row.iri).collect();
        let mut found: Vec<(&IntentRow, NoRecordReason)> = self
            .intent_rows
            .iter()
            .filter(|row| !recorded.contains(&row.iri) && self.guides_work(&row.iri))
            .filter_map(|row| {
                let why = if self.has_check(&row.iri, &ecosystems) {
                    NoRecordReason::NoResult
                } else if for_it.contains(&row.iri) {
                    NoRecordReason::NoCheck
                } else {
                    return None;
                };
                Some((row, why))
            })
            .collect();
        found.sort_by_cached_key(|(row, why)| (*why, place(row)));
        found
            .into_iter()
            .map(|(row, why)| WithoutRecord {
                intent: row.iri.clone(),
                title: row.title.clone(),
                category: row.category.clone(),
                why,
            })
            .collect()
    }

    /// Every intent for a codebase with these projects that nobody decided
    /// about, by category and then title. What a check found is not a decision,
    /// so an intent is here whatever a check found. One that a person said does
    /// not apply here is not, and neither is one whose status says that it should
    /// no longer guide work.
    ///
    /// A general intent is here when nothing stands for it, as
    /// [`Self::intents_for`] says, so it is back when the codebase turns down the
    /// one that specializes it. One with a check for one of the ecosystems is here
    /// even when another stands for it, as in [`Self::without_record`]: that check
    /// runs, and what it finds waits for a decision.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// use alloy_graph::model::{Literal, Term};
    /// use alloy_graph::ecosystems::Project;
    /// use std::collections::BTreeSet;
    ///
    /// # let mut draft = Draft::default();
    /// # for key in ["team/say-why", "team/isolate", "team/go/handle-errors"] {
    /// #     let intent = vocab::instance(Kind::Intent, &[key]);
    /// #     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// # }
    /// # // A program of the catalogue checks team/say-why in Rust.
    /// # let evidence = vocab::instance(Kind::Evidence, &["team/say-why", "1"]);
    /// # for (subject, property, object) in [
    /// #     (
    /// #         vocab::instance(Kind::Intent, &["team/say-why"]),
    /// #         "requiresEvidence",
    /// #         evidence.clone().into(),
    /// #     ),
    /// #     (evidence.clone(), "evidenceLanguage", Literal::from("rust").into()),
    /// #     (evidence, "evidenceRun", Literal::from("checks/say-why.sh").into()),
    /// # ] {
    /// #     let object: Term = object;
    /// #     draft.stage_add(Statement::new(subject, vocab::i(property), object)?);
    /// # }
    /// # let model = DomainModel::default().with_draft(&draft);
    /// // The catalogue has team/say-why with a check for Rust, and team/isolate and
    /// // team/go/handle-errors with none. Nobody decided about any of them.
    /// let project = Project::at_root(BTreeSet::from(["rust".into()]));
    /// let found: Vec<_> = model
    ///     .undecided(&[project])
    ///     .into_iter()
    ///     .map(|one| (vocab::key(&one.intent, Kind::Intent).unwrap_or_default(), one.has_check))
    ///     .collect();
    /// assert_eq!(found, [("team/isolate".into(), false), ("team/say-why".into(), true)]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn undecided(&self, projects: &[Project]) -> Vec<Undecided> {
        let ecosystems = ecosystems::of_all(projects);
        let settled: HashSet<&NamedNode> = self
            .codebase()
            .into_iter()
            .flat_map(|codebase| &codebase.standings)
            .filter(|standing| {
                standing.stance.is_some() || standing.left_out() == Some(LeftOut::DoesNotApply)
            })
            .map(|standing| &standing.intent)
            .collect();
        let for_it: HashSet<&NamedNode> =
            self.intents_for(projects).into_iter().map(|row| &row.iri).collect();
        let mut found: Vec<(&IntentRow, bool)> = self
            .intent_rows
            .iter()
            .filter(|row| !settled.contains(&row.iri) && self.guides_work(&row.iri))
            .map(|row| (row, self.has_check(&row.iri, &ecosystems)))
            .filter(|(row, has_check)| *has_check || for_it.contains(&row.iri))
            .collect();
        found.sort_by_cached_key(|(row, _)| place(row));
        found
            .into_iter()
            .map(|(row, has_check)| Undecided {
                intent: row.iri.clone(),
                title: row.title.clone(),
                category: row.category.clone(),
                has_check,
            })
            .collect()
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
