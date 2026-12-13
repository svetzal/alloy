//! The domain layer: the read model, the implications, the commands and the
//! sentences that describe a change.
mod common;

use alloy_graph::{
    Draft, Statement,
    domain::{
        Backing, ClaimIssue, ClaimKind, IntentIssue, Origin, Sameness, Status,
        commands::{BackingInput, Command, IntentField, Stance},
        new_intent::NewIntent,
    },
    model::{Literal, NamedNode, Term},
    vocab,
};
use common::{Desk, evidence as asks, new_intent, sentences};

const GENERAL_TITLE: &str = "Isolate the functional core";
const RUST_TITLE: &str = "Isolate the functional core in Rust";
const SPARSE_TITLE: &str = "A record with one field";
const THREAT: &str = "Logic tangled with effects is slow and fragile to test.";
const EXPECTATION: &str = "Rules will change more often than the systems around them.";
const COST: &str = "Data must be passed in and out of the core explicitly.";

fn general() -> NamedNode {
    vocab::instance(vocab::Kind::Intent, &["craftsperson/isolate-functional-core"])
}

fn rust() -> NamedNode {
    vocab::instance(vocab::Kind::Intent, &["craftsperson/rust/isolate-functional-core"])
}

fn sparse() -> NamedNode {
    vocab::instance(vocab::Kind::Intent, &["craftsperson/rust/sparse"])
}

fn claim(slot: &str) -> NamedNode {
    vocab::instance(vocab::Kind::Claim, &["craftsperson/isolate-functional-core", slot])
}

fn note(text: &str) -> Term {
    Literal::new_simple_literal(text).into()
}

/// The fixture atlas, which is only read, with edits laid over it.
struct World(Desk);

impl std::ops::Deref for World {
    type Target = Desk;

    fn deref(&self) -> &Desk {
        &self.0
    }
}

impl std::ops::DerefMut for World {
    fn deref_mut(&mut self) -> &mut Desk {
        &mut self.0
    }
}

impl World {
    fn new() -> Self {
        Self(Desk::new(common::build_fixture(7)))
    }

    /// The sentences a command gives when staged alone.
    fn tells(&self, command: Command) -> Vec<String> {
        let mut draft = Draft::default();
        self.stage(&mut draft, &command);
        sentences(&self.model().with_draft(&draft), &draft)
    }

    /// Rest an intent on one more threat.
    fn reason(&mut self, intent: &NamedNode, text: &str) -> NamedNode {
        let claim = self.new_claim(text, ClaimKind::Threat);
        self.rest(intent, &claim);
        claim
    }
}

fn titles(refs: &[alloy_graph::domain::IntentRef]) -> Vec<&str> {
    refs.iter().map(|intent| intent.title.as_str()).collect()
}

// The read model.

#[test]
fn an_intent_view_reads_every_section_of_a_full_record() {
    let view = World::new().model().intent(&general()).unwrap();
    assert_eq!(view.title.value, GENERAL_TITLE);
    assert_eq!(view.ecosystem, "general");
    assert_eq!(view.category.as_deref(), Some("architecture"));
    assert_eq!(view.tags, ["functional-core", "testing"]);
    assert!(view.strategy.unwrap().value.starts_with("Keep decisions in pure functions"));
    assert!(view.capability.unwrap().value.starts_with("Business rules can be tested"));
    let reasons: Vec<_> = view.reasons.iter().map(|r| (r.kind, r.text.value.as_str())).collect();
    assert_eq!(
        reasons,
        [
            (ClaimKind::Threat, THREAT),
            (ClaimKind::Expectation, EXPECTATION)
        ]
    );
    assert_eq!(view.costs[0].text.value, COST);
    assert_eq!(view.costs[0].kind, ClaimKind::Cost);
    assert_eq!(view.evidence.len(), 1);
    assert_eq!(view.evidence[0].kind.as_deref(), Some("Code review"));
    assert_eq!(view.evidence[0].required, Some(true));
    let languages: Vec<_> = view.examples.iter().map(|e| e.language.as_str()).collect();
    assert_eq!(languages, ["python", "rust"]);
    assert!(view.examples[0].bad.is_none() && view.examples[1].bad.is_some());
    assert_eq!(view.status.unwrap().value, "hypothesized");
    assert_eq!(view.confidence.unwrap().0, 0.9);
    assert_eq!(titles(&view.specialized_by), [RUST_TITLE]);
    assert_eq!(view.sources.len(), 2);
    assert_eq!(view.sources[0].kind.as_deref(), Some("Document"));
    assert_eq!(view.project.as_deref(), Some("fixture"));
    assert_eq!(view.applies_to, ["docs/core.md", "docs/shell.md"]);
    assert_eq!(view.imported_from.as_deref(), Some("craftsperson/isolate-functional-core"));
    assert!(view.issues.is_empty() && view.history.is_empty());
    assert_eq!(view.title.origin, Origin::Imported);
}

#[test]
fn an_intent_view_shows_what_it_specializes_and_relations_from_both_sides() {
    let model = World::new().model();
    let view = model.intent(&rust()).unwrap();
    assert_eq!(view.ecosystem, "rust");
    assert_eq!(titles(&view.specializes), [GENERAL_TITLE]);
    assert_eq!(titles(&view.related), [SPARSE_TITLE]);
    assert_eq!(view.evidence[0].language.as_deref(), Some("rust"));
    assert_eq!(view.evidence[0].run.as_deref(), Some("checks/rust/core-has-no-io.py"));
    assert_eq!(view.confidence.unwrap().0, 1.0);
    // The other side of the relation sees it too.
    assert_eq!(titles(&model.intent(&sparse()).unwrap().related), [RUST_TITLE]);
}

#[test]
fn an_intent_with_only_a_title_has_empty_sections_and_one_issue() {
    let view = World::new().model().intent(&sparse()).unwrap();
    assert_eq!(view.title.value, SPARSE_TITLE);
    assert!(view.has_title);
    assert!(view.strategy.is_none() && view.capability.is_none());
    assert!(view.reasons.is_empty() && view.costs.is_empty() && view.evidence.is_empty());
    assert!(view.examples.is_empty() && view.sources.is_empty() && view.tags.is_empty());
    assert!(view.status.is_none() && view.confidence.is_none());
    assert_eq!(view.issues, [IntentIssue::NoReasons]);
}

