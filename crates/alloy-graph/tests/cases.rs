//! Threats that are cases of broader threats: marking them, merging them,
//! what their pages show, and arranging many of them from a file.
mod common;

use alloy_graph::{
    Draft, GraphStore,
    domain::{
        ClaimKind, DomainModel, StandingGroup, ThreatView,
        arrange::{self, Arrangement, Summary},
        commands::{Command, stage},
    },
    model::NamedNode,
    vocab::{self, Kind},
};
use common::CountingIds;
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

struct World {
    dir: tempfile::TempDir,
    repository: Option<PathBuf>,
    store: GraphStore,
    ids: CountingIds,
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
        let journal = dir.path().join("journal.jsonl");
        let repository = repository.map(|copy| copy(dir.path()));
        let store = match &repository {
            Some(root) => common::build_with_repo(&journal, root, 7),
            None => common::build(&journal, 7),
        };
        Self {
            dir,
            repository,
            store,
            ids: common::ids(9),
        }
    }

    fn journal(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("journal.jsonl")).unwrap_or_default()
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

    fn refusal(&self, command: Command) -> String {
        let mut draft = Draft::default();
        let error = stage(&command, &self.model(), &self.ids, &mut draft).unwrap_err();
        assert!(draft.is_empty(), "a refused command staged something");
        error.to_string()
    }

    /// The sentences of the latest saved edit.
    fn told(&self) -> Vec<String> {
        self.model().activity()[0]
            .sentences
            .iter()
            .map(|sentence| sentence.text.clone())
            .collect()
    }

    fn new_threat(&mut self, text: &str) -> NamedNode {
        self.apply(Command::CreateClaim {
            text: text.into(),
            kind: ClaimKind::Threat,
        })
        .unwrap()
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
        assert!(!common::ask(&world.store, "ASK { ?threat k:caseOf ?broader }"));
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
        world.apply(Command::LinkReason {
            intent: intent(RUST),
            claim: claim.clone(),
        });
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
    world.apply(Command::LinkReason {
        intent: intent(SPARSE),
        claim: broad.clone(),
    });
    // Nothing is recorded about a new one.
    let fresh = world
        .apply(Command::CreateIntent {
            title: "Say what the code does".into(),
            ecosystem: None,
        })
        .unwrap();
    world.apply(Command::LinkReason {
        intent: fresh,
        claim: middle.clone(),
    });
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
    assert_eq!(world.journal().matches("caseOf").count(), 1);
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
    let store = common::build_with_repo(&dir.path().join("journal.jsonl"), &root, 7);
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
    assert!(common::ask(&world.store, "ASK { ?threat k:caseOf ?broader }"));
    assert!(!common::ask(
        &world.store,
        "ASK { ?claim a/rdfs:subClassOf* k:Claim ; ?says ?intent . ?intent a i:Intent }"
    ));
}

// Arranging from a file.

const FILE: &str = r#"
[[threat]]
name = "broad"
text = "People cannot change the system safely."

[[threat]]
name = "middle"
text = "A reader cannot tell what the code does."
case_of = ["broad"]
cases = [
  "craftsperson/isolate-functional-core",
  "craftsperson/rust/isolate-functional-core",
  "craftsperson/document-public-items",
]

[[merge]]
into = "craftsperson/isolate-functional-core"
from = ["craftsperson/rust/isolate-functional-core"]
"#;

impl World {
    fn arrange(&self, file: &str) -> Result<(Draft, Summary), String> {
        let arrangement = Arrangement::parse(file).map_err(|error| error.to_string())?;
        arrange::stage(&arrangement, &self.model(), &self.ids).map_err(|error| error.to_string())
    }
}

