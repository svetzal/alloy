//! Decisions a person makes on a page, compiled into staged adds and removes.
//!
//! A command is checked against the model that already includes the draft, so
//! commands compose: the second edit sees the first. A command that fails
//! stages nothing and says why in plain words.
//!
//! Direction rule: knowledge never points at intent. Every link between an
//! intent and a claim is a statement about the intent. No command here writes
//! a statement about a claim whose value is an intent.
//!
//! Where an edit is kept is not decided here. A command about the open
//! codebase mints names that are local to it, and the store sends everything
//! said about such a name to the repository's own records.
use super::{
    ClaimKind, Decision, DomainModel, Measure, MeasureValue, Method, Outcome, StandingKind, Status,
    T,
    new_intent::{self, EvidenceInput, NewIntent},
};
use crate::{
    Revision,
    edit::Draft,
    env::IdSource,
    error::Error,
    projection,
    statement::Statement,
    vocab::{self, Kind},
};
use chrono::{DateTime, SecondsFormat, Utc};
use oxigraph::model::{Literal, NamedNode, Term, vocab::xsd};
use std::collections::BTreeMap;

/// One place an observation points at, as it was given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindingInput {
    /// What sort of thing, in plain words.
    pub kind: String,
    /// What was seen.
    pub value: Option<String>,
    /// The file it is about, relative to the root of the codebase.
    pub path: Option<String>,
    /// The line in the file.
    pub line: Option<u64>,
    /// Anything else.
    pub detail: Option<String>,
}

/// Everything recorded about one observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ObservationRecord {
    pub iri: NamedNode,
    pub of: NamedNode,
    pub codebase: NamedNode,
    pub revision: Option<Revision>,
    pub fingerprint: Option<String>,
    pub atlas_revision: Option<Revision>,
    pub atlas_fingerprint: Option<String>,
    /// What the intent asked of the codebase when it was looked at. `None`
    /// when what is loaded now is no evidence of what the look read.
    pub intent_fingerprint: Option<String>,
    pub answers: Option<NamedNode>,
    pub required: Option<bool>,
    pub outcome: Outcome,
    /// True when an observation this one replaces found the intent held. Set
    /// by [`Recorder::record`].
    pub held_before: bool,
    pub by: String,
    pub by_tool: bool,
    pub method: Method,
    pub at: DateTime<Utc>,
    pub note: Option<String>,
    pub measures: Vec<Measure>,
    pub findings: Vec<FindingInput>,
}

fn integer(value: u64) -> Term {
    Literal::new_typed_literal(value.to_string(), vocab::xsd("integer")).into()
}

/// The agent node for whoever looked. A tool keeps its name without its
/// version, so every run of one tool is by the same agent.
pub(crate) fn observer(name: &str, tool: bool) -> NamedNode {
    let stable = if tool {
        name.split_whitespace().next().unwrap_or(name)
    } else {
        name
    };
    vocab::agent(stable)
}

impl ObservationRecord {
    /// The statements that record the observation, its measures, its findings
    /// and who made it. A measure or a finding is named after its observation
    /// and its place in the list, so the same run always gives the same
    /// names.
    pub(crate) fn statements(&self) -> Vec<Statement> {
        let mut out = vec![];
        let mut say = |subject: &NamedNode, predicate: &NamedNode, object: Term| {
            out.push(Statement {
                subject: subject.clone(),
                predicate: predicate.clone(),
                object,
            });
        };
        let iri = &self.iri;
        let optional = |text: &Option<String>| {
            text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(text_literal)
        };
        say(iri, &T.rdf_type, T.observation.clone().into());
        say(iri, &T.of, self.of.clone().into());
        say(iri, &T.in_codebase, self.codebase.clone().into());
        // A fingerprint is kept only with a "next after" pointer. It is what
        // lets the pointer be settled once the commit exists.
        for (revision, fingerprint, atlas, property) in [
            (&self.revision, &self.fingerprint, false, &T.tree_fingerprint),
            (&self.atlas_revision, &self.atlas_fingerprint, true, &T.atlas_tree_fingerprint),
        ] {
            let Some(revision) = revision else { continue };
            say(iri, &vocab::revision_property(revision, atlas), text_literal(revision.commit()));
            if let (false, Some(fingerprint)) = (revision.is_clean(), fingerprint) {
                say(iri, property, text_literal(fingerprint));
            }
        }
        if let Some(fingerprint) = &self.intent_fingerprint {
            say(iri, &T.intent_fingerprint, text_literal(fingerprint));
        }
        if let Some(evidence) = &self.answers {
            say(iri, &T.answers, evidence.clone().into());
        }
        if let Some(required) = self.required {
            say(iri, &T.required, Literal::from(required).into());
        }
        say(iri, &T.found, self.outcome.node().into());
        if self.held_before {
            say(iri, &T.held_before, Literal::from(true).into());
        }
        let agent = observer(&self.by, self.by_tool);
        say(iri, &T.observed_by, agent.clone().into());
        let class = if self.by_tool {
            &T.software_agent
        } else {
            &T.agent
        };
        say(&agent, &T.rdf_type, class.clone().into());
        say(&agent, &T.label, text_literal(self.by.trim()));
        say(iri, &T.method, self.method.node().into());
        say(
            iri,
            &T.observed_at,
            Literal::new_typed_literal(
                self.at.to_rfc3339_opts(SecondsFormat::Secs, true),
                vocab::xsd("dateTime"),
            )
            .into(),
        );
        if let Some(note) = optional(&self.note) {
            say(iri, &T.note, note);
        }
        let name = vocab::key(iri, Kind::Observation).unwrap_or_default();
        for (index, measure) in self.measures.iter().enumerate() {
            let node = vocab::instance(Kind::Measure, &[&name, &(index + 1).to_string()]);
            say(iri, &T.has_measure, node.clone().into());
            say(&node, &T.rdf_type, T.measure.clone().into());
            say(&node, &T.measure_name, text_literal(measure.name.trim()));
            let value = match &measure.value {
                MeasureValue::Count(count) => integer(*count),
                MeasureValue::Flag(flag) => Literal::from(*flag).into(),
                MeasureValue::Number(number) => {
                    Literal::new_typed_literal(number, vocab::xsd("double")).into()
                }
            };
            say(&node, &T.value, value);
        }
        for (index, finding) in self.findings.iter().enumerate() {
            let node = vocab::instance(Kind::Finding, &[&name, &(index + 1).to_string()]);
            say(iri, &T.has_finding, node.clone().into());
            say(&node, &T.rdf_type, T.finding.clone().into());
            say(&node, &T.finding_kind, text_literal(finding.kind.trim()));
            if let Some(value) = optional(&finding.value) {
                say(&node, &T.value, value);
            }
            if let Some(path) = optional(&finding.path) {
                say(&node, &T.finding_path, path);
                if let Some(line) = finding.line {
                    say(&node, &T.finding_line, integer(line));
                }
            }
            if let Some(detail) = optional(&finding.detail) {
                say(&node, &T.finding_detail, detail);
            }
        }
        out
    }
}

