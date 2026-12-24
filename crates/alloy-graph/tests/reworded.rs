//! An intent that uses a claim with a file of its own says that its old words
//! and the words of the claim mean the same. An intent that was checked on the
//! old words was checked against what it asks now, so it does not read as
//! changed. That holds for the two texts as they stood then, and for nothing
//! else.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    Draft, GraphStore, Statement,
    domain::{
        ClaimKind, Decision, DomainModel, Outcome, StandingKind,
        commands::{Command, IntentField},
    },
    files::{FileGateway, FileKind, MemoryFiles},
    model::{Literal, NamedNode, Term},
    vocab::{self, Kind},
};
use common::{Desk, FixedRevision, build_to_edit, codebase_with, new_intent};

const GENERAL: &str = "craftsperson/isolate-functional-core";
const RUST: &str = "craftsperson/rust/isolate-functional-core";
const SHARED: &str = "A rule that needs a database cannot be tested alone.";
const LEAKS: &str = "Async and I/O types leak into domain functions.";
const TANGLED: &str = "Logic tangled with effects is slow and fragile to test.";
const CHANGED: StandingKind = StandingKind::IntentChanged {
    earlier: Some(Outcome::BorneOut),
};

struct World {
    files: MemoryFiles,
    desk: Desk,
}

impl std::ops::Deref for World {
    type Target = Desk;

    fn deref(&self) -> &Desk {
        &self.desk
    }
}

impl std::ops::DerefMut for World {
    fn deref_mut(&mut self) -> &mut Desk {
        &mut self.desk
    }
}

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn claim(key: &str, slot: &str) -> NamedNode {
    vocab::instance(Kind::Claim, &[key, slot])
}

fn threat(key: &str) -> NamedNode {
    claim(key, "threat")
}

/// The Rust intent uses a claim in place of its own.
fn uses(claim: &NamedNode) -> Command {
    Command::UseClaim {
        intent: intent(RUST),
        claim: claim.clone(),
    }
}

fn own_words(kind: ClaimKind, text: &str) -> Command {
    Command::UseOwnWords {
        intent: intent(RUST),
        kind,
        text: text.into(),
    }
}

fn reword(claim: &NamedNode, text: &str) -> Command {
    Command::SetClaimText {
        claim: claim.clone(),
        text: text.into(),
    }
}

fn looked(outcome: Outcome) -> Command {
    Command::RecordObservation {
        intent: intent(RUST),
        outcome,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Stacey Vetzal".into(),
        at: "2026-12-02T12:00:00Z".parse().unwrap(),
    }
}

fn store(files: &MemoryFiles) -> GraphStore {
    build_to_edit(files, FixedRevision::at(Some("abc123")))
}

impl World {
    /// The fixture atlas, and a repository with no records.
    fn new() -> Self {
        let files = codebase_with(&[]);
        let store = store(&files);
        Self {
            files,
            desk: Desk::new(store),
        }
    }

    /// The same, with the Rust intent found held on its own words.
    fn checked() -> Self {
        let mut world = Self::new();
        world.apply(looked(Outcome::BorneOut));
        world
    }

    /// A claim file with a threat.
    fn shared(&mut self) -> NamedNode {
        self.new_claim(SHARED, ClaimKind::Threat)
    }

    /// Build again from the files, as a later start of the program.
    fn reopen(&mut self) {
        self.desk.store = store(&self.files);
    }

    /// Change one text of a file of the atlas, by hand.
    fn rewrite(&mut self, file: &str, from: &str, to: &str) {
        let path = common::atlas().join(file);
        let before = self.files.read(&path).unwrap();
        assert!(before.contains(from), "the record has the text");
        self.files.put(path, before.replacen(from, to, 1));
        self.reopen();
    }

