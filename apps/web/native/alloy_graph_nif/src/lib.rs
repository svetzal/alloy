//! The graph library as Erlang native functions, for `Alloy.Graph.Native`.
//!
//! Nothing here decides anything. Each type is a copy of one in
//! [`alloy_graph::report`] that Elixir can read, and each `From` copies
//! fields. A rule belongs in alloy-graph.
use alloy_graph::{
    Environment, Error, Revision as Pointer,
    domain::{self, MeasureValue, StandingGroup},
    report,
};
use rustler::{NifMap, NifUnitEnum, NifUntaggedEnum};
use std::{path::Path, thread};

/// The stack a read runs on. The Erlang VM gives its own threads a few
/// hundred kilobytes, and running out of stack would end the whole VM.
const STACK_BYTES: usize = 8 * 1024 * 1024;

#[derive(NifMap)]
struct Codebase {
    name: String,
    description: Option<String>,
    revision: Option<Revision>,
    intents: Vec<Intent>,
    without_record: Result<Vec<WithoutRecord>, String>,
    unreadable_catalogue_records: Vec<String>,
}

#[derive(NifMap)]
struct Revision {
    commit: String,
    uncommitted: bool,
}

#[derive(NifMap)]
struct Intent {
    key: String,
    title: String,
    known: bool,
    capability: Option<String>,
    strategy: Option<String>,
    threats: Vec<String>,
    expectations: Vec<String>,
    tradeoffs: Vec<String>,
    own: OwnTerms,
    decision: Decision,
    standing: Standing,
    group: Group,
    sentence: String,
    observation: Option<Observation>,
}

#[derive(NifMap)]
struct WithoutRecord {
    key: String,
    title: String,
    category: Option<String>,
    why: NoRecordReason,
}

#[derive(NifUnitEnum)]
enum NoRecordReason {
    NoCheck,
    NoResult,
}

#[derive(NifMap)]
struct OwnTerms {
    strategy: Option<String>,
    threats: Vec<String>,
    expectations: Vec<String>,
    tradeoffs: Vec<String>,
    paths: Vec<String>,
}

#[derive(NifMap)]
struct Decision {
    choice: Choice,
    by: Option<String>,
    on: Option<String>,
    sentence: Option<String>,
}

#[derive(NifUnitEnum)]
enum Choice {
    Adopted,
    Declined,
    Deferred,
    None,
}

#[derive(NifUnitEnum)]
enum Standing {
    IntentChanged,
    Drifted,
    NotHeld,
    HeldUnrecorded,
    Undetermined,
    Held,
    NotChecked,
    Deferred,
    Declined,
    DoesNotApply,
    NoRecord,
}

#[derive(NifUnitEnum)]
enum Group {
    NeedsAttention,
    Held,
    Planned,
    SetAside,
    DoesNotApply,
}

#[derive(NifMap)]
struct Observation {
    outcome: Option<Outcome>,
    at: Option<String>,
    verifier: Option<String>,
    verifier_version: Option<String>,
    revision: Option<Revision>,
    note: Option<String>,
    trusted: bool,
    doubts: Vec<Doubt>,
    measures: Vec<Measure>,
    findings_total: usize,
    findings: Vec<Finding>,
}

#[derive(NifUnitEnum)]
enum Outcome {
    Held,
    NotHeld,
    Undetermined,
    DoesNotApply,
}

#[derive(NifMap)]
struct Doubt {
    reason: DoubtReason,
    sentence: String,
}

#[derive(NifUnitEnum)]
enum DoubtReason {
    IntentChanged,
    OlderCheckCode,
    UncommittedCatalogue,
}

#[derive(NifMap)]
struct Measure {
    name: String,
    value: Value,
}

#[derive(NifUntaggedEnum)]
enum Value {
    Count(u64),
    Flag(bool),
    Number(String),
}

#[derive(NifMap)]
struct Finding {
    kind: String,
    value: Option<String>,
    path: Option<String>,
    line: Option<u64>,
    detail: Option<String>,
}

fn all<A, B: From<A>>(items: Vec<A>) -> Vec<B> {
    items.into_iter().map(B::from).collect()
}

impl From<report::CodebaseReport> for Codebase {
    fn from(from: report::CodebaseReport) -> Self {
        Self {
            name: from.name,
            description: from.description,
            revision: from.revision.map(Into::into),
            intents: all(from.intents),
            without_record: from.without_record.map(all),
            unreadable_catalogue_records: from.unreadable_catalogue_records,
        }
    }
}

impl From<Pointer> for Revision {
    fn from(from: Pointer) -> Self {
        Self {
            commit: from.commit().to_owned(),
            uncommitted: !from.is_clean(),
        }
    }
}

impl From<report::IntentReport> for Intent {
    fn from(from: report::IntentReport) -> Self {
        Self {
            key: from.key,
            title: from.title,
            known: from.known,
            capability: from.capability,
            strategy: from.strategy,
            threats: from.threats,
            expectations: from.expectations,
            tradeoffs: from.tradeoffs,
            own: from.own.into(),
            decision: from.decision.into(),
            standing: from.state.into(),
            group: from.group.into(),
            sentence: from.sentence,
            observation: from.observation.map(Into::into),
        }
    }
}

