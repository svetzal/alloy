//! The domain layer: what the statements mean, in the words of the people who
//! use them. Intents, the reasons they rest on, the costs they accept and the
//! evidence they ask for.
//!
//! [`DomainModel`] is a plain-data read model taken from the store in one
//! pass. [`commands`] turns a decision into staged adds and removes, and
//! [`describe`] turns adds and removes back into sentences. Nothing in the
//! public surface of this module names a resource by its IRI in text.
mod asked;
pub mod cases;
pub mod check;
pub mod codebase;
pub mod commands;
mod decisions;
pub mod describe;
mod guidance;
mod looked_at;
mod named_check;
pub mod new_intent;
mod relations;
pub mod resolve;
pub mod shared;
mod without_record;

use crate::{
    Revision,
    edit::Draft,
    projection,
    record_homes::RecordHomes,
    statement::Statement,
    vocab::{self, Kind},
};
pub use cases::{CaseView, StandingCounts, ThreatView};
pub use codebase::{
    CodebaseView, Decision, Doubt, FindingView, LeftOut, Measure, MeasureValue, Method,
    ObservationView, Outcome, Standing, StandingGroup, StandingKind, StandingState,
};
use describe::Sentence;
pub use guidance::{Guidance, Guide, LintRules};
pub use named_check::NamedCheck;
use oxigraph::model::{NamedNode, Term};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{Arc, LazyLock},
};
pub(crate) use without_record::folders_of_key;
pub use without_record::{NoRecordReason, Undecided, WithoutRecord};

/// The terms the domain layer reads and writes, built once.
pub(crate) struct Terms {
    pub rdf_type: NamedNode,
    pub intent: NamedNode,
    pub capability: NamedNode,
    pub evidence: NamedNode,
    pub title: NamedNode,
    pub identifier: NamedNode,
    pub description: NamedNode,
    pub strategy: NamedNode,
    pub status: NamedNode,
    pub confidence: NamedNode,
    pub category: NamedNode,
    pub tag: NamedNode,
    pub pursues: NamedNode,
    pub rests_on: NamedNode,
    pub accepts: NamedNode,
    pub specializes: NamedNode,
    pub supersedes: NamedNode,
    pub serves: NamedNode,
    pub requires_evidence: NamedNode,
    pub evidence_of: NamedNode,
    pub has_example: NamedNode,
    pub scope_project: NamedNode,
    pub scope_path: NamedNode,
    pub evidence_type: NamedNode,
    pub evidence_description: NamedNode,
    pub evidence_required: NamedNode,
    pub evidence_language: NamedNode,
    pub evidence_run: NamedNode,
    pub evidence_tool: NamedNode,
    pub evidence_rule: NamedNode,
    pub example_language: NamedNode,
    pub example_good: NamedNode,
    pub example_bad: NamedNode,
    pub source_type: NamedNode,
    pub source_ref: NamedNode,
    pub source_summary: NamedNode,
    pub source_confidence: NamedNode,
    pub statement: NamedNode,
    pub supported_by: NamedNode,
    pub contested_by: NamedNode,
    pub case_of: NamedNode,
    pub wording_at_merge: NamedNode,
    pub reworded_as: NamedNode,
    pub related: NamedNode,
    pub pref_label: NamedNode,
    pub label: NamedNode,
    pub derived_from: NamedNode,
    pub replaces: NamedNode,
    pub applies_in: NamedNode,
    pub stance: NamedNode,
    pub observation: NamedNode,
    pub measure: NamedNode,
    pub finding: NamedNode,
    pub of: NamedNode,
    pub in_codebase: NamedNode,
    pub at_revision: NamedNode,
    pub next_after_revision: NamedNode,
    pub at_atlas_revision: NamedNode,
    pub next_after_atlas_revision: NamedNode,
    pub tree_fingerprint: NamedNode,
    pub atlas_tree_fingerprint: NamedNode,
    pub intent_fingerprint: NamedNode,
    pub answers: NamedNode,
    pub required: NamedNode,
    pub found: NamedNode,
    pub held_before: NamedNode,
    pub note: NamedNode,
    pub observed_by: NamedNode,
    pub method: NamedNode,
    pub observed_at: NamedNode,
    pub has_measure: NamedNode,
    pub measure_name: NamedNode,
    pub value: NamedNode,
    pub has_finding: NamedNode,
    pub finding_kind: NamedNode,
    pub finding_path: NamedNode,
    pub finding_line: NamedNode,
    pub finding_detail: NamedNode,
    pub agent: NamedNode,
    pub software_agent: NamedNode,
    pub attributed_to: NamedNode,
    pub codebase: NamedNode,
    pub decided_on: NamedNode,
}

pub(crate) static T: LazyLock<Terms> = LazyLock::new(|| Terms {
    rdf_type: vocab::rdf("type"),
    intent: vocab::i("Intent"),
    capability: vocab::i("Capability"),
    evidence: vocab::i("EvidenceRequirement"),
    title: vocab::dcterms("title"),
    identifier: vocab::dcterms("identifier"),
    description: vocab::dcterms("description"),
    strategy: vocab::i("strategy"),
    status: vocab::i("status"),
    confidence: vocab::i("confidence"),
    category: vocab::i("category"),
    tag: vocab::i("tag"),
    pursues: vocab::i("pursues"),
    rests_on: vocab::i("restsOn"),
    accepts: vocab::i("accepts"),
    specializes: vocab::i("specializes"),
    supersedes: vocab::i("supersedes"),
    serves: vocab::i("serves"),
    requires_evidence: vocab::i("requiresEvidence"),
    evidence_of: vocab::i("evidenceOf"),
    has_example: vocab::i("hasExample"),
    scope_project: vocab::i("scopeProject"),
    scope_path: vocab::i("scopePath"),
    evidence_type: vocab::i("evidenceType"),
    evidence_description: vocab::i("evidenceDescription"),
    evidence_required: vocab::i("evidenceRequired"),
    evidence_language: vocab::i("evidenceLanguage"),
    evidence_run: vocab::i("evidenceRun"),
    evidence_tool: vocab::i("evidenceTool"),
    evidence_rule: vocab::i("evidenceRule"),
    example_language: vocab::i("exampleLanguage"),
    example_good: vocab::i("exampleGood"),
    example_bad: vocab::i("exampleBad"),
    source_type: vocab::i("sourceType"),
    source_ref: vocab::i("sourceRef"),
    source_summary: vocab::i("sourceSummary"),
    source_confidence: vocab::i("sourceConfidence"),
    statement: vocab::k("statement"),
    supported_by: vocab::k("supportedBy"),
    contested_by: vocab::k("contestedBy"),
    case_of: vocab::k("caseOf"),
    wording_at_merge: vocab::k("wordingAtMerge"),
    reworded_as: vocab::k("rewordedAs"),
    related: vocab::skos("related"),
    pref_label: vocab::skos("prefLabel"),
    label: vocab::rdfs("label"),
    derived_from: vocab::prov("wasDerivedFrom"),
    replaces: vocab::dcterms("replaces"),
    applies_in: vocab::i("appliesIn"),
    stance: vocab::i("stance"),
    observation: vocab::o("Observation"),
    measure: vocab::o("Measure"),
    finding: vocab::o("Finding"),
    of: vocab::o("of"),
    in_codebase: vocab::o("inCodebase"),
    at_revision: vocab::o("atRevision"),
    next_after_revision: vocab::o("nextAfterRevision"),
    at_atlas_revision: vocab::o("atAtlasRevision"),
    next_after_atlas_revision: vocab::o("nextAfterAtlasRevision"),
    tree_fingerprint: vocab::o("treeFingerprint"),
    atlas_tree_fingerprint: vocab::o("atlasTreeFingerprint"),
    intent_fingerprint: vocab::o("intentFingerprint"),
    answers: vocab::o("answers"),
    required: vocab::o("required"),
    found: vocab::o("found"),
    held_before: vocab::o("heldBefore"),
    note: vocab::o("note"),
    observed_by: vocab::o("observedBy"),
    method: vocab::o("method"),
    observed_at: vocab::o("observedAt"),
    has_measure: vocab::o("hasMeasure"),
    measure_name: vocab::o("name"),
    value: vocab::o("value"),
    has_finding: vocab::o("hasFinding"),
    finding_kind: vocab::o("kind"),
    finding_path: vocab::o("path"),
    finding_line: vocab::o("line"),
    finding_detail: vocab::o("detail"),
    agent: vocab::prov("Agent"),
    software_agent: vocab::prov("SoftwareAgent"),
    attributed_to: vocab::prov("wasAttributedTo"),
    codebase: vocab::i("Codebase"),
    decided_on: vocab::dcterms("date"),
});

/// The ecosystem of an intent whose record sits directly under its collection.
pub const GENERAL: &str = "general";

/// Where a recorded value came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Imported from the atlas and unchanged since.
    Imported,
    /// Changed in Alloy and not saved yet.
    Pending,
    /// One of the open repository's own records.
    Local,
}

/// What the model knows about where it was built.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    /// Which file of the atlas each record is in, and where a new one goes.
    pub(crate) record_homes: RecordHomes,
    /// Where the atlas that was loaded stands, when it has a history.
    pub atlas_revision: Option<Revision>,
    /// The fingerprint of the atlas's check code as it is on disk, when the
    /// atlas is on the next commit after the one it names.
    pub atlas_fingerprint: Option<String>,
    /// The fingerprint of the check code of the atlas that was loaded,
    /// whichever form its pointer has. `None` when it could not be read.
    pub atlas_checks: Option<String>,
    /// The fingerprint of the check code of each atlas commit an observation
    /// says it was made at, by commit. A commit that could not be read is
    /// left out.
    pub checks_at: BTreeMap<String, String>,
    /// What became of each "next after" pointer an observation carries.
    pub resolutions: Vec<resolve::Resolution>,
    /// The codebase whose repository is open, when one is.
    pub codebase: Option<CodebaseContext>,
}

