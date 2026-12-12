//! What a page about one codebase shows, as plain data: each intent the
//! codebase has a decision or an observation about, what was decided, what was
//! found, and how the intent stands. The intents for the codebase that nothing
//! is recorded about are listed apart.
//!
//! Nothing here decides how an intent stands. It copies what the read model
//! worked out and drops the identifiers, which a page never shows.
use crate::{
    Environment, Error, GraphStore, Inputs, Revision,
    domain::{
        ClaimKind, ClaimRef, Decision, DomainModel, Doubt, FindingView, IntentView, Measure,
        NoRecordReason, ObservationView, Outcome, Standing, StandingGroup, StandingKind,
        WithoutRecord,
    },
    ecosystems,
    model::NamedNode,
    projection::ParseFailure,
    repository,
    vocab::{self, Kind},
};
use chrono::{DateTime, NaiveDate, Utc};
use std::path::Path;

/// The most findings of one observation a report lists. The rest are counted.
pub const FINDINGS_LISTED: usize = 20;

/// One codebase and how each intent stands in it.
#[derive(Debug, Clone, PartialEq)]
pub struct CodebaseReport {
    /// What the codebase is called.
    pub name: String,
    /// What it is.
    pub description: Option<String>,
    /// Where its code stands, when it has a history.
    pub revision: Option<Revision>,
    /// Every intent with a decision or an observation here, by group and then
    /// by title.
    pub intents: Vec<IntentReport>,
    /// The intents for this codebase that nothing is recorded about, by reason,
    /// then category, then title. When the ecosystems of the codebase are not
    /// known, this is why, for the person who asked.
    pub without_record: Result<Vec<WithoutRecordReport>, String>,
    /// Catalogue records that could not be read, so nothing is known of them.
    pub unreadable_catalogue_records: Vec<String>,
}

/// One intent, what it asks and how it stands in the codebase.
#[derive(Debug, Clone, PartialEq)]
pub struct IntentReport {
    /// The record key, such as `craftsperson/rust/prefer-fakes`.
    pub key: String,
    /// The title, or the key when the catalogue does not have the intent.
    pub title: String,
    /// False when the codebase's records name an intent that is neither in the
    /// catalogue nor its own. What it asks is then not known.
    pub known: bool,
    /// What it gives us.
    pub capability: Option<String>,
    /// What we do.
    pub strategy: Option<String>,
    /// What goes wrong otherwise.
    pub threats: Vec<String>,
    /// What we expect to be true.
    pub expectations: Vec<String>,
    /// What it costs.
    pub tradeoffs: Vec<String>,
    /// What the codebase states for itself, beside the shared intent.
    pub own: OwnTerms,
    /// What the codebase decided.
    pub decision: DecisionReport,
    /// How it stands.
    pub state: StandingState,
    /// The group the standing belongs to.
    pub group: StandingGroup,
    /// The standing in words, with a second sentence when it rests on a check
    /// made with older check code.
    pub sentence: String,
    /// What was found the last time someone or something looked.
    pub observation: Option<ObservationReport>,
}

/// One intent for the codebase that nothing is recorded about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithoutRecordReport {
    /// The record key.
    pub key: String,
    /// The title.
    pub title: String,
    /// The category, as the catalogue spells it.
    pub category: Option<String>,
    /// Why nothing is recorded.
    pub why: NoRecordReason,
}

/// What a codebase states for itself about a shared intent. The reason for a
/// decision against an intent is one of its expectations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnTerms {
    /// Its own strategy, when it differs from the shared one.
    pub strategy: Option<String>,
    /// Its own threats.
    pub threats: Vec<String>,
    /// Its own expectations.
    pub expectations: Vec<String>,
    /// The costs it accepts.
    pub tradeoffs: Vec<String>,
    /// The paths the intent applies to. Empty when it applies everywhere.
    pub paths: Vec<String>,
}

/// What a codebase decided about an intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionReport {
    /// The decision. `None` when none is recorded.
    pub choice: Option<Decision>,
    /// Who decided.
    pub by: Option<String>,
    /// The day it was decided.
    pub on: Option<NaiveDate>,
    /// Who decided, when and from what, in a sentence.
    pub sentence: Option<String>,
}

