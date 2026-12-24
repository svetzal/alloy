//! The open codebase: what it decided about each intent, what was found when
//! someone looked, and how each intent stands there as a result.
//!
//! Standing is worked out, never stored. It comes from two recorded things:
//! the stance of the codebase's own intent, and the observation of the
//! intent. A codebase keeps one observation of each intent: the latest.
use super::{
    ClaimKind, ClaimRef, DomainModel, T, Text, check,
    resolve::{Tree, Verdict},
};
use crate::{
    Revision, time,
    vocab::{self, Kind},
};
use jiff::{Timestamp, civil::Date};
use oxigraph::model::{NamedNode, Term};
use std::collections::{BTreeMap, BTreeSet};

/// What a codebase decided about an intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Decision {
    /// The codebase commits to it.
    Adopted,
    /// The codebase means to take it up later.
    Deferred,
    /// The codebase decided against it.
    Declined,
}

impl Decision {
    /// Every stance.
    pub const ALL: [Self; 3] = [Self::Adopted, Self::Deferred, Self::Declined];

    pub(crate) fn node(self) -> NamedNode {
        crate::vocab::i(match self {
            Self::Adopted => "adopted",
            Self::Deferred => "deferred",
            Self::Declined => "declined",
        })
    }

    pub(crate) fn from_node(node: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|stance| stance.node() == *node)
    }

    /// The stance in a word or two.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Self::Adopted => "Adopted",
            Self::Deferred => "Put off for later",
            Self::Declined => "Decided against",
        }
    }
}

/// What an observation found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// The intent is held.
    BorneOut,
    /// The intent is not held.
    NotBorneOut,
    /// Someone looked and could not decide.
    Undetermined,
    /// The intent has no bearing on the codebase.
    DoesNotApply,
}

impl Outcome {
    /// Every outcome.
    pub const ALL: [Self; 4] = [
        Self::BorneOut,
        Self::NotBorneOut,
        Self::Undetermined,
        Self::DoesNotApply,
    ];

    pub(crate) fn node(self) -> NamedNode {
        crate::vocab::o(match self {
            Self::BorneOut => "borneOut",
            Self::NotBorneOut => "notBorneOut",
            Self::Undetermined => "undetermined",
            Self::DoesNotApply => "doesNotApply",
        })
    }

    pub(crate) fn from_node(node: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|outcome| outcome.node() == *node)
    }

    /// The outcome in the words used for an intent.
    ///
    /// ```
    /// use alloy_graph::domain::Outcome;
    ///
    /// assert_eq!(Outcome::NotBorneOut.words(), "Not held");
    /// // Someone looked, which is more than an intent that nobody has checked.
    /// assert_eq!(Outcome::Undetermined.words(), "Could not tell");
    /// ```
    pub fn words(self) -> &'static str {
        match self {
            Self::BorneOut => "Held",
            Self::NotBorneOut => "Not held",
            Self::Undetermined => "Could not tell",
            Self::DoesNotApply => "Does not apply",
        }
    }
}

/// How an observation was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    /// A tool looked.
    ToolRun,
    /// A person looked.
    Review,
    /// A person looked, with a tool's help.
    AssistedReview,
}

impl Method {
    const ALL: [Self; 3] = [Self::ToolRun, Self::Review, Self::AssistedReview];

    pub(crate) fn node(self) -> NamedNode {
        crate::vocab::o(match self {
            Self::ToolRun => "toolRun",
            Self::Review => "review",
            Self::AssistedReview => "assistedReview",
        })
    }

    fn from_node(node: &NamedNode) -> Option<Self> {
        Self::ALL.into_iter().find(|method| method.node() == *node)
    }

    /// True when a person says what was found, with or without the help of a tool. No
    /// check code stands behind that.
    fn is_the_word_of_a_person(self) -> bool {
        match self {
            Self::ToolRun => false,
            Self::Review | Self::AssistedReview => true,
        }
    }

    /// The verb for who looked.
    fn verb(self) -> &'static str {
        match self {
            Self::ToolRun => "Checked",
            Self::Review | Self::AssistedReview => "Reviewed",
        }
    }
}

/// What a measure holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeasureValue {
    /// How many there were.
    Count(u64),
    /// Yes or no.
    Flag(bool),
    /// A number that is not a whole count, as it was written.
    Number(String),
}

/// One thing an observation counted or answered, such as "public items" with
/// the count 717.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measure {
    /// What was counted or asked, in plain words.
    pub name: String,
    /// The count or the answer.
    pub value: MeasureValue,
}

impl Measure {
    /// The value in words: a number, or "yes" or "no".
    ///
    /// ```
    /// use alloy_graph::domain::{Measure, MeasureValue};
    ///
    /// let measure = |value| Measure {
    ///     name: "tracing declared".into(),
    ///     value,
    /// };
    /// assert_eq!(measure(MeasureValue::Flag(false)).value_words(), "no");
    /// // A rate stays as the check wrote it.
    /// assert_eq!(measure(MeasureValue::Number("0.50".into())).value_words(), "0.50");
    /// ```
    pub fn value_words(&self) -> String {
        match &self.value {
            MeasureValue::Count(count) => count.to_string(),
            MeasureValue::Flag(true) => "yes".into(),
            MeasureValue::Flag(false) => "no".into(),
            MeasureValue::Number(number) => number.clone(),
        }
    }

    /// The measure in words, such as "public items: 717".
    ///
    /// ```
    /// use alloy_graph::domain::{Measure, MeasureValue};
    ///
    /// let measure = Measure {
    ///     name: "public items".into(),
    ///     value: MeasureValue::Count(717),
    /// };
    /// assert_eq!(measure.words(), "public items: 717");
    /// ```
    pub fn words(&self) -> String {
        format!("{}: {}", self.name, self.value_words())
    }
}

/// One place an observation points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingView {
    /// What sort of thing, in plain words.
    pub kind: String,
    /// What was seen.
    pub value: Option<String>,
    /// The file it is about.
    pub path: Option<String>,
    /// The line in the file.
    pub line: Option<u64>,
    /// Anything else that was said.
    pub detail: Option<String>,
}

impl FindingView {
    /// The finding in a line of words: what kind of thing, what was seen,
    /// where, and anything else that was said.
    ///
    /// ```
    /// use alloy_graph::domain::FindingView;
    ///
    /// let finding = FindingView {
    ///     kind: "print macro".into(),
    ///     value: Some("eprintln".into()),
    ///     path: Some("src/main.rs".into()),
    ///     line: Some(63),
    ///     detail: Some("in test scope: false".into()),
    /// };
    /// assert_eq!(
    ///     finding.words(),
    ///     "print macro: eprintln, in src/main.rs:63 (in test scope: false)"
    /// );
    /// ```
    pub fn words(&self) -> String {
        let mut text = self.kind.clone();
        if let Some(value) = &self.value {
            text.push_str(&format!(": {value}"));
        }
        if let Some(place) = self.place() {
            text.push_str(&format!(", in {place}"));
        }
        if let Some(detail) = &self.detail {
            text.push_str(&format!(" ({detail})"));
        }
        text
    }