/// The open repository's codebase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodebaseContext {
    /// Identifies the codebase. Never shown.
    pub iri: NamedNode,
    /// False when the repository's records do not describe a codebase yet.
    pub declared: bool,
    /// The folder name of the repository.
    pub name: String,
    /// Where the repository's code stands, when it has a history. Changes
    /// to its own records do not count as changes waiting to be committed.
    pub revision: Option<Revision>,
    /// The fingerprint of the code as it is on disk, when it is on the next
    /// commit after the one it names.
    pub fingerprint: Option<String>,
    /// Record files that could not be read, relative to the repository root.
    pub unreadable: Vec<String>,
}

impl Origin {
    /// True unless the value is as imported or is one of the repository's own
    /// records.
    ///
    /// ```
    /// use alloy_graph::domain::Origin;
    ///
    /// assert!(Origin::Pending.is_changed());
    /// // A record of the open repository is its own work, not an edit to save.
    /// assert!(!Origin::Local.is_changed());
    /// assert!(!Origin::Imported.is_changed());
    /// ```
    pub fn is_changed(&self) -> bool {
        !matches!(self, Self::Imported | Self::Local)
    }
}

/// The kinds of claim, in the order they are listed. They are the threat,
/// the expectation and the tradeoff of an Alloy Engineering Intent Record.
/// There is no other kind: a resource that is none of the three is not a
/// claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ClaimKind {
    /// The force that erodes what an intent protects.
    Threat,
    /// The change, uncertainty or pressure that makes the threat matter.
    Expectation,
    /// What a strategy costs: the tradeoff.
    Cost,
}

impl ClaimKind {
    /// Every kind, in display order.
    pub const ALL: [Self; 3] = [Self::Threat, Self::Expectation, Self::Cost];

    pub(crate) fn class(self) -> NamedNode {
        vocab::k(match self {
            Self::Threat => "Threat",
            Self::Expectation => "Expectation",
            Self::Cost => "Tradeoff",
        })
    }

    pub(crate) fn from_class(class: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.class() == *class)
    }

    /// The heading a claim of this kind sits under on an intent page.
    ///
    /// ```
    /// use alloy_graph::domain::ClaimKind;
    ///
    /// let headings = ClaimKind::ALL.map(ClaimKind::heading);
    /// assert_eq!(
    ///     headings,
    ///     ["What goes wrong otherwise", "What we expect to be true", "What it costs"]
    /// );
    /// ```
    pub fn heading(self) -> &'static str {
        match self {
            Self::Threat => "What goes wrong otherwise",
            Self::Expectation => "What we expect to be true",
            Self::Cost => "What it costs",
        }
    }

    /// One word for filters and chips.
    ///
    /// ```
    /// use alloy_graph::domain::ClaimKind;
    ///
    /// // The vocabulary calls this kind a tradeoff. People see "Cost".
    /// assert_eq!(ClaimKind::Cost.name(), "Cost");
    /// ```
    pub fn name(self) -> &'static str {
        match self {
            Self::Threat => "Threat",
            Self::Expectation => "Expectation",
            Self::Cost => "Cost",
        }
    }

    /// The kind inside a sentence, with its article.
    pub(crate) fn noun(self) -> &'static str {
        match self {
            Self::Threat => "a threat",
            Self::Expectation => "an expectation",
            Self::Cost => "a cost",
        }
    }
}

/// A piece of text with where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// The text.
    pub value: String,
    /// Where it came from.
    pub origin: Origin,
}

/// An intent as other pages name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentRef {
    /// Identifies the intent. Never shown.
    pub iri: NamedNode,
    /// Its title.
    pub title: String,
    /// True when another intent has replaced it.
    pub replaced: bool,
}

/// A claim as other pages name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimRef {
    /// Identifies the claim. Never shown.
    pub iri: NamedNode,
    /// Its statement text.
    pub text: String,
}

/// Something that supports or contests a claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backing {
    /// Another claim.
    Claim(ClaimRef),
    /// A note about a source, in the author's words.
    Note(String),
}

impl Backing {
    /// The text to show.
    ///
    /// ```
    /// use alloy_graph::{domain::{Backing, ClaimRef}, vocab::{self, Kind}};
    ///
    /// let contested_by = [
    ///     Backing::Claim(ClaimRef {
    ///         iri: vocab::instance(Kind::Claim, &["fast-fakes"]),
    ///         text: "Fakes in memory are fast.".into(),
    ///     }),
    ///     Backing::Note("A survey of build times.".into()),
    /// ];
    /// let texts: Vec<&str> = contested_by.iter().map(Backing::text).collect();
    /// assert_eq!(texts, ["Fakes in memory are fast.", "A survey of build times."]);
    /// ```
    pub fn text(&self) -> &str {
        match self {
            Self::Claim(claim) => &claim.text,
            Self::Note(note) => note,
        }
    }
}

/// A reason or a cost on an intent page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasonCard {
    /// The claim.
    pub claim: NamedNode,
    /// Its statement text.
    pub text: Text,
    /// Its kind.
    pub kind: ClaimKind,
    /// How many other intents use the same claim.
    pub shared_with: usize,
    /// What contests the claim. Empty when nothing does.
    pub contested_by: Vec<Backing>,
    /// Where the link between the intent and the claim came from.
    pub link: Origin,
    /// True when the claim stands on its own, and is not in the words of this
    /// intent.
    pub stands_alone: bool,
}

/// One piece of evidence that shows an intent is held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceView {
    /// Identifies the requirement. Never shown.
    pub iri: NamedNode,
    /// What must be shown.
    pub description: Option<Text>,
    /// The kind of evidence, in words.
    pub kind: Option<String>,
    /// The kind as the record writes it.
    pub recorded_kind: Option<String>,
    /// Required or optional. `None` when the record does not say.
    pub required: Option<bool>,
    /// The language the evidence applies to.
    pub language: Option<String>,
    /// The program of the catalogue that produces it. [`Self::check`] says what
    /// the check is, if there is one.
    pub run: Option<String>,
    /// The linter whose rules look for it.
    pub tool: Option<String>,
    /// The names of those rules, sorted.
    pub rules: Vec<String>,
    /// The language pack that has it. `None` when the intent itself asks for
    /// it.
    pub pack: Option<String>,
}

impl EvidenceView {
    /// Where it is from, when that is not the intent itself: "from the rust
    /// pack".
    ///
    /// ```
    /// use alloy_graph::{domain::EvidenceView, vocab::{self, Kind}};
    ///
    /// let mut evidence = EvidenceView {
    ///     iri: vocab::instance(Kind::Evidence, &["small-modules"]),
    ///     description: None,
    ///     kind: None,
    ///     recorded_kind: None,
    ///     required: None,
    ///     language: None,
    ///     run: None,
    ///     tool: None,
    ///     rules: vec![],
    ///     pack: Some("rust".into()),
    /// };
    /// assert_eq!(evidence.from_pack().as_deref(), Some("from the rust pack"));
    ///
    /// // The intent itself asks for it, so there is nothing to say.
    /// evidence.pack = None;
    /// assert_eq!(evidence.from_pack(), None);
    /// ```
    pub fn from_pack(&self) -> Option<String> {
        self.pack.as_ref().map(|pack| format!("from the {pack} pack"))
    }
}

/// Good and bad examples in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExampleView {
    /// The language.
    pub language: String,
    /// An example that holds the intent.
    pub good: Option<String>,
    /// An example that breaks it.
    pub bad: Option<String>,
}

/// Where an intent's content was taken from.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceView {
    /// The kind of source, in words.
    pub kind: Option<String>,
    /// Where to find it.
    pub reference: Option<String>,
    /// What it says.
    pub summary: Option<String>,
    /// How much the source is trusted, from 0 to 1.
    pub confidence: Option<f64>,
}

/// Where an intent is in its life. These are the seven states of an Alloy
/// Engineering Intent Record. Nothing moves an intent from one to another but
/// a person's decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Found by reading, not yet confirmed.
    Hypothesized,
    /// Drafted and ready for review.
    Proposed,
    /// Confirmed as something that should guide work.
    Accepted,
    /// Accepted and in use.
    Active,
    /// An older intent that no longer applies in general.
    Deprecated,
    /// Shown to be untrue, too broad or in conflict with how things are.
    Contradicted,
    /// Replaced by a newer intent.
    Superseded,
}

impl Status {
    /// Every status, in the order of an intent's life.
    pub const ALL: [Self; 7] = [
        Self::Hypothesized,
        Self::Proposed,
        Self::Accepted,
        Self::Active,
        Self::Deprecated,
        Self::Contradicted,
        Self::Superseded,
    ];