#[test]
fn a_claim_with_only_text_has_empty_sections_and_is_unused() {
    let mut world = World::new();
    let created = world.new_claim("Small modules are easier to review.", ClaimKind::Expectation);
    let view = world.model().claim(&created).unwrap();
    assert_eq!(view.text.value, "Small modules are easier to review.");
    assert_eq!(view.kind, ClaimKind::Expectation);
    assert!(view.supported_by.is_empty());
    assert!(view.contested_by.is_empty() && view.depended_on_by.is_empty());
    assert!(view.accepted_by.is_empty() && view.same_idea.is_empty());
    assert!(!view.imported);
    assert_eq!(view.issues, [ClaimIssue::Unused]);
}

#[test]
fn a_resource_of_another_kind_has_no_intent_or_claim_view() {
    let model = World::new().model();
    assert!(model.intent(&claim("threat")).is_none());
    assert!(model.claim(&general()).is_none());
}

#[test]
fn list_rows_carry_the_counts_and_markers_the_lists_need() {
    let model = World::new().model();
    let rows = model.intent_rows();
    assert_eq!(rows.len(), 5);
    let row = rows.iter().find(|row| row.iri == general()).unwrap();
    assert_eq!((row.reasons, row.flags.any(), row.edited), (2, false, false));
    assert!(rows.iter().find(|row| row.iri == sparse()).unwrap().flags.no_reasons);
    let claims = model.claim_rows();
    assert_eq!(claims.len(), 8);
    assert!(claims.iter().all(|row| row.used_by == 1 && row.twins == 0 && !row.contested));
    assert_eq!(model.ecosystems(), ["general", "rust"]);
    assert_eq!(model.categories(), ["architecture"]);
    assert_eq!(model.tags(), ["functional-core", "rust", "testing"]);
    assert_eq!(model.overview().intents, 5);
    assert_eq!(model.overview().claims_by_kind[&ClaimKind::Cost], 2);
}

#[test]
fn a_staged_value_is_pending_and_the_rest_is_as_it_was_read() {
    let world = World::new();
    let mut draft = Draft::default();
    world.stage(
        &mut draft,
        &Command::SetIntentText {
            intent: general(),
            field: IntentField::Title,
            text: "Keep the core pure".into(),
        },
    );
    let model = world.model().with_draft(&draft);
    let view = model.intent(&general()).unwrap();
    assert_eq!(view.title.value, "Keep the core pure");
    assert_eq!(view.title.origin, Origin::Pending);
    assert_eq!(view.strategy.unwrap().origin, Origin::Imported);
    assert!(model.intent_rows().iter().find(|row| row.iri == general()).unwrap().edited);
}

// The implications.

#[test]
fn intents_with_nothing_to_rest_on_have_no_recorded_reasons() {
    let model = World::new().model();
    assert_eq!(
        titles(&model.overview().without_reasons),
        ["A record with an unmapped relation", SPARSE_TITLE]
    );
    assert_eq!(
        IntentIssue::NoReasons.sentence(),
        "No recorded reasons. Nothing says why this intent exists."
    );
}

#[test]
fn an_intent_resting_on_a_contested_claim_is_flagged_with_the_claim_and_the_contest() {
    let mut world = World::new();
    world.say([(
        claim("threat"),
        vocab::k("contestedBy"),
        note("Fast in-memory fakes make it cheap enough."),
    )]);
    let model = world.model();
    let view = model.intent(&general()).unwrap();
    let [
        IntentIssue::RestsOnContested {
            claim,
            contested_by,
        },
    ] = &view.issues[..]
    else {
        panic!("expected one contested reason, got {:?}", view.issues);
    };
    assert_eq!(claim.text, THREAT);
    assert_eq!(contested_by[0].text(), "Fast in-memory fakes make it cheap enough.");
    assert_eq!(
        view.issues[0].sentence(),
        format!(
            "Rests on the contested reason '{THREAT}', which is contested by 'Fast in-memory fakes make it cheap enough.'"
        )
    );
    assert_eq!(view.reasons[0].contested_by.len(), 1);
    assert!(
        model
            .intent_rows()
            .iter()
            .find(|row| row.iri == general())
            .unwrap()
            .flags
            .contested
    );
    let (intent, claims) = &model.overview().resting_on_contested[0];
    assert_eq!((intent.title.as_str(), claims[0].text.as_str()), (GENERAL_TITLE, THREAT));
    assert_eq!(model.claim(&claim.iri).unwrap().issues, [ClaimIssue::Contested]);
}

#[test]
fn a_replaced_intent_and_what_still_specializes_it_are_both_flagged() {
    let mut world = World::new();
    let new = world
        .apply(Command::CreateIntent(Box::new(new_intent(
            "craftsperson/keep-decisions-pure",
            "Keep decisions pure",
        ))))
        .unwrap();
    world.apply(Command::ReplaceIntent {
        old: general(),
        new: new.clone(),
    });
    let model = world.model();

    let old = model.intent(&general()).unwrap();
    assert_eq!(titles(&old.superseded_by), ["Keep decisions pure"]);
    assert_eq!(old.issues[0].sentence(), "Replaced by 'Keep decisions pure'.");
    assert_eq!(titles(&model.intent(&new).unwrap().supersedes), [GENERAL_TITLE]);

    let specializer = model.intent(&rust()).unwrap();
    assert!(specializer.specializes[0].replaced);
    assert_eq!(
        specializer.issues[0].sentence(),
        format!(
            "Specializes a replaced intent, '{GENERAL_TITLE}'. Consider moving to its replacement, 'Keep decisions pure'."
        )
    );
    let rows = model.intent_rows();
    assert!(rows.iter().find(|row| row.iri == general()).unwrap().flags.replaced);
    assert!(rows.iter().find(|row| row.iri == rust()).unwrap().flags.specializes_replaced);
    let (replaced, still) = &model.overview().replaced_still_specialized[0];
    assert_eq!((replaced.title.as_str(), titles(still)), (GENERAL_TITLE, vec![RUST_TITLE]));
}

#[test]
fn a_claim_no_intent_uses_is_unused_unless_it_backs_another_claim() {
    let mut world = World::new();
    assert!(world.model().overview().unused_claims.is_empty());
    world.unsay(&general(), vocab::i("restsOn"), &claim("threat"));
    let model = world.model();
    assert_eq!(model.overview().unused_claims[0].text, THREAT);
    assert_eq!(model.claim(&claim("threat")).unwrap().issues, [ClaimIssue::Unused]);

    world.say([(claim("expectation"), vocab::k("supportedBy"), claim("threat").into())]);
    assert!(world.model().overview().unused_claims.is_empty());
}