/// What was found the last time someone or something looked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationReport {
    /// What was found.
    pub outcome: Option<Outcome>,
    /// When.
    pub at: Option<DateTime<Utc>>,
    /// The tool or person that looked.
    pub verifier: Option<String>,
    /// The version of the tool.
    pub verifier_version: Option<String>,
    /// Where the codebase stood.
    pub revision: Option<Revision>,
    /// What the looker wrote.
    pub note: Option<String>,
    /// Why the check can no longer be relied on. Empty when it can.
    pub doubts: Vec<Doubt>,
    /// What was counted.
    pub measures: Vec<Measure>,
    /// How many places it points at.
    pub findings_total: usize,
    /// The first [`FINDINGS_LISTED`] of them.
    pub findings: Vec<FindingView>,
}

/// How an intent stands, as one word. It is [`StandingKind`] without what an
/// earlier look found, which the sentence says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StandingState {
    /// The intent has changed since it was checked.
    IntentChanged,
    /// It was held before, and the latest check found it is not.
    Drifted,
    /// The latest check found it is not held.
    NotHeld,
    /// Held, with no decision recorded.
    HeldUnrecorded,
    /// The latest check could not tell.
    Undetermined,
    /// Adopted and held.
    Held,
    /// Adopted, and nobody has checked it.
    NotChecked,
    /// Put off for later.
    Deferred,
    /// Decided against.
    Declined,
    /// It has no bearing on the codebase.
    DoesNotApply,
    /// The codebase names the intent and says nothing more about it.
    NoRecord,
}

impl From<StandingKind> for StandingState {
    fn from(kind: StandingKind) -> Self {
        match kind {
            StandingKind::IntentChanged { .. } => Self::IntentChanged,
            StandingKind::NotHeld { drifted: true } => Self::Drifted,
            StandingKind::NotHeld { drifted: false } => Self::NotHeld,
            StandingKind::HeldUnrecorded => Self::HeldUnrecorded,
            StandingKind::Undetermined => Self::Undetermined,
            StandingKind::Held => Self::Held,
            StandingKind::NotObserved => Self::NotChecked,
            StandingKind::Deferred => Self::Deferred,
            StandingKind::Declined => Self::Declined,
            StandingKind::DoesNotApply => Self::DoesNotApply,
            StandingKind::NoRecord => Self::NoRecord,
        }
    }
}

/// Read how each intent stands in a codebase, from the catalogue and the
/// records in the repository's `.intent` folder. Nothing is written.
///
/// A folder that is missing, a repository with no records, records that are
/// not valid, and a catalogue with no readable intent are errors. One
/// catalogue record that cannot be read is not: it is named in the report.
pub fn read_codebase(
    catalogue: &Path,
    repository: &Path,
    env: Environment,
) -> Result<CodebaseReport, Error> {
    for (what, folder) in [("catalogue", catalogue), ("repository", repository)] {
        if !folder.is_dir() {
            return Err(Error::Reading(format!(
                "The {what} folder {} does not exist.",
                folder.display()
            )));
        }
    }
    if !catalogue.join("intents").is_dir() {
        return Err(no_intents(catalogue));
    }
    let records = repository::read(repository)?;
    if records.files.is_empty() {
        return Err(Error::Reading(format!(
            "The repository {} has no records: there are no record files in {}.",
            repository.display(),
            repository::FOLDER
        )));
    }
    if !records.failures.is_empty() {
        return Err(Error::Reading(format!(
            "The repository has records that cannot be read: {}.",
            listed(&records.failures)
        )));
    }
    let store = GraphStore::build(
        &Inputs {
            atlas: catalogue.into(),
            journal: None,
            repository: Some(repository.into()),
        },
        env,
    )?;
    if store.report().records == 0 {
        return Err(no_intents(catalogue));
    }
    let model = store.domain()?;
    let codebase = model
        .codebase()
        .ok_or_else(|| Error::Reading("No codebase could be read from the repository.".into()))?;
    Ok(CodebaseReport {
        name: codebase.title.clone(),
        description: codebase.description.clone(),
        revision: codebase.revision.clone(),
        intents: codebase.standings.iter().map(|standing| intent(&model, standing)).collect(),
        without_record: ecosystems::of_codebase(catalogue, repository, &model)
            .map(|ecosystems| {
                model.without_record(&ecosystems).into_iter().map(without_record).collect()
            })
            // An error ends without a full stop, for a command line to go on
            // from. This one is shown as a sentence.
            .map_err(|error| format!("{}.", error.to_string().trim_end())),
        unreadable_catalogue_records: store
            .report()
            .parse_failures
            .iter()
            .map(|failure| failure.path.clone())
            .collect(),
    })
}