/// The identifier of the observation of an intent in a codebase. A codebase
/// keeps one observation of each intent, so it is named for the two and
/// nothing else, and a later observation takes the same name. A codebase's own
/// intent is observed as the intent it specializes.
pub(crate) fn observation_name(
    model: &DomainModel,
    codebase: &NamedNode,
    intent: &NamedNode,
) -> NamedNode {
    let owner = vocab::key(codebase, Kind::Codebase).unwrap_or_default();
    let subject = model.standing_subject(intent);
    let key = vocab::key(&subject, Kind::Intent).unwrap_or_else(|| subject.as_str().to_owned());
    vocab::instance(Kind::Observation, &[&owner, &key])
}

/// Stage the removal of everything said about a resource.
fn erase(model: &DomainModel, subject: &NamedNode, draft: &mut Draft) {
    for fact in model.facts(subject) {
        draft.stage_remove(Statement {
            subject: subject.clone(),
            predicate: fact.predicate.clone(),
            object: fact.object.clone(),
        });
    }
}

/// Stage the removal of an observation with its measures and findings, so
/// that nothing of it is left. An adoption that was read from it is then read
/// from the observation that takes its place, or from nothing when none does.
fn remove_observation(
    model: &DomainModel,
    observation: &NamedNode,
    replacement: Option<&NamedNode>,
    draft: &mut Draft,
) {
    for has in [&T.has_measure, &T.has_finding] {
        for part in model.nodes(observation, has) {
            erase(model, part, draft);
        }
    }
    erase(model, observation, draft);
    if replacement == Some(observation) {
        return;
    }
    for reader in model.pointing(observation, &T.derived_from) {
        let read_from = |from: &NamedNode| Statement {
            subject: reader.clone(),
            predicate: T.derived_from.clone(),
            object: from.clone().into(),
        };
        draft.stage_remove(read_from(observation));
        if let Some(replacement) = replacement {
            draft.stage_add(read_from(replacement));
        }
    }
}

/// Records observations of the open codebase so that each intent keeps one:
/// the latest. Git is the history of the file they are written to.
pub(crate) struct Recorder<'a> {
    model: &'a DomainModel,
    /// The observations already there, by intent and newest first, less the
    /// ones this recorder has replaced.
    standing: BTreeMap<NamedNode, Vec<NamedNode>>,
}

impl<'a> Recorder<'a> {
    pub(crate) fn new(model: &'a DomainModel) -> Self {
        Self {
            model,
            standing: model.observed(),
        }
    }

    /// Stage an observation in place of every observation of the same intent
    /// that is already there. The new one keeps one thing of those it
    /// replaces: whether any of them found the intent held. It keeps that
    /// only of one that looked at the intent as it is asked now. When the
    /// intent has changed since, a look that finds it not held has not found
    /// drift: the code did not move away, the target moved. Returns true when
    /// it replaced one.
    pub(crate) fn record(&mut self, mut record: ObservationRecord, draft: &mut Draft) -> bool {
        let subject = self.model.standing_subject(&record.of);
        let mut replaced = self.standing.remove(&subject).unwrap_or_default();
        // Whatever else already has the name goes too, so the new statements
        // never join old ones.
        if self.model.is_observation(&record.iri) && !replaced.contains(&record.iri) {
            replaced.push(record.iri.clone());
        }
        // An observation that finds the intent held says as much itself.
        let asked = record.intent_fingerprint.as_deref();
        record.held_before = record.outcome != Outcome::BorneOut
            && replaced.iter().any(|earlier| self.model.held_as_asked(earlier, asked));
        for earlier in &replaced {
            remove_observation(self.model, earlier, Some(&record.iri), draft);
        }
        for statement in record.statements() {
            draft.stage_add(statement);
        }
        !replaced.is_empty()
    }

    /// Stage the removal of every observation, of an intent not recorded
    /// here, that is not the latest of its intent. This reduces a file that
    /// was written before a new observation replaced the earlier one. Returns
    /// how many were removed.
    pub(crate) fn finish(self, draft: &mut Draft) -> usize {
        let mut removed = 0;
        for observations in self.standing.values() {
            let Some((latest, earlier)) = observations.split_first() else {
                continue;
            };
            let asked = self.model.literal(latest, &T.intent_fingerprint).map(|(asked, _)| asked);
            if !self.model.has_held(latest)
                && earlier.iter().any(|e| self.model.held_as_asked(e, asked))
            {
                draft.stage_add(Statement {
                    subject: latest.clone(),
                    predicate: T.held_before.clone(),
                    object: Literal::from(true).into(),
                });
            }
            for observation in earlier {
                remove_observation(self.model, observation, Some(latest), draft);
                removed += 1;
            }
        }
        removed
    }
}

/// A text field of an intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentField {
    /// The title.
    Title,
    /// What we do.
    Strategy,
    /// What it gives us.
    Capability,
}

/// What supports or contests a claim, as the person gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackingInput {
    /// Another claim.
    Claim(NamedNode),
    /// A note about a source.
    Note(String),
}

/// Whether a backing speaks for a claim or against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stance {
    /// It gives a reason to hold the claim.
    Supports,
    /// It gives a reason to doubt the claim.
    Contests,
}

