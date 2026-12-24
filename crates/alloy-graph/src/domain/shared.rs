//! Claims that stand on their own: several intents can use one, and threats
//! can be cases of a broader one.
//!
//! An intent states its claims in its own words. When it uses a claim that
//! stands on its own instead, a person says that the two texts mean the same.
//! Both texts are kept with the claim, so that a codebase that was checked on
//! the old words is not asked to check again. `asked` has that rule.
use super::{
    ClaimKind, ClaimRef, ClaimRow, DomainModel, IntentRef, T,
    commands::{Stager, refuse, required_text, text_literal},
    new_intent::{fault_of_part, parted, proposed_name},
};
use crate::{
    error::Error,
    projection::{self, CatalogueFile},
    vocab::{self, Kind},
};
use oxigraph::model::{NamedNode, Term};
use std::collections::BTreeMap;

/// What a new claim that stands on its own needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewClaim {
    /// The path of its file under `claims/`, without `.toml`.
    pub key: String,
    /// Its kind.
    pub kind: ClaimKind,
    /// What it says.
    pub text: String,
    /// The broader threats it is a case of, when it is a threat.
    pub case_of: Vec<NamedNode>,
    /// The threats that are cases of it from the start, when it is a threat.
    pub cases: Vec<NamedNode>,
}

/// How many words of a claim its proposed name has at most.
const NAME_WORDS: usize = 5;

/// Words that say little in a name.
const SMALL_WORDS: [&str; 25] = [
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "for", "from", "in", "is", "it", "its",
    "of", "on", "or", "that", "the", "to", "what", "when", "will", "with",
];

/// The folder that is proposed for the first claims of a catalogue.
const FIRST_FOLDER: &str = "general";

/// The property by which an intent has a claim of a kind.
fn link_of(kind: ClaimKind) -> &'static NamedNode {
    match kind {
        ClaimKind::Threat | ClaimKind::Expectation => &T.rests_on,
        ClaimKind::Cost => &T.accepts,
    }
}

/// True for a claim that has a file of its own in the catalogue.
pub(super) fn stands_alone(claim: &NamedNode) -> bool {
    vocab::shared_claim_key(claim).is_some()
}

/// Refuse a link between threats when one end is something else.
fn only_a_threat(kind: ClaimKind, text: &str) -> Result<(), Error> {
    if kind == ClaimKind::Threat {
        return Ok(());
    }
    refuse(format!(
        "Only a threat can be a case of another threat. '{text}' is {}.",
        kind.noun()
    ))
}

fn folder(key: &str) -> &str {
    key.rsplit_once('/').map_or("", |(folder, _)| folder)
}