    /// Merge two claims of the codebase itself, as its records hold it.
    /// `earlier` was merged into the first of them before.
    fn merge_by_hand(&mut self, from: &NamedNode, into: &NamedNode, earlier: &[&NamedNode]) {
        let model = self.model();
        let owner = self.model().local_intent(&intent(RUST)).unwrap();
        let kind = vocab::k("Expectation");
        let text = |claim| Literal::new_simple_literal(model.claim_text(claim));
        let (old, new) = (text(from), text(into));
        let say = |subject: &NamedNode, predicate, object: Term| {
            Statement::new(subject.clone(), predicate, object).unwrap()
        };
        let mut draft = Draft::default();
        for link in [from, into] {
            draft.stage_remove(say(&owner, vocab::i("restsOn"), link.clone().into()));
        }
        draft.stage_remove(say(from, vocab::rdf("type"), kind.into()));
        draft.stage_remove(say(from, vocab::k("statement"), old.clone().into()));
        draft.stage_add(say(&owner, vocab::i("restsOn"), into.clone().into()));
        draft.stage_add(say(into, vocab::dcterms("replaces"), from.clone().into()));
        draft.stage_add(say(from, vocab::k("wordingAtMerge"), old.into()));
        draft.stage_add(say(from, vocab::k("rewordedAs"), new.into()));
        for merged in earlier {
            draft.stage_remove(say(from, vocab::dcterms("replaces"), (*merged).clone().into()));
            draft.stage_add(say(into, vocab::dcterms("replaces"), (*merged).clone().into()));
        }
        self.store.commit(&draft).unwrap();
    }

    /// How the Rust intent stands. It is the same after a rebuild from the
    /// files.
    #[track_caller]
    fn stands(&mut self) -> StandingKind {
        let kind = |world: &Self| world.model().standing(&intent(RUST)).unwrap().kind;
        let live = kind(self);
        self.reopen();
        assert_eq!(live, kind(self), "a rebuild gives the same answer");
        live
    }
}

// Using a claim in place of the same thing in other words.

#[test]
fn a_check_made_on_the_old_words_still_counts() {
    for outcome in [Outcome::BorneOut, Outcome::NotBorneOut] {
        let mut world = World::new();
        world.apply(looked(outcome));
        let before = world.stands();
        let asked = world.model().intent_fingerprint(&intent(RUST));
        let shared = world.shared();
        world.apply(uses(&shared));
        assert_eq!(world.stands(), before);
        let model = world.model();
        assert!(!model.standing(&intent(RUST)).unwrap().observation.unwrap().intent_changed);
        assert!(model.claim(&threat(RUST)).is_none(), "the intent has no threat of its own");
        // The intent does rest on the other text now. Its recorded
        // fingerprint is accepted, not made to look the same.
        assert_ne!(model.intent_fingerprint(&intent(RUST)), asked);
    }
}