/// One decision.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Start a new intent of the catalogue, with everything a sound record
    /// has.
    CreateIntent(Box<NewIntent>),
    /// Change a text field of an intent. Empty text clears the strategy or
    /// the capability. A title cannot be cleared.
    SetIntentText {
        /// The intent.
        intent: NamedNode,
        /// Which field.
        field: IntentField,
        /// The new text.
        text: String,
    },
    /// Give an intent a new reason.
    AddReason {
        /// The intent.
        intent: NamedNode,
        /// The statement of the new claim.
        text: String,
        /// Its kind. A cost is recorded with [`Command::RecordCost`].
        kind: ClaimKind,
    },
    /// Rest an intent on a claim that already exists.
    LinkReason {
        /// The intent.
        intent: NamedNode,
        /// The claim.
        claim: NamedNode,
    },
    /// Stop resting an intent on a claim. The claim stays.
    RemoveReason {
        /// The intent.
        intent: NamedNode,
        /// The claim.
        claim: NamedNode,
    },
    /// Record a new cost an intent accepts.
    RecordCost {
        /// The intent.
        intent: NamedNode,
        /// The statement of the cost.
        text: String,
    },
    /// Accept a cost that already exists.
    AcceptCost {
        /// The intent.
        intent: NamedNode,
        /// The cost.
        claim: NamedNode,
    },
    /// Stop accepting a cost. The claim stays.
    StopAccepting {
        /// The intent.
        intent: NamedNode,
        /// The cost.
        claim: NamedNode,
    },
    /// Ask for a piece of evidence.
    AddEvidence {
        /// The intent.
        intent: NamedNode,
        /// The evidence.
        input: EvidenceInput,
    },
    /// Change a piece of evidence.
    EditEvidence {
        /// The evidence requirement.
        evidence: NamedNode,
        /// What it is to say.
        input: EvidenceInput,
    },
    /// Stop asking for a piece of evidence.
    RemoveEvidence {
        /// The intent.
        intent: NamedNode,
        /// The evidence requirement.
        evidence: NamedNode,
    },
    /// Say which more general intent this one specializes. `None` says it
    /// specializes nothing.
    SetSpecializes {
        /// The intent.
        intent: NamedNode,
        /// The more general intent.
        parent: Option<NamedNode>,
    },
    /// Mark two intents as related.
    MarkRelated {
        /// One intent.
        intent: NamedNode,
        /// The other.
        other: NamedNode,
    },
    /// Undo [`Command::MarkRelated`], whichever of the two says it.
    UnmarkRelated {
        /// One intent.
        intent: NamedNode,
        /// The other.
        other: NamedNode,
    },
    /// Undo [`Command::ReplaceIntent`]. Both intents stay.
    UndoReplacement {
        /// The intent that was replaced.
        old: NamedNode,
        /// The intent that replaced it.
        new: NamedNode,
    },
    /// Replace an intent with another.
    ReplaceIntent {
        /// The intent that is replaced.
        old: NamedNode,
        /// The intent that replaces it.
        new: NamedNode,
    },
    /// Start a new claim that no intent uses yet.
    CreateClaim {
        /// Its statement.
        text: String,
        /// Its kind.
        kind: ClaimKind,
    },
    /// Reword a claim.
    SetClaimText {
        /// The claim.
        claim: NamedNode,
        /// The new statement.
        text: String,
    },
    /// Change the kind of a claim.
    SetClaimKind {
        /// The claim.
        claim: NamedNode,
        /// The new kind.
        kind: ClaimKind,
    },
    /// Record support or a contest for a claim.
    Back {
        /// The claim.
        claim: NamedNode,
        /// For or against.
        stance: Stance,
        /// What supports or contests it.
        by: BackingInput,
    },
    /// Mark a threat as a case of a broader threat: one way the broader
    /// threat comes about. A threat can be a case of several. It is
    /// knowledge about the threat. It says nothing about an intent.
    MarkCaseOf {
        /// The narrower threat, which is what the statement is about.
        threat: NamedNode,
        /// The broader threat.
        broader: NamedNode,
    },
    /// Undo [`Command::MarkCaseOf`]. Both threats stay.
    UnmarkCaseOf {
        /// The narrower threat.
        threat: NamedNode,
        /// The broader threat.
        broader: NamedNode,
    },
    /// Mark two claims as the same idea, keeping both.
    MarkSameIdea {
        /// One claim.
        claim: NamedNode,
        /// The other.
        other: NamedNode,
    },
    /// Merge one claim into another. Every intent that rests on or accepts
    /// the first then rests on or accepts the second, and the first is gone.
    /// Merging two claims of the same kind says that their texts, as they
    /// stand, say the same thing: an intent checked on the first is not
    /// changed by it.
    MergeClaims {
        /// The claim that goes away.
        from: NamedNode,
        /// The claim that stays.
        into: NamedNode,
    },
    /// Set the status and the confidence of an intent. `None` clears the
    /// value.
    SetStatus {
        /// The intent.
        intent: NamedNode,
        /// Where it is in its life.
        status: Option<Status>,
        /// Confidence from 0 to 1.
        confidence: Option<f64>,
    },
    /// Record what the open codebase decided about an intent: adopt it,
    /// decide against it, or put it off. The first decision creates the
    /// codebase's own intent, which specializes the shared one. Deciding
    /// against it or putting it off needs a reason, which becomes an
    /// expectation the codebase's intent rests on: what is expected here that
    /// makes the shared intent not apply, or not yet.
    TakeStance {
        /// The shared intent, or the codebase's own.
        intent: NamedNode,
        /// The decision.
        stance: Decision,
        /// Why.
        reason: Option<String>,
        /// Who decided.
        by: String,
        /// When.
        at: DateTime<Utc>,
    },
    /// Set how the open codebase does it, when that differs from the shared
    /// strategy. Empty text clears it.
    SetLocalStrategy {
        /// The shared intent, or the codebase's own.
        intent: NamedNode,
        /// The strategy.
        text: String,
    },
    /// Give the open codebase's own reason for an intent.
    AddLocalReason {
        /// The shared intent, or the codebase's own.
        intent: NamedNode,
        /// What the reason says.
        text: String,
        /// Its kind.
        kind: ClaimKind,
    },
    /// Say which paths in the open codebase an intent applies to. No paths
    /// says it applies to all of it.
    SetLocalScope {
        /// The shared intent, or the codebase's own.
        intent: NamedNode,
        /// The paths, from the root of the codebase.
        paths: Vec<String>,
    },
    /// Record a cost the open codebase accepts for an intent.
    RecordLocalCost {
        /// The shared intent, or the codebase's own.
        intent: NamedNode,
        /// What the cost is.
        text: String,
    },
    /// Record what a person found when they looked at the open codebase. It
    /// replaces the observation of the intent that is already there.
    RecordObservation {
        /// The intent that was looked at.
        intent: NamedNode,
        /// What was found.
        outcome: Outcome,
        /// What the person wrote.
        note: Option<String>,
        /// What the person counted.
        measures: Vec<Measure>,
        /// The places the person points at.
        findings: Vec<FindingInput>,
        /// Who looked.
        by: String,
        /// When.
        at: DateTime<Utc>,
    },
    /// Say what the open codebase is called and what it is. An empty
    /// description clears it.
    DescribeCodebase {
        /// Its name.
        title: String,
        /// What it is.
        description: String,
    },
    /// Remove an observation with its measures and findings.
    RemoveObservation {
        /// The observation.
        observation: NamedNode,
    },
}

fn refuse<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error::Command(message.into()))
}

fn text_literal(value: &str) -> Term {
    Literal::new_simple_literal(value).into()
}

/// The space before and after the words of a text.
fn around(text: &str) -> (&str, &str) {
    let words = text.trim();
    match text.split_once(words) {
        Some((before, after)) if !words.is_empty() => (before, after),
        _ => ("", ""),
    }
}

