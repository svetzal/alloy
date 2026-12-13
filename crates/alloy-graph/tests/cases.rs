//! Threats that are cases of broader threats: marking them, merging them,
//! what their pages show, and arranging many of them from a file.
mod common;

use alloy_graph::{
    Draft,
    domain::{
        ClaimKind, StandingGroup, ThreatView,
        commands::{Command, stage},
    },
    model::{NamedNode, Term},
    vocab::{self, Kind},
};
use common::{Desk, new_intent};
use std::path::{Path, PathBuf};

const GENERAL: &str = "craftsperson/isolate-functional-core";
const RUST: &str = "craftsperson/rust/isolate-functional-core";
const DOCUMENTED: &str = "craftsperson/document-public-items";
const SPARSE: &str = "craftsperson/rust/sparse";

const TANGLED: &str = "Logic tangled with effects is slow and fragile to test.";
const LEAKS: &str = "Async and I/O types leak into domain functions.";
const EXPECTATION: &str = "Rules will change more often than the systems around them.";
const BROAD: &str = "People cannot change the system safely.";
const MIDDLE: &str = "A reader cannot tell what the code does.";

/// The fixture atlas, which is only read, with edits laid over it.
struct World {
    _dir: tempfile::TempDir,
    repository: Option<PathBuf>,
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

fn threat(key: &str) -> NamedNode {
    vocab::instance(Kind::Claim, &[key, "threat"])
}

fn expectation() -> NamedNode {
    vocab::instance(Kind::Claim, &[GENERAL, "expectation"])
}

fn case(threat: &NamedNode, broader: &NamedNode) -> Command {
    Command::MarkCaseOf {
        threat: threat.clone(),
        broader: broader.clone(),
    }
}

fn no_longer(threat: &NamedNode, broader: &NamedNode) -> Command {
    Command::UnmarkCaseOf {
        threat: threat.clone(),
        broader: broader.clone(),
    }
}

fn merge(from: &NamedNode, into: &NamedNode) -> Command {
    Command::MergeClaims {
        from: from.clone(),
        into: into.clone(),
    }
}

fn texts<'a>(refs: impl IntoIterator<Item = &'a alloy_graph::domain::ClaimRef>) -> Vec<&'a str> {
    refs.into_iter().map(|claim| claim.text.as_str()).collect()
}

impl World {
    fn new() -> Self {
        Self::build(None)
    }

    /// With a copy of the fixture repository open.
    fn with_repository() -> Self {
        Self::build(Some(common::copy_repo))
    }

    fn build(repository: Option<fn(&Path) -> PathBuf>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repository = repository.map(|copy| copy(dir.path()));
        let store = match &repository {
            Some(root) => common::build_with_repo(root, 7),
            None => common::build_fixture(7),
        };
        Self {
            _dir: dir,
            repository,
            desk: Desk::new(store),
        }
    }

    /// The links between threats that are stated anywhere.
    fn links(&self) -> usize {
        let model = self.model();
        let threats = model.claim_rows().iter().filter_map(|row| model.claim(&row.iri)?.threat);
        threats.map(|threat| threat.broader.len()).sum()
    }

    fn new_threat(&mut self, text: &str) -> NamedNode {
        self.new_claim(text, ClaimKind::Threat)
    }

    fn view(&self, threat: &NamedNode) -> ThreatView {
        self.model().claim(threat).unwrap().threat.unwrap()
    }

    fn guards(&self, threat: &NamedNode) -> Vec<String> {
        self.view(threat).guarded_by.into_iter().map(|intent| intent.title).collect()
    }
}

// Marking and undoing.

#[test]
fn a_threat_is_marked_as_a_case_of_several_broader_threats_and_unmarked() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let middle = world.new_threat(MIDDLE);
    world.apply(case(&threat(GENERAL), &broad));
    assert_eq!(world.told(), [format!("Marked '{TANGLED}' as a case of '{BROAD}'")]);
    world.apply(case(&threat(GENERAL), &middle));

    assert_eq!(texts(&world.view(&threat(GENERAL)).broader), [MIDDLE, BROAD]);
    let view = world.view(&broad);
    assert_eq!(texts(view.cases.iter().map(|case| &case.claim)), [TANGLED]);

    world.apply(no_longer(&threat(GENERAL), &broad));
    assert_eq!(world.told(), [format!("'{TANGLED}' is no longer a case of '{BROAD}'")]);
    assert_eq!(texts(&world.view(&threat(GENERAL)).broader), [MIDDLE]);
    assert!(world.view(&broad).cases.is_empty());
    assert_eq!(
        world.refusal(no_longer(&threat(GENERAL), &broad)),
        format!("'{TANGLED}' is not a case of '{BROAD}'.")
    );
}