#[test]
fn a_claim_several_intents_use_is_shared_and_names_them() {
    let mut world = World::new();
    world.rest(&rust(), &claim("threat"));
    let model = world.model();
    let view = model.claim(&claim("threat")).unwrap();
    assert_eq!(titles(&view.depended_on_by), [GENERAL_TITLE, RUST_TITLE]);
    assert_eq!(view.issues, [ClaimIssue::Shared { intents: 2 }]);
    assert_eq!(
        view.issues[0].sentence(),
        "2 intents use this. Weakening it affects all of them."
    );
    let shared = &model.overview().shared_claims;
    assert_eq!((shared[0].0.text.as_str(), shared[0].1), (THREAT, 2));
    let card = &model.intent(&general()).unwrap().reasons[0];
    assert_eq!(card.shared_with, 1);
}

#[test]
fn claims_with_the_same_or_nearly_the_same_text_are_grouped() {
    let mut world = World::new();
    assert!(world.model().overview().twin_groups.is_empty());
    let exact = world.reason(&sparse(), THREAT);
    let near = world.reason(&sparse(), "logic tangled with effects is slow, and fragile to test");
    let model = world.model();

    let groups = &model.overview().twin_groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].claims.len(), 3);
    assert!(!groups[0].exact);

    let view = model.claim(&claim("threat")).unwrap();
    let mut found: Vec<_> = view.same_idea.iter().map(|(c, s)| (c.iri.clone(), *s)).collect();
    found.sort_by_key(|(iri, _)| iri.as_str().to_owned());
    let mut expected = vec![
        (exact, Sameness::Identical),
        (near, Sameness::NearlyIdentical),
    ];
    expected.sort_by_key(|(iri, _)| iri.as_str().to_owned());
    assert_eq!(found, expected);
    assert!(view.issues.contains(&ClaimIssue::Twins {
        identical: 1,
        near: 1
    }));
    assert_eq!(
        model.claim_rows().iter().find(|row| row.iri == claim("threat")).unwrap().twins,
        2
    );
}

#[test]
fn knowledge_never_points_at_intent() {
    let mut world = World::new();
    let commands = [
        Command::AddReason {
            intent: sparse(),
            text: "A new reason.".into(),
            kind: ClaimKind::Expectation,
        },
        Command::RecordCost {
            intent: sparse(),
            text: "A new cost.".into(),
        },
    ];
    let mut draft = Draft::default();
    for command in &commands {
        world.stage(&mut draft, command);
    }
    let effective = world.model().with_draft(&draft);
    for statement in draft.adds() {
        let about_a_claim = effective.claim_kind(&statement.subject).is_some();
        let points_at_an_intent = matches!(
            &statement.object,
            Term::NamedNode(node) if effective.is_intent(node)
        );
        assert!(!(about_a_claim && points_at_an_intent), "{statement}");
    }
    // The dependents of a claim are derived from what the intents say.
    world.keep(draft);
    world.say([(rust(), vocab::i("accepts"), claim("tradeoff").into())]);
    let view = world.model().claim(&claim("tradeoff")).unwrap();
    assert_eq!(titles(&view.accepted_by), [GENERAL_TITLE, RUST_TITLE]);
}

// The commands.

#[test]
fn a_new_intent_has_everything_that_was_given_for_it() {
    let mut world = World::new();
    let key = "craftsperson/rust/keep-modules-small";
    let created = world
        .apply(Command::CreateIntent(Box::new(new_intent(key, "  Keep modules small "))))
        .unwrap();
    let view = world.model().intent(&created).unwrap();
    assert_eq!(
        (view.title.value.as_str(), view.ecosystem.as_str()),
        ("Keep modules small", "rust")
    );
    assert_eq!(view.category.as_deref(), Some("architecture"));
    assert_eq!(view.status.unwrap().value, "proposed");
    let reasons: Vec<_> = view.reasons.iter().map(|card| card.text.value.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "A large module hides its mistakes.",
            "Modules are read more than written."
        ]
    );
    assert_eq!(view.costs[0].text.value, "There are more files.");
    assert_eq!(view.evidence[0].recorded_kind.as_deref(), Some("review"));
    assert!(view.issues.is_empty());
}

#[test]
fn a_new_intent_with_something_missing_or_a_key_that_is_taken_is_refused() {
    let world = World::new();
    let refusal = |change: &dyn Fn(&mut NewIntent)| {
        let mut new = new_intent("craftsperson/keep-modules-small", "Keep modules small");
        change(&mut new);
        world.refusal(Command::CreateIntent(Box::new(new)))
    };
    let empty = [
        (refusal(&|new| new.title = "  ".into()), "A title"),
        (refusal(&|new| new.id.clear()), "The id"),
        (refusal(&|new| new.category.clear()), "The category"),
        (refusal(&|new| new.strategy.clear()), "What we do"),
        (refusal(&|new| new.capability.clear()), "What it gives us"),
        (refusal(&|new| new.threat.clear()), "What goes wrong otherwise"),
        (refusal(&|new| new.expectation.clear()), "What we expect to be true"),
        (refusal(&|new| new.tradeoff.clear()), "What it costs"),
        (refusal(&|new| new.evidence.kind.clear()), "The kind of the evidence"),
        (
            refusal(&|new| new.evidence.description.clear()),
            "The description of the evidence",
        ),
    ];
    for (refusal, what) in empty {
        assert_eq!(refusal, format!("{what} cannot be empty."));
    }
    assert_eq!(
        refusal(&|new| new.key = "craftsperson/rust/sparse".into()),
        "The catalogue has intents/craftsperson/rust/sparse.toml already. Choose another name for the file."
    );
    for key in [
        "craftsperson/a.b",
        "craftsperson/",
        "alone",
        "craftsperson/../x",
    ] {
        assert!(refusal(&|new| new.key = key.into()).contains("cannot be the name of a file"));
    }
    assert!(refusal(&|new| new.category = "a b".into()).contains("cannot be a category"));
    assert_eq!(
        refusal(&|new| new.confidence = Some(1.5)),
        "Confidence is a number from 0 to 1."
    );
}