    /// The word a record carries.
    ///
    /// ```
    /// use alloy_graph::domain::Status;
    ///
    /// let words = Status::ALL.map(Status::word);
    /// assert_eq!(words[0], "hypothesized");
    /// assert_eq!(words[6], "superseded");
    /// ```
    pub fn word(self) -> &'static str {
        match self {
            Self::Hypothesized => "hypothesized",
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Active => "active",
            Self::Deprecated => "deprecated",
            Self::Contradicted => "contradicted",
            Self::Superseded => "superseded",
        }
    }

    /// The status a recorded word names, when it is one of the seven.
    ///
    /// ```
    /// use alloy_graph::domain::Status;
    ///
    /// assert_eq!(Status::from_word("active"), Some(Status::Active));
    /// // Only the word as a record carries it, not the name that people see.
    /// assert_eq!(Status::from_word("Active"), None);
    /// assert_eq!(Status::from_word("under_review"), None);
    /// ```
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.word() == word)
    }

    /// False for an intent that should no longer guide work.
    pub(crate) fn guides_work(self) -> bool {
        !matches!(self, Self::Deprecated | Self::Contradicted | Self::Superseded)
    }

    /// One word for a list of choices.
    ///
    /// ```
    /// use alloy_graph::domain::Status;
    ///
    /// let choices = Status::ALL.map(Status::name);
    /// assert_eq!(choices[..3], ["Hypothesized", "Proposed", "Accepted"]);
    /// ```
    pub fn name(self) -> &'static str {
        match self {
            Self::Hypothesized => "Hypothesized",
            Self::Proposed => "Proposed",
            Self::Accepted => "Accepted",
            Self::Active => "Active",
            Self::Deprecated => "Deprecated",
            Self::Contradicted => "Contradicted",
            Self::Superseded => "Superseded",
        }
    }

    /// What the status means, in one sentence.
    ///
    /// ```
    /// use alloy_graph::domain::Status;
    ///
    /// // "Accepted" and "Active" are easy to confuse, so a list of choices says both.
    /// assert_eq!(
    ///     Status::Accepted.meaning(),
    ///     "A qualified person has confirmed that it should guide work."
    /// );
    /// assert_eq!(Status::Active.meaning(), "Accepted, and in use now to guide work.");
    /// ```
    pub fn meaning(self) -> &'static str {
        match self {
            Self::Hypothesized => {
                "Found by reading code, conversations or traces, and not yet confirmed by a person."
            }
            Self::Proposed => "Drafted by a person or an assistant, and ready for review.",
            Self::Accepted => "A qualified person has confirmed that it should guide work.",
            Self::Active => "Accepted, and in use now to guide work.",
            Self::Deprecated => {
                "An older intent that no longer applies in general, kept because its history is useful."
            }
            Self::Contradicted => {
                "Code, traces or a review show that it is no longer true, was too broad, or conflicts with how things are now."
            }
            Self::Superseded => "Replaced by a newer intent.",
        }
    }
}

/// A recorded status word as its name and what it means. A word that is not
/// one of the seven is shown as it is.
///
/// ```
/// use alloy_graph::domain::status_words;
///
/// assert_eq!(status_words("superseded"), "Superseded. Replaced by a newer intent.");
/// assert_eq!(status_words("under_review"), "Under review");
/// ```
pub fn status_words(status: &str) -> String {
    Status::from_word(status).map_or_else(
        || humanise(status),
        |status| format!("{}. {}", status.name(), status.meaning()),
    )
}

/// A machine word such as `code_review` as words: "Code review".
///
/// ```
/// use alloy_graph::domain::humanise;
///
/// assert_eq!(humanise("static-check"), "Static check");
/// // Only the first letter changes.
/// assert_eq!(humanise("API_review"), "API review");
/// ```
pub fn humanise(word: &str) -> String {
    let spaced = word.replace(['_', '-'], " ");
    let mut chars = spaced.trim().chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Something an intent page should draw attention to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntentIssue {
    /// Nothing says why the intent exists.
    NoReasons,
    /// A reason it rests on is contested.
    RestsOnContested {
        /// The contested claim.
        claim: ClaimRef,
        /// What contests it.
        contested_by: Vec<Backing>,
    },
    /// Another intent has replaced this one.
    Replaced {
        /// The replacements.
        by: Vec<IntentRef>,
    },
    /// It specializes an intent that has been replaced.
    SpecializesReplaced {
        /// The replaced intent.
        replaced: IntentRef,
        /// What replaced it.
        replacements: Vec<IntentRef>,
    },
}

/// End a sentence with a full stop, unless it has an end already: a full stop, a
/// question mark, an exclamation mark or an ellipsis. One just inside closing
/// quotes counts.
///
/// ```
/// use alloy_graph::domain::close;
///
/// assert_eq!(close("Split large modules"), "Split large modules.");
/// assert_eq!(close("Split large modules."), "Split large modules.");
/// assert_eq!(close("Reworded to 'Split it.'"), "Reworded to 'Split it.'");
/// assert_eq!(close("Now called 'Small modules'"), "Now called 'Small modules'.");
/// assert_eq!(close("Why split it?"), "Why split it?");
/// assert_eq!(close("He said \"Split it.\""), "He said \"Split it.\"");
/// // What is in brackets does not end the sentence around them.
/// assert_eq!(close("Split it (why?)"), "Split it (why?).");
/// ```
pub fn close(sentence: &str) -> String {
    let words = sentence.trim_end_matches(['\'', '"', '\u{2019}', '\u{201d}']);
    if words.ends_with(['.', '?', '!', '\u{2026}']) {
        sentence.to_owned()
    } else {
        format!("{sentence}.")
    }
}

fn quoted_list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names.map(|name| format!("'{name}'")).collect::<Vec<_>>().join(", ")
}

impl IntentIssue {
    /// The issue as a sentence.
    ///
    /// ```
    /// use alloy_graph::{domain::{IntentIssue, IntentRef}, vocab::{self, Kind}};
    ///
    /// let issue = IntentIssue::Replaced {
    ///     by: vec![IntentRef {
    ///         iri: vocab::instance(Kind::Intent, &["handbook/small-modules"]),
    ///         title: "Keep modules small".into(),
    ///         replaced: false,
    ///     }],
    /// };
    /// assert_eq!(issue.sentence(), "Replaced by 'Keep modules small'.");
    /// ```
    pub fn sentence(&self) -> String {
        match self {
            Self::NoReasons => "No recorded reasons. Nothing says why this intent exists.".into(),
            Self::RestsOnContested {
                claim,
                contested_by,
            } => close(&format!(
                "Rests on the contested reason '{}', which is contested by {}",
                claim.text,
                quoted_list(contested_by.iter().map(Backing::text))
            )),
            Self::Replaced { by } => {
                format!("Replaced by {}.", quoted_list(by.iter().map(|i| i.title.as_str())))
            }
            Self::SpecializesReplaced {
                replaced,
                replacements,
            } => format!(
                "Specializes a replaced intent, '{}'. Consider moving to its replacement, {}.",
                replaced.title,
                quoted_list(replacements.iter().map(|i| i.title.as_str()))
            ),
        }
    }
}

/// Something a claim page should draw attention to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimIssue {
    /// No intent uses the claim, it backs no other claim and no threat is a
    /// case of it.
    Unused,
    /// Several intents use it, so weakening it affects all of them.
    Shared {
        /// How many intents.
        intents: usize,
    },
    /// Something contests it.
    Contested,
    /// Other claims say the same thing.
    Twins {
        /// Claims with exactly the same text.
        identical: usize,
        /// Claims whose text differs only in case, spacing or punctuation.
        near: usize,
    },
}

impl ClaimIssue {
    /// The issue as a sentence.
    ///
    /// ```
    /// use alloy_graph::domain::ClaimIssue;
    ///
    /// let twins = ClaimIssue::Twins { identical: 2, near: 1 };
    /// assert_eq!(
    ///     twins.sentence(),
    ///     "3 other claims say the same thing: 2 word for word, 1 almost."
    /// );
    /// ```
    pub fn sentence(&self) -> String {
        let plural = |n: usize, one: &str, many: &str| {
            if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            }
        };
        match self {
            Self::Unused => "No intent uses this.".into(),
            Self::Shared { intents } => {
                format!("{intents} intents use this. Weakening it affects all of them.")
            }
            Self::Contested => {
                "Something gives a reason to doubt this. The intents that depend on it are marked."
                    .into()
            }
            Self::Twins { identical, near } => match (identical, near) {
                (i, 0) => format!(
                    "{} the same thing, word for word.",
                    plural(*i, "other claim says", "other claims say")
                ),
                (0, n) => format!(
                    "{} almost the same thing.",
                    plural(*n, "other claim says", "other claims say")
                ),
                (i, n) => format!(
                    "{} the same thing: {i} word for word, {n} almost.",
                    plural(i + n, "other claim says", "other claims say")
                ),
            },
        }
    }
}

/// Everything an intent page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct IntentView {
    /// Identifies the intent. Never shown.
    pub iri: NamedNode,
    /// The title, or a placeholder when none is recorded.
    pub title: Text,
    /// False when the title is the placeholder.
    pub has_title: bool,
    /// The ecosystem, from where the record sits in the atlas.
    pub ecosystem: String,
    /// The category.
    pub category: Option<String>,
    /// The tags, sorted.
    pub tags: Vec<String>,
    /// What we do.
    pub strategy: Option<Text>,
    /// What it gives us.
    pub capability: Option<Text>,
    /// The claims it rests on.
    pub reasons: Vec<ReasonCard>,
    /// The costs it accepts.
    pub costs: Vec<ReasonCard>,
    /// How we know it is held.
    pub evidence: Vec<EvidenceView>,
    /// Good and bad examples by language.
    pub examples: Vec<ExampleView>,
    /// Where it is in its life: the recorded status word.
    pub status: Option<Text>,
    /// Confidence from 0 to 1, with where it came from.
    pub confidence: Option<(f64, Origin)>,
    /// The more general intents this one specializes.
    pub specializes: Vec<IntentRef>,
    /// The intents that specialize this one.
    pub specialized_by: Vec<IntentRef>,
    /// Intents marked as related, from either side.
    pub related: Vec<IntentRef>,
    /// Intents this one replaced.
    pub supersedes: Vec<IntentRef>,
    /// Intents that replaced this one.
    pub superseded_by: Vec<IntentRef>,
    /// Intents this one serves.
    pub serves: Vec<IntentRef>,
    /// The project it is scoped to.
    pub project: Option<String>,
    /// The paths it applies to.
    pub applies_to: Vec<String>,
    /// Where its content was taken from.
    pub sources: Vec<SourceView>,
    /// The atlas record it was imported from, when it was imported.
    pub imported_from: Option<String>,
    /// How it stands in the open codebase. `None` when no repository is open.
    pub here: Option<Standing>,
    /// What needs attention.
    pub issues: Vec<IntentIssue>,
}