#[test]
fn an_arrangement_is_one_edit_and_a_second_time_there_is_nothing_to_do() {
    let mut world = World::new();
    let (draft, summary) = world.arrange(FILE).unwrap();
    // The two merged records rest on one threat, so that is one case.
    assert_eq!(
        summary,
        Summary {
            created: 2,
            merged: 1,
            linked: 3,
            ..Summary::default()
        }
    );
    world.store.commit(&draft).unwrap();
    assert_eq!(world.journal().lines().count(), 1);
    assert_eq!(
        world.told(),
        [
            format!("Merged '{LEAKS}' into '{TANGLED}'"),
            format!("Created the claim '{BROAD}'"),
            format!("Created the claim '{MIDDLE}'"),
            format!("Marked '{MIDDLE}' as a case of '{BROAD}'"),
            format!("Marked 2 threats as cases of '{MIDDLE}'"),
        ]
    );
    let model = world.model();
    let broad = model.claim_rows().iter().find(|row| row.text == BROAD).unwrap().iri.clone();
    assert_eq!(world.guards(&broad).len(), 3);

    let (draft, summary) = world.arrange(FILE).unwrap();
    assert!(draft.is_empty());
    assert_eq!(
        summary,
        Summary {
            reused: 2,
            merged_already: 1,
            linked_already: 3,
            ..Summary::default()
        }
    );
}

#[test]
fn undoing_an_arrangement_is_told_in_the_same_words_turned_round() {
    let mut world = World::new();
    let (draft, _) = world.arrange(FILE).unwrap();
    world.store.commit(&draft).unwrap();
    let id = world.store.change_sets()[0].id;
    let undo = world.store.revert_draft(&id).unwrap();
    world.store.commit(&undo).unwrap();
    assert!(!common::ask(&world.store, "ASK { ?threat k:caseOf ?broader }"));
    let told = world.told();
    assert!(
        told.contains(&format!("2 threats are no longer cases of '{MIDDLE}'")),
        "{told:?}"
    );
}

#[test]
fn an_arrangement_names_everything_wrong_with_it_and_stages_nothing() {
    let mut world = World::new();
    world.apply(Command::AddReason {
        intent: intent(DOCUMENTED),
        text: "A second threat.".into(),
        kind: ClaimKind::Threat,
    });
    let file = r#"
[[threat]]
name = "one"
text = "One."
case_of = ["nobody"]
cases = ["craftsperson/no-such-record", "craftsperson/rust/sparse", "craftsperson/document-public-items"]

[[threat]]
name = "one"
text = " "

[[merge]]
into = "craftsperson/isolate-functional-core"
from = ["craftsperson/rust/isolate-functional-core", "not a key"]

[[merge]]
into = "craftsperson/odd-relation"
from = ["craftsperson/rust/isolate-functional-core"]
"#;
    let error = world.arrange(file).unwrap_err();
    let lines: Vec<&str> = error.lines().collect();
    assert_eq!(
        lines,
        [
            "Two threats are named 'one'.",
            "The threat 'one' has no text.",
            "'one' is a case of 'nobody', and no threat in the file has that name.",
            "The threat of 'craftsperson/rust/isolate-functional-core' is merged into that of 'craftsperson/isolate-functional-core' and into that of 'craftsperson/odd-relation'. It can go into one.",
            "No record has the key 'craftsperson/no-such-record'.",
            "The record 'craftsperson/rust/sparse' rests on no threat.",
            "The record 'craftsperson/document-public-items' rests on 2 threats, so it does not say which one is meant.",
            "No record has the key 'not a key'.",
            "The record 'craftsperson/odd-relation' rests on no threat.",
        ]
    );
}

#[test]
fn an_arrangement_that_goes_in_a_circle_is_refused_with_the_name_it_is_about() {
    let world = World::new();
    let error = world
        .arrange(
            r#"
[[threat]]
name = "one"
text = "One."
case_of = ["two"]

[[threat]]
name = "two"
text = "Two."
case_of = ["one"]
"#,
        )
        .unwrap_err();
    assert_eq!(
        error,
        "'two' cannot be marked as a case. 'One.' is already a case of 'Two.', so this would go in a circle."
    );
}

#[test]
fn a_word_the_format_does_not_have_is_an_error() {
    let world = World::new();
    let error = world
        .arrange("[[threat]]\nname = \"a\"\ntext = \"A.\"\ncase = []\n")
        .unwrap_err();
    assert!(error.starts_with("This is not an arrangement of threats."), "{error}");
    assert!(error.contains("case"), "{error}");
}

#[test]
fn a_broader_threat_does_not_take_over_an_expectation_with_the_same_text() {
    let world = World::new();
    let file = format!("[[threat]]\nname = \"a\"\ntext = \"{EXPECTATION}\"\n");
    let (_, summary) = world.arrange(&file).unwrap();
    assert_eq!((summary.created, summary.reused), (1, 0));
}