#[test]
fn what_is_proposed_for_a_new_intent_follows_its_neighbours() {
    let model = World::new().model();
    assert_eq!(model.collections(), ["craftsperson"]);
    for (ecosystem, key) in [
        ("general", "craftsperson/x"),
        ("rust", "craftsperson/rust/x"),
        ("elixir", "craftsperson/elixir/x"),
    ] {
        assert_eq!(model.key_for("craftsperson", ecosystem, "x"), key);
        assert_eq!(model.proposed_id(key), "fixture.intent.x");
    }
}

#[test]
fn intent_text_fields_can_be_set_changed_and_cleared_but_a_title_cannot_be_empty() {
    let mut world = World::new();
    let set = |intent: NamedNode, field, text: &str| Command::SetIntentText {
        intent,
        field,
        text: text.into(),
    };
    world.apply(set(general(), IntentField::Title, "Keep the core pure"));
    world.apply(set(general(), IntentField::Strategy, ""));
    world.apply(set(general(), IntentField::Capability, "Rules run without a database."));
    world.apply(set(sparse(), IntentField::Capability, "A new capability."));
    world.apply(set(rust(), IntentField::Capability, " "));
    let model = world.model();
    let view = model.intent(&general()).unwrap();
    assert_eq!(view.title.value, "Keep the core pure");
    assert!(view.strategy.is_none());
    assert_eq!(view.capability.unwrap().value, "Rules run without a database.");
    assert_eq!(model.intent(&sparse()).unwrap().capability.unwrap().value, "A new capability.");
    assert!(model.intent(&rust()).unwrap().capability.is_none());

    assert_eq!(
        world.refusal(set(general(), IntentField::Title, "")),
        "A title cannot be empty."
    );
    assert_eq!(
        world.refusal(set(claim("threat"), IntentField::Strategy, "x")),
        "That is not an intent."
    );
}

#[test]
fn setting_a_field_to_what_it_already_says_stages_nothing() {
    let world = World::new();
    let mut draft = Draft::default();
    world.stage(
        &mut draft,
        &Command::SetIntentText {
            intent: general(),
            field: IntentField::Title,
            text: GENERAL_TITLE.into(),
        },
    );
    assert!(draft.is_empty());
}

#[test]
fn a_reason_and_a_cost_are_added_with_a_text_and_each_by_its_own_command() {
    let mut world = World::new();
    world.apply(Command::AddReason {
        intent: sparse(),
        text: "Sleeps make tests flaky.".into(),
        kind: ClaimKind::Threat,
    });
    world.apply(Command::RecordCost {
        intent: sparse(),
        text: "More files to read.".into(),
    });
    let view = world.model().intent(&sparse()).unwrap();
    assert_eq!(view.reasons[0].text.value, "Sleeps make tests flaky.");
    assert_eq!(view.costs[0].text.value, "More files to read.");
    let reason = |text: &str, kind| Command::AddReason {
        intent: sparse(),
        text: text.into(),
        kind,
    };
    assert_eq!(
        world.refusal(reason("x", ClaimKind::Cost)),
        "A cost is not a reason. Record it as a cost instead."
    );
    assert_eq!(
        world.refusal(reason("", ClaimKind::Expectation)),
        "The text of a claim cannot be empty."
    );
}

#[test]
fn a_reason_can_be_added_linked_and_removed() {
    let mut world = World::new();
    let added = world.reason(&sparse(), "Sleeps make tests flaky.");
    world.apply(Command::LinkReason {
        intent: sparse(),
        claim: claim("expectation"),
    });
    let view = world.model().intent(&sparse()).unwrap();
    let texts: Vec<_> = view.reasons.iter().map(|card| card.text.value.as_str()).collect();
    assert_eq!(texts, ["Sleeps make tests flaky.", EXPECTATION]);
    assert!(view.issues.is_empty());

    world.apply(Command::RemoveReason {
        intent: sparse(),
        claim: added.clone(),
    });
    assert_eq!(world.model().intent(&sparse()).unwrap().reasons.len(), 1);
    // The claim itself stays.
    assert!(world.model().claim(&added).is_some());

    assert_eq!(
        world.refusal(Command::LinkReason {
            intent: sparse(),
            claim: claim("expectation")
        }),
        format!("'{SPARSE_TITLE}' already rests on that reason.")
    );
    assert_eq!(
        world.refusal(Command::LinkReason {
            intent: sparse(),
            claim: claim("tradeoff")
        }),
        format!("'{COST}' is a cost, not a reason. Accept it as a cost instead.")
    );
    assert_eq!(
        world.refusal(Command::RemoveReason {
            intent: sparse(),
            claim: added
        }),
        format!("'{SPARSE_TITLE}' does not rest on that reason.")
    );
    assert_eq!(
        world.refusal(Command::AddReason {
            intent: sparse(),
            text: "x".into(),
            kind: ClaimKind::Cost
        }),
        "A cost is not a reason. Record it as a cost instead."
    );
    assert_eq!(
        world.refusal(Command::AddReason {
            intent: sparse(),
            text: String::new(),
            kind: ClaimKind::Threat
        }),
        "The text of a claim cannot be empty."
    );
    assert_eq!(
        world.refusal(Command::LinkReason {
            intent: sparse(),
            claim: general()
        }),
        "That is not a claim."
    );
}

#[test]
fn a_cost_can_be_recorded_accepted_and_no_longer_accepted() {
    let mut world = World::new();
    world.apply(Command::RecordCost {
        intent: sparse(),
        text: "More files to read.".into(),
    });
    world.apply(Command::AcceptCost {
        intent: sparse(),
        claim: claim("tradeoff"),
    });
    let costs = world.model().intent(&sparse()).unwrap().costs;
    assert_eq!(costs.len(), 2);
    assert_eq!(costs.iter().find(|card| card.text.value == COST).unwrap().shared_with, 1);

    world.apply(Command::StopAccepting {
        intent: sparse(),
        claim: claim("tradeoff"),
    });
    assert_eq!(world.model().intent(&sparse()).unwrap().costs.len(), 1);

    assert_eq!(
        world.refusal(Command::AcceptCost {
            intent: sparse(),
            claim: claim("threat")
        }),
        format!("Only a cost can be accepted. '{THREAT}' is a threat.")
    );
    assert_eq!(
        world.refusal(Command::AcceptCost {
            intent: general(),
            claim: claim("tradeoff")
        }),
        format!("'{GENERAL_TITLE}' already accepts that cost.")
    );
    assert_eq!(
        world.refusal(Command::StopAccepting {
            intent: sparse(),
            claim: claim("tradeoff")
        }),
        format!("'{SPARSE_TITLE}' does not accept that cost.")
    );
}