/// Why two claims may be one idea.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sameness {
    /// The texts are equal.
    Identical,
    /// The texts differ only in case, spacing or punctuation.
    NearlyIdentical,
}

/// Everything a claim page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimView {
    /// Identifies the claim. Never shown.
    pub iri: NamedNode,
    /// The statement, or a placeholder when none is recorded.
    pub text: Text,
    /// False when the text is the placeholder.
    pub has_text: bool,
    /// Its kind.
    pub kind: ClaimKind,
    /// What supports it.
    pub supported_by: Vec<Backing>,
    /// What contests it.
    pub contested_by: Vec<Backing>,
    /// The broader threats and the cases around it. `None` when the claim is
    /// not a threat.
    pub threat: Option<ThreatView>,
    /// The intents that rest on it. Derived: a claim never points at an intent.
    pub depended_on_by: Vec<IntentRef>,
    /// The intents that accept it as a cost. Derived in the same way.
    pub accepted_by: Vec<IntentRef>,
    /// Claims that may be the same idea.
    pub same_idea: Vec<(ClaimRef, Sameness)>,
    /// How many claims were merged into this one.
    pub merged_from: usize,
    /// True when some of it was imported from the atlas.
    pub imported: bool,
    /// True when it has a file of its own in the catalogue.
    pub stands_alone: bool,
    /// What needs attention.
    pub issues: Vec<ClaimIssue>,
}

/// The markers an intent carries in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntentFlags {
    /// Nothing says why it exists.
    pub no_reasons: bool,
    /// It rests on a contested claim.
    pub contested: bool,
    /// Another intent replaced it.
    pub replaced: bool,
    /// It specializes a replaced intent.
    pub specializes_replaced: bool,
}

impl IntentFlags {
    /// True when any marker is set.
    ///
    /// ```
    /// use alloy_graph::domain::IntentFlags;
    ///
    /// assert!(!IntentFlags::default().any());
    /// let flags = IntentFlags { contested: true, ..IntentFlags::default() };
    /// assert!(flags.any());
    /// ```
    pub fn any(self) -> bool {
        self.no_reasons || self.contested || self.replaced || self.specializes_replaced
    }
}

/// A row of the intent list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentRow {
    /// Identifies the intent. Never shown.
    pub iri: NamedNode,
    /// Its title.
    pub title: String,
    /// Its ecosystem: the outermost one that it is in.
    pub ecosystem: String,
    /// The ecosystem that it is right in, with those around it, as
    /// [`DomainModel::ecosystems`] names one.
    pub ecosystem_path: String,
    /// Its category.
    pub category: Option<String>,
    /// Its tags, sorted.
    pub tags: Vec<String>,
    /// How many claims it rests on.
    pub reasons: usize,
    /// What needs attention.
    pub flags: IntentFlags,
    /// True when something about it was changed in Alloy: added, reworded or
    /// taken out. Its evidence, its capability and its claims in its own words
    /// are a part of it. A claim that stands on its own is not.
    pub edited: bool,
}

impl IntentRow {
    /// True when the intent is in this ecosystem or in one inside it. The ecosystem is
    /// named as [`DomainModel::ecosystems`] names it.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/elixir/phoenix/streams"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let row = &model.intent_rows()[0];
    /// assert!(row.is_in("elixir") && row.is_in("elixir/phoenix"));
    /// assert!(!row.is_in("rust"));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn is_in(&self, ecosystem: &str) -> bool {
        self.ecosystem_path
            .strip_prefix(ecosystem)
            .is_some_and(|inside| inside.is_empty() || inside.starts_with('/'))
    }
}

/// A row of the claim list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimRow {
    /// Identifies the claim. Never shown.
    pub iri: NamedNode,
    /// Its statement text.
    pub text: String,
    /// Its kind.
    pub kind: ClaimKind,
    /// How many intents rest on it or accept it.
    pub used_by: usize,
    /// True when it supports or contests another claim.
    pub backs_a_claim: bool,
    /// How many threats are stated to be a case of it.
    pub cases: usize,
    /// True when something contests it.
    pub contested: bool,
    /// How many other claims have the same or nearly the same text.
    pub twins: usize,
    /// True when it has a file of its own in the catalogue. Intents can use
    /// it, and threats can be cases of it when it is a threat.
    pub stands_alone: bool,
    /// True when something about it was changed in Alloy: added, reworded or
    /// taken out.
    pub edited: bool,
}

impl ClaimRow {
    /// No intent uses it, it backs no other claim and no threat is a case of
    /// it.
    ///
    /// ```
    /// use alloy_graph::{domain::{ClaimKind, ClaimRow}, vocab::{self, Kind}};
    ///
    /// let mut row = ClaimRow {
    ///     iri: vocab::instance(Kind::Claim, &["slow-tests"]),
    ///     text: "Slow tests are not run.".into(),
    ///     kind: ClaimKind::Threat,
    ///     used_by: 0,
    ///     backs_a_claim: false,
    ///     cases: 0,
    ///     contested: false,
    ///     twins: 0,
    ///     stands_alone: true,
    ///     edited: false,
    /// };
    /// assert!(row.unused());
    ///
    /// // No intent uses it, but another threat is a case of it.
    /// row.cases = 1;
    /// assert!(!row.unused());
    /// ```
    pub fn unused(&self) -> bool {
        self.used_by == 0 && !self.backs_a_claim && !self.broad()
    }

    /// It is a threat with cases.
    ///
    /// ```
    /// use alloy_graph::{domain::{ClaimKind, ClaimRow}, vocab::{self, Kind}};
    ///
    /// let mut row = ClaimRow {
    ///     iri: vocab::instance(Kind::Claim, &["slow-tests"]),
    ///     text: "Slow tests are not run.".into(),
    ///     kind: ClaimKind::Threat,
    ///     used_by: 3,
    ///     backs_a_claim: false,
    ///     cases: 0,
    ///     contested: false,
    ///     twins: 0,
    ///     stands_alone: true,
    ///     edited: false,
    /// };
    /// // Many intents use it, but that does not make it broad. A case does.
    /// assert!(!row.broad());
    /// row.cases = 1;
    /// assert!(row.broad());
    /// ```
    pub fn broad(&self) -> bool {
        self.cases > 0
    }

    /// Several intents use it.
    ///
    /// ```
    /// use alloy_graph::{domain::{ClaimKind, ClaimRow}, vocab::{self, Kind}};
    ///
    /// let mut row = ClaimRow {
    ///     iri: vocab::instance(Kind::Claim, &["slow-tests"]),
    ///     text: "Slow tests are not run.".into(),
    ///     kind: ClaimKind::Threat,
    ///     used_by: 1,
    ///     backs_a_claim: true,
    ///     cases: 2,
    ///     contested: false,
    ///     twins: 0,
    ///     stands_alone: true,
    ///     edited: false,
    /// };
    /// // Only intents count. Its cases and the claims it backs do not.
    /// assert!(!row.shared());
    /// row.used_by = 2;
    /// assert!(row.shared());
    /// ```
    pub fn shared(&self) -> bool {
        self.used_by > 1
    }
}

/// Claims that say the same thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TwinGroup {
    /// The text of the first claim in the group.
    pub text: String,
    /// The claims, sorted by text.
    pub claims: Vec<ClaimRef>,
    /// True when every text is equal. False when some differ in case, spacing
    /// or punctuation.
    pub exact: bool,
}

/// What needs attention across the whole atlas.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Overview {
    /// Number of intents.
    pub intents: usize,
    /// Number of claims.
    pub claims: usize,
    /// Number of claims of each kind.
    pub claims_by_kind: BTreeMap<ClaimKind, usize>,
    /// Intents with no recorded reasons.
    pub without_reasons: Vec<IntentRef>,
    /// Intents that rest on a contested claim, with those claims.
    pub resting_on_contested: Vec<(IntentRef, Vec<ClaimRef>)>,
    /// Replaced intents that other intents still specialize.
    pub replaced_still_specialized: Vec<(IntentRef, Vec<IntentRef>)>,
    /// Claims no intent uses.
    pub unused_claims: Vec<ClaimRef>,
    /// Claims several intents use, most used first.
    pub shared_claims: Vec<(ClaimRef, usize)>,
    /// Groups of claims with the same or nearly the same text, largest first.
    pub twin_groups: Vec<TwinGroup>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fact {
    pub predicate: NamedNode,
    pub object: Term,
    pub origin: Origin,
}

impl Fact {
    /// True when a statement about the same subject says this.
    fn states(&self, statement: &Statement) -> bool {
        self.predicate == statement.predicate && self.object == statement.object
    }
}

pub(crate) type Facts = HashMap<NamedNode, Vec<Fact>>;

/// Take what a statement says out of the facts, when it is there.
fn take(facts: &mut Facts, statement: &Statement) -> Option<Fact> {
    let list = facts.get_mut(&statement.subject)?;
    let index = list.iter().position(|fact| fact.states(statement))?;
    Some(list.remove(index))
}

/// The read model. It is a snapshot: build a new one after the store changes,
/// or lay a draft over it with [`DomainModel::with_draft`].
#[derive(Debug, Clone, Default)]
pub struct DomainModel {
    facts: Facts,
    /// What was read and a draft takes out, by subject.
    removed: Facts,
    context: Arc<Context>,
    codebase: Option<CodebaseView>,
    /// For each resource, the subjects and predicates that point at it.
    incoming: HashMap<NamedNode, Vec<(NamedNode, NamedNode)>>,
    /// For each claim, the other claims with the same normalised text.
    twins: HashMap<NamedNode, Vec<NamedNode>>,
    intent_rows: Vec<IntentRow>,
    claim_rows: Vec<ClaimRow>,
    overview: Overview,
}