#[test]
fn several_cases_of_one_threat_are_told_as_one_sentence() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let mut draft = Draft::default();
    for key in [GENERAL, RUST] {
        world.stage(&mut draft, &case(&threat(key), &broad));
    }
    world.keep(draft);
    assert_eq!(world.told(), [format!("Marked 2 threats as cases of '{BROAD}'")]);
    let undo = world.undone();
    world.keep(undo);
    assert_eq!(world.told(), [format!("2 threats are no longer cases of '{BROAD}'")]);
    assert_eq!(world.links(), 0);
}

#[test]
fn only_two_different_threats_are_linked_once_and_never_in_a_circle() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let middle = world.new_threat(MIDDLE);
    let only = format!(
        "Only a threat can be a case of another threat. '{EXPECTATION}' is an expectation."
    );
    assert_eq!(world.refusal(case(&expectation(), &broad)), only);
    assert_eq!(world.refusal(case(&broad, &expectation())), only);
    assert_eq!(world.refusal(case(&intent(GENERAL), &broad)), "That is not a claim.");
    assert_eq!(world.refusal(case(&broad, &broad)), "A threat cannot be a case of itself.");

    world.apply(case(&middle, &broad));
    world.apply(case(&threat(GENERAL), &middle));
    assert_eq!(
        world.refusal(case(&middle, &broad)),
        format!("'{MIDDLE}' is already a case of '{BROAD}'.")
    );
    // One link back, and two.
    assert_eq!(
        world.refusal(case(&broad, &middle)),
        format!("'{MIDDLE}' is already a case of '{BROAD}', so this would go in a circle.")
    );
    assert_eq!(
        world.refusal(case(&broad, &threat(GENERAL))),
        format!("'{TANGLED}' is already a case of '{BROAD}', so this would go in a circle.")
    );
}

#[test]
fn the_choices_offered_are_the_ones_the_command_takes() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let middle = world.new_threat(MIDDLE);
    world.apply(case(&middle, &broad));
    world.apply(case(&threat(GENERAL), &middle));
    let model = world.model();
    for row in model.claim_rows() {
        for (offered, command) in [
            (model.possible_broader(&middle), case(&middle, &row.iri)),
            (model.possible_cases(&middle), case(&row.iri, &middle)),
        ] {
            let offered = offered.iter().any(|choice| choice.iri == row.iri);
            let taken = stage(&command, &model, &world.ids, &mut Draft::default()).is_ok();
            assert_eq!(offered, taken, "{command:?}");
        }
    }
    assert_eq!(model.possible_broader(&middle).len(), 2);
}

#[test]
fn a_linked_threat_keeps_its_kind_until_the_links_are_gone() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let narrow = world.new_threat(MIDDLE);
    world.apply(case(&narrow, &broad));
    for end in [&narrow, &broad] {
        assert_eq!(
            world.refusal(Command::SetClaimKind {
                claim: end.clone(),
                kind: ClaimKind::Expectation,
            }),
            "This is linked to a broader threat or to a case of it. Remove those links before changing its kind."
        );
    }
    world.apply(no_longer(&narrow, &broad));
    world.apply(Command::SetClaimKind {
        claim: narrow.clone(),
        kind: ClaimKind::Expectation,
    });
    assert!(world.model().claim(&narrow).unwrap().threat.is_none());
}

// Merging.

#[test]
fn a_merge_carries_the_links_at_both_ends_once() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let from = world.new_threat("First wording.");
    let into = world.new_threat("Second wording.");
    // Both are a case of the broad threat, and each has a case of its own
    // and one they share.
    world.apply(case(&from, &broad));
    world.apply(case(&into, &broad));
    world.apply(case(&threat(GENERAL), &from));
    world.apply(case(&threat(RUST), &from));
    world.apply(case(&threat(RUST), &into));
    world.apply(merge(&from, &into));

    assert_eq!(world.told(), ["Merged 'First wording.' into 'Second wording.'"]);
    assert_eq!(texts(&world.view(&into).broader), [BROAD]);
    let cases = world.view(&into).cases;
    assert_eq!(texts(cases.iter().map(|case| &case.claim)), [LEAKS, TANGLED]);
    assert_eq!(
        texts(world.view(&broad).cases.iter().map(|case| &case.claim)),
        ["Second wording."]
    );
}