#[test]
fn evidence_can_be_added_changed_and_removed() {
    let mut world = World::new();
    let evidence = world
        .apply(Command::AddEvidence {
            intent: sparse(),
            input: asks("review", "A test fails when the rule is broken.", false),
        })
        .unwrap();
    let view = world.model().intent(&sparse()).unwrap();
    assert_eq!(view.evidence[0].required, Some(false));

    world.apply(Command::EditEvidence {
        evidence: evidence.clone(),
        input: asks("review", "A test fails when the rule breaks.", true),
    });
    let view = world.model().intent(&sparse()).unwrap();
    assert_eq!(
        view.evidence[0].description.as_ref().unwrap().value,
        "A test fails when the rule breaks."
    );
    assert_eq!(view.evidence[0].required, Some(true));

    world.apply(Command::RemoveEvidence {
        intent: sparse(),
        evidence: evidence.clone(),
    });
    assert!(world.model().intent(&sparse()).unwrap().evidence.is_empty());

    assert_eq!(
        world.refusal(Command::AddEvidence {
            intent: sparse(),
            input: asks("review", " ", true),
        }),
        "The description of the evidence cannot be empty."
    );
    assert_eq!(
        world.refusal(Command::EditEvidence {
            evidence: general(),
            input: asks("review", "x", true),
        }),
        "That is not a piece of evidence."
    );
    assert_eq!(
        world.refusal(Command::RemoveEvidence {
            intent: sparse(),
            evidence
        }),
        format!("'{SPARSE_TITLE}' does not ask for that evidence.")
    );
}

#[test]
fn an_intent_specializes_one_parent_and_never_in_a_circle() {
    let mut world = World::new();
    world.apply(Command::SetSpecializes {
        intent: rust(),
        parent: Some(sparse()),
    });
    assert_eq!(titles(&world.model().intent(&rust()).unwrap().specializes), [SPARSE_TITLE]);
    world.apply(Command::SetSpecializes {
        intent: rust(),
        parent: None,
    });
    assert!(world.model().intent(&rust()).unwrap().specializes.is_empty());

    world.apply(Command::SetSpecializes {
        intent: rust(),
        parent: Some(general()),
    });
    assert_eq!(
        world.refusal(Command::SetSpecializes {
            intent: general(),
            parent: Some(rust())
        }),
        format!(
            "'{RUST_TITLE}' already specializes '{GENERAL_TITLE}', so this would go in a circle."
        )
    );
    assert_eq!(
        world.refusal(Command::SetSpecializes {
            intent: rust(),
            parent: Some(general())
        }),
        format!("'{RUST_TITLE}' already specializes '{GENERAL_TITLE}'.")
    );
    assert_eq!(
        world.refusal(Command::SetSpecializes {
            intent: rust(),
            parent: Some(rust())
        }),
        "An intent cannot specialize itself."
    );
}

#[test]
fn two_intents_can_be_marked_related_once_and_unmarked_from_either_side() {
    let mut world = World::new();
    world.apply(Command::MarkRelated {
        intent: general(),
        other: sparse(),
    });
    let model = world.model();
    assert_eq!(titles(&model.intent(&general()).unwrap().related), [SPARSE_TITLE]);
    assert_eq!(
        world.refusal(Command::MarkRelated {
            intent: sparse(),
            other: general()
        }),
        "Those two are already marked as related."
    );
    assert_eq!(
        world.refusal(Command::MarkRelated {
            intent: sparse(),
            other: sparse()
        }),
        "An intent cannot be related to itself."
    );
    world.apply(Command::UnmarkRelated {
        intent: sparse(),
        other: general(),
    });
    assert!(world.model().intent(&general()).unwrap().related.is_empty());
    assert_eq!(
        world.refusal(Command::UnmarkRelated {
            intent: sparse(),
            other: general()
        }),
        "Those two are not marked as related."
    );
}

#[test]
fn an_intent_cannot_replace_itself_or_what_already_replaced_it() {
    let mut world = World::new();
    world.apply(Command::ReplaceIntent {
        old: general(),
        new: sparse(),
    });
    assert_eq!(
        world.refusal(Command::ReplaceIntent {
            old: general(),
            new: sparse()
        }),
        format!("'{SPARSE_TITLE}' already replaces '{GENERAL_TITLE}'.")
    );
    assert_eq!(
        world.refusal(Command::ReplaceIntent {
            old: sparse(),
            new: general()
        }),
        format!(
            "'{SPARSE_TITLE}' already replaces '{GENERAL_TITLE}', so this would go in a circle."
        )
    );
    assert_eq!(
        world.refusal(Command::ReplaceIntent {
            old: general(),
            new: general()
        }),
        "An intent cannot replace itself."
    );
    assert_eq!(
        world.refusal(Command::ReplaceIntent {
            old: general(),
            new: claim("threat")
        }),
        "That is not an intent."
    );
    let undo = Command::UndoReplacement {
        old: general(),
        new: sparse(),
    };
    world.apply(undo.clone());
    assert_eq!(
        world.told(),
        [format!(
            "'{SPARSE_TITLE}' no longer replaces '{GENERAL_TITLE}'"
        )]
    );
    assert!(world.model().intent(&general()).unwrap().superseded_by.is_empty());
    assert_eq!(
        world.refusal(undo),
        format!("'{SPARSE_TITLE}' does not replace '{GENERAL_TITLE}'.")
    );
}

#[test]
fn a_claim_can_be_reworded_but_not_emptied() {
    let mut world = World::new();
    let reword = |claim: NamedNode, text: &str| Command::SetClaimText {
        claim,
        text: text.into(),
    };
    world.apply(reword(claim("threat"), "Tangled logic is slow to test."));
    let view = world.model().claim(&claim("threat")).unwrap();
    assert_eq!(view.text.value, "Tangled logic is slow to test.");
    assert_eq!(view.text.origin, Origin::Pending);
    assert_eq!(
        world.refusal(reword(claim("threat"), "")),
        "The text of a claim cannot be empty."
    );
    assert_eq!(world.refusal(reword(general(), "x")), "That is not a claim.");
}