    /// The file and line, as `path:line`.
    ///
    /// ```
    /// use alloy_graph::domain::FindingView;
    ///
    /// let mut finding = FindingView {
    ///     kind: "location".into(),
    ///     value: None,
    ///     path: Some("Cargo.toml".into()),
    ///     line: Some(14),
    ///     detail: None,
    /// };
    /// assert_eq!(finding.place().as_deref(), Some("Cargo.toml:14"));
    ///
    /// // A finding can be about a whole file, or about no file at all.
    /// finding.line = None;
    /// assert_eq!(finding.place().as_deref(), Some("Cargo.toml"));
    /// finding.path = None;
    /// assert_eq!(finding.place(), None);
    /// ```
    pub fn place(&self) -> Option<String> {
        self.path.as_ref().map(|path| match self.line {
            Some(line) => format!("{path}:{line}"),
            None => path.clone(),
        })
    }
}

/// A reason not to rely on what an observation found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Doubt {
    /// The intent asks something else now than it did when it was checked.
    IntentChanged,
    /// The check code has changed since, or cannot be compared.
    OlderCheckCode,
    /// The catalogue the check was read from had changes not yet committed.
    UncommittedCatalogue,
}

impl Doubt {
    /// The doubt as a sentence.
    ///
    /// ```
    /// use alloy_graph::domain::Doubt;
    ///
    /// assert_eq!(
    ///     Doubt::IntentChanged.sentence(),
    ///     "This is what was found of the intent as it was then. \
    ///      Nobody has checked the intent as it is now."
    /// );
    /// ```
    pub fn sentence(self) -> &'static str {
        match self {
            Self::IntentChanged => {
                "This is what was found of the intent as it was then. Nobody has checked the intent as it is now."
            }
            Self::OlderCheckCode => {
                "The check code in the catalogue has changed since, or cannot be compared with the code that was used."
            }
            Self::UncommittedCatalogue => {
                "The check was read from a catalogue with changes not yet committed, so it may not be the check in any revision."
            }
        }
    }
}

/// One time someone or something looked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationView {
    /// Identifies the observation. Never shown.
    pub iri: NamedNode,
    /// What was found.
    pub outcome: Option<Outcome>,
    /// True when an observation this one replaced found the intent held.
    pub held_before: bool,
    /// When.
    pub when: Option<Timestamp>,
    /// The person or tool that looked.
    pub by: Option<String>,
    /// How.
    pub method: Option<Method>,
    /// Where the codebase stood when it was looked at.
    pub revision: Option<Revision>,
    /// The fingerprint of the codebase's tree, kept when it was on the next
    /// commit after the one named.
    pub fingerprint: Option<String>,
    /// Where the atlas stood when the intent and its check were read.
    pub atlas_revision: Option<Revision>,
    /// True when the atlas had changes not yet committed when it was read, and
    /// no later commit is known to be what was read.
    pub atlas_uncommitted: bool,
    /// The fingerprint of the atlas's check code, kept the same way.
    pub atlas_fingerprint: Option<String>,
    /// The fingerprint of what the intent asked of the codebase when this
    /// was recorded. `None` on an observation that makes no such claim.
    pub intent_fingerprint: Option<String>,
    /// True when the intent asks something else of the codebase now than it
    /// did when this was recorded.
    pub intent_changed: bool,
    /// What is known about a "next after" pointer once commits have followed
    /// it, in sentences. Empty while the commit is still to come.
    pub pointer_notes: Vec<String>,
    /// True when the check code this was made with is not the check code of
    /// the atlas loaded now, or the two cannot be compared and the atlas was
    /// read at a different commit. Never true when a person said what was found,
    /// because no check code stands behind that. An observation that does not say
    /// how it was made counts as the work of a tool.
    pub stale: bool,
    /// True when the atlas was read at exactly what is loaded now: the same
    /// commit, with nothing waiting to be committed then or now.
    pub exact: bool,
    /// What the looker wrote.
    pub note: Option<String>,
    /// True when the check was required, false when optional.
    pub required: Option<bool>,
    /// The evidence the observation answers, in the intent's words.
    pub answers: Option<String>,
    /// What was counted.
    pub measures: Vec<Measure>,
    /// The places it points at.
    pub findings: Vec<FindingView>,
}

/// How many measures a list line names before it says how many more there
/// are.
const MEASURES_IN_BRIEF: usize = 3;

fn day(at: Timestamp) -> String {
    at.strftime(time::FOR_PEOPLE).to_string()
}

impl ObservationView {
    /// The observation in words, such as "Held. Checked by cmv on 4 Dec 2026
    /// at revision fc16afe."
    ///
    /// ```
    /// # use alloy_graph::domain::Standing;
    /// # fn example(standing: &Standing) {
    /// match &standing.observation {
    ///     // Whatever was not recorded, such as who looked, is left out.
    ///     Some(latest) => println!("{}", latest.sentence()),
    ///     None => println!("Nobody has looked."),
    /// }
    /// # }
    /// ```
    pub fn sentence(&self) -> String {
        let mut text =
            format!("{}.", self.outcome.map_or("Nothing recorded as found", Outcome::words));
        let mut who = String::from(self.method.map_or("Checked", Method::verb));
        if let Some(by) = &self.by {
            who.push_str(&format!(" by {by}"));
        }
        if let Some(when) = self.when {
            who.push_str(&format!(" on {}", day(when)));
        }
        if let Some(revision) = &self.revision {
            who.push_str(&format!(" {}", revision.words()));
        }
        if who.contains(' ') {
            text.push_str(&format!(" {who}."));
        }
        text
    }

    /// Every reason not to rely on what was found. Empty when the check still
    /// counts.
    ///
    /// ```
    /// # use alloy_graph::domain::ObservationView;
    /// # fn example(latest: &ObservationView) {
    /// println!("{}", latest.sentence());
    /// // More than one can apply to the same check.
    /// for doubt in latest.doubts() {
    ///     println!("{}", doubt.sentence());
    /// }
    /// # }
    /// ```
    pub fn doubts(&self) -> Vec<Doubt> {
        [
            (self.intent_changed, Doubt::IntentChanged),
            (self.stale, Doubt::OlderCheckCode),
            (self.atlas_uncommitted, Doubt::UncommittedCatalogue),
        ]
        .into_iter()
        .filter_map(|(applies, doubt)| applies.then_some(doubt))
        .collect()
    }