impl DomainModel {
    /// The claims of a kind that an intent can use in place of words of its
    /// own, sorted by text.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    /// use alloy_graph::domain::ClaimKind;
    ///
    /// let shared = vocab::shared_claim("comprehension/purpose")?;
    /// let own = vocab::instance(Kind::Claim, &["team/say-why", "threat"]);
    /// let mut draft = Draft::default();
    /// for (claim, text) in [(&shared, "Nobody can tell what it is for."), (&own, "Nobody knows why.")] {
    ///     draft.stage_add(Statement::new(claim.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    ///     draft.stage_add(Statement::new(claim.clone(), vocab::k("statement"), Literal::from(text))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // The words of one intent are not offered to another.
    /// let threats: Vec<&str> =
    ///     model.claims_to_use(ClaimKind::Threat).map(|row| row.text.as_str()).collect();
    /// assert_eq!(threats, ["Nobody can tell what it is for."]);
    /// assert_eq!(model.claims_to_use(ClaimKind::Cost).count(), 0);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn claims_to_use(&self, kind: ClaimKind) -> impl Iterator<Item = &ClaimRow> {
        self.claim_rows().iter().filter(move |row| row.kind == kind && row.stands_alone)
    }

    /// The claim of a kind that an intent has.
    pub(super) fn claim_of_intent(
        &self,
        intent: &NamedNode,
        kind: ClaimKind,
    ) -> Option<&NamedNode> {
        self.nodes(intent, link_of(kind))
            .find(|claim| self.claim_kind(claim) == Some(kind))
    }

    /// The words an intent had before it used a claim that stands on its own.
    /// `None` when it has words of its own, or never had any.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    /// use alloy_graph::{domain::commands::{Command, stage}, env::RandomIds};
    ///
    /// # let mut draft = Draft::default();
    /// # let intent = vocab::instance(Kind::Intent, &["team/say-why"]);
    /// # let own = vocab::instance(Kind::Claim, &["team/say-why", "threat"]);
    /// # let text = Literal::from("Nobody knows why.");
    /// # draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// # draft.stage_add(Statement::new(intent.clone(), vocab::i("restsOn"), own.clone())?);
    /// # draft.stage_add(Statement::new(own.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    /// # draft.stage_add(Statement::new(own.clone(), vocab::k("statement"), text)?);
    /// # let model = DomainModel::default().with_draft(&draft);
    /// // In this model, `intent` has the threat `own` in its own words: "Nobody knows why."
    /// let share = Command::ShareClaim {
    ///     claim: own,
    ///     key: "comprehension/reasons".into(),
    ///     with: vec![],
    /// };
    /// stage(&share, &model, &RandomIds, &mut draft)?;
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // The intent uses the shared claim now, and what it said itself is kept.
    /// let shared = vocab::shared_claim("comprehension/reasons")?;
    /// assert_eq!(model.earlier_words(&intent, &shared).as_deref(), Some("Nobody knows why."));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn earlier_words(&self, intent: &NamedNode, claim: &NamedNode) -> Option<String> {
        let kind = self.claim_kind(claim).filter(|_| stands_alone(claim))?;
        let own = projection::own_claim(&vocab::key(intent, Kind::Intent)?, kind);
        self.nodes(claim, &T.replaces).find(|old| **old == own)?;
        self.string(&own, &T.wording_at_merge)
    }

    /// The claims of other intents that say the same thing as the claim of one
    /// intent, word for word or almost, with the intent that each belongs to.
    /// [`Command::ShareClaim`](super::commands::Command::ShareClaim) can have
    /// them all use one claim.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// for (key, text) in [
    ///     ("team/say-why", "Nobody knows why."),
    ///     ("team/rust/say-why", "nobody knows why"),
    ///     ("team/fail-loudly", "A failure is not seen."),
    /// ] {
    ///     let intent = vocab::instance(Kind::Intent, &[key]);
    ///     let threat = vocab::instance(Kind::Claim, &[key, "threat"]);
    ///     draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    ///     draft.stage_add(Statement::new(intent, vocab::i("restsOn"), threat.clone())?);
    ///     draft.stage_add(Statement::new(threat.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    ///     draft.stage_add(Statement::new(threat, vocab::k("statement"), Literal::from(text))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // Capitals and punctuation make no difference.
    /// let claim = vocab::instance(Kind::Claim, &["team/say-why", "threat"]);
    /// let others = model.others_that_say(&claim);
    /// assert_eq!(others.len(), 1);
    /// let (other, intent) = &others[0];
    /// assert_eq!(other.text, "nobody knows why");
    /// assert_eq!(intent.iri, vocab::instance(Kind::Intent, &["team/rust/say-why"]));
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn others_that_say(&self, claim: &NamedNode) -> Vec<(ClaimRef, IntentRef)> {
        let kind = self.claim_kind(claim);
        let mut others: Vec<(ClaimRef, IntentRef)> = self
            .twins_of(claim)
            .filter(|other| self.claim_kind(other) == kind)
            .filter_map(|other| {
                let intent = self.intent_stating(other)?;
                Some((self.claim_ref(other), self.intent_ref(&intent)))
            })
            .collect();
        others
            .sort_by(|(_, a), (_, b)| (&a.title, a.iri.as_str()).cmp(&(&b.title, b.iri.as_str())));
        others
    }

    /// The shared intent that states a claim in its own words.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// let intent = vocab::instance(Kind::Intent, &["team/say-why"]);
    /// let own = vocab::instance(Kind::Claim, &["team/say-why", "threat"]);
    /// let text = Literal::from("Nobody knows why.");
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// draft.stage_add(Statement::new(intent.clone(), vocab::i("restsOn"), own.clone())?);
    /// draft.stage_add(Statement::new(own.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    /// draft.stage_add(Statement::new(own.clone(), vocab::k("statement"), text)?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert_eq!(model.intent_stating(&own), Some(intent));
    ///
    /// // A claim that stands on its own is in the words of no intent.
    /// let shared = vocab::shared_claim("comprehension/purpose")?;
    /// assert_eq!(model.intent_stating(&shared), None);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn intent_stating(&self, claim: &NamedNode) -> Option<NamedNode> {
        let (key, _) = projection::owner_of(claim)?;
        let intent = vocab::instance(Kind::Intent, &[&key]);
        (self.is_intent(&intent) && self.claim_kind(claim).is_some()).then_some(intent)
    }

    fn claims_by_folder(&self) -> BTreeMap<String, usize> {
        let mut folders = BTreeMap::new();
        for key in self.claim_rows().iter().filter_map(|row| vocab::shared_claim_key(&row.iri)) {
            *folders.entry(folder(&key).to_owned()).or_default() += 1;
        }
        folders
    }

    /// The folder for a new claim: that of the broader threats it is a case
    /// of, or else the one that holds the most claims.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// for key in ["change/cost", "change/fear", "comprehension/purpose"] {
    ///     let claim = vocab::shared_claim(key)?;
    ///     draft.stage_add(Statement::new(claim, vocab::rdf("type"), vocab::k("Threat"))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert_eq!(model.proposed_claim_folder(&[]), "change");
    /// let broader = vocab::shared_claim("comprehension/purpose")?;
    /// assert_eq!(model.proposed_claim_folder(&[broader]), "comprehension");
    ///
    /// // A catalogue with no claims yet has to start somewhere.
    /// assert_eq!(DomainModel::default().proposed_claim_folder(&[]), "general");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn proposed_claim_folder(&self, broader: &[NamedNode]) -> String {
        broader
            .iter()
            .find_map(|threat| Some(folder(&vocab::shared_claim_key(threat)?).to_owned()))
            .or_else(|| {
                let folders = self.claims_by_folder().into_iter();
                folders
                    .max_by_key(|(name, count)| (*count, std::cmp::Reverse(name.clone())))
                    .map(|(name, _)| name)
            })
            .unwrap_or_else(|| FIRST_FOLDER.into())
    }

    /// The name of a new claim that stands on its own. It fails when none can
    /// have this key, and says which part of it is at fault.
    pub(crate) fn check_new_claim_key(&self, key: &str) -> Result<NamedNode, Error> {
        let Ok(claim) = vocab::shared_claim(key) else {
            if parted(key).0.is_empty() {
                return refuse("A new claim has to be in a folder, so say which folder it is in.");
            }
            return refuse(fault_of_part(key, "claim"));
        };
        if self.claim_kind(&claim).is_some() {
            return refuse(format!(
                "The catalogue has {} already. Choose another name.",
                CatalogueFile::Claim(key.into()).path()
            ));
        }
        Ok(claim)
    }
}