#[test]
fn a_claim_can_be_created_reworded_and_given_another_kind() {
    let mut world = World::new();
    world.apply(Command::SetClaimText {
        claim: claim("threat"),
        text: "Tangled logic is slow to test.".into(),
    });
    world.apply(Command::SetClaimKind {
        claim: claim("threat"),
        kind: ClaimKind::Expectation,
    });
    let view = world.model().claim(&claim("threat")).unwrap();
    assert_eq!(
        (view.text.value.as_str(), view.kind),
        ("Tangled logic is slow to test.", ClaimKind::Expectation)
    );
    assert_eq!(view.text.origin, Origin::Pending);

    assert_eq!(
        world.refusal(Command::SetClaimKind {
            claim: claim("threat"),
            kind: ClaimKind::Expectation
        }),
        "'Tangled logic is slow to test.' is already an expectation."
    );
    assert_eq!(
        world.refusal(Command::SetClaimKind {
            claim: claim("threat"),
            kind: ClaimKind::Cost
        }),
        "Intents rest on this as a reason. Remove it from them before making it a cost."
    );
    assert_eq!(
        world.refusal(Command::SetClaimKind {
            claim: claim("tradeoff"),
            kind: ClaimKind::Threat
        }),
        "Intents accept this as a cost. Stop accepting it there before changing its kind."
    );
    assert_eq!(
        world.refusal(Command::SetClaimText {
            claim: claim("threat"),
            text: String::new()
        }),
        "The text of a claim cannot be empty."
    );
    assert_eq!(
        world.refusal(Command::CreateClaim {
            text: " ".into(),
            kind: ClaimKind::Expectation
        }),
        "The text of a claim cannot be empty."
    );
}

#[test]
fn a_resource_that_is_only_a_claim_is_no_claim_and_no_reason() {
    let mut world = World::new();
    // A record file can state anything. A claim that is no threat, no
    // expectation and no cost has no place on a page.
    let bare = vocab::instance(vocab::Kind::Claim, &["bare"]);
    world.say([
        (bare.clone(), vocab::rdf("type"), vocab::k("Claim").into()),
        (
            bare.clone(),
            vocab::k("statement"),
            Literal::new_simple_literal("Small modules are easier to review.").into(),
        ),
        (sparse(), vocab::i("restsOn"), bare.clone().into()),
    ]);

    let model = world.model();
    assert!(model.claim(&bare).is_none());
    assert_eq!(model.claim_kind(&bare), None);
    assert!(model.claim_rows().iter().all(|row| row.iri != bare));
    let view = model.intent(&sparse()).unwrap();
    assert!(view.reasons.is_empty());
    assert_eq!(view.issues, [IntentIssue::NoReasons]);
    assert!(model.overview().without_reasons.iter().any(|intent| intent.iri == sparse()));
    assert_eq!(
        world.refusal(Command::SetClaimText {
            claim: bare,
            text: "Small modules are easier to read.".into()
        }),
        "That is not a claim."
    );
}

#[test]
fn a_claim_shows_what_supports_and_contests_it_and_what_is_marked_as_the_same_idea() {
    let mut world = World::new();
    world.say([
        (claim("threat"), vocab::k("supportedBy"), note("Seen in three projects.")),
        (claim("threat"), vocab::k("contestedBy"), claim("expectation").into()),
        (claim("threat"), vocab::skos("closeMatch"), claim("expectation").into()),
    ]);
    let model = world.model();
    let view = model.claim(&claim("threat")).unwrap();
    assert_eq!(view.supported_by, [Backing::Note("Seen in three projects.".into())]);
    assert_eq!(view.contested_by[0].text(), EXPECTATION);
    // Both ends show a mark that is recorded at one.
    for (end, other) in [("threat", EXPECTATION), ("expectation", THREAT)] {
        let same = model.claim(&claim(end)).unwrap().same_idea;
        assert_eq!((same[0].0.text.as_str(), same[0].1), (other, Sameness::Marked));
    }
    assert_eq!(model.claim_rows().len(), 8);
}

#[test]
fn a_claim_takes_support_and_contests() {
    let mut world = World::new();
    world.apply(Command::Back {
        claim: claim("threat"),
        stance: Stance::Supports,
        by: BackingInput::Note("Seen in three projects.".into()),
    });
    world.apply(Command::Back {
        claim: claim("threat"),
        stance: Stance::Contests,
        by: BackingInput::Claim(claim("expectation")),
    });
    let view = world.model().claim(&claim("threat")).unwrap();
    assert_eq!(view.supported_by, [Backing::Note("Seen in three projects.".into())]);
    assert_eq!(view.contested_by[0].text(), EXPECTATION);

    let back = |by| Command::Back {
        claim: claim("threat"),
        stance: Stance::Contests,
        by,
    };
    assert_eq!(
        world.refusal(back(BackingInput::Claim(claim("expectation")))),
        "That is already recorded."
    );
    assert_eq!(
        world.refusal(back(BackingInput::Claim(claim("threat")))),
        "A claim cannot support or contest itself."
    );
    assert_eq!(
        world.refusal(back(BackingInput::Note("  ".into()))),
        "The note cannot be empty."
    );
    assert_eq!(world.refusal(back(BackingInput::Claim(general()))), "That is not a claim.");
}

#[test]
fn two_claims_can_be_marked_as_the_same_idea_and_both_stay() {
    let mut world = World::new();
    world.apply(Command::MarkSameIdea {
        claim: claim("threat"),
        other: claim("expectation"),
    });
    let model = world.model();
    let view = model.claim(&claim("expectation")).unwrap();
    assert_eq!(view.same_idea[0].0.text, THREAT);
    assert_eq!(view.same_idea[0].1, Sameness::Marked);
    assert_eq!(model.claim_rows().len(), 8);
    assert_eq!(
        world.refusal(Command::MarkSameIdea {
            claim: claim("expectation"),
            other: claim("threat")
        }),
        "Those two are already marked as the same idea."
    );
    assert_eq!(
        world.refusal(Command::MarkSameIdea {
            claim: claim("threat"),
            other: claim("threat")
        }),
        "A claim is already the same idea as itself."
    );
}