    /// True when the note is what a reader of a list needs first: the check
    /// could not tell, and the note says why, or the intent is not held, and
    /// the note says what is wrong.
    ///
    /// ```
    /// # use alloy_graph::domain::ObservationView;
    /// # fn example(latest: &ObservationView) {
    /// // The note of an intent that is held can wait for the intent's own page.
    /// if let Some(note) = latest.note.as_ref().filter(|_| latest.explains()) {
    ///     println!("{note}");
    /// }
    /// # }
    /// ```
    pub fn explains(&self) -> bool {
        matches!(self.outcome, Some(Outcome::Undetermined | Outcome::NotBorneOut))
    }

    /// True when the measure counts what the findings point at. A measure
    /// does when its name, said as one thing, is the kind of a finding:
    /// "print macros" for findings of the kind "print macro". Findings that
    /// are only places have no kind to match, so for them it is the count
    /// that is the same as the number of those places.
    fn counts_findings(&self, measure: &Measure) -> bool {
        let places = self.findings.iter().filter(|finding| finding.kind == check::LOCATION).count();
        let kind = check::kind_words(&measure.name);
        self.findings.iter().any(|finding| finding.kind == kind)
            || (places > 0 && measure.value == MeasureValue::Count(places as u64))
    }

    /// The measures in a short form for a list line, such as "undocumented
    /// public items: 8, public items: 717 and 2 more". When the intent is
    /// not held, the measures that count what the findings point at come
    /// first, since they are what counts against it. `None` when nothing was
    /// counted.
    ///
    /// ```
    /// # use alloy_graph::domain::ObservationView;
    /// # fn example(latest: &ObservationView) {
    /// if let Some(measures) = latest.measures_brief() {
    ///     println!("Counted {measures}.");
    /// }
    /// # }
    /// ```
    pub fn measures_brief(&self) -> Option<String> {
        if self.measures.is_empty() {
            return None;
        }
        let (against, rest): (Vec<&Measure>, Vec<&Measure>) =
            self.measures.iter().partition(|measure| {
                self.outcome == Some(Outcome::NotBorneOut) && self.counts_findings(measure)
            });
        let named: Vec<String> = against
            .into_iter()
            .chain(rest)
            .take(MEASURES_IN_BRIEF)
            .map(Measure::words)
            .collect();
        let mut text = named.join(", ");
        let more = self.measures.len().saturating_sub(MEASURES_IN_BRIEF);
        if more > 0 {
            text.push_str(&format!(" and {more} more"));
        }
        Some(text)
    }
}

/// How an intent stands in the codebase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StandingKind {
    /// The intent has changed since the latest look, so that look was at the
    /// earlier intent and nobody has looked at the current one. The code has
    /// a target it has not been checked against.
    IntentChanged {
        /// What the look at the earlier intent found.
        earlier: Option<Outcome>,
    },
    /// Adopted, or seen with no decision recorded, and the latest look found
    /// it is not held. `drifted` when an earlier look found it held.
    NotHeld {
        /// An observation that the latest one replaced found it held.
        drifted: bool,
    },
    /// The latest look found it held, and no decision is recorded. It counts
    /// as adopted.
    HeldUnrecorded,
    /// The latest look could not decide.
    Undetermined,
    /// Adopted, and the latest look found it held.
    Held,
    /// Adopted, and nobody has looked.
    NotObserved,
    /// Put off for later.
    Deferred,
    /// Decided against.
    Declined,
    /// The latest look found it has no bearing here.
    DoesNotApply,
    /// Nothing is recorded: no decision and no observation.
    NoRecord,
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

/// The groups the codebase page shows, in the order it shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StandingGroup {
    /// The intent changed since it was checked, not held, drifted, held but
    /// not recorded, could not tell, or checked with older check code. A check
    /// with older code that found that the intent does not apply is here too. An
    /// intent that is retired and not adopted never is.
    NeedsAttention,
    /// Adopted and held.
    Held,
    /// Adopted, not yet looked at.
    Planned,
    /// Declined or deferred, or retired and not adopted.
    SetAside,
    /// Does not apply, by the check code of now or by the word of a person.
    DoesNotApply,
}

impl StandingGroup {
    /// The heading of the group.
    ///
    /// ```
    /// use alloy_graph::domain::StandingGroup;
    ///
    /// // The groups sort in the order in which they are shown.
    /// let mut groups = [StandingGroup::Planned, StandingGroup::NeedsAttention, StandingGroup::Held];
    /// groups.sort();
    /// assert_eq!(
    ///     groups.map(StandingGroup::heading),
    ///     ["Needs attention", "Adopted and held", "Adopted, not yet checked"]
    /// );
    /// ```
    pub fn heading(self) -> &'static str {
        match self {
            Self::NeedsAttention => "Needs attention",
            Self::Held => "Adopted and held",
            Self::Planned => "Adopted, not yet checked",
            Self::SetAside => "Declined, put off or retired",
            Self::DoesNotApply => "Does not apply here",
        }
    }
}

/// Why a run of every check leaves an intent out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeftOut {
    /// The codebase decided against it.
    Declined,
    /// The codebase put it off for later.
    Deferred,
    /// A person looked and said that it has no bearing on the codebase.
    DoesNotApply,
    /// Its status says that it should no longer guide work, and the codebase
    /// did not adopt it.
    Retired,
}

/// How one intent stands in the open codebase, with what that rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    /// The intent this is about: the shared intent, or the codebase's own
    /// intent when it specializes nothing.
    pub intent: NamedNode,
    /// Its title.
    pub title: String,
    /// The codebase's own intent, when a decision is recorded.
    pub local: Option<NamedNode>,
    /// The standing.
    pub kind: StandingKind,
    /// True when the observation was made with check code that is not the
    /// check code of the atlas loaded now, as [`ObservationView::stale`] says.
    pub stale: bool,
    /// True when the status of the intent says that it should no longer guide work,
    /// and the codebase did not adopt it. Whatever was found of it, nobody has to do
    /// anything about it.
    pub retired: bool,
    /// The recorded decision.
    pub stance: Option<Decision>,
    /// Who recorded the decision.
    pub decided_by: Option<String>,
    /// The day the decision was recorded.
    pub decided_on: Option<Date>,
    /// Who recorded the decision and when, in a sentence.
    pub decided: Option<String>,
    /// What the codebase expects that makes the intent matter here, or not
    /// matter: its own expectations. The reason for a decision against the
    /// intent, or to put it off, is one of them.
    pub expectations: Vec<ClaimRef>,
    /// What goes wrong in this codebase otherwise: its own threats.
    pub threats: Vec<ClaimRef>,
    /// The paths in the codebase the intent applies to, sorted. Empty when
    /// the codebase does not narrow it.
    pub paths: Vec<String>,
    /// The costs the codebase accepts for it.
    pub costs: Vec<ClaimRef>,
    /// The codebase's own strategy, when it differs from the shared one.
    pub strategy: Option<Text>,
    /// What was found the last time someone or something looked. `None` when
    /// nobody has.
    pub observation: Option<ObservationView>,
}

