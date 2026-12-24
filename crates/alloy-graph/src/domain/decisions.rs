//! What the open codebase says of itself and of the intents: which of them it
//! decided about, and what it says of one in its own words.
//!
//! A decision is kept on an intent of the codebase's own, which specializes the
//! one it is about.
use super::{
    ClaimKind, Decision, StandingKind, T,
    commands::{Stager, observer, refuse, text_literal},
    shared::stands_alone,
};
use crate::{
    error::Error,
    time,
    vocab::{self, Kind},
};
use jiff::Timestamp;
use oxigraph::model::{Literal, NamedNode, Term};

const NO_CODEBASE: &str = "No repository is open, so there is nowhere to record this.";

impl Stager<'_> {
    pub(super) fn codebase(&self) -> Result<NamedNode, Error> {
        self.model
            .codebase_iri()
            .cloned()
            .ok_or_else(|| Error::Command(NO_CODEBASE.into()))
    }

    /// The open codebase's own intent for an intent, when it has one.
    pub(super) fn local(&self, intent: &NamedNode) -> Result<NamedNode, Error> {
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

    pub(super) fn take_stance(
        &mut self,
        intent: &NamedNode,
        stance: Decision,
        reason: Option<&str>,
        by: &str,
        at: Timestamp,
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
        if current.is_some_and(|current| current != stance) {
            self.drop_expectations(&local);
        }
        self.set(&local, &T.stance, Some(stance.node().into()));
        self.set(&local, &T.derived_from, inferred_from.map(Term::from));
        let agent = observer(by, false);
        self.set(&local, &T.attributed_to, Some(agent.clone().into()));
        self.set(
            &local,
            &T.decided_on,
            Some(Literal::new_typed_literal(time::date_in_utc(at), vocab::xsd("date")).into()),
        );
        if self.model.facts(&agent).is_empty() {
            self.add(&agent, &T.rdf_type, T.agent.clone());
            self.add(&agent, &T.label, text_literal(by.trim()));
        }
        if let Some(reason) = reason {
            let claim = self.new_claim(reason, ClaimKind::Expectation, &local)?;
            self.add(&local, &T.rests_on, claim);
        }
        Ok(local)
    }

    /// Take out what the codebase expects of an intent. A claim that something
    /// else uses, or that has a file in the catalogue, stays.
    fn drop_expectations(&mut self, local: &NamedNode) {
        let model = self.model;
        let expectations = model
            .nodes(local, &T.rests_on)
            .filter(|claim| model.claim_kind(claim) == Some(ClaimKind::Expectation));
        for claim in expectations {
            self.remove(local, &T.rests_on, claim.clone());
            let used_elsewhere = model.incoming(claim).iter().any(|(user, _)| user != local);
            if !used_elsewhere && !stands_alone(claim) {
                self.erase_claim(claim);
            }
        }
    }

    /// What the codebase does about an intent, in its own words. Empty text
    /// clears it.
    pub(super) fn set_local_strategy(
        &mut self,
        intent: &NamedNode,
        text: &str,
    ) -> Result<(), Error> {
        let local = self.local(intent)?;
        let text = text.trim();
        self.set(&local, &T.strategy, (!text.is_empty()).then(|| text_literal(text)));
        Ok(())
    }

    /// Where in the codebase an intent applies: these paths and no others.
    pub(super) fn set_local_scope(
        &mut self,
        intent: &NamedNode,
        paths: &[String],
    ) -> Result<(), Error> {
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
        Ok(())
    }

    /// What the codebase is called and what it is.
    pub(super) fn describe_codebase(
        &mut self,
        title: &str,
        description: &str,
    ) -> Result<(), Error> {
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
        Ok(())
    }
}