#[test]
fn merging_a_case_into_its_broader_threat_leaves_no_link_to_itself() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    world.apply(case(&threat(GENERAL), &broad));
    let mut other_way = World::new();
    let other_broad = other_way.new_threat(BROAD);
    other_way.apply(case(&threat(GENERAL), &other_broad));

    world.apply(merge(&threat(GENERAL), &broad));
    other_way.apply(merge(&other_broad, &threat(GENERAL)));
    for (world, kept) in [(&world, &broad), (&other_way, &threat(GENERAL))] {
        let view = world.view(kept);
        assert!(view.broader.is_empty() && view.cases.is_empty());
        assert_eq!(world.links(), 0);
        assert_eq!(world.told().len(), 1);
    }
}

#[test]
fn a_merge_that_would_go_in_a_circle_is_refused_both_ways() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let middle = world.new_threat(MIDDLE);
    world.apply(case(&middle, &broad));
    world.apply(case(&threat(GENERAL), &middle));
    // A link straight from one to the other does not make up for the way
    // round by the middle one.
    world.apply(case(&threat(GENERAL), &broad));
    assert_eq!(
        world.refusal(merge(&threat(GENERAL), &broad)),
        format!(
            "One of '{TANGLED}' and '{BROAD}' is a case of the other by way of a third threat, so merging them would go in a circle."
        )
    );
    assert!(world.refusal(merge(&broad, &threat(GENERAL))).contains("go in a circle"));
}

#[test]
fn a_linked_threat_is_not_merged_into_an_expectation() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    world.apply(case(&threat(GENERAL), &broad));
    for linked in [(&threat(GENERAL), TANGLED), (&broad, BROAD)] {
        assert_eq!(
            world.refusal(merge(linked.0, &expectation())),
            format!(
                "'{}' is linked to a broader threat or to a case of it, and '{EXPECTATION}' is an expectation. Remove those links first.",
                linked.1
            )
        );
    }
    // The other way round the links stay on a threat.
    world.apply(merge(&expectation(), &broad));
    assert_eq!(world.view(&broad).cases.len(), 1);
}

// The read model.

#[test]
fn the_intents_that_guard_against_a_broad_threat_are_counted_once_at_any_depth() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let middle = world.new_threat(MIDDLE);
    world.apply(case(&middle, &broad));
    world.apply(case(&threat(GENERAL), &middle));
    world.apply(case(&threat(RUST), &middle));
    // The same threat by a second way, and an intent that rests on two of
    // them and on the broad one itself.
    world.apply(case(&threat(GENERAL), &broad));
    for claim in [&threat(GENERAL), &broad] {
        world.rest(&intent(RUST), claim);
    }
    let view = world.view(&broad);
    assert_eq!(world.guards(&broad).len(), 2);
    let cases: Vec<_> = view
        .cases
        .iter()
        .map(|case| (case.claim.text.as_str(), case.cases, case.intents))
        .collect();
    assert_eq!(cases, [(MIDDLE, 2, 2), (TANGLED, 0, 2)]);
    // No repository is open, so nothing is said about one.
    assert!(view.here.is_none() && view.cases.iter().all(|case| case.here.is_none()));
    // What rests on it directly is still told apart.
    assert_eq!(world.model().claim(&broad).unwrap().depended_on_by.len(), 1);
}

#[test]
fn a_threat_with_cases_is_not_unused() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    let unused = |world: &World| texts(&world.model().overview().unused_claims).len();
    assert_eq!(unused(&world), 1);
    world.apply(case(&threat(GENERAL), &broad));
    assert_eq!(unused(&world), 0);
    let model = world.model();
    assert!(model.claim(&broad).unwrap().issues.is_empty());
    let row = model.claim_rows().iter().find(|row| row.iri == broad).unwrap();
    assert!(row.broad() && row.cases == 1 && row.used_by == 0);
}

#[test]
fn the_guarding_intents_are_counted_by_how_they_stand_in_the_open_codebase() {
    let mut world = World::with_repository();
    let broad = world.new_threat(BROAD);
    let middle = world.new_threat(MIDDLE);
    world.apply(case(&middle, &broad));
    for key in [GENERAL, RUST, DOCUMENTED] {
        world.apply(case(&threat(key), &middle));
    }
    // Declined in the fixture repository.
    world.rest(&intent(SPARSE), &broad);
    // Nothing is recorded about a new one.
    let fresh = world
        .apply(Command::CreateIntent(Box::new(new_intent(
            "craftsperson/say-what-the-code-does",
            "Say what the code does",
        ))))
        .unwrap();
    world.rest(&fresh, &middle);
    let view = world.view(&broad);
    let here = view.here.unwrap();
    assert_eq!(
        here.groups,
        [
            (StandingGroup::NeedsAttention, 3),
            (StandingGroup::SetAside, 1)
        ]
    );
    assert_eq!(here.no_record, 1);
    assert_eq!(here.words(), "3 need attention, 1 declined or put off, 1 with nothing recorded");
    assert_eq!(
        view.cases[0].here.as_ref().unwrap().words(),
        "3 need attention, 1 with nothing recorded"
    );
    assert_eq!(view.guarded_by.len(), 5);
}