#[test]
fn words_that_are_the_same_already_still_count() {
    // The name of the claim is in what the intent asks, so the old words have
    // to be kept even when they are the words of the claim.
    let mut world = World::checked();
    let shared = world.new_claim(LEAKS, ClaimKind::Threat);
    world.apply(uses(&shared));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn sharing_the_words_of_one_intent_keeps_every_check() {
    let mut world = World::checked();
    let shared = world
        .apply(Command::ShareClaim {
            claim: threat(GENERAL),
            key: "testing/tangled".into(),
            with: vec![threat(RUST)],
        })
        .unwrap();
    assert_eq!(world.model().claim(&shared).unwrap().depended_on_by.len(), 2);
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn the_fingerprint_of_a_known_record_does_not_change_by_accident() {
    // Worked out apart from the program, as a hash over the statements of the
    // six fields and the scope. Observations in repositories carry
    // fingerprints like them, and all of those would read as changed if the
    // rule for what counts moved.
    let model = World::new().model();
    let asked = |key| model.intent_fingerprint(&intent(key)).unwrap();
    assert_eq!(
        asked(GENERAL),
        "sha256:a3dd6c2a84f7dd8c8a3835a1a95b77cfb68b9196f41641c40ec9dd833a1866d1"
    );
    assert_eq!(
        asked(RUST),
        "sha256:17063eb785d3a0aa9e27110f418b60602d889f7dc4cc3908cb337c18986a71d4"
    );
}

#[test]
fn what_is_not_saved_yet_reads_as_it_will() {
    let mut world = World::checked();
    let shared = world.shared();
    let mut draft = Draft::default();
    world.stage(&mut draft, &uses(&shared));
    let kind = |model: DomainModel| model.standing(&intent(RUST)).unwrap().kind;
    assert_eq!(kind(world.model().with_draft(&draft)), StandingKind::HeldUnrecorded);
}

#[test]
fn all_three_claims_of_an_intent_can_be_replaced() {
    let mut world = World::checked();
    for (kind, text) in [
        (ClaimKind::Expectation, "More systems will be added."),
        (ClaimKind::Cost, "Every boundary costs a type."),
        (ClaimKind::Threat, SHARED),
    ] {
        let shared = world.new_claim(text, kind);
        world.apply(uses(&shared));
        assert_eq!(world.stands(), StandingKind::HeldUnrecorded, "{kind:?}");
    }
    // One of them no longer says what it said then.
    let cost = world.model().intent(&intent(RUST)).unwrap().costs[0].claim.clone();
    world.apply(reword(&cost, "Everything takes twice as long."));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn a_claim_that_many_intents_use_counts_for_each_of_them() {
    // Every intent uses the same three claims. The old words of the others are
    // not an earlier form of this one, so they do not use up the search.
    let mut world = World::checked();
    let claims: Vec<NamedNode> = ClaimKind::ALL
        .into_iter()
        .map(|kind| world.new_claim("The same for all.", kind))
        .collect();
    let mut draft = Draft::default();
    for number in 0..20 {
        let new = new_intent(&format!("craftsperson/made-{number}"), &format!("Made {number}"));
        let made = world.stage(&mut draft, &Command::CreateIntent(Box::new(new))).unwrap();
        for claim in &claims {
            let intent = made.clone();
            let claim = claim.clone();
            world.stage(&mut draft, &Command::UseClaim { intent, claim });
        }
    }
    world.keep(draft);
    for claim in &claims {
        world.apply(uses(claim));
    }
    assert_eq!(world.model().claim(&claims[0]).unwrap().depended_on_by.len(), 21);
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

// It holds for the two texts as they stood then.

#[test]
fn a_later_edit_of_the_claim_is_a_change() {
    let mut world = World::checked();
    let shared = world.shared();
    world.apply(uses(&shared));
    world.apply(reword(&shared, "Tangled logic cannot be tested at all."));
    assert_eq!(world.stands(), CHANGED);
    // Put back in the same words, it says what the old words said.
    world.apply(reword(&shared, SHARED));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn an_edit_of_the_files_by_hand_counts_in_the_same_way() {
    let mut world = World::checked();
    let shared = world.shared();
    world.apply(uses(&shared));
    let key = vocab::shared_claim_key(&shared).unwrap();
    let file = format!("claims/{key}.toml");
    let text = |text: &str| format!("text = \"{text}\"");
    world.rewrite(&file, &text(SHARED), &text("No crate may name an async runtime."));
    assert_eq!(world.stands(), CHANGED);
    world.rewrite(&file, &text("No crate may name an async runtime."), &text(SHARED));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);

    // Words of its own again, with the entry for the old ones left behind.
    let record = format!("intents/{RUST}.toml");
    let used = format!("{{ claim = \"{key}\" }}");
    world.rewrite(&record, &used, "\"No crate may name an async runtime.\"");
    assert_eq!(world.stands(), CHANGED);
    world.rewrite(&record, "No crate may name an async runtime.", LEAKS);
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn it_says_nothing_about_words_the_intent_had_before() {
    // The check was made on the first words. They then changed, and the claim
    // took the place of the second ones.
    let mut world = World::checked();
    let shared = world.shared();
    world.apply(reword(&threat(RUST), "No crate may name an async runtime."));
    world.apply(uses(&shared));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn editing_the_text_of_a_claim_is_a_change_as_before() {
    let mut world = World::checked();
    world.apply(reword(&threat(RUST), TANGLED));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn any_other_change_to_the_intent_is_a_change_with_its_own_words_or_without() {
    for replaced in [false, true] {
        for change in [
            Command::SetIntentText {
                intent: intent(RUST),
                field: IntentField::Strategy,
                text: "No core crate may name an I/O crate.".into(),
            },
            Command::SetIntentText {
                intent: intent(RUST),
                field: IntentField::Capability,
                text: "The core builds alone.".into(),
            },
            reword(&claim(RUST, "expectation"), "Integrations will double."),
        ] {
            let mut world = World::checked();
            if replaced {
                let shared = world.shared();
                world.apply(uses(&shared));
            }
            world.apply(change);
            assert_eq!(world.stands(), CHANGED);
        }
    }
}

#[test]
fn what_a_threat_is_a_case_of_never_changes_how_an_intent_stands() {
    let mut world = World::checked();
    let broad = world.new_claim("People cannot change the system.", ClaimKind::Threat);
    let shared = world.shared();
    let link = |threat: &NamedNode, broader: &NamedNode| {
        let (threat, broader) = (threat.clone(), broader.clone());
        Command::MarkCaseOf { threat, broader }
    };
    let unlink = |threat: &NamedNode, broader: &NamedNode| {
        let (threat, broader) = (threat.clone(), broader.clone());
        Command::UnmarkCaseOf { threat, broader }
    };
    world.apply(link(&threat(RUST), &broad));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    world.apply(unlink(&threat(RUST), &broad));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    world.apply(uses(&shared));
    world.apply(link(&shared, &broad));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    world.apply(unlink(&shared, &broad));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

// Words of its own again, and another claim.

#[test]
fn an_intent_with_its_old_words_back_is_the_intent_that_was_checked() {
    let mut world = World::checked();
    let shared = world.shared();
    world.apply(uses(&shared));
    assert_eq!(world.model().earlier_words(&intent(RUST), &shared).unwrap(), LEAKS);
    world.apply(own_words(ClaimKind::Threat, LEAKS));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    assert_eq!(world.model().earlier_words(&intent(RUST), &shared), None);
    // Other words are a change.
    world.apply(uses(&shared));
    world.apply(own_words(ClaimKind::Threat, "Tests are slow."));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn a_check_made_on_the_claim_does_not_count_for_words_of_its_own() {
    let mut world = World::new();
    let shared = world.shared();
    world.apply(uses(&shared));
    world.apply(looked(Outcome::BorneOut));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    world.apply(own_words(ClaimKind::Threat, LEAKS));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn the_old_words_go_along_from_one_claim_to_the_next() {
    let mut world = World::checked();
    let first = world.shared();
    let next = world.new_claim("Nobody can test the rules.", ClaimKind::Threat);
    world.apply(uses(&first));
    world.apply(uses(&next));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    assert_eq!(world.model().earlier_words(&intent(RUST), &next).unwrap(), LEAKS);
    assert_eq!(world.model().earlier_words(&intent(RUST), &first), None);
    world.apply(reword(&next, "The rules cannot be read."));
    assert_eq!(world.stands(), CHANGED);

    // A claim with the same words takes them along too.
    let mut world = World::checked();
    let (first, next) = (world.shared(), world.shared());
    world.apply(uses(&first));
    world.apply(uses(&next));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn the_old_words_do_not_go_along_from_a_claim_that_was_reworded() {
    let mut world = World::checked();
    let first = world.shared();
    let next = world.new_claim("Nobody can test the rules.", ClaimKind::Threat);
    world.apply(uses(&first));
    world.apply(reword(&first, "The rules are slow to build."));
    world.apply(uses(&next));
    assert_eq!(world.stands(), CHANGED);
}

// The records of a codebase can hold a merge of two claims of its own.

#[test]
fn what_the_codebase_states_for_an_intent_can_be_reworded_by_a_merge() {
    let mut world = World::new();
    world.apply(Command::TakeStance {
        intent: intent(RUST),
        stance: Decision::Adopted,
        reason: None,
        by: "Stacey Vetzal".into(),
        at: "2026-12-01T12:00:00Z".parse().unwrap(),
    });
    let reason = |text: &str| Command::AddLocalReason {
        intent: intent(RUST),
        text: text.into(),
        kind: ClaimKind::Expectation,
    };
    let first = world.apply(reason("Prices change often.")).unwrap();
    world.apply(looked(Outcome::BorneOut));
    let second = world.apply(reason("Pricing rules change every quarter.")).unwrap();
    assert_eq!(world.stands(), CHANGED);
    world.merge_by_hand(&first, &second, &[]);
    assert_eq!(world.stands(), StandingKind::Held);
    // One merge leads on to the next.
    let third = world.apply(reason("Nobody can say what a price will be.")).unwrap();
    world.merge_by_hand(&second, &third, &[&first]);
    assert_eq!(world.stands(), StandingKind::Held);
    world.apply(reword(&third, "Prices never change."));
    assert_eq!(world.stands(), CHANGED);
    let intents = common::sample().join(".intent/intents.ttl");
    assert_eq!(world.files.kind(&intents), Some(FileKind::File));
}

#[test]
fn a_reversed_decision_takes_the_old_words_of_its_reasons_along() {
    let mut world = World::new();
    let decide = |stance, reason: Option<&str>| Command::TakeStance {
        intent: intent(RUST),
        stance,
        reason: reason.map(str::to_owned),
        by: "Stacey Vetzal".into(),
        at: "2026-12-01T12:00:00Z".parse().unwrap(),
    };
    world.apply(decide(Decision::Declined, Some("Prices never change.")));
    let first = world.model().standing(&intent(RUST)).unwrap().expectations[0].iri.clone();
    let second = world
        .apply(Command::AddLocalReason {
            intent: intent(RUST),
            text: "Prices are fixed.".into(),
            kind: ClaimKind::Expectation,
        })
        .unwrap();
    world.merge_by_hand(&first, &second, &[]);
    let intents = common::sample().join(".intent/intents.ttl");
    assert!(world.files.read(&intents).unwrap().contains("k:wordingAtMerge"));

    world.apply(decide(Decision::Adopted, None));
    let records = world.files.read(&intents).unwrap();
    assert!(!records.contains("Prices") && !records.contains("claim:local"), "{records}");
}

// Whether a failed check has drifted uses the same comparison.

#[test]
fn a_failed_check_on_the_claim_has_drifted_and_after_a_change_it_has_not() {
    let mut world = World::checked();
    let shared = world.shared();
    world.apply(uses(&shared));
    world.apply(looked(Outcome::NotBorneOut));
    assert_eq!(world.stands(), StandingKind::NotHeld { drifted: true });

    let mut world = World::checked();
    let shared = world.shared();
    world.apply(uses(&shared));
    world.apply(reword(&shared, "Tangled logic cannot be tested at all."));
    world.apply(looked(Outcome::NotBorneOut));
    assert_eq!(world.stands(), StandingKind::NotHeld { drifted: false });
}

// The words that are kept are not a claim.

#[test]
fn the_old_words_are_not_a_claim_again() {
    let mut world = World::new();
    let claims = world.model().claim_rows().len();
    let shared = world.new_claim(LEAKS, ClaimKind::Threat);
    assert_eq!(world.model().overview().twin_groups.len(), 1);
    world.apply(uses(&shared));
    for _ in 0..2 {
        let model = world.model();
        assert!(model.claim(&threat(RUST)).is_none());
        assert_eq!(model.claim_rows().len(), claims);
        assert!(model.overview().twin_groups.is_empty());
        assert!(model.claim(&shared).unwrap().same_idea.is_empty());
        world.reopen();
    }
}