impl Standing {
    /// The standing in a sentence.
    ///
    /// ```
    /// # use alloy_graph::domain::Standing;
    /// # fn example(standing: &Standing) {
    /// let mut text = format!("{}\n{}", standing.title, standing.sentence());
    /// // The sentence does not say that the check code has changed since.
    /// if standing.needs_recheck() {
    ///     text.push_str(" Checked with older check code.");
    /// }
    /// println!("{text}");
    /// # }
    /// ```
    pub fn sentence(&self) -> String {
        let mut text = self.what_stands();
        if self.retired && self.observation.is_some() {
            text.push_str(
                " Its status says that it should no longer guide work, and this codebase has not adopted it.",
            );
        }
        text
    }

    /// The standing, without what the status of the intent says about it.
    fn what_stands(&self) -> String {
        let recorded = self.local.is_some();
        const CHANGED: &str = "The intent has changed since this was checked.";
        match self.kind {
            StandingKind::IntentChanged { earlier } => {
                return match earlier {
                    Some(Outcome::BorneOut) => format!(
                        "{CHANGED} It was held under the earlier intent and has not been checked against the current one."
                    ),
                    Some(Outcome::NotBorneOut) => format!(
                        "{CHANGED} It was not held under the earlier intent and has not been checked against the current one."
                    ),
                    Some(Outcome::Undetermined) => format!(
                        "{CHANGED} The check could not tell whether it was held under the earlier intent, and it has not been checked against the current one."
                    ),
                    Some(Outcome::DoesNotApply) => format!(
                        "{CHANGED} The earlier intent was found not to apply here, and it has not been checked against the current one."
                    ),
                    None => format!("{CHANGED} It has not been checked against the current one."),
                };
            }
            StandingKind::Held => "Adopted and held here.",
            StandingKind::NotObserved => "Adopted here. Nobody has checked it yet.",
            StandingKind::NotHeld { drifted: true } => {
                "Drifted. It was held here before, and the latest check found it is not."
            }
            StandingKind::NotHeld { drifted: false } if self.retired => "Not held here.",
            StandingKind::NotHeld { drifted: false } if recorded => {
                "Adopted here, but the latest check found it is not held."
            }
            StandingKind::NotHeld { drifted: false } => {
                "Not held here. No decision about it is recorded."
            }
            StandingKind::HeldUnrecorded if self.retired => "Held here.",
            StandingKind::HeldUnrecorded => "Held here. Not yet recorded as adopted.",
            StandingKind::Undetermined => {
                "The latest check could not tell whether this is held here."
            }
            StandingKind::Deferred => "Put off for later in this codebase.",
            StandingKind::Declined => "This codebase decided against it.",
            StandingKind::DoesNotApply => "Does not apply to this codebase.",
            StandingKind::NoRecord => "Nothing is recorded about this in this codebase yet.",
        }
        .into()
    }

    /// The group the codebase page puts it in.
    ///
    /// What a tool found with older check code needs attention, whether it was
    /// that the intent is held or that it does not apply. No check code stands
    /// behind the word of a person, so an intent stays where that word puts it when
    /// the check code changes.
    ///
    /// An intent that is [retired](Self::retired) is set aside whatever was found of
    /// it, or stays with what does not apply.
    ///
    /// ```
    /// # use alloy_graph::domain::{CodebaseView, StandingGroup};
    /// # fn example(codebase: &CodebaseView) {
    /// // An intent that was held when older code checked it is not among these. It
    /// // needs attention.
    /// let held = codebase
    ///     .standings
    ///     .iter()
    ///     .filter(|standing| standing.group() == StandingGroup::Held)
    ///     .count();
    /// println!("{held} adopted and held");
    /// # }
    /// ```
    pub fn group(&self) -> StandingGroup {
        match self.kind {
            StandingKind::DoesNotApply if self.retired => StandingGroup::DoesNotApply,
            _ if self.retired => StandingGroup::SetAside,
            StandingKind::IntentChanged { .. }
            | StandingKind::NotHeld { .. }
            | StandingKind::HeldUnrecorded
            | StandingKind::Undetermined => StandingGroup::NeedsAttention,
            StandingKind::Held if self.stale => StandingGroup::NeedsAttention,
            StandingKind::Held => StandingGroup::Held,
            StandingKind::NotObserved | StandingKind::NoRecord => StandingGroup::Planned,
            StandingKind::Deferred | StandingKind::Declined => StandingGroup::SetAside,
            StandingKind::DoesNotApply if self.stale => StandingGroup::NeedsAttention,
            StandingKind::DoesNotApply => StandingGroup::DoesNotApply,
        }
    }

    /// True when the latest look did not find the intent held, and one before it
    /// did, of the intent as it is asked now.
    ///
    /// ```
    /// # use alloy_graph::domain::Standing;
    /// # fn example(standing: &Standing) {
    /// // It stays so through every look that comes after, until one finds it held.
    /// if standing.held_before() {
    ///     println!("{} was held here once", standing.title);
    /// }
    /// # }
    /// ```
    pub fn held_before(&self) -> bool {
        self.observation
            .as_ref()
            .is_some_and(|latest| latest.held_before && !latest.intent_changed)
    }

    /// True when the intent is found not held, and that is news since `earlier`, which
    /// is how it stood when that was not recorded yet.
    ///
    /// It is news when the intent was held before. It is also news when the earlier look
    /// could not tell: a check that only looks for faults never finds an intent held, so
    /// "could not tell" is the best that is recorded of one, and a fault is a break. An
    /// intent that changed after the earlier look was not looked at as it is asked now,
    /// so a fault in it is no break.
    ///
    /// ```
    /// # use alloy_graph::{DomainModel, domain::Standing, model::NamedNode};
    /// # fn example(before: &DomainModel, after: &DomainModel, intent: &NamedNode) {
    /// // `after` has what the checks found just now, and `before` does not.
    /// let broken = after
    ///     .standing(intent)
    ///     .is_some_and(|now| now.broken_since(before.standing(intent).as_ref()));
    /// if broken {
    ///     println!("Somebody broke this.");
    /// }
    /// # }
    /// ```
    pub fn broken_since(&self, earlier: Option<&Self>) -> bool {
        match self.kind {
            StandingKind::NotHeld { drifted: true } => true,
            StandingKind::NotHeld { drifted: false } => {
                earlier.is_some_and(|earlier| earlier.kind == StandingKind::Undetermined)
            }
            _ => false,
        }
    }