fn no_intents(catalogue: &Path) -> Error {
    Error::Reading(format!(
        "The catalogue folder {} has no intent that can be read. Intents are the TOML files in its intents folder.",
        catalogue.display()
    ))
}

fn listed(failures: &[ParseFailure]) -> String {
    failures
        .iter()
        .map(|failure| format!("{} ({})", failure.path, failure.message))
        .collect::<Vec<_>>()
        .join(", ")
}

fn key(intent: &NamedNode) -> String {
    vocab::key(intent, Kind::Intent).unwrap_or_else(|| intent.as_str().to_owned())
}

fn without_record(intent: WithoutRecord) -> WithoutRecordReport {
    WithoutRecordReport {
        key: key(&intent.intent),
        title: intent.title,
        category: intent.category,
        why: intent.why,
    }
}

fn intent(model: &DomainModel, standing: &Standing) -> IntentReport {
    let key = key(&standing.intent);
    let shared = model.intent(&standing.intent);
    let shared = shared.as_ref();
    let reasons = |kind: ClaimKind| -> Vec<String> {
        shared
            .iter()
            .flat_map(|intent| intent.reasons.iter().chain(&intent.costs))
            .filter(|card| card.kind == kind)
            .map(|card| card.text.value.clone())
            .collect()
    };
    IntentReport {
        title: shared.map_or_else(|| key.clone(), |_| standing.title.clone()),
        key,
        known: shared.is_some(),
        capability: shared.and_then(|intent| Some(intent.capability.as_ref()?.value.clone())),
        strategy: shared.and_then(|intent| Some(intent.strategy.as_ref()?.value.clone())),
        threats: reasons(ClaimKind::Threat),
        expectations: reasons(ClaimKind::Expectation),
        tradeoffs: reasons(ClaimKind::Cost),
        own: own_terms(standing, shared),
        decision: DecisionReport {
            choice: standing.stance,
            by: standing.decided_by.clone(),
            on: standing.decided_on,
            sentence: standing.decided.clone(),
        },
        state: standing.kind.into(),
        group: standing.group(),
        sentence: sentence(standing),
        observation: standing.observation.as_ref().map(observation),
    }
}

fn sentence(standing: &Standing) -> String {
    let mut text = standing.sentence();
    if standing.needs_recheck() {
        text.push_str(" Checked with older check code.");
    }
    text
}

/// What the codebase states beside the intent itself. An intent of the
/// codebase's own that specializes nothing has its terms in the intent, so
/// they are not given twice.
fn own_terms(standing: &Standing, shared: Option<&IntentView>) -> OwnTerms {
    let is_shared = |claim: &ClaimRef| {
        shared
            .iter()
            .flat_map(|intent| intent.reasons.iter().chain(&intent.costs))
            .any(|card| card.claim == claim.iri)
    };
    let texts = |claims: &[ClaimRef]| -> Vec<String> {
        claims
            .iter()
            .filter(|claim| !is_shared(claim))
            .map(|claim| claim.text.clone())
            .collect()
    };
    OwnTerms {
        strategy: standing.strategy.as_ref().map(|strategy| strategy.value.clone()),
        threats: texts(&standing.threats),
        expectations: texts(&standing.expectations),
        tradeoffs: texts(&standing.costs),
        paths: standing.paths.clone(),
    }
}

fn observation(view: &ObservationView) -> ObservationReport {
    let (verifier, version) = view.verifier().unzip();
    ObservationReport {
        outcome: view.outcome,
        at: view.when,
        verifier: verifier.map(str::to_owned),
        verifier_version: version.flatten().map(str::to_owned),
        revision: view.revision.clone(),
        note: view.note.clone(),
        doubts: view.doubts(),
        measures: view.measures.clone(),
        findings_total: view.findings.len(),
        findings: view.findings.iter().take(FINDINGS_LISTED).cloned().collect(),
    }
}