/// Text reduced to what makes two statements the same idea: lower case
/// letters and digits, single spaces.
pub(crate) fn normalise(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

/// The record key of an imported or authored intent: the parts of its name,
/// joined with `/` as they are in the atlas.
fn intent_key(iri: &NamedNode) -> Option<String> {
    vocab::key(iri, Kind::Intent)
}

/// The ecosystem of a record key: the folder under the collection, or
/// [`GENERAL`] when the record sits directly in the collection.
pub(crate) fn ecosystem_of_key(key: &str) -> String {
    folders_of_key(key).first().map_or(GENERAL, |folder| *folder).to_owned()
}

/// The ecosystem that a record is right in, after those around it, such as
/// `elixir/phoenix`. [`GENERAL`] when the record sits directly in the collection.
fn ecosystem_path_of_key(key: &str) -> String {
    let folders = folders_of_key(key);
    if folders.is_empty() {
        GENERAL.to_owned()
    } else {
        folders.join("/")
    }
}

const UNTITLED: &str = "Untitled intent";
const NO_TEXT: &str = "Claim with no text yet";

impl DomainModel {
    /// Build the model from facts keyed by subject, and from those that a
    /// draft took out.
    pub(crate) fn from_facts(mut facts: Facts, mut removed: Facts, context: Arc<Context>) -> Self {
        facts.retain(|_, list| !list.is_empty());
        removed.retain(|_, list| !list.is_empty());
        for list in facts.values_mut() {
            list.sort_by_cached_key(|fact| {
                (fact.predicate.as_str().to_owned(), sort_key(&fact.object))
            });
        }
        let mut incoming: HashMap<NamedNode, Vec<(NamedNode, NamedNode)>> = HashMap::new();
        for (subject, list) in &facts {
            for fact in list {
                if fact.predicate != T.rdf_type
                    && let Term::NamedNode(object) = &fact.object
                {
                    incoming
                        .entry(object.clone())
                        .or_default()
                        .push((subject.clone(), fact.predicate.clone()));
                }
            }
        }
        for list in incoming.values_mut() {
            list.sort();
        }
        let mut model = Self {
            facts,
            removed,
            context,
            incoming,
            ..Self::default()
        };
        model.derive();
        model
    }

    /// The model as it will be once the draft is saved. Values the draft adds
    /// are marked [`Origin::Pending`]. An intent or a claim that it changes or
    /// takes something out of is marked as edited in its row, until another
    /// draft takes that back.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, domain::Origin, model::Literal, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let title = Literal::from("Keep modules small");
    /// draft.stage_add(Statement::new(intent.clone(), vocab::dcterms("title"), title)?);
    ///
    /// let saved = DomainModel::default();
    /// let model = saved.with_draft(&draft);
    /// let view = model.intent(&intent).expect("the draft states this intent");
    /// assert_eq!(view.title.value, "Keep modules small");
    /// assert_eq!(view.title.origin, Origin::Pending);
    ///
    /// // The model it is laid over does not change.
    /// assert!(saved.intent(&intent).is_none());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    #[must_use]
    pub fn with_draft(&self, draft: &Draft) -> Self {
        if draft.is_empty() {
            return self.clone();
        }
        let mut facts = self.facts.clone();
        let mut removed = self.removed.clone();
        for statement in draft.removes() {
            // What an earlier draft added was never read, so it leaves no trace.
            if let Some(fact) = take(&mut facts, statement)
                && !fact.origin.is_changed()
            {
                removed.entry(statement.subject.clone()).or_default().push(fact);
            }
        }
        for statement in draft.adds() {
            // What was read and comes back is as it was read.
            let fact = take(&mut removed, statement).unwrap_or_else(|| Fact {
                predicate: statement.predicate.clone(),
                object: statement.object.clone(),
                origin: Origin::Pending,
            });
            let list = facts.entry(statement.subject.clone()).or_default();
            if !list.iter().any(|fact| fact.states(statement)) {
                list.push(fact);
            }
        }
        Self::from_facts(facts, removed, self.context.clone())
    }

    fn derive(&mut self) {
        let mut intents = vec![];
        let mut claims = vec![];
        for subject in self.facts.keys() {
            if self.is_intent(subject) {
                // A codebase's own intent is shown with the codebase, not in
                // the list of shared intents.
                if !self.is_local(subject) {
                    intents.push(subject.clone());
                }
            } else if let Some(kind) = self.claim_kind(subject) {
                claims.push((subject.clone(), kind));
            }
        }

        let mut by_text: HashMap<String, Vec<NamedNode>> = HashMap::new();
        for (claim, _) in &claims {
            if let Some((text, _)) = self.literal(claim, &T.statement) {
                let key = normalise(text);
                if !key.is_empty() {
                    by_text.entry(key).or_default().push(claim.clone());
                }
            }
        }
        let mut twin_groups = vec![];
        for group in by_text.into_values().filter(|group| group.len() > 1) {
            for claim in &group {
                let others = group.iter().filter(|other| *other != claim).cloned().collect();
                self.twins.insert(claim.clone(), others);
            }
            let mut members: Vec<ClaimRef> = group.iter().map(|c| self.claim_ref(c)).collect();
            members.sort_by(|a, b| (&a.text, a.iri.as_str()).cmp(&(&b.text, b.iri.as_str())));
            twin_groups.push(TwinGroup {
                text: members[0].text.clone(),
                exact: members.iter().all(|member| member.text == members[0].text),
                claims: members,
            });
        }
        twin_groups.sort_by(|a, b| {
            (b.claims.len(), &a.text, a.claims[0].iri.as_str()).cmp(&(
                a.claims.len(),
                &b.text,
                b.claims[0].iri.as_str(),
            ))
        });

        let mut claim_rows: Vec<ClaimRow> =
            claims.iter().map(|(claim, kind)| self.claim_row(claim, *kind)).collect();
        claim_rows.sort_by(|a, b| {
            (a.text.to_lowercase(), a.iri.as_str()).cmp(&(b.text.to_lowercase(), b.iri.as_str()))
        });
        let mut intent_rows: Vec<IntentRow> = intents.iter().map(|i| self.intent_row(i)).collect();
        intent_rows.sort_by(|a, b| {
            (a.title.to_lowercase(), a.iri.as_str()).cmp(&(b.title.to_lowercase(), b.iri.as_str()))
        });

        let mut overview = Overview {
            intents: intent_rows.len(),
            claims: claim_rows.len(),
            twin_groups,
            ..Overview::default()
        };
        for row in &claim_rows {
            *overview.claims_by_kind.entry(row.kind).or_default() += 1;
            let reference = || ClaimRef {
                iri: row.iri.clone(),
                text: row.text.clone(),
            };
            if row.unused() {
                overview.unused_claims.push(reference());
            }
            if row.shared() {
                overview.shared_claims.push((reference(), row.used_by));
            }
        }
        overview.shared_claims.sort_by_key(|shared| std::cmp::Reverse(shared.1));
        for row in &intent_rows {
            if row.flags.no_reasons {
                overview.without_reasons.push(self.intent_ref(&row.iri));
            }
            if row.flags.contested {
                let contested = self
                    .nodes(&row.iri, &T.rests_on)
                    .filter(|claim| self.is_contested(claim))
                    .map(|claim| self.claim_ref(claim))
                    .collect();
                overview.resting_on_contested.push((self.intent_ref(&row.iri), contested));
            }
            if row.flags.replaced {
                let specializers = self.intents_pointing(&row.iri, &T.specializes);
                if !specializers.is_empty() {
                    overview
                        .replaced_still_specialized
                        .push((self.intent_ref(&row.iri), specializers));
                }
            }
        }
        self.intent_rows = intent_rows;
        self.claim_rows = claim_rows;
        self.overview = overview;
        self.codebase = self.codebase_view();
    }

    pub(crate) fn facts(&self, subject: &NamedNode) -> &[Fact] {
        self.facts.get(subject).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn objects<'a>(
        &'a self,
        subject: &NamedNode,
        predicate: &'a NamedNode,
    ) -> impl Iterator<Item = &'a Fact> {
        self.facts(subject).iter().filter(move |fact| fact.predicate == *predicate)
    }

    pub(crate) fn nodes<'a>(
        &'a self,
        subject: &NamedNode,
        predicate: &'a NamedNode,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.objects(subject, predicate).filter_map(|fact| match &fact.object {
            Term::NamedNode(node) => Some(node),
            _ => None,
        })
    }

    pub(crate) fn literal<'a>(
        &'a self,
        subject: &NamedNode,
        predicate: &'a NamedNode,
    ) -> Option<(&'a str, &'a Origin)> {
        self.objects(subject, predicate).find_map(|fact| match &fact.object {
            Term::Literal(literal) => Some((literal.value(), &fact.origin)),
            _ => None,
        })
    }

    fn text(&self, subject: &NamedNode, predicate: &NamedNode) -> Option<Text> {
        self.literal(subject, predicate).map(|(value, origin)| Text {
            value: value.to_owned(),
            origin: origin.clone(),
        })
    }

    fn string(&self, subject: &NamedNode, predicate: &NamedNode) -> Option<String> {
        self.literal(subject, predicate).map(|(value, _)| value.to_owned())
    }

    /// Every text of a property, sorted, because the store keeps no order.
    fn strings(&self, subject: &NamedNode, predicate: &NamedNode) -> Vec<String> {
        let mut texts: Vec<String> = self
            .objects(subject, predicate)
            .filter_map(|fact| match &fact.object {
                Term::Literal(literal) => Some(literal.value().to_owned()),
                _ => None,
            })
            .collect();
        texts.sort();
        texts
    }

    /// The subjects that point at `object` with `predicate`.
    pub(crate) fn pointing<'a>(
        &'a self,
        object: &NamedNode,
        predicate: &'a NamedNode,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.incoming(object)
            .iter()
            .filter(move |(_, p)| p == predicate)
            .map(|(subject, _)| subject)
    }

    pub(crate) fn incoming(&self, object: &NamedNode) -> &[(NamedNode, NamedNode)] {
        self.incoming.get(object).map_or(&[], Vec::as_slice)
    }

    fn has_type(&self, subject: &NamedNode, class: &NamedNode) -> bool {
        self.nodes(subject, &T.rdf_type).any(|stated| stated == class)
    }

    /// True when the resource is an intent.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert!(model.is_intent(&intent));
    /// // What the model says decides it, not how the identifier is written.
    /// let unknown = vocab::instance(Kind::Intent, &["handbook/unknown"]);
    /// assert!(!model.is_intent(&unknown));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn is_intent(&self, iri: &NamedNode) -> bool {
        self.has_type(iri, &T.intent)
    }

    pub(crate) fn is_evidence(&self, iri: &NamedNode) -> bool {
        self.has_type(iri, &T.evidence)
    }

    /// The kind of a claim, or `None` when the resource is not a claim. A
    /// claim stated with several kinds takes the first in display order.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, domain::ClaimKind, vocab::{self, Kind}};
    ///
    /// let claim = vocab::instance(Kind::Claim, &["slow-tests"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(claim.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.claim_kind(&claim), Some(ClaimKind::Threat));
    ///
    /// // Stated as a cost as well, it is still a threat, which comes first.
    /// draft.stage_add(Statement::new(claim.clone(), vocab::rdf("type"), vocab::k("Tradeoff"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.claim_kind(&claim), Some(ClaimKind::Threat));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn claim_kind(&self, iri: &NamedNode) -> Option<ClaimKind> {
        self.nodes(iri, &T.rdf_type).filter_map(ClaimKind::from_class).min()
    }

    /// The claims an intent rests on. Something that is not a threat or an
    /// expectation is not a claim, so it is no reason.
    pub(crate) fn reasons_of<'a>(
        &'a self,
        intent: &NamedNode,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.nodes(intent, &T.rests_on).filter(|claim| self.claim_kind(claim).is_some())
    }

    /// The other claims that say the same thing, word for word or almost.
    fn twins_of(&self, claim: &NamedNode) -> impl Iterator<Item = &NamedNode> {
        self.twins.get(claim).into_iter().flatten()
    }

    fn is_contested(&self, claim: &NamedNode) -> bool {
        self.objects(claim, &T.contested_by).next().is_some()
    }

    /// The title of an intent, or the placeholder. A codebase's own intent
    /// with no title of its own takes the title of the intent it specializes.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let shared = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let own = vocab::instance(Kind::Intent, &["local.small-modules"]);
    /// let codebase = vocab::instance(Kind::Codebase, &["sample"]);
    /// let title = Literal::from("Keep modules small");
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(shared.clone(), vocab::dcterms("title"), title)?);
    /// draft.stage_add(Statement::new(own.clone(), vocab::i("specializes"), shared)?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.title(&own), "Untitled intent");
    ///
    /// // Once it belongs to a codebase, it takes the title of the shared intent.
    /// draft.stage_add(Statement::new(own.clone(), vocab::i("appliesIn"), codebase)?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.title(&own), "Keep modules small");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn title(&self, intent: &NamedNode) -> String {
        self.string(intent, &T.title)
            .or_else(|| {
                self.is_local(intent).then_some(())?;
                self.nodes(intent, &T.specializes)
                    .find_map(|parent| self.string(parent, &T.title))
            })
            .unwrap_or_else(|| UNTITLED.into())
    }

    /// The model with other names for some of its resources.
    pub(crate) fn renamed(&self, names: &HashMap<NamedNode, NamedNode>) -> Self {
        let name = |node: &NamedNode| names.get(node).unwrap_or(node).clone();
        let renamed = |facts: &Facts| -> Facts {
            facts
                .iter()
                .map(|(subject, facts)| {
                    let facts = facts
                        .iter()
                        .map(|fact| Fact {
                            object: match &fact.object {
                                Term::NamedNode(node) => name(node).into(),
                                other => other.clone(),
                            },
                            ..fact.clone()
                        })
                        .collect();
                    (name(subject), facts)
                })
                .collect()
        };
        Self::from_facts(renamed(&self.facts), renamed(&self.removed), self.context.clone())
    }

    /// True when the intent belongs to one codebase.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let shared = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let own = vocab::instance(Kind::Intent, &["local.small-modules"]);
    /// let codebase = vocab::instance(Kind::Codebase, &["sample"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(own.clone(), vocab::i("specializes"), shared.clone())?);
    /// draft.stage_add(Statement::new(own.clone(), vocab::i("appliesIn"), codebase)?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert!(model.is_local(&own));
    /// assert!(!model.is_local(&shared));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn is_local(&self, intent: &NamedNode) -> bool {
        self.objects(intent, &T.applies_in).next().is_some()
    }

    /// The loaded atlas revision and the open codebase.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// // This model was not read from a catalogue, and no repository is open.
    /// let before = DomainModel::default();
    /// assert!(before.context().atlas_revision.is_none());
    /// assert!(before.context().codebase.is_none());
    ///
    /// // An edit does not change where the model was built.
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let after = before.with_draft(&draft);
    /// assert_eq!(after.context(), before.context());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn context(&self) -> &Context {
        &self.context
    }

    /// The text of a claim, or the placeholder.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let claim = vocab::instance(Kind::Claim, &["slow-tests"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(claim.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.claim_text(&claim), "Claim with no text yet");
    ///
    /// let text = Literal::from("Slow tests are not run.");
    /// draft.stage_add(Statement::new(claim.clone(), vocab::k("statement"), text)?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.claim_text(&claim), "Slow tests are not run.");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn claim_text(&self, claim: &NamedNode) -> String {
        self.string(claim, &T.statement).unwrap_or_else(|| NO_TEXT.into())
    }

    /// The recorded name of any resource, when it has one.
    pub(crate) fn recorded_name(&self, iri: &NamedNode) -> Option<String> {
        naming_predicates().iter().find_map(|predicate| self.string(iri, predicate))
    }

    fn intent_ref(&self, iri: &NamedNode) -> IntentRef {
        IntentRef {
            iri: iri.clone(),
            title: self.title(iri),
            replaced: self.pointing(iri, &T.supersedes).next().is_some(),
        }
    }

    fn claim_ref(&self, iri: &NamedNode) -> ClaimRef {
        ClaimRef {
            iri: iri.clone(),
            text: self.claim_text(iri),
        }
    }

    fn intent_refs<'a>(&self, iris: impl Iterator<Item = &'a NamedNode>) -> Vec<IntentRef> {
        let mut refs: Vec<IntentRef> = iris.map(|iri| self.intent_ref(iri)).collect();
        refs.sort_by(|a, b| (&a.title, a.iri.as_str()).cmp(&(&b.title, b.iri.as_str())));
        refs.dedup();
        refs
    }

    fn intents_pointing(&self, object: &NamedNode, predicate: &NamedNode) -> Vec<IntentRef> {
        self.intent_refs(self.pointing(object, predicate).filter(|subject| self.is_intent(subject)))
    }

    fn users(&self, claim: &NamedNode) -> HashSet<&NamedNode> {
        self.incoming(claim)
            .iter()
            .filter(|(subject, predicate)| {
                (*predicate == T.rests_on || *predicate == T.accepts) && self.is_intent(subject)
            })
            .map(|(subject, _)| subject)
            .collect()
    }

    fn backing(&self, claim: &NamedNode, predicate: &NamedNode) -> Vec<Backing> {
        self.objects(claim, predicate)
            .filter_map(|fact| match &fact.object {
                Term::NamedNode(node) => Some(Backing::Claim(self.claim_ref(node))),
                Term::Literal(literal) => Some(Backing::Note(literal.value().to_owned())),
                _ => None,
            })
            .collect()
    }

    /// True when a draft states something about a resource, or takes out
    /// something that was read about it.
    fn edited(&self, subject: &NamedNode) -> bool {
        self.removed.contains_key(subject)
            || self.facts(subject).iter().any(|fact| fact.origin.is_changed())
    }

    /// True when a draft changes an intent or a part of it. A claim that stands
    /// on its own is no part of the intents that use it.
    fn intent_edited(&self, intent: &NamedNode) -> bool {
        let key = intent_key(intent);
        let own_claims = self
            .nodes(intent, &T.rests_on)
            .chain(self.nodes(intent, &T.accepts))
            .filter(|claim| {
                projection::owner_of(claim).is_some_and(|(owner, _)| Some(owner) == key)
            });
        self.edited(intent)
            || self
                .nodes(intent, &T.pursues)
                .chain(self.nodes(intent, &T.requires_evidence))
                .chain(own_claims)
                .any(|part| self.edited(part))
    }

    /// The key of the catalogue's record that says which ecosystem an intent is in.
    fn key_of_shared(&self, intent: &NamedNode) -> Option<String> {
        // A codebase's own intent is in the ecosystem of what it specializes.
        let shared = self
            .is_local(intent)
            .then(|| self.nodes(intent, &T.specializes).next())
            .flatten()
            .unwrap_or(intent);
        intent_key(shared)
    }

    fn ecosystem(&self, intent: &NamedNode) -> String {
        self.key_of_shared(intent)
            .map_or_else(|| GENERAL.to_owned(), |key| ecosystem_of_key(&key))
    }

    fn concept_names(&self, subject: &NamedNode, predicate: &NamedNode) -> Vec<String> {
        let mut names: Vec<String> = self
            .nodes(subject, predicate)
            .filter_map(|concept| self.string(concept, &T.pref_label))
            .collect();
        names.sort();
        names
    }

    fn intent_flags(&self, intent: &NamedNode) -> IntentFlags {
        IntentFlags {
            no_reasons: self.reasons_of(intent).next().is_none(),
            contested: self.reasons_of(intent).any(|claim| self.is_contested(claim)),
            replaced: self.pointing(intent, &T.supersedes).next().is_some(),
            specializes_replaced: self
                .nodes(intent, &T.specializes)
                .any(|parent| self.pointing(parent, &T.supersedes).next().is_some()),
        }
    }

    fn intent_row(&self, intent: &NamedNode) -> IntentRow {
        IntentRow {
            iri: intent.clone(),
            title: self.title(intent),
            ecosystem: self.ecosystem(intent),
            ecosystem_path: self
                .key_of_shared(intent)
                .map_or_else(|| GENERAL.to_owned(), |key| ecosystem_path_of_key(&key)),
            category: self.concept_names(intent, &T.category).into_iter().next(),
            tags: self.concept_names(intent, &T.tag),
            reasons: self.reasons_of(intent).count(),
            flags: self.intent_flags(intent),
            edited: self.intent_edited(intent),
        }
    }

    fn claim_row(&self, claim: &NamedNode, kind: ClaimKind) -> ClaimRow {
        ClaimRow {
            iri: claim.clone(),
            text: self.claim_text(claim),
            kind,
            used_by: self.users(claim).len(),
            backs_a_claim: self
                .incoming(claim)
                .iter()
                .any(|(_, predicate)| *predicate == T.supported_by || *predicate == T.contested_by),
            cases: self.cases_of(claim).count(),
            contested: self.is_contested(claim),
            twins: self.twins.get(claim).map_or(0, Vec::len),
            stands_alone: shared::stands_alone(claim),
            edited: self.edited(claim),
        }
    }

    /// Rows for the intent list, sorted by title.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// for (key, title) in [("handbook/b", "alpha tests"), ("handbook/a", "Zoned modules")] {
    ///     let intent = vocab::instance(Kind::Intent, &[key]);
    ///     draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    ///     draft.stage_add(Statement::new(intent, vocab::dcterms("title"), Literal::from(title))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // The case of the letters does not matter to the order.
    /// let titles: Vec<&str> = model.intent_rows().iter().map(|row| row.title.as_str()).collect();
    /// assert_eq!(titles, ["alpha tests", "Zoned modules"]);
    /// assert!(model.intent_rows()[0].flags.no_reasons);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn intent_rows(&self) -> &[IntentRow] {
        &self.intent_rows
    }

    /// Rows for the claim list, sorted by text.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// for (key, text) in [("a", "Slow tests are not run."), ("b", "slow tests are not run")] {
    ///     let claim = vocab::instance(Kind::Claim, &[key]);
    ///     draft.stage_add(Statement::new(claim.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    ///     draft.stage_add(Statement::new(claim, vocab::k("statement"), Literal::from(text))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // Each row counts the other claims that say the same thing.
    /// let twins: Vec<usize> = model.claim_rows().iter().map(|row| row.twins).collect();
    /// assert_eq!(twins, [1, 1]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn claim_rows(&self) -> &[ClaimRow] {
        &self.claim_rows
    }

    /// What needs attention.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let title = Literal::from("Keep modules small");
    /// draft.stage_add(Statement::new(intent.clone(), vocab::dcterms("title"), title)?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let overview = model.overview();
    /// assert_eq!(overview.intents, 1);
    /// assert_eq!(overview.without_reasons[0].title, "Keep modules small");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn overview(&self) -> &Overview {
        &self.overview
    }

    /// The sentences that describe a draft laid over this model. Call it on
    /// the model that already includes the draft.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let saved = DomainModel::default().with_draft(&draft);
    ///
    /// let mut draft = Draft::default();
    /// let title = Literal::from("Keep modules small");
    /// draft.stage_add(Statement::new(intent.clone(), vocab::dcterms("title"), title)?);
    /// let model = saved.with_draft(&draft);
    /// let told = model.describe_draft(&draft);
    /// // The sentence has no full stop. `domain::close` adds one.
    /// assert_eq!(told[0].text, "Gave an intent the title 'Keep modules small'");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn describe_draft(&self, draft: &Draft) -> Vec<Sentence> {
        describe::describe(draft.adds(), draft.removes(), self)
    }

    fn reason_card(&self, intent: &NamedNode, fact: &Fact) -> Option<ReasonCard> {
        let Term::NamedNode(claim) = &fact.object else {
            return None;
        };
        let text = self.text(claim, &T.statement).unwrap_or_else(|| Text {
            value: NO_TEXT.into(),
            origin: Origin::Imported,
        });
        Some(ReasonCard {
            claim: claim.clone(),
            text,
            kind: self.claim_kind(claim)?,
            shared_with: self.users(claim).iter().filter(|user| **user != intent).count(),
            contested_by: self.backing(claim, &T.contested_by),
            link: fact.origin.clone(),
            stands_alone: shared::stands_alone(claim),
        })
    }

    fn intent_issues(&self, intent: &NamedNode) -> Vec<IntentIssue> {
        let mut issues = vec![];
        let replacements = self.intents_pointing(intent, &T.supersedes);
        if !replacements.is_empty() {
            issues.push(IntentIssue::Replaced { by: replacements });
        }
        for parent in self.nodes(intent, &T.specializes) {
            let replacements = self.intents_pointing(parent, &T.supersedes);
            if !replacements.is_empty() {
                issues.push(IntentIssue::SpecializesReplaced {
                    replaced: self.intent_ref(parent),
                    replacements,
                });
            }
        }
        for claim in self.reasons_of(intent) {
            if self.is_contested(claim) {
                issues.push(IntentIssue::RestsOnContested {
                    claim: self.claim_ref(claim),
                    contested_by: self.backing(claim, &T.contested_by),
                });
            }
        }
        if self.reasons_of(intent).next().is_none() {
            issues.push(IntentIssue::NoReasons);
        }
        issues
    }

    /// The evidence of an intent: what the intent itself asks for, and then the
    /// checks that language packs have of it. This is the one place that puts
    /// the two together. What a pack has is no part of what the intent asks, so
    /// [`Self::intent_fingerprint`] does not go through here.
    fn evidence(&self, intent: &NamedNode) -> Vec<EvidenceView> {
        self.nodes(intent, &T.requires_evidence)
            .chain(self.pointing(intent, &T.evidence_of))
            .map(|node| EvidenceView {
                iri: node.clone(),
                description: self.text(node, &T.evidence_description),
                kind: self.string(node, &T.evidence_type).map(|kind| humanise(&kind)),
                recorded_kind: self.string(node, &T.evidence_type),
                required: self
                    .literal(node, &T.evidence_required)
                    .and_then(|(value, _)| value.parse().ok()),
                language: self.string(node, &T.evidence_language),
                run: self.string(node, &T.evidence_run),
                tool: self.string(node, &T.evidence_tool),
                rules: self.strings(node, &T.evidence_rule),
                pack: vocab::pack_of(node),
            })
            .collect()
    }

    /// Everything the page of one intent shows, or `None` when the resource
    /// is not an intent.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, domain::IntentIssue, model::Literal, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let title = Literal::from("Keep modules small");
    /// draft.stage_add(Statement::new(intent.clone(), vocab::dcterms("title"), title)?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let view = model.intent(&intent).expect("the draft states this intent");
    /// assert_eq!(view.title.value, "Keep modules small");
    /// assert_eq!(view.ecosystem, "general");
    /// assert_eq!(view.issues, [IntentIssue::NoReasons]);
    /// // No repository is open, so it does not stand anywhere.
    /// assert!(view.here.is_none());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn intent(&self, iri: &NamedNode) -> Option<IntentView> {
        if !self.is_intent(iri) {
            return None;
        }
        let title = self.text(iri, &T.title);
        let cards = |predicate: &NamedNode| -> Vec<ReasonCard> {
            let mut cards: Vec<ReasonCard> = self
                .objects(iri, predicate)
                .filter_map(|fact| self.reason_card(iri, fact))
                .collect();
            cards.sort_by_key(|card| card.kind);
            cards
        };
        let mut examples: Vec<ExampleView> = self
            .nodes(iri, &T.has_example)
            .map(|node| ExampleView {
                language: self.string(node, &T.example_language).unwrap_or_default(),
                good: self.string(node, &T.example_good),
                bad: self.string(node, &T.example_bad),
            })
            .collect();
        examples.sort_by(|a, b| a.language.cmp(&b.language));
        let sources = self
            .nodes(iri, &T.derived_from)
            .map(|node| SourceView {
                kind: self.string(node, &T.source_type).map(|kind| humanise(&kind)),
                reference: self.string(node, &T.source_ref),
                summary: self.string(node, &T.source_summary),
                confidence: self
                    .literal(node, &T.source_confidence)
                    .and_then(|(value, _)| value.parse().ok()),
            })
            .collect();
        let related = self.intent_refs(
            self.nodes(iri, &T.related)
                .chain(self.pointing(iri, &T.related))
                .filter(|other| self.is_intent(other)),
        );
        let imported = self.facts(iri).iter().any(|fact| fact.origin == Origin::Imported);
        Some(IntentView {
            iri: iri.clone(),
            has_title: title.is_some(),
            title: title.unwrap_or_else(|| Text {
                value: UNTITLED.into(),
                origin: Origin::Imported,
            }),
            ecosystem: self.ecosystem(iri),
            category: self.concept_names(iri, &T.category).into_iter().next(),
            tags: self.concept_names(iri, &T.tag),
            strategy: self.text(iri, &T.strategy),
            capability: self
                .nodes(iri, &T.pursues)
                .find_map(|capability| self.text(capability, &T.description)),
            reasons: cards(&T.rests_on),
            costs: cards(&T.accepts),
            evidence: self.evidence(iri),
            examples,
            status: self.text(iri, &T.status),
            confidence: self.literal(iri, &T.confidence).and_then(|(value, origin)| {
                value.parse().ok().map(|number| (number, origin.clone()))
            }),
            specializes: self.intent_refs(self.nodes(iri, &T.specializes)),
            specialized_by: self
                .intents_pointing(iri, &T.specializes)
                .into_iter()
                .filter(|intent| !self.is_local(&intent.iri))
                .collect(),
            related,
            supersedes: self.intent_refs(self.nodes(iri, &T.supersedes)),
            superseded_by: self.intents_pointing(iri, &T.supersedes),
            serves: self.intent_refs(self.nodes(iri, &T.serves)),
            project: self.string(iri, &T.scope_project),
            applies_to: self
                .objects(iri, &T.scope_path)
                .filter_map(|fact| match &fact.object {
                    Term::Literal(literal) => Some(literal.value().to_owned()),
                    _ => None,
                })
                .collect(),
            sources,
            imported_from: imported.then(|| intent_key(iri).unwrap_or_default()),
            here: self.standing(iri),
            issues: self.intent_issues(iri),
        })
    }

    /// Everything the page of one claim shows, or `None` when the resource is
    /// not a claim.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, domain::ClaimIssue, model::Literal, vocab::{self, Kind}};
    ///
    /// let claim = vocab::instance(Kind::Claim, &["slow-tests"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(claim.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    /// let text = Literal::from("Slow tests are not run.");
    /// draft.stage_add(Statement::new(claim.clone(), vocab::k("statement"), text)?);
    /// let doubt = Literal::from("Fakes in memory are fast.");
    /// draft.stage_add(Statement::new(claim.clone(), vocab::k("contestedBy"), doubt)?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let view = model.claim(&claim).expect("the draft states this claim");
    /// assert_eq!(view.contested_by[0].text(), "Fakes in memory are fast.");
    /// assert_eq!(view.issues, [ClaimIssue::Contested, ClaimIssue::Unused]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn claim(&self, iri: &NamedNode) -> Option<ClaimView> {
        let kind = self.claim_kind(iri)?;
        let text = self.text(iri, &T.statement);
        let row = self.claim_row(iri, kind);
        let own_text = text.as_ref().map(|text| text.value.as_str());

        let mut same_idea: Vec<(ClaimRef, Sameness)> = vec![];
        let (mut identical, mut near) = (0, 0);
        for other in self.twins_of(iri) {
            let reference = self.claim_ref(other);
            let sameness = if Some(reference.text.as_str()) == own_text {
                identical += 1;
                Sameness::Identical
            } else {
                near += 1;
                Sameness::NearlyIdentical
            };
            same_idea.push((reference, sameness));
        }
        same_idea.sort_by(|a, b| (&a.0.text, a.0.iri.as_str()).cmp(&(&b.0.text, b.0.iri.as_str())));

        let mut issues = vec![];
        if row.contested {
            issues.push(ClaimIssue::Contested);
        }
        if row.shared() {
            issues.push(ClaimIssue::Shared {
                intents: row.used_by,
            });
        }
        if identical + near > 0 {
            issues.push(ClaimIssue::Twins { identical, near });
        }
        if row.unused() {
            issues.push(ClaimIssue::Unused);
        }
        Some(ClaimView {
            iri: iri.clone(),
            has_text: text.is_some(),
            text: text.unwrap_or_else(|| Text {
                value: NO_TEXT.into(),
                origin: Origin::Imported,
            }),
            kind,
            supported_by: self.backing(iri, &T.supported_by),
            contested_by: self.backing(iri, &T.contested_by),
            threat: (kind == ClaimKind::Threat).then(|| self.threat_view(iri)),
            depended_on_by: self.intents_pointing(iri, &T.rests_on),
            accepted_by: self.intents_pointing(iri, &T.accepts),
            same_idea,
            merged_from: self.objects(iri, &T.replaces).count(),
            imported: self.facts(iri).iter().any(|fact| fact.origin == Origin::Imported),
            stands_alone: row.stands_alone,
            issues,
        })
    }

    /// Ecosystems that have intents, sorted, with [`GENERAL`] first.
    ///
    /// A nested one is named with those around it, such as `elixir/phoenix`, and comes
    /// after the one that holds it. One that holds only nested ones is there too.
    /// [`IntentRow::is_in`] and [`DomainModel::key_for`] take these names.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// for key in ["handbook/elixir/phoenix/streams", "handbook/small-modules", "handbook/rust/errors"] {
    ///     let intent = vocab::instance(Kind::Intent, &[key]);
    ///     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // An intent right under its collection is general.
    /// assert_eq!(model.ecosystems(), ["general", "elixir", "elixir/phoenix", "rust"]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn ecosystems(&self) -> Vec<String> {
        // Compared part by part, so nothing comes between one and those inside it.
        let found: BTreeSet<(bool, Vec<&str>)> = self
            .intent_rows
            .iter()
            .flat_map(|row| {
                let parts: Vec<&str> = row.ecosystem_path.split('/').collect();
                (1..=parts.len()).map(move |depth| parts[..depth].to_vec())
            })
            .map(|parts| (parts != [GENERAL], parts))
            .collect();
        found.into_iter().map(|(_, parts)| parts.join("/")).collect()
    }

    /// Categories that intents use, sorted.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::{Literal, NamedNode}, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let concept = vocab::instance(Kind::Concept, &["architecture"]);
    /// draft.stage_add(Statement::new(intent, vocab::i("category"), concept.clone())?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// // A category with no recorded name is left out.
    /// assert!(model.categories().is_empty());
    ///
    /// let label = NamedNode::new_unchecked(format!("{}prefLabel", vocab::SKOS_NS));
    /// draft.stage_add(Statement::new(concept, label, Literal::from("architecture"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.categories(), ["architecture"]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn categories(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .intent_rows
            .iter()
            .filter_map(|row| row.category.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        found.sort();
        found
    }

    /// Tags that intents use, sorted.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::{Literal, NamedNode}, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["handbook/small-modules"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let concept = vocab::instance(Kind::Concept, &["testing"]);
    /// draft.stage_add(Statement::new(intent, vocab::i("tag"), concept.clone())?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// // A tag with no recorded name is left out.
    /// assert!(model.tags().is_empty());
    ///
    /// let label = NamedNode::new_unchecked(format!("{}prefLabel", vocab::SKOS_NS));
    /// draft.stage_add(Statement::new(concept, label, Literal::from("testing"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert_eq!(model.tags(), ["testing"]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn tags(&self) -> Vec<String> {
        let mut found: Vec<String> = self
            .intent_rows
            .iter()
            .flat_map(|row| row.tags.iter().cloned())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        found.sort();
        found
    }
}