#[test]
fn a_codebases_own_threat_counts_for_the_intent_it_shares() {
    let mut world = World::with_repository();
    let broad = world.new_threat(BROAD);
    let own = world
        .apply(Command::AddLocalReason {
            intent: intent(RUST),
            text: "Prices leak into the rates service.".into(),
            kind: ClaimKind::Threat,
        })
        .unwrap();
    world.apply(case(&own, &broad));
    world.apply(case(&threat(RUST), &broad));
    let view = world.view(&broad);
    assert_eq!(view.cases.len(), 2);
    assert_eq!(view.guarded_by.len(), 1);
    assert_eq!(view.guarded_by[0].iri, intent(RUST));
    // What is said about the codebase's own threat is in its own records.
    let records =
        std::fs::read_to_string(world.repository.as_ref().unwrap().join(".intent/intents.ttl"))
            .unwrap();
    assert_eq!(records.matches("k:caseOf").count(), 1);
}

#[test]
fn links_that_go_in_a_circle_in_a_file_are_read_without_hanging() {
    let dir = tempfile::tempdir().unwrap();
    let root = common::repo_with(
        dir.path(),
        &[(
            "records.ttl",
            r#"@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix claim: <https://vetzal.com/id/claim/> .
claim:craftsperson.isolate-functional-core.threat
    k:caseOf claim:craftsperson.rust.isolate-functional-core.threat ,
        claim:craftsperson.isolate-functional-core.threat ,
        claim:craftsperson.isolate-functional-core.expectation .
claim:craftsperson.rust.isolate-functional-core.threat
    k:caseOf claim:craftsperson.isolate-functional-core.threat .
"#,
        )],
    );
    let store = common::build_with_repo(&root, 7);
    assert!(common::ask(&store, "ASK { ?a k:caseOf ?b . ?b k:caseOf ?a FILTER (?a != ?b) }"));
    let model = store.domain().unwrap();
    for (key, other) in [(GENERAL, LEAKS), (RUST, TANGLED)] {
        let view = model.claim(&threat(key)).unwrap().threat.unwrap();
        // A link to itself or to something that is no threat is passed over.
        assert_eq!(texts(&view.broader), [other]);
        assert_eq!(texts(view.cases.iter().map(|case| &case.claim)), [other]);
        assert_eq!(view.guarded_by.len(), 2);
    }
    // A circle can be taken apart.
    let mut draft = Draft::default();
    let ids = common::ids(9);
    stage(&no_longer(&threat(RUST), &threat(GENERAL)), &model, &ids, &mut draft).unwrap();
    let model = model.with_draft(&draft);
    assert!(model.claim(&threat(RUST)).unwrap().threat.unwrap().broader.is_empty());
}

#[test]
fn a_link_between_threats_is_not_a_change_to_the_intents_that_rest_on_them() {
    let mut world = World::with_repository();
    let broad = world.new_threat(BROAD);
    let before: Vec<_> =
        [GENERAL, RUST].map(|key| world.model().intent_fingerprint(&intent(key))).into();
    world.apply(case(&threat(GENERAL), &broad));
    world.apply(case(&threat(RUST), &threat(GENERAL)));
    let after: Vec<_> =
        [GENERAL, RUST].map(|key| world.model().intent_fingerprint(&intent(key))).into();
    assert!(before.iter().all(Option::is_some));
    assert_eq!(before, after);
    world.apply(no_longer(&threat(GENERAL), &broad));
    assert_eq!(world.model().intent_fingerprint(&intent(GENERAL)), before[0]);
}

#[test]
fn knowledge_still_never_points_at_intent() {
    let mut world = World::new();
    let broad = world.new_threat(BROAD);
    world.apply(case(&threat(GENERAL), &broad));
    assert_eq!(world.links(), 1);
    let model = world.model();
    for statement in world.edits.adds() {
        let names_an_intent =
            matches!(&statement.object, Term::NamedNode(node) if model.is_intent(node));
        assert!(!names_an_intent, "{statement}");
    }
}