    /// Why a run of every check leaves the intent out, when it does: what was
    /// recorded here, or else that the intent is [retired](Self::retired). What a tool
    /// found is never a reason: the code a check had nothing to say about can change,
    /// so the check runs again.
    ///
    /// ```
    /// # use alloy_graph::domain::Standing;
    /// # fn example(standing: &Standing) {
    /// if standing.left_out().is_some() {
    ///     println!("Somebody here settled {}", standing.title);
    /// }
    /// # }
    /// ```
    pub fn left_out(&self) -> Option<LeftOut> {
        match self.kind {
            StandingKind::Declined => Some(LeftOut::Declined),
            StandingKind::Deferred => Some(LeftOut::Deferred),
            StandingKind::DoesNotApply => self
                .observation
                .as_ref()
                .and_then(|latest| latest.method)
                .is_some_and(Method::is_the_word_of_a_person)
                .then_some(LeftOut::DoesNotApply),
            _ => None,
        }
        .or_else(|| self.retired.then_some(LeftOut::Retired))
    }

    /// True when the standing rests on a check made with older check code and
    /// that matters: the intent is in use here, and not declined, put off or retired.
    ///
    /// ```
    /// # use alloy_graph::domain::CodebaseView;
    /// # fn example(codebase: &CodebaseView) {
    /// for standing in codebase.standings.iter().filter(|standing| standing.needs_recheck()) {
    ///     println!("Check this again: {}", standing.title);
    /// }
    /// # }
    /// ```
    pub fn needs_recheck(&self) -> bool {
        self.stale
            && !self.retired
            && !matches!(self.kind, StandingKind::Deferred | StandingKind::Declined)
    }
}

/// The open codebase and how each intent stands in it.
#[derive(Debug, Clone, PartialEq)]
pub struct CodebaseView {
    /// Its title, or the folder name when it has none.
    pub title: String,
    /// What it is.
    pub description: Option<String>,
    /// Where the repository's code stands.
    pub revision: Option<Revision>,
    /// False when the repository's records do not describe the codebase yet.
    pub declared: bool,
    /// Record files that could not be read.
    pub unreadable: Vec<String>,
    /// Every intent with a decision or an observation here, by group and
    /// then by title.
    pub standings: Vec<Standing>,
}

impl CodebaseView {
    /// The standings that need attention.
    ///
    /// ```
    /// # use alloy_graph::domain::CodebaseView;
    /// # fn example(codebase: &CodebaseView) {
    /// println!("{} need attention", codebase.needs_attention().count());
    /// for standing in codebase.needs_attention().take(5) {
    ///     println!("{}: {}", standing.title, standing.sentence());
    /// }
    /// # }
    /// ```
    pub fn needs_attention(&self) -> impl Iterator<Item = &Standing> {
        self.standings
            .iter()
            .filter(|standing| standing.group() == StandingGroup::NeedsAttention)
    }
}

fn number(model: &DomainModel, subject: &NamedNode, predicate: &NamedNode) -> Option<u64> {
    model.literal(subject, predicate).and_then(|(value, _)| value.parse().ok())
}

/// The revision pointer a subject carries. A subject states one of the two
/// forms. When a file states both, the cautious reading wins: the next
/// commit, not yet made.
fn pointer(
    model: &DomainModel,
    subject: &NamedNode,
    at: &NamedNode,
    next_after: &NamedNode,
) -> Option<Revision> {
    words(model, subject, next_after)
        .map(Revision::NextAfter)
        .or_else(|| words(model, subject, at).map(Revision::At))
}

fn flag(model: &DomainModel, subject: &NamedNode, predicate: &NamedNode) -> Option<bool> {
    model.literal(subject, predicate).and_then(|(value, _)| value.parse().ok())
}

pub(super) fn words(
    model: &DomainModel,
    subject: &NamedNode,
    predicate: &NamedNode,
) -> Option<String> {
    model.literal(subject, predicate).map(|(value, _)| value.to_owned())
}

impl DomainModel {
    /// The identifier of the open codebase.
    pub(crate) fn codebase_iri(&self) -> Option<&NamedNode> {
        self.context.codebase.as_ref().map(|codebase| &codebase.iri)
    }

    /// The open codebase and how each intent stands in it. `None` when no
    /// repository is open.
    ///
    /// ```
    /// use alloy_graph::DomainModel;
    ///
    /// fn heading(model: &DomainModel) -> String {
    ///     match model.codebase() {
    ///         Some(codebase) => format!("{}: {} intents", codebase.title, codebase.standings.len()),
    ///         None => "The catalogue alone".into(),
    ///     }
    /// }
    ///
    /// // This model was not built with a repository.
    /// assert_eq!(heading(&DomainModel::default()), "The catalogue alone");
    /// ```
    pub fn codebase(&self) -> Option<&CodebaseView> {
        self.codebase.as_ref()
    }

    /// The open codebase's own intent for a shared intent, when it has one.
    ///
    /// ```
    /// use alloy_graph::{
    ///     DomainModel,
    ///     model::NamedNode,
    ///     vocab::{self, Kind},
    /// };
    ///
    /// fn choice(model: &DomainModel, shared: &NamedNode) -> &'static str {
    ///     // An intent that was only checked has no intent of the codebase's own.
    ///     if model.local_intent(shared).is_some() {
    ///         "Change what was decided"
    ///     } else {
    ///         "Decide about it"
    ///     }
    /// }
    ///
    /// let shared = vocab::instance(Kind::Intent, &["team/small-modules"]);
    /// assert_eq!(choice(&DomainModel::default(), &shared), "Decide about it");
    /// ```
    pub fn local_intent(&self, shared: &NamedNode) -> Option<NamedNode> {
        let codebase = self.codebase_iri()?;
        if self.nodes(shared, &T.applies_in).any(|owner| owner == codebase) {
            return Some(shared.clone());
        }
        self.pointing(shared, &T.specializes)
            .find(|intent| self.nodes(intent, &T.applies_in).any(|owner| owner == codebase))
            .cloned()
    }

    /// The intent a standing is about: what the codebase's own intent
    /// specializes, or the intent itself.
    pub(crate) fn standing_subject(&self, intent: &NamedNode) -> NamedNode {
        if self.is_local(intent) {
            self.nodes(intent, &T.specializes)
                .find(|parent| !self.is_local(parent))
                .unwrap_or(intent)
                .clone()
        } else {
            intent.clone()
        }
    }

    /// True when the resource is an observation.
    pub(crate) fn is_observation(&self, iri: &NamedNode) -> bool {
        self.nodes(iri, &T.rdf_type).any(|class| *class == T.observation)
    }

    fn observed_at(&self, observation: &NamedNode) -> Option<Timestamp> {
        words(self, observation, &T.observed_at).and_then(|text| time::read_time(&text))
    }