/// A new text in the place of an old one, with the space that the old one has
/// around its words. A text over several lines often ends in a line break,
/// which is a matter of layout and not of what is said.
fn in_place_of(old: &Term, new: Term) -> Term {
    match (old, &new) {
        (Term::Literal(old), Term::Literal(text))
            if [old, text].iter().all(|one| one.datatype() == xsd::STRING) =>
        {
            let (before, after) = around(old.value());
            text_literal(&[before, text.value(), after].concat())
        }
        _ => new,
    }
}

fn required_text(text: &str, what: &str) -> Result<String, Error> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        refuse(format!("{what} cannot be empty."))
    } else {
        Ok(trimmed.to_owned())
    }
}

fn check_confidence(confidence: Option<f64>) -> Result<(), Error> {
    if confidence.is_some_and(|value| !(0.0..=1.0).contains(&value)) {
        return refuse("Confidence is a number from 0 to 1.");
    }
    Ok(())
}

const NO_CODEBASE: &str = "No repository is open, so there is nowhere to record this.";

struct Stager<'a> {
    model: &'a DomainModel,
    ids: &'a dyn IdSource,
    draft: Draft,
    /// The codebase's own intent this command created, which the model does
    /// not know yet.
    fresh_local: Option<NamedNode>,
}

impl Stager<'_> {
    fn add(&mut self, subject: &NamedNode, predicate: &NamedNode, object: impl Into<Term>) {
        self.draft.stage_add(Statement {
            subject: subject.clone(),
            predicate: predicate.clone(),
            object: object.into(),
        });
    }

    fn remove(&mut self, subject: &NamedNode, predicate: &NamedNode, object: impl Into<Term>) {
        self.draft.stage_remove(Statement {
            subject: subject.clone(),
            predicate: predicate.clone(),
            object: object.into(),
        });
    }

    /// Remove every value of a property, then add the new one when given.
    fn set(&mut self, subject: &NamedNode, predicate: &NamedNode, value: Option<Term>) {
        let current: Vec<Term> =
            self.model.objects(subject, predicate).map(|fact| fact.object.clone()).collect();
        let value = value.map(|new| match current.as_slice() {
            [old] => in_place_of(old, new),
            _ => new,
        });
        if let Some(value) = &value
            && current.len() == 1
            && current[0] == *value
        {
            return;
        }
        for old in current {
            self.remove(subject, predicate, old);
        }
        if let Some(value) = value {
            self.add(subject, predicate, value);
        }
    }

    /// Remove everything said about a resource.
    fn erase(&mut self, subject: &NamedNode) {
        erase(self.model, subject, &mut self.draft);
    }

    fn mint(&self, kind: Kind) -> NamedNode {
        vocab::instance(kind, &[&self.ids.next_id().to_string()])
    }

    /// A name for a part of an intent. A part of a codebase's own intent is
    /// local to the codebase too, so it is kept with the intent.
    fn mint_for(&self, kind: Kind, intent: &NamedNode) -> NamedNode {
        let local = self.fresh_local.as_ref() == Some(intent) || self.model.is_local(intent);
        match self.model.codebase_iri() {
            Some(codebase) if local => {
                vocab::local(kind, codebase, &[&self.ids.next_id().to_string()])
            }
            _ => self.mint(kind),
        }
    }

    /// The key of the record that holds an intent. `None` when the intent is
    /// the codebase's own.
    fn record_key(&self, intent: &NamedNode) -> Option<String> {
        let local = self.fresh_local.as_ref() == Some(intent) || self.model.is_local(intent);
        vocab::key(intent, Kind::Intent).filter(|_| !local)
    }

    /// The name of a new piece of evidence: the next number after those its
    /// record has, and after any that this change took out.
    fn name_evidence(&self, intent: &NamedNode) -> NamedNode {
        let Some(key) = self.record_key(intent) else {
            return self.mint_for(Kind::Evidence, intent);
        };
        let last = self
            .model
            .nodes(intent, &T.requires_evidence)
            .chain(self.draft.removes().iter().map(|statement| &statement.subject))
            .filter_map(|evidence| projection::evidence_number(&key, evidence))
            .max()
            .unwrap_or_default();
        vocab::instance(Kind::Evidence, &[&key, &(last + 1).to_string()])
    }

    fn add_evidence(
        &mut self,
        intent: &NamedNode,
        evidence: &NamedNode,
        input: &EvidenceInput,
    ) -> Result<(), Error> {
        let kind = required_text(&input.kind, "The kind of the evidence")?;
        let description = required_text(&input.description, "The description of the evidence")?;
        self.add(evidence, &T.rdf_type, T.evidence.clone());
        self.add(evidence, &T.evidence_type, text_literal(&kind));
        self.add(evidence, &T.evidence_description, text_literal(&description));
        if let Some(required) = input.required {
            self.add(evidence, &T.evidence_required, Literal::from(required));
        }
        self.add(intent, &T.requires_evidence, evidence.clone());
        Ok(())
    }

    fn create_intent(&mut self, new: &NewIntent) -> Result<NamedNode, Error> {
        let title = required_text(&new.title, "A title")?;
        let intent = self.model.check_new_key(&new.key)?;
        let id = required_text(&new.id, "The id")?;
        let category = required_text(&new.category, "The category")?;
        let strategy = required_text(&new.strategy, "What we do")?;
        let capability = required_text(&new.capability, "What it gives us")?;
        check_confidence(new.confidence)?;

        self.add(&intent, &T.rdf_type, T.intent.clone());
        self.add(&intent, &T.title, text_literal(&title));
        self.add(&intent, &T.identifier, text_literal(&id));
        self.add(&intent, &T.status, text_literal(new.status.word()));
        if let Some(confidence) = new.confidence {
            self.add(&intent, &T.confidence, Literal::from(confidence));
        }
        self.add(&intent, &T.strategy, text_literal(&strategy));
        let concept = vocab::mint(Kind::Concept, &["category", &category]).map_err(|_| {
            Error::Command(format!(
                "'{category}' cannot be a category. Use letters, digits, '-' and '_'."
            ))
        })?;
        if self.model.facts(&concept).is_empty() {
            self.add(&concept, &T.rdf_type, vocab::skos("Concept"));
            self.add(&concept, &T.pref_label, text_literal(&category));
        }
        self.add(&intent, &T.category, concept);
        self.add_capability(&intent, text_literal(&capability));
        for (kind, text, link, what) in [
            (ClaimKind::Threat, &new.threat, &T.rests_on, "What goes wrong otherwise"),
            (
                ClaimKind::Expectation,
                &new.expectation,
                &T.rests_on,
                "What we expect to be true",
            ),
            (ClaimKind::Cost, &new.tradeoff, &T.accepts, "What it costs"),
        ] {
            let text = required_text(text, what)?;
            let claim = new_intent::claim_of(&new.key, kind);
            self.state_claim(&claim, &text, kind);
            self.add(&intent, link, claim);
        }
        let evidence = vocab::instance(Kind::Evidence, &[&new.key, "1"]);
        self.add_evidence(&intent, &evidence, &new.evidence)?;
        Ok(intent)
    }

    fn add_capability(&mut self, intent: &NamedNode, description: Term) {
        let capability = match self.record_key(intent) {
            Some(key) => vocab::instance(Kind::Capability, &[&key]),
            None => self.mint_for(Kind::Capability, intent),
        };
        self.add(&capability, &T.rdf_type, T.capability.clone());
        self.add(&capability, &T.description, description);
        self.add(intent, &T.pursues, capability);
    }

    fn codebase(&self) -> Result<NamedNode, Error> {
        self.model
            .codebase_iri()
            .cloned()
            .ok_or_else(|| Error::Command(NO_CODEBASE.into()))
    }

    /// The open codebase's own intent for an intent, when it has one.
    fn local(&self, intent: &NamedNode) -> Result<NamedNode, Error> {
        self.codebase()?;
        let title = self.intent(intent)?;
        self.model.local_intent(intent).ok_or_else(|| {
            Error::Command(format!(
                "Nothing is decided about '{title}' in this codebase yet. Adopt it here first."
            ))
        })
    }

    /// The open codebase's own intent for an intent, created when there is
    /// none. It says only what differs: that it applies here and what it
    /// specializes.
    fn ensure_local(&mut self, intent: &NamedNode) -> Result<NamedNode, Error> {
        let codebase = self.codebase()?;
        self.intent(intent)?;
        if let Some(local) = self.model.local_intent(intent) {
            return Ok(local);
        }
        let key =
            vocab::key(intent, Kind::Intent).unwrap_or_else(|| self.ids.next_id().to_string());
        let local = vocab::local(Kind::Intent, &codebase, &[&key]);
        self.add(&local, &T.rdf_type, T.intent.clone());
        self.add(&local, &T.applies_in, codebase);
        self.add(&local, &T.specializes, intent.clone());
        self.fresh_local = Some(local.clone());
        Ok(local)
    }

    fn take_stance(
        &mut self,
        intent: &NamedNode,
        stance: Decision,
        reason: Option<&str>,
        by: &str,
        at: &DateTime<Utc>,
    ) -> Result<NamedNode, Error> {
        let title = self.intent(intent)?;
        if by.trim().is_empty() {
            return refuse("A decision needs the name of who made it.");
        }
        // An intent found held here with no decision recorded counts as
        // adopted. Recording that says which observation it was read from.
        let inferred_from = self
            .model
            .standing(intent)
            .filter(|standing| {
                stance == Decision::Adopted && standing.kind == StandingKind::HeldUnrecorded
            })
            .and_then(|standing| standing.observation.map(|observation| observation.iri));
        let local = self.ensure_local(intent)?;
        let reason = reason.map(str::trim).filter(|reason| !reason.is_empty());
        let current = self.model.nodes(&local, &T.stance).find_map(Decision::from_node);
        if current == Some(stance) && reason.is_none() {
            return refuse(format!(
                "'{title}' is already recorded as {} in this codebase.",
                stance.words().to_lowercase()
            ));
        }
        if stance != Decision::Adopted && reason.is_none() {
            return refuse(
                "Say why. A decision against an intent, or to put it off, needs a reason.",
            );
        }
        self.set(&local, &T.stance, Some(stance.node().into()));
        self.set(&local, &T.derived_from, inferred_from.map(Term::from));
        let agent = observer(by, false);
        self.set(&local, &T.attributed_to, Some(agent.clone().into()));
        self.set(
            &local,
            &T.decided_on,
            Some(
                Literal::new_typed_literal(at.format("%Y-%m-%d").to_string(), vocab::xsd("date"))
                    .into(),
            ),
        );
        if self.model.facts(&agent).is_empty() {
            self.add(&agent, &T.rdf_type, T.agent.clone());
            self.add(&agent, &T.label, text_literal(by.trim()));
        }
        if let Some(reason) = reason {
            let claim = self.new_claim(reason, ClaimKind::Expectation, Some(&local))?;
            self.add(&local, &T.rests_on, claim);
        }
        Ok(local)
    }

    fn record_observation(
        &mut self,
        intent: &NamedNode,
        record: ObservationRecord,
    ) -> Result<NamedNode, Error> {
        self.intent(intent)?;
        if record.by.trim().is_empty() {
            return refuse("An observation needs the name of who looked.");
        }
        if record.measures.iter().any(|measure| measure.name.trim().is_empty()) {
            return refuse("Each count needs a few words that say what was counted.");
        }
        if record.findings.iter().any(|finding| finding.kind.trim().is_empty()) {
            return refuse("Each finding needs a few words that say what kind of thing was seen.");
        }
        let iri = record.iri.clone();
        let mut recorder = Recorder::new(self.model);
        recorder.record(record, &mut self.draft);
        recorder.finish(&mut self.draft);
        Ok(iri)
    }

    fn remove_observation(&mut self, observation: &NamedNode) -> Result<(), Error> {
        if !self.model.is_observation(observation) {
            return refuse("That is not an observation.");
        }
        remove_observation(self.model, observation, None, &mut self.draft);
        Ok(())
    }

    fn intent(&self, iri: &NamedNode) -> Result<String, Error> {
        if self.model.is_intent(iri) {
            Ok(self.model.title(iri))
        } else {
            refuse("That is not an intent.")
        }
    }

    fn claim(&self, iri: &NamedNode) -> Result<(ClaimKind, String), Error> {
        match self.model.claim_kind(iri) {
            Some(kind) => Ok((kind, self.model.claim_text(iri))),
            None => refuse("That is not a claim."),
        }
    }

    fn linked(&self, subject: &NamedNode, predicate: &NamedNode, object: &NamedNode) -> bool {
        self.model.nodes(subject, predicate).any(|node| node == object)
    }

    /// A new claim. `home` is the intent it is first recorded for, which
    /// decides whether the claim is local to the codebase.
    fn new_claim(
        &mut self,
        text: &str,
        kind: ClaimKind,
        home: Option<&NamedNode>,
    ) -> Result<NamedNode, Error> {
        let text = required_text(text, "The text of a claim")?;
        let claim = match home {
            None => self.mint(Kind::Claim),
            Some(home) => match self.record_key(home) {
                None => self.mint_for(Kind::Claim, home),
                // A record has one field for each kind of claim.
                Some(key) => {
                    let claim = new_intent::claim_of(&key, kind);
                    if self.model.claim_kind(&claim).is_some() {
                        return refuse(format!(
                            "'{}' has {} already, and a record of the catalogue holds one. Change the text of that one.",
                            self.model.title(home),
                            kind.noun()
                        ));
                    }
                    claim
                }
            },
        };
        self.state_claim(&claim, &text, kind);
        Ok(claim)
    }

    fn state_claim(&mut self, claim: &NamedNode, text: &str, kind: ClaimKind) {
        self.add(claim, &T.rdf_type, kind.class());
        self.add(claim, &T.statement, text_literal(text));
    }

    fn set_intent_text(
        &mut self,
        intent: &NamedNode,
        field: IntentField,
        text: &str,
    ) -> Result<(), Error> {
        self.intent(intent)?;
        let text = text.trim();
        let value = (!text.is_empty()).then(|| text_literal(text));
        match field {
            IntentField::Title => {
                let title = required_text(text, "A title")?;
                self.set(intent, &T.title, Some(text_literal(&title)));
            }
            IntentField::Strategy => self.set(intent, &T.strategy, value),
            IntentField::Capability => {
                let existing = self.model.nodes(intent, &T.pursues).next().cloned();
                match (existing, value) {
                    (Some(capability), Some(value)) => {
                        self.set(&capability, &T.description, Some(value));
                    }
                    (Some(capability), None) => {
                        self.remove(intent, &T.pursues, capability.clone());
                        self.erase(&capability);
                    }
                    (None, Some(value)) => {
                        self.add_capability(intent, value);
                    }
                    (None, None) => {}
                }
            }
        }
        Ok(())
    }

    fn set_specializes(
        &mut self,
        intent: &NamedNode,
        parent: Option<&NamedNode>,
    ) -> Result<(), Error> {
        let title = self.intent(intent)?;
        if let Some(parent) = parent {
            let parent_title = self.intent(parent)?;
            if parent == intent {
                return refuse("An intent cannot specialize itself.");
            }
            if self.linked(intent, &T.specializes, parent)
                && self.model.nodes(intent, &T.specializes).count() == 1
            {
                return refuse(format!("'{title}' already specializes '{parent_title}'."));
            }
            // Walk up from the parent. Meeting the intent would close a loop.
            let mut seen = vec![parent.clone()];
            let mut next = 0;
            while next < seen.len() {
                let above: Vec<NamedNode> =
                    self.model.nodes(&seen[next], &T.specializes).cloned().collect();
                for node in above {
                    if node == *intent {
                        return refuse(format!(
                            "'{parent_title}' already specializes '{title}', so this would go in a circle."
                        ));
                    }
                    if !seen.contains(&node) {
                        seen.push(node);
                    }
                }
                next += 1;
            }
        }
        self.set(intent, &T.specializes, parent.map(|parent| parent.clone().into()));
        Ok(())
    }

    fn set_claim_kind(&mut self, claim: &NamedNode, kind: ClaimKind) -> Result<(), Error> {
        let (current, text) = self.claim(claim)?;
        if current == kind {
            return refuse(format!("'{text}' is already {}.", kind.noun()));
        }
        if kind == ClaimKind::Cost && self.model.pointing(claim, &T.rests_on).next().is_some() {
            return refuse(
                "Intents rest on this as a reason. Remove it from them before making it a cost.",
            );
        }
        if current == ClaimKind::Cost && self.model.pointing(claim, &T.accepts).next().is_some() {
            return refuse(
                "Intents accept this as a cost. Stop accepting it there before changing its kind.",
            );
        }
        // Only a threat can be a case of a threat, whichever end it is at.
        if self.in_a_family(claim) {
            return refuse(
                "This is linked to a broader threat or to a case of it. Remove those links before changing its kind.",
            );
        }
        let stated: Vec<NamedNode> = self
            .model
            .nodes(claim, &T.rdf_type)
            .filter(|class| ClaimKind::from_class(class).is_some())
            .cloned()
            .collect();
        for class in stated {
            self.remove(claim, &T.rdf_type, class);
        }
        self.add(claim, &T.rdf_type, kind.class());
        Ok(())
    }

    fn back(&mut self, claim: &NamedNode, stance: Stance, by: &BackingInput) -> Result<(), Error> {
        self.claim(claim)?;
        let predicate = match stance {
            Stance::Supports => &T.supported_by,
            Stance::Contests => &T.contested_by,
        };
        match by {
            BackingInput::Note(note) => {
                let note = required_text(note, "The note")?;
                self.add(claim, predicate, text_literal(&note));
            }
            BackingInput::Claim(other) => {
                self.claim(other)?;
                if other == claim {
                    return refuse("A claim cannot support or contest itself.");
                }
                if self.linked(claim, predicate, other) {
                    return refuse("That is already recorded.");
                }
                self.add(claim, predicate, other.clone());
            }
        }
        Ok(())
    }

    /// True when the claim is a case of something or something is a case of
    /// it.
    fn in_a_family(&self, claim: &NamedNode) -> bool {
        self.model.nodes(claim, &T.case_of).next().is_some()
            || self.model.pointing(claim, &T.case_of).next().is_some()
    }

    fn mark_case_of(&mut self, threat: &NamedNode, broader: &NamedNode) -> Result<(), Error> {
        let (kind, text) = self.claim(threat)?;
        let (broader_kind, broader_text) = self.claim(broader)?;
        for (kind, text) in [(kind, &text), (broader_kind, &broader_text)] {
            if kind != ClaimKind::Threat {
                return refuse(format!(
                    "Only a threat can be a case of another threat. '{text}' is {}.",
                    kind.noun()
                ));
            }
        }
        if threat == broader {
            return refuse("A threat cannot be a case of itself.");
        }
        if self.linked(threat, &T.case_of, broader) {
            return refuse(format!("'{text}' is already a case of '{broader_text}'."));
        }
        if self.model.all_broader(broader).contains(threat) {
            return refuse(format!(
                "'{broader_text}' is already a case of '{text}', so this would go in a circle."
            ));
        }
        self.add(threat, &T.case_of, broader.clone());
        Ok(())
    }

    fn merge(&mut self, from: &NamedNode, into: &NamedNode) -> Result<(), Error> {
        let (from_kind, from_text) = self.claim(from)?;
        let (into_kind, into_text) = self.claim(into)?;
        if from == into {
            return refuse("A claim cannot be merged into itself.");
        }
        if (from_kind == ClaimKind::Cost) != (into_kind == ClaimKind::Cost) {
            return refuse("A cost can only be merged into another cost.");
        }
        if into_kind != ClaimKind::Threat && self.in_a_family(from) {
            return refuse(format!(
                "'{from_text}' is linked to a broader threat or to a case of it, and '{into_text}' is {}. Remove those links first.",
                into_kind.noun()
            ));
        }
        if self.model.merging_makes_a_circle(from, into) {
            return refuse(format!(
                "One of '{from_text}' and '{into_text}' is a case of the other by way of a third threat, so merging them would go in a circle."
            ));
        }
        // Everything that pointed at the first claim points at the second.
        for (subject, predicate) in self.model.incoming(from).to_vec() {
            self.remove(&subject, &predicate, from.clone());
            if subject != *into && subject != *from && !self.linked(&subject, &predicate, into) {
                self.add(&subject, &predicate, into.clone());
            }
        }
        // What the first claim said about itself moves across, apart from its
        // own text and kind.
        let facts: Vec<(NamedNode, Term)> = self
            .model
            .facts(from)
            .iter()
            .map(|fact| (fact.predicate.clone(), fact.object.clone()))
            .collect();
        for (predicate, object) in facts {
            let carries = [
                &T.supported_by,
                &T.contested_by,
                &T.case_of,
                &T.close_match,
                &T.replaces,
            ]
            .contains(&&predicate);
            let already = self.model.objects(into, &predicate).any(|fact| fact.object == object);
            let to_itself = [from, into].iter().any(|end| object == Term::from((*end).clone()));
            if carries && !to_itself && !already {
                self.add(into, &predicate, object.clone());
            }
            self.remove(from, &predicate, object);
        }
        self.add(into, &T.replaces, from.clone());
        // Two claims of one kind say the same thing when they are merged, in
        // the words they have now. Keep both texts, so that a check of an
        // intent on the first is known to be a check of what it asks on the
        // second, for as long as the second says this.
        if from_kind == into_kind {
            let text = |claim| self.model.objects(claim, &T.statement).next();
            if let (Some(old), Some(new)) = (text(from), text(into)) {
                let (old, new) = (old.object.clone(), new.object.clone());
                self.add(from, &T.wording_at_merge, old);
                self.add(from, &T.reworded_as, new);
            }
        }
        Ok(())
    }

    fn run(&mut self, command: &Command) -> Result<Option<NamedNode>, Error> {
        match command {
            Command::CreateIntent(new) => return self.create_intent(new).map(Some),
            Command::SetIntentText {
                intent,
                field,
                text,
            } => self.set_intent_text(intent, *field, text)?,
            Command::AddReason { intent, text, kind } => {
                self.intent(intent)?;
                if *kind == ClaimKind::Cost {
                    return refuse("A cost is not a reason. Record it as a cost instead.");
                }
                let claim = self.new_claim(text, *kind, Some(intent))?;
                self.add(intent, &T.rests_on, claim.clone());
                return Ok(Some(claim));
            }
            Command::LinkReason { intent, claim } => {
                let title = self.intent(intent)?;
                let (kind, text) = self.claim(claim)?;
                if kind == ClaimKind::Cost {
                    return refuse(format!(
                        "'{text}' is a cost, not a reason. Accept it as a cost instead."
                    ));
                }
                if self.linked(intent, &T.rests_on, claim) {
                    return refuse(format!("'{title}' already rests on that reason."));
                }
                self.add(intent, &T.rests_on, claim.clone());
            }
            Command::RemoveReason { intent, claim } => {
                let title = self.intent(intent)?;
                if !self.linked(intent, &T.rests_on, claim) {
                    return refuse(format!("'{title}' does not rest on that reason."));
                }
                self.remove(intent, &T.rests_on, claim.clone());
            }
            Command::RecordCost { intent, text } => {
                self.intent(intent)?;
                let claim = self.new_claim(text, ClaimKind::Cost, Some(intent))?;
                self.add(intent, &T.accepts, claim.clone());
                return Ok(Some(claim));
            }
            Command::AcceptCost { intent, claim } => {
                let title = self.intent(intent)?;
                let (kind, text) = self.claim(claim)?;
                if kind != ClaimKind::Cost {
                    return refuse(format!(
                        "Only a cost can be accepted. '{text}' is {}.",
                        kind.noun()
                    ));
                }
                if self.linked(intent, &T.accepts, claim) {
                    return refuse(format!("'{title}' already accepts that cost."));
                }
                self.add(intent, &T.accepts, claim.clone());
            }
            Command::StopAccepting { intent, claim } => {
                let title = self.intent(intent)?;
                if !self.linked(intent, &T.accepts, claim) {
                    return refuse(format!("'{title}' does not accept that cost."));
                }
                self.remove(intent, &T.accepts, claim.clone());
            }
            Command::AddEvidence { intent, input } => {
                self.intent(intent)?;
                let evidence = self.name_evidence(intent);
                self.add_evidence(intent, &evidence, input)?;
                return Ok(Some(evidence));
            }
            Command::EditEvidence { evidence, input } => {
                if !self.model.is_evidence(evidence) {
                    return refuse("That is not a piece of evidence.");
                }
                // A record that has no kind for it may go on without one.
                let kind = if input.kind.trim().is_empty()
                    && self.model.literal(evidence, &T.evidence_type).is_none()
                {
                    None
                } else {
                    Some(text_literal(&required_text(&input.kind, "The kind of the evidence")?))
                };
                let description =
                    required_text(&input.description, "The description of the evidence")?;
                self.set(evidence, &T.evidence_type, kind);
                self.set(evidence, &T.evidence_description, Some(text_literal(&description)));
                self.set(
                    evidence,
                    &T.evidence_required,
                    input.required.map(|required| Literal::from(required).into()),
                );
            }
            Command::RemoveEvidence { intent, evidence } => {
                let title = self.intent(intent)?;
                if !self.linked(intent, &T.requires_evidence, evidence) {
                    return refuse(format!("'{title}' does not ask for that evidence."));
                }
                self.remove(intent, &T.requires_evidence, evidence.clone());
                self.erase(evidence);
            }
            Command::SetSpecializes { intent, parent } => {
                self.set_specializes(intent, parent.as_ref())?;
            }
            Command::MarkRelated { intent, other } => {
                self.intent(intent)?;
                self.intent(other)?;
                if intent == other {
                    return refuse("An intent cannot be related to itself.");
                }
                if self.linked(intent, &T.related, other) || self.linked(other, &T.related, intent)
                {
                    return refuse("Those two are already marked as related.");
                }
                self.add(intent, &T.related, other.clone());
            }
            Command::UnmarkRelated { intent, other } => {
                self.intent(intent)?;
                self.intent(other)?;
                let ends = [(intent, other), (other, intent)];
                let said: Vec<_> =
                    ends.into_iter().filter(|(a, b)| self.linked(a, &T.related, b)).collect();
                if said.is_empty() {
                    return refuse("Those two are not marked as related.");
                }
                for (one, related) in said {
                    self.remove(one, &T.related, related.clone());
                }
            }
            Command::UndoReplacement { old, new } => {
                let old_title = self.intent(old)?;
                let new_title = self.intent(new)?;
                if !self.linked(new, &T.supersedes, old) {
                    return refuse(format!("'{new_title}' does not replace '{old_title}'."));
                }
                self.remove(new, &T.supersedes, old.clone());
            }
            Command::ReplaceIntent { old, new } => {
                let old_title = self.intent(old)?;
                let new_title = self.intent(new)?;
                if old == new {
                    return refuse("An intent cannot replace itself.");
                }
                if self.linked(new, &T.supersedes, old) {
                    return refuse(format!("'{new_title}' already replaces '{old_title}'."));
                }
                if self.linked(old, &T.supersedes, new) {
                    return refuse(format!(
                        "'{old_title}' already replaces '{new_title}', so this would go in a circle."
                    ));
                }
                self.add(new, &T.supersedes, old.clone());
            }
            Command::CreateClaim { text, kind } => {
                return self.new_claim(text, *kind, None).map(Some);
            }
            Command::SetClaimText { claim, text } => {
                self.claim(claim)?;
                let text = required_text(text, "The text of a claim")?;
                self.set(claim, &T.statement, Some(text_literal(&text)));
            }
            Command::SetClaimKind { claim, kind } => self.set_claim_kind(claim, *kind)?,
            Command::Back { claim, stance, by } => self.back(claim, *stance, by)?,
            Command::MarkCaseOf { threat, broader } => self.mark_case_of(threat, broader)?,
            Command::UnmarkCaseOf { threat, broader } => {
                let (_, text) = self.claim(threat)?;
                let (_, broader_text) = self.claim(broader)?;
                if !self.linked(threat, &T.case_of, broader) {
                    return refuse(format!("'{text}' is not a case of '{broader_text}'."));
                }
                self.remove(threat, &T.case_of, broader.clone());
            }
            Command::MarkSameIdea { claim, other } => {
                self.claim(claim)?;
                self.claim(other)?;
                if claim == other {
                    return refuse("A claim is already the same idea as itself.");
                }
                if self.linked(claim, &T.close_match, other)
                    || self.linked(other, &T.close_match, claim)
                {
                    return refuse("Those two are already marked as the same idea.");
                }
                self.add(claim, &T.close_match, other.clone());
            }
            Command::MergeClaims { from, into } => self.merge(from, into)?,
            Command::SetStatus {
                intent,
                status,
                confidence,
            } => {
                self.intent(intent)?;
                check_confidence(*confidence)?;
                self.set(intent, &T.status, status.map(|status| text_literal(status.word())));
                self.set(
                    intent,
                    &T.confidence,
                    confidence.map(|value| Literal::from(value).into()),
                );
            }
            Command::TakeStance {
                intent,
                stance,
                reason,
                by,
                at,
            } => return self.take_stance(intent, *stance, reason.as_deref(), by, at).map(Some),
            Command::SetLocalStrategy { intent, text } => {
                let local = self.local(intent)?;
                let text = text.trim();
                self.set(&local, &T.strategy, (!text.is_empty()).then(|| text_literal(text)));
            }
            Command::AddLocalReason { intent, text, kind } => {
                let local = self.local(intent)?;
                if *kind == ClaimKind::Cost {
                    return refuse("A cost is not a reason. Record it as a cost instead.");
                }
                let claim = self.new_claim(text, *kind, Some(&local))?;
                self.add(&local, &T.rests_on, claim.clone());
                return Ok(Some(claim));
            }
            Command::SetLocalScope { intent, paths } => {
                let local = self.local(intent)?;
                let wanted: Vec<Term> = paths
                    .iter()
                    .map(|path| path.trim())
                    .filter(|path| !path.is_empty())
                    .map(text_literal)
                    .collect();
                let current: Vec<Term> = self
                    .model
                    .objects(&local, &T.scope_path)
                    .map(|fact| fact.object.clone())
                    .collect();
                for old in current.iter().filter(|old| !wanted.contains(old)) {
                    self.remove(&local, &T.scope_path, old.clone());
                }
                for new in wanted.iter().filter(|new| !current.contains(new)) {
                    self.add(&local, &T.scope_path, new.clone());
                }
            }
            Command::RecordLocalCost { intent, text } => {
                let local = self.local(intent)?;
                let claim = self.new_claim(text, ClaimKind::Cost, Some(&local))?;
                self.add(&local, &T.accepts, claim.clone());
                return Ok(Some(claim));
            }
            Command::RecordObservation {
                intent,
                outcome,
                note,
                measures,
                findings,
                by,
                at,
            } => {
                let codebase = self.codebase()?;
                let context = self.model.context();
                let record = ObservationRecord {
                    iri: observation_name(self.model, &codebase, intent),
                    of: intent.clone(),
                    codebase,
                    revision: context.codebase.as_ref().and_then(|c| c.revision.clone()),
                    fingerprint: context.codebase.as_ref().and_then(|c| c.fingerprint.clone()),
                    atlas_revision: context.atlas_revision.clone(),
                    atlas_fingerprint: context.atlas_fingerprint.clone(),
                    // A person looks at the intent as it is shown now.
                    intent_fingerprint: self.model.intent_fingerprint(intent),
                    answers: None,
                    required: None,
                    outcome: *outcome,
                    held_before: false,
                    by: by.clone(),
                    by_tool: false,
                    method: Method::Review,
                    at: *at,
                    note: note.clone(),
                    measures: measures.clone(),
                    findings: findings.clone(),
                };
                return self.record_observation(intent, record).map(Some);
            }
            Command::DescribeCodebase { title, description } => {
                let codebase = self.codebase()?;
                let title = title.trim();
                if title.is_empty() {
                    return refuse("A codebase needs a name.");
                }
                let description = description.trim();
                self.set(&codebase, &T.rdf_type, Some(T.codebase.clone().into()));
                self.set(&codebase, &T.title, Some(text_literal(title)));
                self.set(
                    &codebase,
                    &T.description,
                    (!description.is_empty()).then(|| text_literal(description)),
                );
            }
            Command::RemoveObservation { observation } => self.remove_observation(observation)?,
        }
        Ok(None)
    }
}

/// Stage a command in the draft. `model` must already include the draft: use
/// [`DomainModel::with_draft`]. Returns the resource the command created, when
/// it created one. On failure the draft is left as it was.
pub fn stage(
    command: &Command,
    model: &DomainModel,
    ids: &dyn IdSource,
    draft: &mut Draft,
) -> Result<Option<NamedNode>, Error> {
    let mut stager = Stager {
        model,
        ids,
        draft: draft.clone(),
        fresh_local: None,
    };
    let created = stager.run(command)?;
    *draft = stager.draft;
    Ok(created)
}