impl From<report::WithoutRecordReport> for WithoutRecord {
    fn from(from: report::WithoutRecordReport) -> Self {
        Self {
            key: from.key,
            title: from.title,
            category: from.category,
            why: match from.why {
                domain::NoRecordReason::NoCheck => NoRecordReason::NoCheck,
                domain::NoRecordReason::NoResult => NoRecordReason::NoResult,
            },
        }
    }
}

impl From<report::OwnTerms> for OwnTerms {
    fn from(from: report::OwnTerms) -> Self {
        Self {
            strategy: from.strategy,
            threats: from.threats,
            expectations: from.expectations,
            tradeoffs: from.tradeoffs,
            paths: from.paths,
        }
    }
}

impl From<report::DecisionReport> for Decision {
    fn from(from: report::DecisionReport) -> Self {
        Self {
            choice: match from.choice {
                Some(domain::Decision::Adopted) => Choice::Adopted,
                Some(domain::Decision::Declined) => Choice::Declined,
                Some(domain::Decision::Deferred) => Choice::Deferred,
                None => Choice::None,
            },
            by: from.by,
            on: from.on.map(|day| day.to_string()),
            sentence: from.sentence,
        }
    }
}

impl From<report::StandingState> for Standing {
    fn from(from: report::StandingState) -> Self {
        use report::StandingState as From;
        match from {
            From::IntentChanged => Self::IntentChanged,
            From::Drifted => Self::Drifted,
            From::NotHeld => Self::NotHeld,
            From::HeldUnrecorded => Self::HeldUnrecorded,
            From::Undetermined => Self::Undetermined,
            From::Held => Self::Held,
            From::NotChecked => Self::NotChecked,
            From::Deferred => Self::Deferred,
            From::Declined => Self::Declined,
            From::DoesNotApply => Self::DoesNotApply,
            From::NoRecord => Self::NoRecord,
        }
    }
}

impl From<StandingGroup> for Group {
    fn from(from: StandingGroup) -> Self {
        match from {
            StandingGroup::NeedsAttention => Self::NeedsAttention,
            StandingGroup::Held => Self::Held,
            StandingGroup::Planned => Self::Planned,
            StandingGroup::SetAside => Self::SetAside,
            StandingGroup::DoesNotApply => Self::DoesNotApply,
        }
    }
}

impl From<report::ObservationReport> for Observation {
    fn from(from: report::ObservationReport) -> Self {
        Self {
            outcome: from.outcome.map(Into::into),
            at: from.at.map(|time| time.to_rfc3339()),
            verifier: from.verifier,
            verifier_version: from.verifier_version,
            revision: from.revision.map(Into::into),
            note: from.note,
            trusted: from.doubts.is_empty(),
            doubts: all(from.doubts),
            measures: all(from.measures),
            findings_total: from.findings_total,
            findings: all(from.findings),
        }
    }
}

impl From<domain::Outcome> for Outcome {
    fn from(from: domain::Outcome) -> Self {
        match from {
            domain::Outcome::BorneOut => Self::Held,
            domain::Outcome::NotBorneOut => Self::NotHeld,
            domain::Outcome::Undetermined => Self::Undetermined,
            domain::Outcome::DoesNotApply => Self::DoesNotApply,
        }
    }
}

impl From<domain::Doubt> for Doubt {
    fn from(from: domain::Doubt) -> Self {
        Self {
            reason: match from {
                domain::Doubt::IntentChanged => DoubtReason::IntentChanged,
                domain::Doubt::OlderCheckCode => DoubtReason::OlderCheckCode,
                domain::Doubt::UncommittedCatalogue => DoubtReason::UncommittedCatalogue,
            },
            sentence: from.sentence().to_owned(),
        }
    }
}

impl From<domain::Measure> for Measure {
    fn from(from: domain::Measure) -> Self {
        Self {
            name: from.name,
            value: match from.value {
                MeasureValue::Count(count) => Value::Count(count),
                MeasureValue::Flag(flag) => Value::Flag(flag),
                MeasureValue::Number(text) => Value::Number(text),
            },
        }
    }
}

impl From<domain::FindingView> for Finding {
    fn from(from: domain::FindingView) -> Self {
        Self {
            kind: from.kind,
            value: from.value,
            path: from.path,
            line: from.line,
            detail: from.detail,
        }
    }
}

/// Run `read` on a thread with room for it. A panic there is an error here.
fn on_its_own_stack<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, Error> + Send + 'static,
) -> Result<T, String> {
    thread::Builder::new()
        .name("alloy-graph".into())
        .stack_size(STACK_BYTES)
        .spawn(read)
        .map_err(|error| format!("The records could not be read: {error}."))?
        .join()
        .map_err(|_| {
            "Alloy failed while it read the records. This is a fault in Alloy.".to_owned()
        })?
        .map_err(|error| error.to_string())
}

/// Called through `Alloy.Graph.Native.read_codebase/2`, which first makes it
/// possible to wait for git inside the Erlang VM.
#[rustler::nif(schedule = "DirtyIo")]
fn read_codebase_nif(catalogue_dir: String, repository_dir: String) -> Result<Codebase, String> {
    on_its_own_stack(move || {
        alloy_graph::read_codebase(
            Path::new(&catalogue_dir),
            Path::new(&repository_dir),
            Environment::real("Alloy"),
        )
    })
    .map(Into::into)
}

rustler::init!("Elixir.Alloy.Graph.Native");