    /// The observations of the open codebase, by what each is of, with a
    /// codebase's own intent counted as the intent it specializes. There is
    /// one for each. A file written by hand, or before a new observation
    /// replaced the earlier one, can hold more: they are listed newest first,
    /// the first is the one that stands, and the next observation recorded
    /// removes the rest. An observation with no time is the oldest.
    pub(crate) fn observed(&self) -> BTreeMap<NamedNode, Vec<NamedNode>> {
        let mut found: BTreeMap<NamedNode, Vec<NamedNode>> = BTreeMap::new();
        for observation in self.codebase_iri().into_iter().flat_map(|codebase| {
            self.pointing(codebase, &T.in_codebase).filter(|iri| self.is_observation(iri))
        }) {
            for subject in self.nodes(observation, &T.of) {
                found
                    .entry(self.standing_subject(subject))
                    .or_default()
                    .push(observation.clone());
            }
        }
        for observations in found.values_mut() {
            observations.sort_by_cached_key(|iri| {
                std::cmp::Reverse((self.observed_at(iri), iri.as_str().to_owned()))
            });
            observations.dedup();
        }
        found
    }

    /// True when an observation found its subject held, or replaced one that
    /// did.
    pub(crate) fn has_held(&self, observation: &NamedNode) -> bool {
        self.nodes(observation, &T.found)
            .any(|found| *found == Outcome::BorneOut.node())
            || flag(self, observation, &T.held_before) == Some(true)
    }

    /// True when an observation found its subject held, or replaced one that
    /// did, and the intent asked the same then as an observation with the
    /// fingerprint `asked` says it asks. A subject held under an earlier
    /// intent has not drifted from the current one: the code did not move,
    /// the target did. An observation with no fingerprint makes no claim, so
    /// what it found carries over as it always did.
    pub(crate) fn held_as_asked(&self, observation: &NamedNode, asked: Option<&str>) -> bool {
        self.has_held(observation) && self.made_of(observation, asked)
    }

    /// True when the check code an observation was made with is not the
    /// check code of the atlas loaded now. For an "at" pointer the check code
    /// is that of the commit. For a "next after" pointer it is what the
    /// fingerprint kept with the pointer says. When either side cannot be
    /// read, a different commit counts as different check code.
    fn check_code_differs(&self, checked: Option<&Revision>, kept: Option<&str>) -> bool {
        let Some((checked, loaded)) = checked.zip(self.context.atlas_revision.as_ref()) else {
            return false;
        };
        let then = match checked {
            Revision::At(commit) => self.context.checks_at.get(commit).map(String::as_str),
            Revision::NextAfter(_) => kept,
        };
        match then.zip(self.context.atlas_checks.as_deref()) {
            Some((then, now)) => then != now,
            None => checked.differs_from(loaded),
        }
    }