#[test]
fn merging_moves_every_user_and_everything_said_to_the_claim_that_stays() {
    let mut world = World::new();
    let twin = world.reason(&sparse(), THREAT);
    world.rest(&rust(), &twin);
    world.say([
        (twin.clone(), vocab::k("supportedBy"), note("Seen in three projects.")),
        (claim("expectation"), vocab::k("supportedBy"), twin.clone().into()),
        (twin.clone(), vocab::skos("closeMatch"), claim("threat").into()),
    ]);
    world.apply(Command::MergeClaims {
        from: twin.clone(),
        into: claim("threat"),
    });
    let model = world.model();
    assert!(model.claim(&twin).is_none());
    let kept = model.claim(&claim("threat")).unwrap();
    assert_eq!(titles(&kept.depended_on_by), [SPARSE_TITLE, GENERAL_TITLE, RUST_TITLE]);
    assert_eq!(kept.supported_by, [Backing::Note("Seen in three projects.".into())]);
    assert_eq!(kept.merged_from, 1);
    assert!(kept.same_idea.is_empty());
    assert_eq!(model.claim(&claim("expectation")).unwrap().supported_by[0].text(), THREAT);
    assert!(model.overview().twin_groups.is_empty());
    assert_eq!(model.intent(&sparse()).unwrap().reasons[0].claim, claim("threat"));
}

#[test]
fn a_merge_is_refused_for_one_claim_or_across_costs_and_reasons() {
    let world = World::new();
    assert_eq!(
        world.refusal(Command::MergeClaims {
            from: claim("threat"),
            into: claim("threat")
        }),
        "A claim cannot be merged into itself."
    );
    assert_eq!(
        world.refusal(Command::MergeClaims {
            from: claim("threat"),
            into: claim("tradeoff")
        }),
        "A cost can only be merged into another cost."
    );
    assert_eq!(
        world.refusal(Command::MergeClaims {
            from: general(),
            into: claim("threat")
        }),
        "That is not a claim."
    );
}

#[test]
fn an_intent_takes_a_status_and_a_confidence_from_zero_to_one() {
    let mut world = World::new();
    for status in Status::ALL {
        world.apply(Command::SetStatus {
            intent: sparse(),
            status: Some(status),
            confidence: Some(0.4),
        });
        let view = world.model().intent(&sparse()).unwrap();
        assert_eq!(view.status.unwrap().value, status.word());
        assert_eq!(view.confidence.unwrap().0, 0.4);
    }
    world.apply(Command::SetStatus {
        intent: sparse(),
        status: None,
        confidence: None,
    });
    let view = world.model().intent(&sparse()).unwrap();
    assert!(view.status.is_none() && view.confidence.is_none());
    for confidence in [1.5, -0.1, f64::NAN] {
        assert_eq!(
            world.refusal(Command::SetStatus {
                intent: sparse(),
                status: None,
                confidence: Some(confidence)
            }),
            "Confidence is a number from 0 to 1."
        );
    }
}

#[test]
fn commands_staged_one_after_another_see_each_other() {
    let world = World::new();
    let mut draft = Draft::default();
    let new = new_intent("craftsperson/keep-modules-small", "Keep modules small");
    let created = world.stage(&mut draft, &Command::CreateIntent(Box::new(new))).unwrap();
    let statements = draft.adds().len();
    world.stage(
        &mut draft,
        &Command::SetIntentText {
            intent: created.clone(),
            field: IntentField::Title,
            text: "Keep modules tiny".into(),
        },
    );
    let effective = world.model().with_draft(&draft);
    assert_eq!(effective.intent(&created).unwrap().title.value, "Keep modules tiny");
    // The first title was never saved, so the draft holds only the last one.
    assert_eq!(draft.adds().len(), statements);
    assert!(draft.removes().is_empty());
}

// The descriptions.