fn sort_key(term: &Term) -> String {
    match term {
        Term::NamedNode(node) => node.as_str().to_owned(),
        Term::Literal(literal) => literal.value().to_owned(),
        _ => String::new(),
    }
}

fn naming_predicates() -> [&'static NamedNode; 6] {
    [
        &T.title,
        &T.statement,
        &T.description,
        &T.evidence_description,
        &T.pref_label,
        &T.label,
    ]
}

pub(crate) fn is_naming(predicate: &NamedNode) -> bool {
    naming_predicates().contains(&predicate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalising_ignores_case_spacing_and_punctuation() {
        assert_eq!(normalise("  Sleeps make\ttests FLAKY. "), "sleeps make tests flaky");
        assert_eq!(normalise("Sleeps, make tests flaky!"), normalise("sleeps make tests flaky"));
        assert_ne!(normalise("Sleeps make tests slow"), normalise("Sleeps make tests flaky"));
        assert_eq!(normalise("..."), "");
    }

    #[test]
    fn a_sentence_gets_a_full_stop_only_when_it_has_no_end() {
        for ended in [
            "Split it.",
            "Why?",
            "Stop!",
            "And so on...",
            "And so on\u{2026}",
            "Reworded to 'Split it.'",
            "He said \"Split it.\"",
            "He said \u{201c}Why?\u{201d}",
            "He said \u{2018}Stop!\u{2019}",
            "She wrote \"he said 'Why?'\"",
        ] {
            assert_eq!(close(ended), ended);
        }
        for open in [
            "Split it",
            "Now called 'Small modules'",
            "Use it (why?)",
            "Use it (now.)",
            "First, second:",
            "",
        ] {
            assert_eq!(close(open), format!("{open}."));
        }
    }

    #[test]
    fn the_ecosystem_is_the_folder_under_the_collection() {
        assert_eq!(ecosystem_of_key("craftsperson/rust/isolate"), "rust");
        assert_eq!(ecosystem_of_key("craftsperson/elixir/phoenix/streams"), "elixir");
        assert_eq!(ecosystem_of_key("craftsperson/isolate"), GENERAL);
        assert_eq!(ecosystem_of_key("lonely"), GENERAL);
    }

    #[test]
    fn machine_words_become_plain_words() {
        assert_eq!(humanise("code_review"), "Code review");
        assert_eq!(humanise("static-check"), "Static check");
        assert_eq!(humanise(""), "");
    }

    #[test]
    fn the_statuses_are_the_seven_of_an_alloy_record() {
        let words: Vec<&str> = Status::ALL.iter().map(|status| status.word()).collect();
        assert_eq!(
            words,
            [
                "hypothesized",
                "proposed",
                "accepted",
                "active",
                "deprecated",
                "contradicted",
                "superseded"
            ]
        );
        for status in Status::ALL {
            assert_eq!(Status::from_word(status.word()), Some(status));
        }
        assert_eq!(Status::from_word("supported"), None);
        assert_eq!(
            status_words("proposed"),
            "Proposed. Drafted by a person or an assistant, and ready for review."
        );
        // A word from outside the seven is shown, not hidden.
        assert_eq!(status_words("under_review"), "Under review");
    }

    #[test]
    fn twin_sentences_count_identical_and_near_separately() {
        let twins = |identical, near| ClaimIssue::Twins { identical, near }.sentence();
        assert_eq!(twins(1, 0), "1 other claim says the same thing, word for word.");
        assert_eq!(twins(0, 2), "2 other claims say almost the same thing.");
        assert_eq!(twins(2, 1), "3 other claims say the same thing: 2 word for word, 1 almost.");
    }
}
