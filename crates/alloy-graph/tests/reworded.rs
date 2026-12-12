//! A merge of two claims of the same kind says that their two texts say the
//! same thing. An intent that was checked on the first text was checked
//! against what it asks now, so it does not read as changed. That holds for
//! the two texts as they stood at the merge, and for nothing else.
mod common;

use alloy_graph::{
    Draft, GraphStore,
    domain::{
        ClaimKind, DomainModel, Outcome, StandingKind,
        commands::{Command, IntentField, stage},
    },
    model::NamedNode,
    vocab::{self, Kind},
};
use chrono::{TimeZone, Utc};
use common::{CountingIds, FixedRevision, build_from, copy_atlas, repo_with};
use std::path::{Path, PathBuf};

const GENERAL: &str = "craftsperson/isolate-functional-core";
const RUST: &str = "craftsperson/rust/isolate-functional-core";
const LEAKS: &str = "Async and I/O types leak into domain functions.";
const TANGLED: &str = "Logic tangled with effects is slow and fragile to test.";
const CHANGED: StandingKind = StandingKind::IntentChanged {
    earlier: Some(Outcome::BorneOut),
};

struct World {
    dir: tempfile::TempDir,
    atlas: PathBuf,
    root: PathBuf,
    store: GraphStore,
    ids: CountingIds,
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

fn merge(from: &NamedNode, into: &NamedNode) -> Command {
    Command::MergeClaims {
        from: from.clone(),
        into: into.clone(),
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
        at: Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap(),
    }
}

fn store(dir: &Path, atlas: &Path, root: &Path, seed: u32) -> GraphStore {
    build_from(atlas, &dir.join("journal.jsonl"), root, seed, FixedRevision::at(Some("abc123")))
}

impl World {
    /// The fixture atlas, and a repository with no records.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let atlas = copy_atlas(dir.path());
        let root = repo_with(dir.path(), &[]);
        let store = store(dir.path(), &atlas, &root, 7);
        Self {
            dir,
            atlas,
            root,
            store,
            ids: common::ids(9),
        }
    }

    /// The same, with the Rust intent found held before anything is merged.
    fn checked() -> Self {
        let mut world = Self::new();
        world.apply(looked(Outcome::BorneOut));
        world
    }

    /// Build again from what is on disk, as a later start of the program.
    fn reopen(&mut self) {
        self.store = store(self.dir.path(), &self.atlas, &self.root, 8);
    }

    fn model(&self) -> DomainModel {
        self.store.domain().unwrap()
    }

    fn apply(&mut self, command: Command) -> Option<NamedNode> {
        let mut draft = Draft::default();
        let created = stage(&command, &self.model(), &self.ids, &mut draft).unwrap();
        self.store.commit(&draft).unwrap();
        created
    }

    fn new_claim(&mut self, text: &str, kind: ClaimKind) -> NamedNode {
        self.apply(Command::CreateClaim {
            text: text.into(),
            kind,
        })
        .unwrap()
    }

    /// Change one text of an atlas record on disk.
    fn rewrite(&self, key: &str, from: &str, to: &str) {
        let path = self.atlas.join("intents").join(format!("{key}.toml"));
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains(from), "the record has the text");
        std::fs::write(path, before.replace(from, to)).unwrap();
    }

    /// How the Rust intent stands. It is the same after a rebuild from the
    /// files, so nothing it rests on is held in memory only.
    #[track_caller]
    fn stands(&mut self) -> StandingKind {
        let kind = |world: &Self| world.model().standing(&intent(RUST)).unwrap().kind;
        let live = kind(self);
        self.reopen();
        assert_eq!(live, kind(self), "a rebuild gives the same answer");
        live
    }
}

// A merge of two claims of one kind is only a rewording.