    /// The atlas commits that observations say they were made at.
    pub(crate) fn atlas_commits_checked(&self) -> BTreeSet<String> {
        self.facts
            .iter()
            .filter(|(iri, _)| self.is_observation(iri))
            .flat_map(|(_, facts)| facts)
            .filter(|fact| fact.predicate == T.at_atlas_revision)
            .filter_map(|fact| match &fact.object {
                Term::Literal(commit) => Some(commit.value().to_owned()),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn observation(&self, iri: &NamedNode) -> ObservationView {
        let node = |predicate: &'static NamedNode| self.nodes(iri, predicate).next();
        let atlas_revision = pointer(self, iri, &T.at_atlas_revision, &T.next_after_atlas_revision);
        let atlas_fingerprint = words(self, iri, &T.atlas_tree_fingerprint);
        let loaded = self.context.atlas_revision.as_ref();
        let atlas_matched = self.context.resolutions.iter().any(|resolution| {
            resolution.observation == *iri
                && resolution.tree == Tree::Atlas
                && matches!(resolution.verdict, Verdict::Resolved(_))
        });
        let intent_fingerprint = words(self, iri, &T.intent_fingerprint);
        let intent_changed = !self.made_of_what_is_asked(iri);
        let method = node(&T.method).and_then(Method::from_node);
        let mut measures: Vec<(String, Measure)> = self
            .nodes(iri, &T.has_measure)
            .filter_map(|measure| {
                let Term::Literal(value) = &self.objects(measure, &T.value).next()?.object else {
                    return None;
                };
                let text = value.value();
                let value = if value.datatype() == crate::vocab::xsd("boolean").as_ref() {
                    MeasureValue::Flag(text == "true")
                } else {
                    text.parse()
                        .map_or_else(|_| MeasureValue::Number(text.to_owned()), MeasureValue::Count)
                };
                let name = words(self, measure, &T.measure_name)?;
                Some((measure.as_str().to_owned(), Measure { name, value }))
            })
            .collect();
        measures.sort_by_key(|measure| natural_key(&measure.0));
        let mut findings: Vec<(String, FindingView)> = self
            .nodes(iri, &T.has_finding)
            .map(|finding| {
                let view = FindingView {
                    kind: words(self, finding, &T.finding_kind).unwrap_or_else(|| "finding".into()),
                    value: self.objects(finding, &T.value).next().map(|fact| match &fact.object {
                        Term::Literal(value) => value.value().to_owned(),
                        Term::NamedNode(other) => {
                            self.recorded_name(other).unwrap_or_else(|| "something".into())
                        }
                        _ => String::new(),
                    }),
                    path: words(self, finding, &T.finding_path),
                    line: number(self, finding, &T.finding_line),
                    detail: words(self, finding, &T.finding_detail),
                };
                (finding.as_str().to_owned(), view)
            })
            .collect();
        findings.sort_by_key(|finding| natural_key(&finding.0));
        ObservationView {
            iri: iri.clone(),
            outcome: node(&T.found).and_then(Outcome::from_node),
            held_before: flag(self, iri, &T.held_before) == Some(true),
            when: self.observed_at(iri),
            by: node(&T.observed_by)
                .map(|agent| self.recorded_name(agent).unwrap_or_else(|| "someone".into())),
            method,
            revision: pointer(self, iri, &T.at_revision, &T.next_after_revision),
            fingerprint: words(self, iri, &T.tree_fingerprint),
            stale: !method.is_some_and(Method::is_the_word_of_a_person)
                && self.check_code_differs(atlas_revision.as_ref(), atlas_fingerprint.as_deref()),
            atlas_uncommitted: !atlas_matched
                && atlas_revision.as_ref().is_some_and(|read| !read.is_clean()),
            atlas_fingerprint,
            intent_fingerprint,
            intent_changed,
            pointer_notes: self
                .context
                .resolutions
                .iter()
                .filter(|resolution| resolution.observation == *iri)
                .filter_map(|r| r.verdict.note(r.tree, &r.next_after))
                .collect(),
            exact: atlas_revision
                .as_ref()
                .zip(loaded)
                .is_some_and(|(checked, loaded)| checked.is_exactly(loaded)),
            atlas_revision,
            note: words(self, iri, &T.note),
            required: flag(self, iri, &T.required),
            answers: node(&T.answers)
                .and_then(|evidence| words(self, evidence, &T.evidence_description)),
            measures: measures.into_iter().map(|(_, measure)| measure).collect(),
            findings: findings.into_iter().map(|(_, view)| view).collect(),
        }
    }

    fn decided_by(&self, local: &NamedNode) -> Option<String> {
        self.nodes(local, &T.attributed_to)
            .next()
            .and_then(|who| self.recorded_name(who))
    }

    fn decided_on(&self, local: &NamedNode) -> Option<Date> {
        words(self, local, &T.decided_on).and_then(|text| time::read_date(&text))
    }

    /// Who recorded a decision and when, in a sentence.
    fn decided(&self, local: &NamedNode) -> Option<String> {
        let by = self.decided_by(local);
        let on = self.decided_on(local).map(|date| date.strftime(time::FOR_PEOPLE).to_string());
        let inferred = self.nodes(local, &T.derived_from).any(|from| self.is_observation(from));
        let mut who = String::new();
        if let Some(by) = by {
            who.push_str(&format!(" by {by}"));
        }
        if let Some(on) = on {
            who.push_str(&format!(" on {on}"));
        }
        match (inferred, who.is_empty()) {
            (true, true) => Some("Read from a check that found it held.".into()),
            (true, false) => {
                Some(format!("Read from a check that found it held, and confirmed{who}."))
            }
            (false, true) => None,
            (false, false) => Some(format!("Decided{who}.")),
        }
    }

    fn standing_of(
        &self,
        intent: &NamedNode,
        local: Option<&NamedNode>,
        observation: Option<ObservationView>,
    ) -> Standing {
        let stance =
            local.and_then(|local| self.nodes(local, &T.stance).find_map(Decision::from_node));
        let found = observation.as_ref().and_then(|observation| observation.outcome);
        let held_before = observation.as_ref().is_some_and(|observation| observation.held_before);
        let changed = observation.as_ref().is_some_and(|observation| observation.intent_changed);
        let kind = match (stance, found) {
            (Some(Decision::Declined), _) => StandingKind::Declined,
            (Some(Decision::Deferred), _) => StandingKind::Deferred,
            // Whatever the look found, it found it of the earlier intent.
            _ if changed => StandingKind::IntentChanged { earlier: found },
            (_, Some(Outcome::NotBorneOut)) => StandingKind::NotHeld {
                drifted: held_before,
            },
            (_, Some(Outcome::Undetermined)) => StandingKind::Undetermined,
            (_, Some(Outcome::DoesNotApply)) => StandingKind::DoesNotApply,
            (Some(Decision::Adopted), Some(Outcome::BorneOut)) => StandingKind::Held,
            (None, Some(Outcome::BorneOut)) => StandingKind::HeldUnrecorded,
            (Some(Decision::Adopted), None) => StandingKind::NotObserved,
            (None, None) => StandingKind::NoRecord,
        };
        let claims = |predicate: &NamedNode, kind: ClaimKind| -> Vec<ClaimRef> {
            local
                .into_iter()
                .flat_map(|local| self.nodes(local, predicate))
                .filter(|claim| self.claim_kind(claim) == Some(kind))
                .map(|claim| ClaimRef {
                    iri: claim.clone(),
                    text: self.claim_text(claim),
                })
                .collect()
        };
        let mut paths: Vec<String> = local
            .into_iter()
            .flat_map(|local| self.objects(local, &T.scope_path))
            .filter_map(|fact| match &fact.object {
                Term::Literal(literal) => Some(literal.value().to_owned()),
                _ => None,
            })
            .collect();
        paths.sort();
        let shared_strategy = words(self, intent, &T.strategy);
        let strategy = local
            .filter(|local| *local != intent)
            .and_then(|local| self.literal(local, &T.strategy))
            .filter(|(value, _)| Some(*value) != shared_strategy.as_deref())
            .map(|(value, origin)| Text {
                value: value.to_owned(),
                origin: origin.clone(),
            });
        Standing {
            intent: intent.clone(),
            title: self.title(intent),
            local: local.cloned(),
            kind,
            stale: observation.as_ref().is_some_and(|observation| observation.stale),
            retired: stance != Some(Decision::Adopted) && !self.guides_work(intent),
            stance,
            decided_by: local.and_then(|local| self.decided_by(local)),
            decided_on: local.and_then(|local| self.decided_on(local)),
            decided: local.and_then(|local| self.decided(local)),
            expectations: claims(&T.rests_on, ClaimKind::Expectation),
            threats: claims(&T.rests_on, ClaimKind::Threat),
            paths,
            costs: claims(&T.accepts, ClaimKind::Cost),
            strategy,
            observation,
        }
    }

    pub(super) fn codebase_view(&self) -> Option<CodebaseView> {
        let context = self.context.codebase.as_ref()?;
        let codebase = &context.iri;
        // For each intent: the codebase's own intent and the observation.
        let mut found: BTreeMap<NamedNode, (Option<NamedNode>, Option<ObservationView>)> =
            BTreeMap::new();
        let mut locals: Vec<&NamedNode> = self
            .pointing(codebase, &T.applies_in)
            .filter(|iri| self.is_intent(iri))
            .collect();
        locals.sort();
        for local in locals {
            found
                .entry(self.standing_subject(local))
                .or_default()
                .0
                .get_or_insert(local.clone());
        }
        for (subject, observations) in self.observed() {
            // An observation can be of a claim, which does not stand. One of an
            // intent the atlas no longer has still says what was found.
            let of_an_intent = self.is_intent(&subject)
                || matches!(vocab::split(&subject), Some((Kind::Intent, _)));
            if of_an_intent {
                found.entry(subject).or_default().1 =
                    observations.first().map(|latest| self.observation(latest));
            }
        }
        let mut standings: Vec<Standing> = found
            .into_iter()
            .map(|(intent, (local, observation))| {
                self.standing_of(&intent, local.as_ref(), observation)
            })
            .collect();
        standings.sort_by(|a, b| {
            (a.group(), a.title.to_lowercase(), a.intent.as_str()).cmp(&(
                b.group(),
                b.title.to_lowercase(),
                b.intent.as_str(),
            ))
        });
        Some(CodebaseView {
            title: words(self, codebase, &T.title).unwrap_or_else(|| context.name.clone()),
            description: words(self, codebase, &T.description),
            revision: context.revision.clone(),
            declared: context.declared,
            unreadable: context.unreadable.clone(),
            standings,
        })
    }

    /// How an intent stands in the open codebase. `None` when no repository
    /// is open or the resource is not an intent. An intent nothing is
    /// recorded about stands as [`StandingKind::NoRecord`].
    ///
    /// ```
    /// use alloy_graph::{
    ///     DomainModel,
    ///     model::NamedNode,
    ///     vocab::{self, Kind},
    /// };
    ///
    /// fn told(model: &DomainModel, intent: &NamedNode) -> String {
    ///     match model.standing(intent) {
    ///         // This is so for an intent that nothing is recorded about too.
    ///         Some(standing) => standing.sentence(),
    ///         None => "No codebase is open, or that is not an intent.".into(),
    ///     }
    /// }
    ///
    /// let intent = vocab::instance(Kind::Intent, &["team/small-modules"]);
    /// assert_eq!(
    ///     told(&DomainModel::default(), &intent),
    ///     "No codebase is open, or that is not an intent."
    /// );
    /// ```
    pub fn standing(&self, intent: &NamedNode) -> Option<Standing> {
        let view = self.codebase.as_ref()?;
        if !self.is_intent(intent) {
            return None;
        }
        let subject = self.standing_subject(intent);
        Some(
            view.standings
                .iter()
                .find(|standing| standing.intent == subject)
                .cloned()
                .unwrap_or_else(|| self.standing_of(&subject, None, None)),
        )
    }
}

/// A name with its runs of digits as numbers, so `x.2` sorts before `x.10`.
fn natural_key(name: &str) -> Vec<(u64, String)> {
    let mut key = vec![];
    let mut text = String::new();
    let mut digits = String::new();
    for c in name.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            if !digits.is_empty() {
                key.push((digits.parse().unwrap_or(u64::MAX), std::mem::take(&mut text)));
                digits.clear();
            }
            text.push(c);
        }
    }
    key.push((digits.parse().unwrap_or(0), text));
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observation() -> ObservationView {
        ObservationView {
            iri: NamedNode::new_unchecked("http://example.com/o"),
            outcome: Some(Outcome::BorneOut),
            held_before: false,
            when: time::read_time("2026-12-04T12:17:13Z"),
            by: Some("cmv".into()),
            method: Some(Method::ToolRun),
            revision: Some(Revision::At("fc16afe7a56ec0da3bed2e2bae20588415c45165".into())),
            fingerprint: None,
            atlas_revision: None,
            atlas_fingerprint: None,
            intent_fingerprint: None,
            intent_changed: false,
            atlas_uncommitted: false,
            pointer_notes: vec![],
            stale: false,
            exact: false,
            note: None,
            required: None,
            answers: None,
            measures: vec![],
            findings: vec![],
        }
    }

    #[test]
    fn an_observation_reads_as_a_sentence() {
        assert_eq!(
            observation().sentence(),
            "Held. Checked by cmv on 4 Dec 2026 at revision fc16afe."
        );
        let bare = ObservationView {
            outcome: Some(Outcome::NotBorneOut),
            when: None,
            by: None,
            method: None,
            revision: None,
            ..observation()
        };
        assert_eq!(bare.sentence(), "Not held.");
        let unsaved = ObservationView {
            revision: Some(Revision::NextAfter("fc16afe7a56ec0da3bed2e2bae20588415c45165".into())),
            ..observation()
        };
        assert_eq!(
            unsaved.sentence(),
            "Held. Checked by cmv on 4 Dec 2026 on the next commit after fc16afe, not yet committed."
        );
        let reviewed = ObservationView {
            method: Some(Method::Review),
            by: Some("Stacey".into()),
            revision: None,
            ..observation()
        };
        assert_eq!(reviewed.sentence(), "Held. Reviewed by Stacey on 4 Dec 2026.");
    }

    #[test]
    fn a_list_line_names_the_first_measures_and_counts_the_rest() {
        let measure = |name: &str, value| Measure {
            name: name.into(),
            value,
        };
        let mut counted = ObservationView {
            measures: vec![
                measure("public items", MeasureValue::Count(717)),
                measure("tracing declared", MeasureValue::Flag(false)),
            ],
            ..observation()
        };
        assert_eq!(counted.measures_brief().unwrap(), "public items: 717, tracing declared: no");
        counted.measures.push(measure("adherence", MeasureValue::Number("0.5".into())));
        counted.measures.push(measure("print macros", MeasureValue::Count(88)));
        counted.measures.push(measure("uses tracing", MeasureValue::Flag(true)));
        assert_eq!(
            counted.measures_brief().unwrap(),
            "public items: 717, tracing declared: no, adherence: 0.5 and 2 more"
        );
        assert_eq!(counted.measures[4].words(), "uses tracing: yes");
        assert_eq!(observation().measures_brief(), None);
    }

    #[test]
    fn a_list_line_for_an_intent_not_held_leads_with_what_counts_against_it() {
        let count = |name: &str, value| Measure {
            name: name.into(),
            value: MeasureValue::Count(value),
        };
        let finding = |kind: &str| FindingView {
            kind: kind.into(),
            value: None,
            path: Some("src/main.rs".into()),
            line: None,
            detail: None,
        };
        let measures = vec![
            count("instrumented functions", 0),
            count("panicking macros in production", 1),
            count("print macros", 2),
            count("structured emissions", 0),
            count("undocumented public items", 3),
        ];
        // A measure named for the kind of a finding, then one whose count is
        // the number of findings that are only places.
        let failed = ObservationView {
            outcome: Some(Outcome::NotBorneOut),
            measures: measures.clone(),
            findings: vec![
                finding("print macro"),
                finding("print macro"),
                finding("location"),
                finding("location"),
                finding("location"),
            ],
            ..observation()
        };
        assert_eq!(
            failed.measures_brief().unwrap(),
            "print macros: 2, undocumented public items: 3, instrumented functions: 0 and 2 more"
        );
        // A count that is not the number of places does not lead.
        let other = ObservationView {
            findings: vec![finding("location"); 4],
            ..failed.clone()
        };
        assert_eq!(
            other.measures_brief().unwrap(),
            "instrumented functions: 0, panicking macros in production: 1, print macros: 2 and 2 more"
        );
        // A held observation keeps its order, whatever it points at.
        let held = ObservationView {
            outcome: Some(Outcome::BorneOut),
            ..failed
        };
        assert_eq!(
            held.measures_brief().unwrap(),
            "instrumented functions: 0, panicking macros in production: 1, print macros: 2 and 2 more"
        );
    }

    #[test]
    fn a_finding_names_its_place_as_path_and_line() {
        let finding = FindingView {
            kind: "test fake".into(),
            value: Some("FixedClock".into()),
            path: Some("tests/common/mod.rs".into()),
            line: Some(23),
            detail: None,
        };
        assert_eq!(finding.place().unwrap(), "tests/common/mod.rs:23");
        assert_eq!(finding.words(), "test fake: FixedClock, in tests/common/mod.rs:23");
        let bare = FindingView {
            value: None,
            path: None,
            detail: Some("in test scope".into()),
            ..finding.clone()
        };
        assert_eq!(bare.words(), "test fake (in test scope)");
        assert_eq!(
            FindingView {
                line: None,
                ..finding
            }
            .place()
            .unwrap(),
            "tests/common/mod.rs"
        );
    }

    #[test]
    fn finding_names_sort_by_number() {
        assert!(natural_key("f.2") < natural_key("f.10"));
    }
}