/// A name for a claim from its text: its first words that say something.
/// Empty when the text has no letter or digit that a name can have.
///
/// ```
/// use alloy_graph::domain::shared::proposed_claim_name;
///
/// // Small words are left out, and five of the others are enough.
/// assert_eq!(
///     proposed_claim_name("A reader cannot tell what the code is for or what it means."),
///     "reader-cannot-tell-code-means"
/// );
///
/// // Text with nothing but small words keeps them.
/// assert_eq!(proposed_claim_name("What is it for?"), "what-is-it-for");
/// ```
pub fn proposed_claim_name(text: &str) -> String {
    let all = proposed_name(text);
    let words: Vec<&str> = all
        .split('-')
        .filter(|word| !SMALL_WORDS.contains(word))
        .take(NAME_WORDS)
        .collect();
    if words.is_empty() {
        all
    } else {
        words.join("-")
    }
}

impl Stager<'_> {
    pub(super) fn create_claim(&mut self, new: &NewClaim) -> Result<NamedNode, Error> {
        let text = required_text(&new.text, "The text of a claim")?;
        let claim = self.model.check_new_claim_key(&new.key)?;
        self.state_claim(&claim, &text, new.kind);
        for broader in &new.case_of {
            self.check_case(new.kind, &text, broader)?;
            self.add(&claim, &T.case_of, broader.clone());
        }
        for case in &new.cases {
            let (kind, case_text) = self.claim(case)?;
            for (kind, text) in [(kind, &case_text), (new.kind, &text)] {
                only_a_threat(kind, text)?;
            }
            let narrower = self.model.all_cases(case);
            if new.case_of.iter().any(|broader| broader == case || narrower.contains(broader)) {
                return refuse(format!(
                    "'{text}' cannot be a case of '{case_text}' and have it as a case."
                ));
            }
            self.add(case, &T.case_of, claim.clone());
        }
        Ok(claim)
    }

    /// Make a claim that stands on its own of the words of one intent, and
    /// have that intent and the ones that state `with` use it.
    pub(super) fn share_claim(
        &mut self,
        claim: &NamedNode,
        key: &str,
        with: &[NamedNode],
    ) -> Result<NamedNode, Error> {
        let (kind, _) = self.claim(claim)?;
        let shared = self.model.check_new_claim_key(key)?;
        let Some(words) = self.words(claim) else {
            return refuse("A claim with no text has no words to share.");
        };
        self.add(&shared, &T.rdf_type, kind.class());
        self.add(&shared, &T.statement, words.clone());
        for own in std::iter::once(claim).chain(with.iter().filter(|other| *other != claim)) {
            let (other_kind, text) = self.claim(own)?;
            let Some(intent) = self.model.intent_stating(own) else {
                return refuse(format!("'{text}' is not in the words of one intent."));
            };
            if other_kind != kind {
                return refuse(format!("'{text}' is {}, not {}.", other_kind.noun(), kind.noun()));
            }
            self.move_onto(&intent, &shared, kind, &words)?;
        }
        Ok(shared)
    }

    /// Have an intent use a claim that stands on its own in place of the one
    /// it has of that kind.
    pub(super) fn use_claim(
        &mut self,
        intent: &NamedNode,
        shared: &NamedNode,
    ) -> Result<(), Error> {
        let title = self.intent(intent)?;
        let (kind, text) = self.claim(shared)?;
        if !stands_alone(shared) {
            return refuse(format!(
                "'{text}' is in the words of one intent. Share those words first."
            ));
        }
        if self.model.claim_of_intent(intent, kind) == Some(shared) {
            return refuse(format!("'{title}' uses that already."));
        }
        let Some(words) = self.words(shared) else {
            return refuse("A claim with no text cannot be used.");
        };
        self.move_onto(intent, shared, kind, &words)
    }

    fn move_onto(
        &mut self,
        intent: &NamedNode,
        shared: &NamedNode,
        kind: ClaimKind,
        words: &Term,
    ) -> Result<(), Error> {
        let key = self.key_of_shared(intent)?;
        let own = projection::own_claim(&key, kind);
        let mut had = None;
        if let Some(current) = self.model.claim_of_intent(intent, kind).cloned() {
            self.remove(intent, link_of(kind), current.clone());
            if current == own {
                had = self.words(&own);
                let broader: Vec<NamedNode> = self.model.nodes(&own, &T.case_of).cloned().collect();
                // What this codebase says of the old words stays with them.
                for property in [&T.rdf_type, &T.statement, &T.case_of] {
                    self.set(&own, property, None);
                }
                for broader in broader.iter().filter(|broader| *broader != shared) {
                    self.link_to_broader(shared, broader)?;
                }
            } else {
                // The old words said what the claim says that the intent
                // leaves. They go on to the next one, unless that claim was
                // reworded since.
                let now = self.words(&current);
                let (was, reworded_as) = self.forget_old_words(&current, &own);
                had = was.filter(|_| now.is_some() && reworded_as == now);
            }
        }
        self.add(intent, link_of(kind), shared.clone());
        if let Some(had) = had {
            self.add(shared, &T.replaces, own.clone());
            self.add(&own, &T.wording_at_merge, had);
            self.add(&own, &T.reworded_as, words.clone());
        }
        Ok(())
    }

    /// Give an intent words of its own again in place of a claim that stands
    /// on its own. A threat stays a case of what the claim is a case of.
    pub(super) fn use_own_words(
        &mut self,
        intent: &NamedNode,
        kind: ClaimKind,
        text: &str,
    ) -> Result<NamedNode, Error> {
        let title = self.intent(intent)?;
        let text = required_text(text, "The text of a claim")?;
        let key = self.key_of_shared(intent)?;
        let current = self.model.claim_of_intent(intent, kind).filter(|claim| stands_alone(claim));
        let Some(current) = current.cloned() else {
            return refuse(format!("'{title}' does not use a shared claim for {}.", kind.noun()));
        };
        let own = projection::own_claim(&key, kind);
        let (was, _) = self.forget_old_words(&current, &own);
        // The same words are the same to the last space, so that a check made
        // on them counts again.
        let words = match was {
            Some(Term::Literal(was)) if was.value().trim() == text => was.into(),
            _ => text_literal(&text),
        };
        self.remove(intent, link_of(kind), current.clone());
        self.add(&own, &T.rdf_type, kind.class());
        self.add(&own, &T.statement, words);
        for broader in self.model.nodes(&current, &T.case_of).cloned().collect::<Vec<_>>() {
            self.add(&own, &T.case_of, broader);
        }
        self.add(intent, link_of(kind), own.clone());
        Ok(own)
    }

    /// Take out what a claim keeps about the old words of an intent. Returns
    /// them, with what they were said to match.
    fn forget_old_words(
        &mut self,
        claim: &NamedNode,
        own: &NamedNode,
    ) -> (Option<Term>, Option<Term>) {
        if !self.linked(claim, &T.replaces, own) {
            return (None, None);
        }
        self.remove(claim, &T.replaces, own.clone());
        let [was, now] = [&T.wording_at_merge, &T.reworded_as].map(|property| {
            let value = self.model.objects(own, property).next()?.object.clone();
            self.remove(own, property, value.clone());
            Some(value)
        });
        (was, now)
    }

    /// Remove a claim that stands on its own and that nothing uses.
    pub(super) fn remove_claim(&mut self, claim: &NamedNode) -> Result<(), Error> {
        let (_, text) = self.claim(claim)?;
        if !stands_alone(claim) {
            return refuse(format!("'{text}' is a part of an intent. Change it there."));
        }
        let users = self.model.incoming(claim).len();
        if users > 0 {
            return refuse(format!(
                "'{text}' is in use. First give the intents that use it words of their own, and take out the cases it has."
            ));
        }
        self.erase_claim(claim);
        Ok(())
    }

    /// Remove everything said about a claim, with the old words that it keeps.
    pub(super) fn erase_claim(&mut self, claim: &NamedNode) {
        for own in self.model.nodes(claim, &T.replaces) {
            self.forget_old_words(claim, own);
        }
        self.erase(claim);
    }

    pub(super) fn mark_case_of(
        &mut self,
        threat: &NamedNode,
        broader: &NamedNode,
    ) -> Result<(), Error> {
        let (kind, text) = self.claim(threat)?;
        let broader_text = self.check_case(kind, &text, broader)?;
        if threat == broader {
            return refuse("A threat cannot be a case of itself.");
        }
        if self.linked(threat, &T.case_of, broader) {
            return refuse(format!("'{text}' is already a case of '{broader_text}'."));
        }
        self.link_to_broader(threat, broader)
    }

    pub(super) fn unmark_case_of(
        &mut self,
        threat: &NamedNode,
        broader: &NamedNode,
    ) -> Result<(), Error> {
        let (_, text) = self.claim(threat)?;
        let (_, broader_text) = self.claim(broader)?;
        if !self.linked(threat, &T.case_of, broader) {
            return refuse(format!("'{text}' is not a case of '{broader_text}'."));
        }
        self.remove(threat, &T.case_of, broader.clone());
        Ok(())
    }

    /// Check that something of a kind can be a case of a claim. Returns the
    /// text of that claim.
    fn check_case(
        &self,
        kind: ClaimKind,
        text: &str,
        broader: &NamedNode,
    ) -> Result<String, Error> {
        let (broader_kind, broader_text) = self.claim(broader)?;
        for (kind, text) in [(kind, text), (broader_kind, &broader_text)] {
            only_a_threat(kind, text)?;
        }
        if !stands_alone(broader) {
            return refuse(format!(
                "'{broader_text}' is in the words of one intent, and nothing can be a case of that. Share those words first."
            ));
        }
        Ok(broader_text)
    }

    /// Link a threat to a broader one, unless that would go in a circle.
    fn link_to_broader(&mut self, threat: &NamedNode, broader: &NamedNode) -> Result<(), Error> {
        if self.model.all_broader(broader).contains(threat) {
            return refuse(format!(
                "'{}' is already a case of '{}', so this would go in a circle.",
                self.model.claim_text(broader),
                self.model.claim_text(threat)
            ));
        }
        if !self.linked(threat, &T.case_of, broader) {
            self.add(threat, &T.case_of, broader.clone());
        }
        Ok(())
    }

    /// The exact text of a claim.
    fn words(&self, claim: &NamedNode) -> Option<Term> {
        Some(self.model.objects(claim, &T.statement).next()?.object.clone())
    }

    /// The key of the record of an intent, which is one of the catalogue.
    fn key_of_shared(&self, intent: &NamedNode) -> Result<String, Error> {
        let title = self.intent(intent)?;
        self.record_key(intent).ok_or_else(|| {
            Error::Command(format!(
                "'{title}' is this codebase's own, and only an intent of the catalogue can use a shared claim."
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_claim_is_its_first_words_that_say_something() {
        for (text, name) in [
            (
                "A reader cannot tell what the code is for or what it means in the domain.",
                "reader-cannot-tell-code-means",
            ),
            ("It's of the.", "its-of-the"),
            ("Callers can't see a failure.", "callers-cant-see-failure"),
            ("\u{e9}", ""),
        ] {
            assert_eq!(proposed_claim_name(text), name);
        }
    }
}