#[test]
fn a_check_made_before_a_merge_still_counts_after_it() {
    for outcome in [Outcome::BorneOut, Outcome::NotBorneOut] {
        let mut world = World::new();
        world.apply(looked(outcome));
        let before = world.stands();
        let asked = world.model().intent_fingerprint(&intent(RUST));
        world.apply(merge(&threat(RUST), &threat(GENERAL)));
        assert_eq!(world.stands(), before);
        let model = world.model();
        assert!(!model.standing(&intent(RUST)).unwrap().observation.unwrap().intent_changed);
        // The intent does rest on the other text now. Its recorded
        // fingerprint is accepted, not made to look the same.
        assert_ne!(model.intent_fingerprint(&intent(RUST)), asked);
    }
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
fn an_unsaved_merge_reads_as_it_will_when_it_is_saved() {
    let world = World::checked();
    let mut draft = Draft::default();
    let command = merge(&threat(RUST), &threat(GENERAL));
    stage(&command, &world.model(), &world.ids, &mut draft).unwrap();
    let kind = |model: DomainModel| model.standing(&intent(RUST)).unwrap().kind;
    assert_eq!(kind(world.model().with_draft(&draft)), StandingKind::HeldUnrecorded);
}

#[test]
fn costs_and_expectations_are_reworded_by_a_merge_too() {
    let mut world = World::checked();
    for slot in ["expectation", "tradeoff"] {
        world.apply(merge(&claim(RUST, slot), &claim(GENERAL, slot)));
        assert_eq!(world.stands(), StandingKind::HeldUnrecorded, "{slot}");
    }
}

// It holds for the two texts as they stood at the merge.

#[test]
fn a_later_edit_of_the_claim_that_stayed_is_a_change() {
    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(reword(&threat(GENERAL), "Tangled logic cannot be tested at all."));
    assert_eq!(world.stands(), CHANGED);
    // Put back in the same words, it says what the merge said it says.
    world.apply(reword(&threat(GENERAL), TANGLED));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn a_later_edit_of_the_atlas_record_of_either_claim_is_a_change() {
    for (key, text) in [(GENERAL, TANGLED), (RUST, LEAKS)] {
        let mut world = World::checked();
        world.apply(merge(&threat(RUST), &threat(GENERAL)));
        world.rewrite(key, text, "No crate may name an async runtime.");
        world.reopen();
        assert_eq!(world.stands(), CHANGED, "{key}");
        world.rewrite(key, "No crate may name an async runtime.", text);
        world.reopen();
        assert_eq!(world.stands(), StandingKind::HeldUnrecorded, "{key}");
    }
}

#[test]
fn a_merge_says_nothing_about_a_text_the_claim_had_before_it() {
    // The check was made on the first text. The record then changed, and the
    // merge was made on the second.
    let mut world = World::checked();
    world.rewrite(RUST, LEAKS, "No crate may name an async runtime.");
    world.reopen();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    assert_eq!(world.stands(), CHANGED);
    // Putting the record back does not make the merge one of the first text.
    world.rewrite(RUST, "No crate may name an async runtime.", LEAKS);
    world.reopen();
    assert_eq!(world.stands(), CHANGED);

    // The same with an edit made in the app.
    let mut world = World::checked();
    world.apply(reword(&threat(RUST), "No crate may name an async runtime."));
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn editing_the_text_of_a_claim_is_a_change_as_before() {
    let mut world = World::checked();
    world.apply(reword(&threat(RUST), TANGLED));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn any_other_change_to_the_intent_is_a_change_with_or_without_a_merge() {
    for merged in [false, true] {
        for change in [
            Command::SetIntentText {
                intent: intent(RUST),
                field: IntentField::Strategy,
                text: "No core crate may name an I/O crate.".into(),
            },
            Command::AddReason {
                intent: intent(RUST),
                text: "Tests need a network.".into(),
                kind: ClaimKind::Threat,
            },
            reword(&claim(RUST, "expectation"), "Integrations will double."),
        ] {
            let mut world = World::checked();
            if merged {
                world.apply(merge(&threat(RUST), &threat(GENERAL)));
            }
            world.apply(change);
            assert_eq!(world.stands(), CHANGED);
        }
    }
}

#[test]
fn a_merge_into_a_claim_of_another_kind_is_a_change() {
    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &claim(GENERAL, "expectation")));
    assert_eq!(world.stands(), CHANGED);
    // And so it stays when the claim then takes the first kind.
    world.apply(Command::SetClaimKind {
        claim: claim(GENERAL, "expectation"),
        kind: ClaimKind::Threat,
    });
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn a_claim_that_takes_another_kind_after_the_merge_is_a_change() {
    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(Command::SetClaimKind {
        claim: threat(GENERAL),
        kind: ClaimKind::Expectation,
    });
    assert_eq!(world.stands(), CHANGED);
}

// Several merges.

#[test]
fn one_merge_leads_on_to_the_next() {
    let mut world = World::checked();
    let last = world.new_claim("Nobody can test the rules.", ClaimKind::Threat);
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(merge(&threat(GENERAL), &last));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    // A check made between the two counts as well.
    let mut between = World::new();
    let last = between.new_claim("Nobody can test the rules.", ClaimKind::Threat);
    between.apply(merge(&threat(RUST), &threat(GENERAL)));
    between.apply(looked(Outcome::BorneOut));
    between.apply(merge(&threat(GENERAL), &last));
    assert_eq!(between.stands(), StandingKind::HeldUnrecorded);
    // The text at the end is what every merge in the row led to.
    world.apply(reword(&last, "The rules cannot be read."));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn an_edit_between_two_merges_breaks_the_row() {
    let mut world = World::checked();
    let last = world.new_claim("Nobody can test the rules.", ClaimKind::Threat);
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(reword(&threat(GENERAL), "The rules are slow to build."));
    world.apply(merge(&threat(GENERAL), &last));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn a_row_with_a_claim_of_another_kind_in_it_is_a_change() {
    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &claim(GENERAL, "expectation")));
    let last = world.new_claim("Rules change weekly.", ClaimKind::Expectation);
    world.apply(merge(&claim(GENERAL, "expectation"), &last));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn several_claims_merged_into_one_each_count() {
    let mut world = World::checked();
    for text in [
        "Tests are slow.",
        "Tests are flaky.",
        "Tests need a network.",
    ] {
        let other = world.new_claim(text, ClaimKind::Threat);
        world.apply(merge(&other, &threat(GENERAL)));
    }
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn several_claims_of_one_intent_each_merged_elsewhere_count_together() {
    let mut world = World::checked();
    for slot in ["threat", "expectation", "tradeoff"] {
        world.apply(merge(&claim(RUST, slot), &claim(GENERAL, slot)));
    }
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    // One of them no longer says what it said at its merge.
    world.apply(reword(&claim(GENERAL, "tradeoff"), "Everything takes twice as long."));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn an_intent_that_rested_on_both_claims_is_not_changed_by_their_merge() {
    let mut world = World::new();
    world.apply(Command::LinkReason {
        intent: intent(RUST),
        claim: threat(GENERAL),
    });
    world.apply(looked(Outcome::BorneOut));
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
}

#[test]
fn what_the_codebase_states_for_an_intent_can_be_reworded_by_a_merge() {
    let mut world = World::new();
    world.apply(Command::TakeStance {
        intent: intent(RUST),
        stance: alloy_graph::domain::Decision::Adopted,
        reason: None,
        by: "Stacey Vetzal".into(),
        at: Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap(),
    });
    let reason = |text: &str| Command::AddLocalReason {
        intent: intent(RUST),
        text: text.into(),
        kind: ClaimKind::Expectation,
    };
    let first = world.apply(reason("Prices change often.")).unwrap();
    let second = world.apply(reason("Pricing rules change every quarter.")).unwrap();
    world.apply(looked(Outcome::BorneOut));
    // Both claims are in the repository's own records, so the merge is too.
    world.apply(merge(&first, &second));
    assert_eq!(world.stands(), StandingKind::Held);
    let records = std::fs::read_to_string(world.root.join(".intent/intents.ttl")).unwrap();
    assert!(
        records.contains("k:rewordedAs \"Pricing rules change every quarter.\""),
        "{records}"
    );
    world.apply(reword(&second, "Prices never change."));
    assert_eq!(world.stands(), CHANGED);
}

#[test]
fn undoing_a_merge_leaves_the_check_as_good_as_it_was() {
    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    let undo = Draft::inverse_of(world.store.change_sets().last().unwrap());
    world.store.commit(&undo).unwrap();
    assert_eq!(world.stands(), StandingKind::HeldUnrecorded);
    assert!(world.model().claim(&threat(RUST)).is_some());
    let model = world.model();
    let told: Vec<&str> = model.activity()[0]
        .sentences
        .iter()
        .map(|sentence| sentence.text.as_str())
        .collect();
    assert_eq!(
        told,
        [
            format!("Undid the merge of '{LEAKS}' into '{TANGLED}'"),
            format!("Added the reason '{LEAKS}' to 'Isolate the functional core in Rust'"),
            format!("Removed the reason '{TANGLED}' from 'Isolate the functional core in Rust'"),
        ]
    );
    // A check made while the two were one was of the second text, and the
    // person has since said that the merge does not hold.
    let mut world = World::new();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(looked(Outcome::BorneOut));
    let merged = world.store.change_sets().last().unwrap();
    world.store.commit(&Draft::inverse_of(merged)).unwrap();
    assert_eq!(world.stands(), CHANGED);
}

// Whether a failed check has drifted uses the same comparison.

#[test]
fn a_failed_check_after_a_merge_has_drifted_and_after_a_change_it_has_not() {
    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(looked(Outcome::NotBorneOut));
    assert_eq!(world.stands(), StandingKind::NotHeld { drifted: true });

    let mut world = World::checked();
    world.apply(merge(&threat(RUST), &threat(GENERAL)));
    world.apply(reword(&threat(GENERAL), "Tangled logic cannot be tested at all."));
    world.apply(looked(Outcome::NotBorneOut));
    assert_eq!(world.stands(), StandingKind::NotHeld { drifted: false });
}

// The text that a merge keeps is not a claim.

#[test]
fn the_kept_text_of_a_merged_claim_is_not_a_claim_again() {
    let mut world = World::new();
    let claims = world.model().claim_rows().len();
    let twin = world.new_claim(TANGLED, ClaimKind::Threat);
    assert_eq!(world.model().overview().twin_groups.len(), 1);
    world.apply(merge(&twin, &threat(GENERAL)));
    for _ in 0..2 {
        let model = world.model();
        assert!(model.claim(&twin).is_none());
        assert_eq!(model.claim_rows().len(), claims);
        assert!(model.overview().twin_groups.is_empty());
        assert!(model.claim(&threat(GENERAL)).unwrap().same_idea.is_empty());
        world.reopen();
    }
    let told: Vec<String> =
        world.model().activity()[0].sentences.iter().map(|s| s.text.clone()).collect();
    assert_eq!(told, [format!("Merged an identical claim into '{TANGLED}'")]);
}

#[test]
fn a_claim_made_and_merged_away_in_one_edit_is_told_as_one_merge() {
    let world = World::new();
    let mut draft = Draft::default();
    let base = world.model();
    let create = Command::CreateClaim {
        text: "Tests are slow.".into(),
        kind: ClaimKind::Threat,
    };
    let made = stage(&create, &base, &world.ids, &mut draft).unwrap().unwrap();
    let command = merge(&made, &threat(GENERAL));
    stage(&command, &base.with_draft(&draft), &world.ids, &mut draft).unwrap();
    let told: Vec<String> = base
        .with_draft(&draft)
        .describe_draft(&draft)
        .into_iter()
        .map(|sentence| sentence.text)
        .collect();
    assert_eq!(told, [format!("Merged 'Tests are slow.' into '{TANGLED}'")]);
}