#[test]
fn each_command_is_told_as_one_plain_sentence() {
    let mut world = World::new();
    let twin = world.reason(&sparse(), THREAT);
    let other = world.reason(&sparse(), "Sleeps make tests flaky.");
    let evidence = world
        .apply(Command::AddEvidence {
            intent: sparse(),
            input: asks("review", "A test fails.", true),
        })
        .unwrap();
    let cases: Vec<(Command, String)> = vec![
        (
            Command::CreateIntent(Box::new(new_intent(
                "craftsperson/keep-modules-small",
                "Keep modules small",
            ))),
            "Created the intent 'Keep modules small'".into(),
        ),
        (
            Command::SetIntentText {
                intent: general(),
                field: IntentField::Title,
                text: "Keep the core pure".into(),
            },
            format!("Renamed '{GENERAL_TITLE}' to 'Keep the core pure'"),
        ),
        (
            Command::SetIntentText {
                intent: general(),
                field: IntentField::Strategy,
                text: "Other".into(),
            },
            format!("Changed the strategy of '{GENERAL_TITLE}'"),
        ),
        (
            Command::SetIntentText {
                intent: sparse(),
                field: IntentField::Strategy,
                text: "New".into(),
            },
            format!("Set the strategy of '{SPARSE_TITLE}'"),
        ),
        (
            Command::SetIntentText {
                intent: general(),
                field: IntentField::Strategy,
                text: String::new(),
            },
            format!("Cleared the strategy of '{GENERAL_TITLE}'"),
        ),
        (
            Command::SetIntentText {
                intent: general(),
                field: IntentField::Capability,
                text: "Other".into(),
            },
            format!("Changed what '{GENERAL_TITLE}' gives us"),
        ),
        (
            Command::SetIntentText {
                intent: sparse(),
                field: IntentField::Capability,
                text: "New".into(),
            },
            format!("Set what '{SPARSE_TITLE}' gives us"),
        ),
        (
            Command::SetIntentText {
                intent: general(),
                field: IntentField::Capability,
                text: String::new(),
            },
            format!("Cleared what '{GENERAL_TITLE}' gives us"),
        ),
        (
            Command::AddReason {
                intent: sparse(),
                text: "A new reason.".into(),
                kind: ClaimKind::Threat,
            },
            format!("Added the reason 'A new reason.' to '{SPARSE_TITLE}'"),
        ),
        (
            Command::LinkReason {
                intent: rust(),
                claim: claim("threat"),
            },
            format!("Linked '{RUST_TITLE}' to the reason '{THREAT}'"),
        ),
        (
            Command::RemoveReason {
                intent: general(),
                claim: claim("threat"),
            },
            format!("Removed the reason '{THREAT}' from '{GENERAL_TITLE}'"),
        ),
        (
            Command::RecordCost {
                intent: sparse(),
                text: "A new cost.".into(),
            },
            format!("Recorded the cost 'A new cost.' for '{SPARSE_TITLE}'"),
        ),
        (
            Command::AcceptCost {
                intent: rust(),
                claim: claim("tradeoff"),
            },
            format!("'{RUST_TITLE}' now accepts the cost '{COST}'"),
        ),
        (
            Command::StopAccepting {
                intent: general(),
                claim: claim("tradeoff"),
            },
            format!("'{GENERAL_TITLE}' no longer accepts the cost '{COST}'"),
        ),
        (
            Command::AddEvidence {
                intent: rust(),
                input: asks("review", "A check passes.", true),
            },
            format!("Added the evidence 'A check passes.' to '{RUST_TITLE}'"),
        ),
        (
            Command::EditEvidence {
                evidence: evidence.clone(),
                input: asks("review", "A test fails loudly.", false),
            },
            format!("Changed the evidence 'A test fails loudly.' for '{SPARSE_TITLE}'"),
        ),
        (
            Command::RemoveEvidence {
                intent: sparse(),
                evidence,
            },
            format!("Removed the evidence 'A test fails.' from '{SPARSE_TITLE}'"),
        ),
        (
            Command::SetSpecializes {
                intent: sparse(),
                parent: Some(general()),
            },
            format!("'{SPARSE_TITLE}' now specializes '{GENERAL_TITLE}'"),
        ),
        (
            Command::SetSpecializes {
                intent: rust(),
                parent: Some(sparse()),
            },
            format!("Changed what '{RUST_TITLE}' specializes to '{SPARSE_TITLE}'"),
        ),
        (
            Command::SetSpecializes {
                intent: rust(),
                parent: None,
            },
            format!("'{RUST_TITLE}' no longer specializes '{GENERAL_TITLE}'"),
        ),
        (
            Command::MarkRelated {
                intent: general(),
                other: sparse(),
            },
            format!("Marked '{GENERAL_TITLE}' and '{SPARSE_TITLE}' as related"),
        ),
        (
            Command::UnmarkRelated {
                intent: sparse(),
                other: rust(),
            },
            format!("'{RUST_TITLE}' and '{SPARSE_TITLE}' are no longer marked as related"),
        ),
        (
            Command::ReplaceIntent {
                old: general(),
                new: sparse(),
            },
            format!("Replaced '{GENERAL_TITLE}' with '{SPARSE_TITLE}'"),
        ),
        (
            Command::CreateClaim {
                text: "A lone claim.".into(),
                kind: ClaimKind::Expectation,
            },
            "Created the claim 'A lone claim.'".into(),
        ),
        (
            Command::SetClaimText {
                claim: claim("threat"),
                text: "Tangled logic is slow.".into(),
            },
            format!("Reworded '{THREAT}' to 'Tangled logic is slow.'"),
        ),
        (
            Command::SetClaimKind {
                claim: claim("threat"),
                kind: ClaimKind::Expectation,
            },
            format!("Changed '{THREAT}' to an expectation"),
        ),
        (
            Command::Back {
                claim: claim("threat"),
                stance: Stance::Supports,
                by: BackingInput::Note("Seen in three projects.".into()),
            },
            format!("Recorded that 'Seen in three projects.' supports '{THREAT}'"),
        ),
        (
            Command::Back {
                claim: claim("threat"),
                stance: Stance::Contests,
                by: BackingInput::Claim(claim("expectation")),
            },
            format!("Recorded that '{EXPECTATION}' contests '{THREAT}'"),
        ),
        (
            Command::MarkSameIdea {
                claim: claim("threat"),
                other: claim("expectation"),
            },
            format!("Marked '{THREAT}' and '{EXPECTATION}' as the same idea"),
        ),
        (
            Command::MergeClaims {
                from: twin,
                into: claim("threat"),
            },
            format!("Merged an identical claim into '{THREAT}'"),
        ),
        (
            Command::MergeClaims {
                from: other,
                into: claim("threat"),
            },
            format!("Merged 'Sleeps make tests flaky.' into '{THREAT}'"),
        ),
        (
            Command::SetStatus {
                intent: general(),
                status: Some(Status::Accepted),
                confidence: Some(0.5),
            },
            format!("Changed the status or confidence of '{GENERAL_TITLE}'"),
        ),
    ];
    for (command, expected) in cases {
        assert_eq!(world.tells(command.clone()), [expected], "{command:?}");
    }
}

#[test]
fn several_merges_into_one_claim_are_told_as_one_sentence() {
    let mut world = World::new();
    let twins: Vec<NamedNode> = (0..3).map(|_| world.reason(&sparse(), THREAT)).collect();
    let mut draft = Draft::default();
    for twin in &twins {
        world.stage(
            &mut draft,
            &Command::MergeClaims {
                from: twin.clone(),
                into: claim("threat"),
            },
        );
    }
    let effective = world.model().with_draft(&draft);
    assert_eq!(sentences(&effective, &draft), [format!("Merged 3 claims into '{THREAT}'")]);
    assert_eq!(effective.intent(&sparse()).unwrap().reasons.len(), 1);
}

#[test]
fn anything_unrecognised_is_counted_per_resource_and_named_by_its_title() {
    let world = World::new();
    let mut draft = Draft::default();
    for object in ["\"one\"", "\"two\""] {
        draft.stage_add(
            Statement::parse(
                common::INTENT,
                "<http://www.w3.org/2000/01/rdf-schema#comment>",
                object,
            )
            .unwrap(),
        );
    }
    draft.stage_add(
        Statement::parse(
            "<https://example.com/unknown>",
            "<https://example.com/p>",
            "<https://example.com/o>",
        )
        .unwrap(),
    );
    assert_eq!(
        sentences(&world.model().with_draft(&draft), &draft),
        [
            format!("Changed 2 other facts about '{GENERAL_TITLE}'"),
            "Changed 1 other fact about an unnamed item".to_owned()
        ]
    );
}

#[test]
fn no_sentence_or_refusal_shows_an_address_or_a_prefixed_name() {
    let mut world = World::new();
    let nameless = vocab::instance(vocab::Kind::Intent, &["authored", "nameless"]);
    world.say([(nameless.clone(), vocab::rdf("type"), vocab::i("Intent").into())]);
    let mut draft = Draft::default();
    world.stage(
        &mut draft,
        &Command::MarkRelated {
            intent: nameless.clone(),
            other: sparse(),
        },
    );
    world.stage(
        &mut draft,
        &Command::SetSpecializes {
            intent: nameless,
            parent: Some(general()),
        },
    );
    let told = sentences(&world.model().with_draft(&draft), &draft);
    assert_eq!(told[0], format!("an untitled intent now specializes '{GENERAL_TITLE}'"));
    for text in told {
        for banned in ["http", "id:", "i:", "k:", "<"] {
            assert!(!text.contains(banned), "{text}");
        }
    }
}
