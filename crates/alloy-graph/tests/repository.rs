//! A repository's own records: reading them, how each intent stands in the
//! codebase, the commands that change them, where each edit is written, and
//! recording what checks found.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    Draft, Error, GraphStore, Inputs, Revision, TreeEntry,
    domain::{
        ClaimKind, Decision, DomainModel, Doubt, LeftOut, Measure, MeasureValue, Outcome, Standing,
        StandingGroup, StandingKind,
        check::{self, Report, Run, Summary, Verdict as Found},
        commands::{Command, FindingInput, IntentField, stage},
        new_intent::EvidenceInput,
        resolve::{Tree, Verdict},
        shared::NewClaim,
    },
    files::{FileGateway, MemoryFiles},
    model::NamedNode,
    repository::FOLDER,
    store::ExportFormat,
    vocab::{self, Kind},
};
use common::{
    CountingIds, FixedRevision, ask, atlas, build_to_edit, codebase_with, column, environment_on,
    files_in, fixture_codebase, found, passing, quads, reports, run, sample,
};
use jiff::{Timestamp, civil::date};
use oxigraph::io::{RdfFormat, RdfParser};
use serde_json::json;
use std::{collections::BTreeMap, path::PathBuf};

const PREFIXES: &str = "
@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix i: <https://vetzal.com/ns/intent#> .
@prefix o: <https://vetzal.com/ns/observation#> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix claim: <https://vetzal.com/id/claim/> .
@prefix codebase: <https://vetzal.com/id/codebase/> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix dcterms: <http://purl.org/dc/terms/> .
codebase:sample a i:Codebase ; dcterms:title 'Sample service' .
";

fn general() -> NamedNode {
    vocab::instance(Kind::Intent, &["craftsperson/isolate-functional-core"])
}

fn rust() -> NamedNode {
    vocab::instance(Kind::Intent, &["craftsperson/rust/isolate-functional-core"])
}

fn sparse() -> NamedNode {
    vocab::instance(Kind::Intent, &["craftsperson/rust/sparse"])
}

/// An intent of the codebase itself, which specializes nothing.
fn own() -> NamedNode {
    NamedNode::new("https://vetzal.com/id/intent/local.sample.own").unwrap()
}

fn odd() -> NamedNode {
    vocab::instance(Kind::Intent, &["craftsperson/odd-relation"])
}

fn noon(day: u32) -> Timestamp {
    format!("2026-12-{day:02}T12:00:00Z").parse().unwrap()
}

struct World {
    files: MemoryFiles,
    store: GraphStore,
    ids: CountingIds,
}

impl World {
    /// The fixture atlas, with the records of the fixture repository.
    fn fixture() -> Self {
        Self::open(fixture_codebase(), FixedRevision::at(Some("abc123")))
    }

    /// The fixture atlas with a repository that has these record files.
    fn with(records: &[(&str, &str)]) -> Self {
        Self::open(codebase_with(records), FixedRevision::at(Some("abc123")))
    }

    /// A repository whose one record file is the prefixes, the codebase and
    /// the given Turtle.
    fn records(turtle: &str) -> Self {
        Self::with(&[("records.ttl", &format!("{PREFIXES}{turtle}"))])
    }

    /// A repository with one record file of the prefixes, the codebase and
    /// the given Turtle, with the trees standing as given.
    fn standing_as(turtle: &str, revisions: FixedRevision) -> Self {
        let records = format!("{PREFIXES}{turtle}");
        Self::open(codebase_with(&[("records.ttl", &records)]), revisions)
    }

    fn open(files: MemoryFiles, revisions: FixedRevision) -> Self {
        let store = build_to_edit(&files, revisions);
        Self {
            files,
            store,
            ids: common::ids(9),
        }
    }

    /// Build again from the files.
    fn reopen(&mut self) {
        self.reopen_as(FixedRevision::at(Some("abc123")));
    }

    /// Build again from the files, with the trees standing as given: time has
    /// passed and commits may have been made.
    fn reopen_as(&mut self, revisions: FixedRevision) {
        self.store = build_to_edit(&self.files, revisions);
    }

    fn model(&self) -> DomainModel {
        self.store.domain().unwrap()
    }

    fn standing(&self, intent: &NamedNode) -> Standing {
        self.model().standing(intent).unwrap()
    }

    fn try_apply(&mut self, command: &Command) -> Result<Option<NamedNode>, Error> {
        let mut draft = Draft::default();
        let created = stage(command, &self.model(), &self.ids, &mut draft)?;
        self.store.commit(&draft)?;
        Ok(created)
    }

    fn apply(&mut self, command: Command) -> Option<NamedNode> {
        self.try_apply(&command).unwrap()
    }

    /// The message of a command that must be refused. No file changes.
    #[track_caller]
    fn refusal(&mut self, command: Command) -> String {
        let before = self.all_files();
        let message = match self.try_apply(&command) {
            Err(Error::Command(message)) => message,
            other => panic!("expected a refusal, got {other:?}"),
        };
        assert_eq!(self.all_files(), before, "a refused command wrote something");
        message
    }

    /// The text of a record file, and nothing when there is no such file.
    fn file(&self, name: &str) -> String {
        self.files.read(&record(name)).unwrap_or_default()
    }

    /// Every file there is, of the atlas and of the codebase.
    fn all_files(&self) -> BTreeMap<PathBuf, String> {
        files_in(&self.files, "/")
    }

    /// Record what checks found in the codebase as it is open now.
    fn observe(&mut self, reports: &[Report]) -> Summary {
        self.observe_by(reports, &run(4))
    }

    fn observe_by(&mut self, reports: &[Report], run: &Run) -> Summary {
        let (draft, summary) = check::draft(reports, &self.model(), run).unwrap();
        self.store.commit(&draft).unwrap();
        summary
    }

    /// Record what the five checks of the fixture found.
    fn observe_fixture(&mut self) -> Summary {
        self.observe(&reports(&self.model()))
    }

    /// Open the repository again with its code at another commit.
    fn move_to(&mut self, commit: &str) {
        self.reopen_as(code_at(commit));
    }
}

/// Where a record file of the codebase is.
fn record(name: &str) -> PathBuf {
    sample().join(FOLDER).join(name)
}

fn adopt(intent: NamedNode) -> Command {
    decide(intent, Decision::Adopted, None)
}

fn decide(intent: NamedNode, stance: Decision, reason: Option<&str>) -> Command {
    Command::TakeStance {
        intent,
        stance,
        reason: reason.map(str::to_owned),
        by: "Stacey Vetzal".into(),
        at: noon(4),
    }
}

fn looked(intent: NamedNode, outcome: Outcome, day: u32) -> Command {
    Command::RecordObservation {
        intent,
        outcome,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Stacey Vetzal".into(),
        at: noon(day),
    }
}

/// The code of the repository at a clean commit, and the atlas at abc123.
fn code_at(commit: &str) -> FixedRevision {
    FixedRevision {
        code: Some(Revision::At(commit.into())),
        ..FixedRevision::at(Some("abc123"))
    }
}

fn count(name: &str, count: u64) -> Measure {
    Measure {
        name: name.into(),
        value: MeasureValue::Count(count),
    }
}

/// True when no identifier of ours is written out in full below the prefixes.
fn no_angle_brackets(turtle: &str) -> bool {
    turtle
        .lines()
        .filter(|line| !line.starts_with("@prefix"))
        .all(|line| !line.contains("<https://vetzal.com/id/"))
}

// Reading the records.

#[test]
fn each_record_file_is_read_into_its_own_graph_with_where_it_came_from() {
    let world = World::fixture();
    assert_eq!(world.store.report().repository.as_deref(), Some("sample"));
    assert!(world.store.report().repository_failures.is_empty());
    let files = "SELECT ?file WHERE { ?file prov:wasGeneratedBy <https://vetzal.com/id/activity/read-repository> }";
    assert_eq!(column(&world.store, files).len(), 3);
    assert!(ask(
        &world.store,
        "ASK { GRAPH <https://vetzal.com/id/graph/repository.codebase>
                 { <https://vetzal.com/id/codebase/sample> a i:Codebase }
               <https://vetzal.com/id/graph/repository.codebase> a prov:Entity ;
                 i:sourcePath '.intent/codebase.ttl' ;
                 o:atRevision 'abc123' ;
                 prov:wasGeneratedBy <https://vetzal.com/id/activity/read-repository> .
               <https://vetzal.com/id/activity/read-repository> o:atRevision 'abc123' }"
    ));
    assert!(ask(
        &world.store,
        "ASK { GRAPH <https://vetzal.com/id/graph/repository.observations>
                 { ?observation a o:Observation } }"
    ));
    // The atlas is still all there.
    assert_eq!(world.store.report().records, 5);
    assert_eq!(world.model().intent_rows().len(), 5);
}

#[test]
fn a_record_file_that_cannot_be_read_is_reported_and_the_rest_still_load() {
    let world = World::with(&[
        ("codebase.ttl", PREFIXES),
        ("broken.ttl", "this is not turtle ."),
        ("nameless.ttl", "[] <http://example.com/p> 1 ."),
    ]);
    let failures = &world.store.report().repository_failures;
    let paths: Vec<&str> = failures.iter().map(|failure| failure.path.as_str()).collect();
    assert_eq!(paths, [".intent/broken.ttl", ".intent/nameless.ttl"]);
    assert!(failures.iter().all(|failure| !failure.message.is_empty()));
    assert!(failures[1].message.contains("blank nodes"));
    let codebase = world.model().codebase().unwrap().clone();
    assert_eq!(codebase.title, "Sample service");
    assert_eq!(codebase.unreadable, [".intent/broken.ttl", ".intent/nameless.ttl"]);
}

#[test]
fn with_no_repository_open_there_is_no_codebase_and_no_standing() {
    let store = common::build_fixture();
    let model = store.domain().unwrap();
    assert!(model.codebase().is_none());
    assert!(model.standing(&general()).is_none());
    assert!(model.intent(&general()).unwrap().here.is_none());

    let mut draft = Draft::default();
    let error = stage(&adopt(general()), &model, &common::ids(3), &mut draft).unwrap_err();
    assert!(error.to_string().contains("No repository is open"), "{error}");
    assert!(draft.is_empty());
}

#[test]
fn a_repository_with_no_records_takes_its_name_from_its_folder() {
    let world = World::with(&[]);
    let codebase = world.model().codebase().unwrap().clone();
    assert_eq!(codebase.title, "sample");
    assert!(!codebase.declared);
    assert!(codebase.standings.is_empty());
    assert_eq!(world.standing(&general()).kind, StandingKind::NoRecord);
}

// How an intent stands.

#[test]
fn the_fixture_shows_drift_an_unrecorded_hold_a_decline_and_an_unchecked_adoption() {
    let world = World::fixture();
    let model = world.model();
    let codebase = model.codebase().unwrap();
    let rows: Vec<(&str, StandingKind)> =
        codebase.standings.iter().map(|s| (s.title.as_str(), s.kind)).collect();
    assert_eq!(
        rows,
        [
            (
                "Document public items",
                StandingKind::IntentChanged {
                    earlier: Some(Outcome::BorneOut)
                }
            ),
            ("Isolate the functional core", StandingKind::HeldUnrecorded),
            ("Isolate the functional core in Rust", StandingKind::NotHeld { drifted: true }),
            ("A record with an unmapped relation", StandingKind::NotObserved),
            ("A record with one field", StandingKind::Declined),
        ]
    );
    assert_eq!(codebase.needs_attention().count(), 3);

    let drifted = world.standing(&rust());
    assert_eq!(
        drifted.sentence(),
        "Drifted. It was held here before, and the latest check found it is not."
    );
    assert_eq!(drifted.stance, Some(Decision::Adopted));
    assert_eq!(drifted.decided.as_deref(), Some("Decided by Stacey Vetzal on 18 Nov 2026."));
    assert_eq!(drifted.decided_on, Some(date(2026, 11, 18)));
    assert_eq!(
        drifted.strategy.as_ref().unwrap().value,
        "Keep the pricing rules in the pricing crate, which depends on no I/O crate."
    );
    // The one observation is the latest. All it keeps of the check it took
    // the place of is that the intent was held then.
    let latest = drifted.observation.as_ref().unwrap();
    assert_eq!(latest.sentence(), "Not held. Checked by cmv on 2 Dec 2026 at revision 2222222.");
    assert!(latest.held_before);
    assert_eq!(
        latest.measures,
        [
            count("core crates", 2),
            count("core crates with an I/O dependency", 1)
        ]
    );
    assert_eq!(
        drifted.observation.as_ref().unwrap().note.as_deref(),
        Some("1 core crate depends on an I/O crate.")
    );
    let finding = &drifted.observation.as_ref().unwrap().findings[0];
    assert_eq!(finding.kind, "core crate with an I/O dependency");
    assert_eq!(finding.value.as_deref(), Some("pricing"));
    assert_eq!(finding.place().as_deref(), Some("crates/pricing/Cargo.toml:14"));
    assert_eq!(finding.detail.as_deref(), Some("depends on reqwest"));
    assert_eq!(drifted.observation.as_ref().unwrap().required, Some(true));

    let unrecorded = world.standing(&general());
    assert_eq!(unrecorded.sentence(), "Held here. Not yet recorded as adopted.");
    assert!(unrecorded.local.is_none() && unrecorded.stance.is_none());
    assert_eq!(
        unrecorded.observation.as_ref().unwrap().sentence(),
        "Held. Reviewed by Stacey Vetzal on 3 Dec 2026 on the next commit after 2222222, not yet committed."
    );

    let declined = world.standing(&sparse());
    assert_eq!(declined.sentence(), "This codebase decided against it.");
    assert_eq!(declined.group(), StandingGroup::SetAside);
    assert_eq!(
        declined.expectations[0].text,
        "This service has one record type, so the rule has nothing to act on."
    );

    let planned = world.standing(&odd());
    assert_eq!(planned.sentence(), "Adopted here. Nobody has checked it yet.");
    assert_eq!(planned.group(), StandingGroup::Planned);

    // The intent page carries the same standing.
    assert_eq!(model.intent(&rust()).unwrap().here.unwrap().kind, drifted.kind);
}

#[test]
fn a_check_of_an_intent_that_changed_since_is_in_doubt() {
    let documented = vocab::instance(Kind::Intent, &["craftsperson/document-public-items"]);
    let doubts = World::fixture().standing(&documented).observation.unwrap().doubts();
    assert!(doubts.contains(&Doubt::IntentChanged), "{doubts:?}");
}

#[test]
fn a_check_made_with_older_check_code_is_in_doubt() {
    let mut world = World::fixture();
    let doubts = |world: &World| world.standing(&rust()).observation.unwrap().doubts();
    assert_eq!(doubts(&world), [Doubt::UncommittedCatalogue]);
    world.reopen_as(FixedRevision::at(Some("def456")));
    assert_eq!(doubts(&world), [Doubt::OlderCheckCode, Doubt::UncommittedCatalogue]);
}

#[test]
fn findings_are_in_the_order_they_were_recorded_past_the_ninth() {
    let findings: String = (1..=23)
        .map(|n| {
            format!(
                "observation:a o:hasFinding <https://vetzal.com/id/finding/a.{n}> .
                 <https://vetzal.com/id/finding/a.{n}> a o:Finding ; o:line {n} .\n"
            )
        })
        .collect();
    let world = World::records(&format!(
        "observation:a a o:Observation ; o:of intent:craftsperson.rust.sparse ;
           o:inCodebase codebase:sample ; o:found o:notBorneOut .\n{findings}"
    ));
    let found = world.standing(&sparse()).observation.unwrap().findings;
    let lines: Vec<_> = found.iter().filter_map(|finding| finding.line).collect();
    assert_eq!(lines, (1..=23).collect::<Vec<_>>());
}

#[test]
fn an_intent_the_catalogue_does_not_have_keeps_its_decision_and_what_was_found() {
    let world = World::records(
        "intent:local.sample.craftsperson.gone a i:Intent ; i:stance i:adopted ;
           i:specializes intent:craftsperson.gone ; i:appliesIn codebase:sample .
         observation:a a o:Observation ; o:of intent:craftsperson.gone ;
           o:inCodebase codebase:sample ; o:found o:notBorneOut .",
    );
    let model = world.model();
    let gone = vocab::instance(Kind::Intent, &["craftsperson/gone"]);
    assert!(model.intent(&gone).is_none());
    let [standing] = model.codebase().unwrap().standings.as_slice() else {
        panic!("expected one standing");
    };
    assert_eq!(standing.intent, gone);
    assert_eq!(standing.stance, Some(Decision::Adopted));
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: false });
    assert_eq!(standing.observation.as_ref().unwrap().outcome, Some(Outcome::NotBorneOut));
}

#[test]
fn a_codebases_own_intents_are_not_listed_among_the_shared_intents() {
    let world = World::fixture();
    let model = world.model();
    assert_eq!(model.intent_rows().len(), 5);
    assert!(model.intent_rows().iter().all(|row| !model.is_local(&row.iri)));
    // The shared intent does not list the codebase's own as a specialization.
    assert!(model.intent(&sparse()).unwrap().specialized_by.is_empty());
}

#[test]
fn an_adopted_intent_whose_latest_check_held_is_adopted_and_held() {
    let mut world = World::with(&[]);
    world.apply(adopt(general()));
    assert_eq!(world.standing(&general()).kind, StandingKind::NotObserved);
    world.apply(looked(general(), Outcome::BorneOut, 2));
    let standing = world.standing(&general());
    assert_eq!(standing.kind, StandingKind::Held);
    assert_eq!(standing.sentence(), "Adopted and held here.");
    assert_eq!(standing.group(), StandingGroup::Held);
}

#[test]
fn an_adopted_intent_whose_only_check_failed_is_not_held_and_has_not_drifted() {
    let mut world = World::with(&[]);
    world.apply(adopt(general()));
    world.apply(looked(general(), Outcome::NotBorneOut, 2));
    let standing = world.standing(&general());
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: false });
    assert_eq!(standing.sentence(), "Adopted here, but the latest check found it is not held.");
    assert_eq!(standing.group(), StandingGroup::NeedsAttention);

    // A later check that holds clears it, and the one after that is drift.
    world.apply(looked(general(), Outcome::BorneOut, 3));
    assert_eq!(world.standing(&general()).kind, StandingKind::Held);
    world.apply(looked(general(), Outcome::NotBorneOut, 4));
    assert_eq!(world.standing(&general()).kind, StandingKind::NotHeld { drifted: true });
}

#[test]
fn a_failed_check_with_no_decision_is_not_held_and_says_nothing_was_decided() {
    let mut world = World::with(&[]);
    world.apply(looked(general(), Outcome::NotBorneOut, 2));
    let standing = world.standing(&general());
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: false });
    assert_eq!(standing.sentence(), "Not held here. No decision about it is recorded.");
}

#[test]
fn a_deferred_intent_stays_deferred_whatever_was_found_and_keeps_its_reason() {
    let mut world = World::with(&[]);
    world.apply(looked(general(), Outcome::BorneOut, 2));
    world.apply(decide(general(), Decision::Deferred, Some("After the billing rewrite.")));
    let standing = world.standing(&general());
    assert_eq!(standing.kind, StandingKind::Deferred);
    assert_eq!(standing.sentence(), "Put off for later in this codebase.");
    assert_eq!(standing.group(), StandingGroup::SetAside);
    assert_eq!(standing.expectations[0].text, "After the billing rewrite.");
    assert_eq!(standing.decided.as_deref(), Some("Decided by Stacey Vetzal on 4 Dec 2026."));
}

#[test]
fn a_check_that_found_no_bearing_or_could_not_tell_is_shown_as_that() {
    let mut world = World::with(&[]);
    world.apply(looked(general(), Outcome::DoesNotApply, 2));
    world.apply(looked(rust(), Outcome::Undetermined, 2));
    let apart = world.standing(&general());
    assert_eq!(apart.kind, StandingKind::DoesNotApply);
    assert_eq!(apart.group(), StandingGroup::DoesNotApply);
    assert_eq!(apart.sentence(), "Does not apply to this codebase.");
    let unsure = world.standing(&rust());
    assert_eq!(unsure.kind, StandingKind::Undetermined);
    assert_eq!(unsure.group(), StandingGroup::NeedsAttention);
}

#[test]
fn only_an_intent_stands_whatever_an_observation_is_of() {
    let world = World::records(
        "observation:a a o:Observation ; o:inCodebase codebase:sample ; o:found o:borneOut ;
           o:of claim:craftsperson.isolate-functional-core.threat ;
           o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime .",
    );
    let threat = vocab::instance(Kind::Claim, &["craftsperson/isolate-functional-core", "threat"]);
    let model = world.model();
    assert_eq!(model.codebase().unwrap().standings, []);
    assert_eq!(model.standing(&threat), None);
    assert_eq!(world.standing(&general()).kind, StandingKind::NoRecord);
}

#[test]
fn a_review_that_a_tool_helped_with_is_the_word_of_a_person() {
    let looked_at = |method: &str| {
        World::records(&format!(
            "observation:a a o:Observation ; o:of intent:craftsperson.rust.isolate-functional-core ;
               o:inCodebase codebase:sample ; o:found o:doesNotApply ; o:method o:{method} ;
               o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime ."
        ))
    };
    let ecosystems = [common::project("", &["rust"])];
    for (method, is_undecided) in [
        ("assistedReview", false),
        ("review", false),
        ("toolRun", true),
    ] {
        let model = looked_at(method).model();
        let undecided = model.undecided(&ecosystems);
        assert_eq!(undecided.iter().any(|one| one.intent == rust()), is_undecided, "{method}");
    }
}

#[test]
fn a_check_against_an_older_atlas_makes_a_held_intent_need_attention() {
    let observation = |name: &str, atlas: &str| {
        format!(
            "observation:{name} a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
               o:inCodebase codebase:sample ; o:found o:borneOut ; o:atAtlasRevision '{atlas}' ;
               o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime .
             intent:local.sample.x a i:Intent ; i:appliesIn codebase:sample ;
               i:specializes intent:craftsperson.isolate-functional-core ; i:stance i:adopted ."
        )
    };
    // The test environment reads the atlas at revision abc123. It has no
    // history to read the check code of either commit from, so a check at
    // another commit counts as made with other check code.
    let current = World::records(&observation("a", "abc123")).standing(&general());
    assert_eq!(current.kind, StandingKind::Held);
    assert!(!current.stale && !current.needs_recheck());
    assert!(current.observation.as_ref().unwrap().exact);
    assert_eq!(current.group(), StandingGroup::Held);

    let stale = World::records(&observation("a", "older999")).standing(&general());
    assert_eq!(stale.kind, StandingKind::Held);
    assert!(stale.stale && stale.needs_recheck());
    assert!(stale.observation.as_ref().unwrap().stale);
    assert_eq!(stale.group(), StandingGroup::NeedsAttention);
}

#[test]
fn a_tools_word_that_an_intent_does_not_apply_needs_attention_once_the_check_code_changed() {
    let observation = |atlas: &str, how: &str| {
        format!(
            "observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
               o:inCodebase codebase:sample ; o:found o:doesNotApply ; {how}
               o:atAtlasRevision '{atlas}' ;
               o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime ."
        )
    };
    let attention = |world: &World| world.model().codebase().unwrap().needs_attention().count();
    const TOOL: &str = "o:method o:toolRun ;";

    let world = World::records(&observation("abc123", TOOL));
    let current = world.standing(&general());
    assert_eq!((current.kind, current.stale), (StandingKind::DoesNotApply, false));
    assert_eq!(current.group(), StandingGroup::DoesNotApply);
    assert_eq!(attention(&world), 0);

    let world = World::records(&observation("older999", TOOL));
    let stale = world.standing(&general());
    assert_eq!((stale.kind, stale.stale), (StandingKind::DoesNotApply, true));
    assert_eq!(stale.group(), StandingGroup::NeedsAttention);
    assert_eq!(stale.sentence(), "Does not apply to this codebase.");
    assert!(stale.needs_recheck());
    assert_eq!(stale.left_out(), None);
    assert_eq!(attention(&world), 1);

    // Nothing says that a person made this one, so it counts as a check.
    let unsaid = World::records(&observation("older999", "")).standing(&general());
    assert_eq!((unsaid.needs_recheck(), unsaid.left_out()), (true, None));

    // No check code stands behind the word of a person, and no run looks again.
    for how in ["o:method o:review ;", "o:method o:assistedReview ;"] {
        let world = World::records(&observation("older999", how));
        let said = world.standing(&general());
        assert_eq!(said.kind, StandingKind::DoesNotApply, "{how}");
        assert_eq!(said.group(), StandingGroup::DoesNotApply, "{how}");
        assert_eq!(said.left_out(), Some(LeftOut::DoesNotApply), "{how}");
        assert_eq!(attention(&world), 0, "{how}");
        assert!(!said.stale && !said.needs_recheck(), "{how}");
        let latest = said.observation.unwrap();
        assert!(!latest.stale, "{how}");
        assert_eq!(latest.doubts(), [], "{how}");
    }
}

#[test]
fn what_a_person_found_does_not_rest_on_check_code_whatever_it_was() {
    let found = |found: &str, method: &str| {
        World::records(&format!(
            "observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
               o:inCodebase codebase:sample ; o:found o:{found} ; o:method o:{method} ;
               o:atAtlasRevision 'older999' .
             intent:local.sample.x a i:Intent ; i:appliesIn codebase:sample ;
               i:specializes intent:craftsperson.isolate-functional-core ; i:stance i:adopted ."
        ))
        .standing(&general())
    };
    for outcome in Outcome::ALL {
        let word = match outcome {
            Outcome::BorneOut => "borneOut",
            Outcome::NotBorneOut => "notBorneOut",
            Outcome::Undetermined => "undetermined",
            Outcome::DoesNotApply => "doesNotApply",
        };
        assert!(found(word, "toolRun").needs_recheck(), "{word}");
        for method in ["review", "assistedReview"] {
            let standing = found(word, method);
            assert!(!standing.needs_recheck(), "{word}, {method}");
            assert_eq!(standing.observation.unwrap().doubts(), [], "{word}, {method}");
        }
    }
    assert_eq!(found("borneOut", "review").group(), StandingGroup::Held);
    assert_eq!(found("borneOut", "toolRun").group(), StandingGroup::NeedsAttention);
}

#[test]
fn a_retired_intent_needs_nothing_whatever_older_check_code_found_unless_it_is_adopted() {
    let stands = |status: &str, found: &str, stance: &str| {
        let files = codebase_with(&[(
            "records.ttl",
            &format!(
                "{PREFIXES}observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
                   o:inCodebase codebase:sample ; o:method o:toolRun ; o:found o:{found} ;
                   o:atAtlasRevision 'older999' .
                 intent:local.sample.x a i:Intent ; i:appliesIn codebase:sample ;
                   i:specializes intent:craftsperson.isolate-functional-core {stance} ."
            ),
        )]);
        let path = common::atlas().join("intents/craftsperson/isolate-functional-core.toml");
        let text = files.read(&path).unwrap();
        files.put(&path, text.replace("\"hypothesized\"", &format!("\"{status}\"")));
        World::open(files, FixedRevision::at(Some("abc123"))).standing(&general())
    };
    const ADOPTED: &str = "; i:stance i:adopted";
    let put = |standing: Standing| (standing.group(), standing.needs_recheck());
    for (found, group) in [
        ("borneOut", StandingGroup::SetAside),
        ("notBorneOut", StandingGroup::SetAside),
        ("undetermined", StandingGroup::SetAside),
        ("doesNotApply", StandingGroup::DoesNotApply),
    ] {
        assert_eq!(put(stands("deprecated", found, "")), (group, false), "{found}");
        for (status, stance) in [("active", ""), ("deprecated", ADOPTED)] {
            assert_eq!(
                put(stands(status, found, stance)),
                (StandingGroup::NeedsAttention, true),
                "{found}, {status}, {stance}"
            );
        }
    }
}

#[test]
fn an_intent_is_broken_only_when_that_is_news_since_the_earlier_look() {
    let looked = |found: &str| {
        World::records(&format!(
            "observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
               o:inCodebase codebase:sample ; o:method o:toolRun ; o:found {found} ."
        ))
        .standing(&general())
    };
    const FAULT: &str = "o:notBorneOut";
    const DRIFTED: &str = "o:notBorneOut ; o:heldBefore true";
    const OTHER_INTENT: &str = "o:intentFingerprint 'sha256:0'";
    for (earlier, now, broken) in [
        ("o:borneOut", DRIFTED, true),
        (DRIFTED, DRIFTED, true),
        ("o:undetermined", FAULT, true),
        (FAULT, FAULT, false),
        ("o:doesNotApply", FAULT, false),
        // It could not tell of an intent that asked something else.
        (&format!("o:undetermined ; {OTHER_INTENT}"), FAULT, false),
        ("o:undetermined", "o:undetermined ; o:heldBefore true", false),
        ("o:undetermined", "o:borneOut", false),
    ] {
        let earlier_look = looked(earlier);
        assert_eq!(looked(now).broken_since(Some(&earlier_look)), broken, "{earlier}, then {now}");
    }
    assert!(!looked(FAULT).broken_since(None));

    assert!(looked(DRIFTED).held_before());
    assert!(looked("o:undetermined ; o:heldBefore true").held_before());
    assert!(!looked(FAULT).held_before());
    assert!(!looked(&format!("{DRIFTED} ; {OTHER_INTENT}")).held_before());
}

/// An adopted intent with one check that found it held, the check stating
/// the given pointers.
fn checked(pointers: &str) -> String {
    format!(
        "observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
           o:inCodebase codebase:sample ; o:found o:borneOut ; {pointers} ;
           o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime .
         intent:local.sample.x a i:Intent ; i:appliesIn codebase:sample ;
           i:specializes intent:craftsperson.isolate-functional-core ; i:stance i:adopted ."
    )
}

#[test]
fn a_check_with_a_time_in_another_form_is_shown_with_no_date() {
    let said = |time: &str| {
        let records = checked("o:atRevision 'aaa'").replace("2026-12-02T10:00:00Z", time);
        let observation = World::records(&records).standing(&general()).observation.unwrap();
        observation.sentence()
    };
    // The date is the one in UTC.
    assert_eq!(
        said("2026-12-02T23:30:00.5-05:00"),
        "Held. Checked on 3 Dec 2026 at revision aaa."
    );
    for time in [
        "2026-12-02T10:00:00",
        "2026-12-02T10:00Z",
        "2026-12-02T10:00:00Z[UTC]",
    ] {
        assert_eq!(said(time), "Held. Checked at revision aaa.", "{time}");
    }
}

#[test]
fn an_observation_states_where_each_tree_stood_in_one_of_two_forms() {
    let world =
        World::records(&checked("o:nextAfterRevision '1111111aaaaa' ; o:atAtlasRevision 'abc123'"));
    let observation = world.standing(&general()).observation.clone().unwrap();
    assert_eq!(observation.revision, Some(Revision::NextAfter("1111111aaaaa".into())));
    assert_eq!(observation.atlas_revision, Some(Revision::At("abc123".into())));
    assert_eq!(
        observation.sentence(),
        "Held. Checked on 2 Dec 2026 on the next commit after 1111111, not yet committed."
    );

    let world =
        World::records(&checked("o:atRevision '1111111aaaaa' ; o:nextAfterAtlasRevision 'abc123'"));
    let observation = world.standing(&general()).observation.clone().unwrap();
    assert_eq!(observation.revision, Some(Revision::At("1111111aaaaa".into())));
    assert_eq!(observation.atlas_revision, Some(Revision::NextAfter("abc123".into())));
    assert_eq!(observation.sentence(), "Held. Checked on 2 Dec 2026 at revision 1111111.");

    // A file that states both forms is read the cautious way.
    let world = World::records(&checked("o:atRevision 'aaa' ; o:nextAfterRevision 'aaa'"));
    let observation = world.standing(&general()).observation.clone().unwrap();
    assert_eq!(observation.revision, Some(Revision::NextAfter("aaa".into())));
    assert_eq!(observation.atlas_revision, None);
    assert!(!observation.stale && !observation.exact);
}

#[test]
fn a_check_on_the_next_atlas_commit_is_stale_at_another_commit_and_never_exact() {
    // The test environment reads the atlas at revision abc123, clean.
    let same = World::records(&checked("o:nextAfterAtlasRevision 'abc123'")).standing(&general());
    assert!(!same.stale && !same.needs_recheck());
    assert!(!same.observation.as_ref().unwrap().stale);
    assert!(
        !same.observation.as_ref().unwrap().exact,
        "the next commit is never exactly the commit"
    );

    let moved =
        World::records(&checked("o:nextAfterAtlasRevision 'older999'")).standing(&general());
    assert!(moved.stale && moved.needs_recheck());
    assert!(
        moved.observation.as_ref().unwrap().stale && !moved.observation.as_ref().unwrap().exact
    );
    assert_eq!(moved.group(), StandingGroup::NeedsAttention);

    // A clean check is not exact either when the loaded atlas has
    // changes not yet committed on top of the same commit.
    let unsaved = FixedRevision {
        atlas: Some(Revision::NextAfter("abc123".into())),
        ..FixedRevision::at(Some("abc123"))
    };
    let world = World::standing_as(&checked("o:atAtlasRevision 'abc123'"), unsaved.clone());
    let observation = world.standing(&general()).observation.clone().unwrap();
    assert!(!observation.stale && !observation.exact);
    let world = World::standing_as(&checked("o:atAtlasRevision 'older999'"), unsaved);
    assert!(world.standing(&general()).observation.as_ref().unwrap().stale);
}

#[test]
fn what_was_read_says_whether_it_was_at_a_commit_or_the_next_after_one() {
    let revisions = FixedRevision {
        atlas: Some(Revision::NextAfter("aaa111".into())),
        code: Some(Revision::At("bbb222".into())),
        records: Some(Revision::NextAfter("bbb222".into())),
        ..FixedRevision::default()
    };
    let world = World::standing_as("", revisions);
    assert!(ask(
        &world.store,
        "ASK { <https://vetzal.com/id/graph/repository.records> o:nextAfterRevision 'bbb222' ;
                 prov:wasGeneratedBy ?reading .
               ?reading o:atRevision 'bbb222' .
               ?import a prov:Activity ; o:nextAfterRevision 'aaa111' .
               FILTER NOT EXISTS { ?import o:atRevision ?any }
               FILTER NOT EXISTS { ?reading o:nextAfterRevision ?other } }"
    ));
    let model = world.model();
    assert_eq!(model.context().atlas_revision, Some(Revision::NextAfter("aaa111".into())));
    assert_eq!(model.codebase().unwrap().revision, Some(Revision::At("bbb222".into())));
}

#[test]
fn a_local_intent_that_specializes_nothing_stands_on_its_own() {
    let world = World::records(
        "intent:local.sample.own a i:Intent ; dcterms:title 'Ship on Fridays' ;
           i:appliesIn codebase:sample ; i:stance i:adopted .",
    );
    let codebase = world.model().codebase().unwrap().clone();
    assert_eq!(codebase.standings.len(), 1);
    assert_eq!(codebase.standings[0].title, "Ship on Fridays");
    assert_eq!(codebase.standings[0].kind, StandingKind::NotObserved);
}

// Commands, and where each edit is written.

#[test]
fn adopting_a_shared_intent_writes_the_codebases_own_intent_and_not_the_catalogue() {
    let mut world = World::with(&[]);
    let mut draft = Draft::default();
    let local = stage(&adopt(rust()), &world.model(), &world.ids, &mut draft).unwrap().unwrap();
    assert_eq!(
        world.model().with_draft(&draft).describe_draft(&draft)[0].text,
        "Adopted 'Isolate the functional core in Rust' in this codebase"
    );
    let catalogue = files_in(&world.files, atlas());
    let outcome = world.store.commit(&draft).unwrap();
    assert!(outcome.catalogue.is_empty());
    assert_eq!(files_in(&world.files, atlas()), catalogue);
    assert_eq!(outcome.codebase, [".intent/codebase.ttl", ".intent/intents.ttl"]);

    assert_eq!(
        local.as_str(),
        "https://vetzal.com/id/intent/local.sample.craftsperson.rust.isolate-functional-core"
    );
    let intents = world.file("intents.ttl");
    assert!(
        intents.contains(
            "intent:local.sample.craftsperson.rust.isolate-functional-core a i:Intent ;\n"
        )
    );
    assert!(
        intents.contains("    i:specializes intent:craftsperson.rust.isolate-functional-core ;\n")
    );
    assert!(intents.contains("    i:appliesIn codebase:sample ;\n"));
    assert!(intents.contains("    i:stance i:adopted ;\n"));
    assert!(intents.contains("    dcterms:date \"2026-12-04\"^^xsd:date ;\n"));
    assert!(intents.contains("    prov:wasAttributedTo agent:stacey-vetzal .\n"));
    // The first write also says what the codebase is.
    let codebase = world.file("codebase.ttl");
    assert!(
        codebase.starts_with("# This codebase, and the people and tools that work on it.\n#\n")
    );
    assert!(codebase.contains("codebase:sample a i:Codebase ;\n    dcterms:title \"sample\" .\n"));
    assert!(
        codebase
            .contains("agent:stacey-vetzal a prov:Agent ;\n    rdfs:label \"Stacey Vetzal\" .\n")
    );
    assert!(!world.files.is_there(&record("observations.ttl")));
    for file in ["codebase.ttl", "intents.ttl"] {
        assert!(no_angle_brackets(&world.file(file)), "{file}");
    }

    let before = world.standing(&rust());
    assert_eq!(before.kind, StandingKind::NotObserved);
    world.reopen();
    assert_eq!(world.standing(&rust()), before);
    assert!(world.model().codebase().unwrap().declared);
}

#[test]
fn an_intent_of_the_codebase_itself_cannot_use_a_shared_claim() {
    let mut world = World::records(
        "intent:local.sample.own a i:Intent ; dcterms:title 'Ship on Fridays' ;
           i:appliesIn codebase:sample ; i:stance i:adopted .",
    );
    let shared = world
        .apply(Command::CreateClaim(Box::new(NewClaim {
            key: "delivery/late".into(),
            kind: ClaimKind::Threat,
            text: "Work waits.".into(),
            case_of: vec![],
            cases: vec![],
        })))
        .unwrap();
    assert_eq!(
        world.refusal(Command::UseClaim {
            intent: own(),
            claim: shared,
        }),
        "'Ship on Fridays' is this codebase's own, and only an intent of the catalogue can use a shared claim."
    );
}

#[test]
fn what_is_said_of_an_intent_of_the_codebase_itself_is_kept_in_its_records_alone() {
    let mut world = World::records(
        "intent:local.sample.own a i:Intent ; dcterms:title 'Ship on Fridays' ;
           i:appliesIn codebase:sample ; i:stance i:adopted .",
    );
    let catalogue = files_in(&world.files, atlas());
    let evidence = world
        .apply(Command::AddEvidence {
            intent: own(),
            input: EvidenceInput {
                kind: "review".into(),
                description: "There is a release each Friday.".into(),
                required: None,
            },
        })
        .unwrap();
    world.apply(Command::SetIntentText {
        intent: own(),
        field: IntentField::Capability,
        text: "People know when to look.".into(),
    });
    // A decision about it is a change of that intent, and makes no second one.
    let decided = world.apply(decide(own(), Decision::Declined, Some("Nobody is there.")));
    assert_eq!(decided, Some(own()));

    assert_eq!(files_in(&world.files, atlas()), catalogue);
    world.reopen();
    let standings = world.model().codebase().unwrap().standings.clone();
    let told: Vec<_> = standings.iter().map(|one| (one.title.as_str(), one.kind)).collect();
    assert_eq!(told, [("Ship on Fridays", StandingKind::Declined)]);
    let view = world.model().intent(&own()).unwrap();
    assert_eq!(view.capability.unwrap().value, "People know when to look.");
    assert_eq!(view.evidence.len(), 1);
    assert_eq!(view.evidence[0].required, None);

    world.apply(Command::RemoveEvidence {
        intent: own(),
        evidence,
    });
    assert!(!world.file("records.ttl").contains("each Friday"));
    assert_eq!(files_in(&world.files, atlas()), catalogue);
}

#[test]
fn recording_an_unrecorded_hold_says_it_was_read_from_the_check() {
    let mut world = World::fixture();
    world.apply(adopt(general()));
    let standing = world.standing(&general());
    assert_eq!(standing.kind, StandingKind::Held);
    assert_eq!(
        standing.decided.as_deref(),
        Some("Read from a check that found it held, and confirmed by Stacey Vetzal on 4 Dec 2026.")
    );
    let intents = world.file("intents.ttl");
    assert!(
        intents.contains(
            "    prov:wasDerivedFrom observation:sample.craftsperson.isolate-functional-core .\n"
        ),
        "{intents}"
    );

    // Changing the decision later drops the link to the check.
    world.apply(decide(general(), Decision::Declined, Some("Not worth it here.")));
    let standing = world.standing(&general());
    assert_eq!(standing.kind, StandingKind::Declined);
    assert_eq!(standing.decided.as_deref(), Some("Decided by Stacey Vetzal on 4 Dec 2026."));
    assert!(!world.file("intents.ttl").contains("prov:wasDerivedFrom"));
}

#[test]
fn a_decision_against_an_intent_needs_a_reason_and_a_repeat_is_refused() {
    let mut world = World::with(&[]);
    for stance in [Decision::Declined, Decision::Deferred] {
        let message = world.refusal(decide(general(), stance, Some("  ")));
        assert!(message.contains("needs a reason"), "{message}");
    }
    assert_eq!(world.file("intents.ttl"), "");

    world.apply(decide(general(), Decision::Declined, Some("We ship no business rules.")));
    assert_eq!(world.standing(&general()).expectations[0].text, "We ship no business rules.");
    // The reason is the codebase's own expectation.
    assert!(
        world
            .file("intents.ttl")
            .contains("a k:Expectation ;\n    k:statement \"We ship no business rules.\" .\n")
    );
    let message = world.refusal(decide(general(), Decision::Declined, None));
    assert!(message.contains("already recorded as decided against"), "{message}");

    // A changed mind replaces the stance, and the earlier reason goes with it.
    world.apply(adopt(general()));
    let standing = world.standing(&general());
    assert_eq!(standing.stance, Some(Decision::Adopted));
    assert!(standing.expectations.is_empty());
    assert_eq!(world.file("intents.ttl").matches("i:stance").count(), 1);

    world.apply(decide(sparse(), Decision::Deferred, Some("After the rewrite.")));
    let message = world.refusal(decide(sparse(), Decision::Deferred, None));
    assert!(message.contains("already recorded as put off for later"), "{message}");

    let nobody = Command::TakeStance {
        intent: rust(),
        stance: Decision::Adopted,
        reason: None,
        by: " ".into(),
        at: noon(4),
    };
    assert!(world.refusal(nobody).contains("who made it"));
    let message = world.refusal(adopt(vocab::instance(Kind::Intent, &["nothing"])));
    assert_eq!(message, "That is not an intent.");
}

/// What the codebase says that it expects of an intent.
fn expected(world: &World, intent: &NamedNode) -> Vec<String> {
    let mut texts: Vec<String> = world
        .standing(intent)
        .expectations
        .into_iter()
        .map(|claim| claim.text)
        .collect();
    texts.sort();
    texts
}

fn expect_here(intent: NamedNode, text: &str) -> Command {
    Command::AddLocalReason {
        intent,
        text: text.into(),
        kind: ClaimKind::Expectation,
    }
}

#[test]
fn a_reversed_decision_leaves_the_records_as_if_only_the_last_one_was_made() {
    let mut once = World::with(&[]);
    once.apply(adopt(general()));
    for earlier in [Decision::Declined, Decision::Deferred] {
        let mut world = World::with(&[]);
        world.apply(decide(general(), earlier, Some("No service runs yet.")));
        world.apply(adopt(general()));
        assert_eq!(world.file("intents.ttl"), once.file("intents.ttl"), "{earlier:?}");
        world.reopen();
        assert!(expected(&world, &general()).is_empty(), "{earlier:?}");
    }
}

#[test]
fn every_expectation_under_the_earlier_decision_goes_and_the_new_reason_stays() {
    let mut world = World::with(&[]);
    world.apply(decide(general(), Decision::Adopted, Some("Our standard.")));
    world.apply(expect_here(general(), "Prices change weekly."));
    world.apply(decide(general(), Decision::Declined, Some("Not worth it here.")));
    assert_eq!(expected(&world, &general()), ["Not worth it here."]);
    let intents = world.file("intents.ttl");
    assert_eq!(intents.matches("a k:Expectation").count(), 1, "{intents}");
}

#[test]
fn another_reason_for_the_same_decision_joins_the_first() {
    let mut world = World::with(&[]);
    world.apply(decide(general(), Decision::Declined, Some("It is run by hand.")));
    world.apply(decide(general(), Decision::Declined, Some("Nobody pays for it.")));
    assert_eq!(expected(&world, &general()), ["It is run by hand.", "Nobody pays for it."]);
}

/// The codebase's own intent for the general one, with more said of it.
fn own_general(more: &str) -> String {
    format!(
        "intent:local.sample.craftsperson.isolate-functional-core a i:Intent ;
            i:appliesIn codebase:sample ;
            i:specializes intent:craftsperson.isolate-functional-core ; {more} .\n"
    )
}

#[test]
fn a_first_decision_removes_nothing_that_the_codebase_said_before_it() {
    let mut world = World::records(&format!(
        "{}claim:local.sample.a a k:Expectation ; k:statement 'Prices change weekly.' .",
        own_general("i:restsOn claim:local.sample.a")
    ));
    assert_eq!(world.standing(&general()).stance, None);
    world.apply(adopt(general()));
    assert_eq!(expected(&world, &general()), ["Prices change weekly."]);
}

#[test]
fn an_expectation_that_two_decisions_rest_on_stays_until_both_are_reversed() {
    let mut world = World::records(&format!(
        "{}intent:local.sample.craftsperson.rust.sparse a i:Intent ;
            i:appliesIn codebase:sample ; i:specializes intent:craftsperson.rust.sparse ;
            i:stance i:declined ; i:restsOn claim:local.sample.a .
        claim:local.sample.a a k:Expectation ; k:statement 'We ship no rules.' .",
        own_general("i:stance i:declined ; i:restsOn claim:local.sample.a")
    ));
    world.apply(adopt(general()));
    assert!(expected(&world, &general()).is_empty());
    assert_eq!(expected(&world, &sparse()), ["We ship no rules."]);

    world.apply(adopt(sparse()));
    assert!(expected(&world, &sparse()).is_empty());
    assert!(!world.file("records.ttl").contains("We ship no rules."));
}

#[test]
fn a_reversal_leaves_a_claim_of_the_catalogue_that_the_codebase_named_as_it_was() {
    let mut world = World::with(&[]);
    let shared = world
        .apply(Command::CreateClaim(Box::new(NewClaim {
            key: "scale/one-team".into(),
            kind: ClaimKind::Expectation,
            text: "One team owns the code.".into(),
            case_of: vec![],
            cases: vec![],
        })))
        .unwrap();
    let records = format!(
        "{PREFIXES}{}",
        own_general("i:stance i:declined ; i:restsOn claim:claims.scale.one-team")
    );
    world.files.put(record("records.ttl"), records);
    world.reopen();
    let catalogue = files_in(&world.files, atlas());
    assert_eq!(expected(&world, &general()), ["One team owns the code."]);

    world.apply(adopt(general()));
    assert!(expected(&world, &general()).is_empty());
    assert_eq!(files_in(&world.files, atlas()), catalogue);
    assert_eq!(world.model().claim_text(&shared), "One team owns the code.");
}

#[test]
fn a_reversal_keeps_what_the_codebase_said_that_is_no_expectation() {
    let mut world = World::with(&[]);
    world.apply(adopt(rust()));
    world.apply(Command::SetLocalStrategy {
        intent: rust(),
        text: "The pricing crate has no I/O dependency.".into(),
    });
    world.apply(Command::SetLocalScope {
        intent: rust(),
        paths: vec!["crates/pricing".into()],
    });
    world.apply(Command::RecordLocalCost {
        intent: rust(),
        text: "Two crates to release.".into(),
    });
    world.apply(Command::AddLocalReason {
        intent: rust(),
        text: "A slow rule makes slow tests.".into(),
        kind: ClaimKind::Threat,
    });
    let before = world.standing(&rust());
    world.apply(decide(rust(), Decision::Deferred, Some("After the move.")));
    let after = world.standing(&rust());
    assert_eq!(
        (after.strategy, after.paths, after.costs, after.threats),
        (before.strategy, before.paths, before.costs, before.threats)
    );
}

#[test]
fn a_reversal_says_once_which_reason_it_removes() {
    let mut world = World::with(&[]);
    world.apply(decide(rust(), Decision::Declined, Some("One crate.")));
    let model = world.model();
    let mut draft = Draft::default();
    stage(&adopt(rust()), &model, &world.ids, &mut draft).unwrap();
    assert_eq!(
        common::sentences(&model.with_draft(&draft), &draft),
        [
            "Adopted 'Isolate the functional core in Rust' in this codebase",
            "Removed the reason 'One crate.' from 'Isolate the functional core in Rust'",
        ]
    );
}

#[test]
fn a_decision_that_is_taken_back_before_a_save_leaves_no_reason_behind() {
    let world = World::with(&[]);
    let mut draft = Draft::default();
    for command in [
        decide(rust(), Decision::Declined, Some("One crate.")),
        adopt(rust()),
    ] {
        let model = world.model().with_draft(&draft);
        stage(&command, &model, &world.ids, &mut draft).unwrap();
    }
    assert_eq!(
        common::sentences(&world.model().with_draft(&draft), &draft),
        ["Adopted 'Isolate the functional core in Rust' in this codebase"]
    );
}

#[test]
fn a_local_strategy_reason_and_cost_belong_to_the_codebases_own_intent() {
    let mut world = World::with(&[]);
    let early = Command::SetLocalStrategy {
        intent: rust(),
        text: "Ours.".into(),
    };
    assert!(world.refusal(early).contains("Adopt it here first"));

    world.apply(adopt(rust()));
    // The shared strategy said again is not a difference.
    world.apply(Command::SetLocalStrategy {
        intent: rust(),
        text: "Put gateways behind traits and keep the core free of them.".into(),
    });
    assert!(world.standing(&rust()).strategy.is_none());
    world.apply(Command::SetLocalStrategy {
        intent: rust(),
        text: "The pricing crate has no I/O dependency.".into(),
    });
    let reason = world
        .apply(Command::AddLocalReason {
            intent: rust(),
            text: "Pricing rules change every quarter.".into(),
            kind: ClaimKind::Expectation,
        })
        .unwrap();
    world.apply(Command::RecordLocalCost {
        intent: rust(),
        text: "Two crates where one would build faster.".into(),
    });
    let cost_as_reason = Command::AddLocalReason {
        intent: rust(),
        text: "x".into(),
        kind: ClaimKind::Cost,
    };
    assert!(world.refusal(cost_as_reason).contains("Record it as a cost"));

    world.apply(Command::AddLocalReason {
        intent: rust(),
        text: "A rates call inside a rule makes its tests slow.".into(),
        kind: ClaimKind::Threat,
    });

    let standing = world.standing(&rust());
    assert_eq!(standing.strategy.unwrap().value, "The pricing crate has no I/O dependency.");
    assert_eq!(standing.expectations.len(), 1);
    assert_eq!(standing.expectations[0].text, "Pricing rules change every quarter.");
    assert_eq!(standing.threats[0].text, "A rates call inside a rule makes its tests slow.");
    assert_eq!(standing.costs[0].text, "Two crates where one would build faster.");
    // The claim is the codebase's own and is kept with its intent.
    assert!(reason.as_str().starts_with("https://vetzal.com/id/claim/local.sample."));
    assert!(world.file("intents.ttl").contains(
        "a k:Expectation ;\n    k:statement \"Pricing rules change every quarter.\" .\n"
    ));
    // The shared intent is as the atlas gave it.
    let shared = world.model().intent(&rust()).unwrap();
    assert_eq!(
        shared.strategy.unwrap().value,
        "Put gateways behind traits and keep the core free of them."
    );
    assert_eq!(shared.reasons.len(), 2);

    // Clearing the strategy removes it.
    world.apply(Command::SetLocalStrategy {
        intent: rust(),
        text: "  ".into(),
    });
    assert!(world.standing(&rust()).strategy.is_none());
    assert!(!world.file("intents.ttl").contains("i:strategy"));
}

#[test]
fn a_codebase_says_which_of_its_paths_an_intent_applies_to() {
    let mut world = World::with(&[]);
    let scope = |paths: &[&str]| Command::SetLocalScope {
        intent: rust(),
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
    };
    assert!(world.refusal(scope(&["crates/pricing"])).contains("Adopt it here first"));

    world.apply(adopt(rust()));
    assert!(world.standing(&rust()).paths.is_empty());
    let model = world.model();
    let mut draft = Draft::default();
    stage(
        &scope(&[" crates/pricing ", "", "crates/billing"]),
        &model,
        &world.ids,
        &mut draft,
    )
    .unwrap();
    let told: Vec<String> = model
        .with_draft(&draft)
        .describe_draft(&draft)
        .into_iter()
        .map(|sentence| sentence.text)
        .collect();
    assert_eq!(told, ["Changed where 'Isolate the functional core in Rust' applies"]);
    world.store.commit(&draft).unwrap();
    assert_eq!(world.standing(&rust()).paths, ["crates/billing", "crates/pricing"]);
    // The paths are the codebase's own and are kept with its intent.
    let intents = world.file("intents.ttl");
    assert!(
        intents.contains("    i:scopePath \"crates/billing\" ,\n        \"crates/pricing\" ;\n"),
        "{intents}"
    );
    // The shared intent keeps the scope the atlas gave it.
    assert_eq!(world.model().intent(&rust()).unwrap().applies_to, ["docs/rust.md"]);

    // Saying the same again changes nothing. Naming other paths replaces them.
    let mut draft = Draft::default();
    stage(
        &scope(&["crates/pricing", "crates/billing"]),
        &world.model(),
        &world.ids,
        &mut draft,
    )
    .unwrap();
    assert!(draft.is_empty());
    world.apply(scope(&["crates/rates"]));
    world.reopen();
    assert_eq!(world.standing(&rust()).paths, ["crates/rates"]);

    // No paths says it applies to all of the codebase.
    world.apply(scope(&[]));
    assert!(world.standing(&rust()).paths.is_empty());
    assert!(!world.file("intents.ttl").contains("i:scopePath"));
}

#[test]
fn an_observation_recorded_by_hand_keeps_its_note_measures_and_findings() {
    let mut world = World::with(&[]);
    let observation = world
        .apply(Command::RecordObservation {
            intent: rust(),
            outcome: Outcome::NotBorneOut,
            note: Some("One crate slipped.".into()),
            measures: vec![
                count("core crates", 2),
                Measure {
                    name: "rates client behind a gateway".into(),
                    value: MeasureValue::Flag(false),
                },
            ],
            findings: vec![
                FindingInput {
                    kind: "core crate with an I/O dependency".into(),
                    value: Some("pricing".into()),
                    path: Some("crates/pricing/Cargo.toml".into()),
                    line: Some(14),
                    detail: Some("depends on reqwest".into()),
                },
                FindingInput {
                    kind: "core crate".into(),
                    value: Some("tax".into()),
                    ..FindingInput::default()
                },
            ],
            by: "Stacey Vetzal".into(),
            at: noon(4),
        })
        .unwrap();
    let view = world.standing(&rust()).observation.clone().unwrap();
    assert_eq!(
        view.sentence(),
        "Not held. Reviewed by Stacey Vetzal on 4 Dec 2026 at revision abc123."
    );
    assert_eq!(
        view.measures_brief().as_deref(),
        Some("core crates: 2, rates client behind a gateway: no")
    );
    assert_eq!(view.note.as_deref(), Some("One crate slipped."));
    assert_eq!(view.revision, Some(Revision::At("abc123".into())));
    assert_eq!(view.atlas_revision, Some(Revision::At("abc123".into())));
    assert!(!view.stale);
    assert_eq!(view.findings.len(), 2);
    assert_eq!(view.findings[0].place().as_deref(), Some("crates/pricing/Cargo.toml:14"));
    assert_eq!(view.findings[1].value.as_deref(), Some("tax"));

    let text = world.file("observations.ttl");
    assert!(text.contains("    o:name \"core crates\" ;\n    o:value 2 .\n"));
    assert!(text.contains("    o:name \"rates client behind a gateway\" ;\n    o:value false .\n"));
    assert!(text.contains("    o:line 14 ;\n"));
    assert!(text.contains("    o:method o:review ;\n"));
    assert!(
        world
            .file("codebase.ttl")
            .contains("agent:stacey-vetzal a prov:Agent ;\n    rdfs:label \"Stacey Vetzal\" .\n")
    );

    world.reopen();
    assert_eq!(world.standing(&rust()).observation, Some(view));

    // Removing it takes its measures and findings with it.
    world.apply(Command::RemoveObservation { observation });
    assert_eq!(world.standing(&rust()).kind, StandingKind::NoRecord);
    let text = world.file("observations.ttl");
    for class in ["o:Observation", "o:Measure", "o:Finding"] {
        assert!(!text.contains(class), "{text}");
    }
}

#[test]
fn text_with_marks_of_its_own_is_read_back_as_it_was_written() {
    let mut world = World::with(&[]);
    let note = "In C:\\rates\\new:\r\n\t\"pricing\" # 'tax' <b>\u{e9}\u{7f}";
    world.apply(Command::RecordObservation {
        intent: rust(),
        outcome: Outcome::BorneOut,
        note: Some(note.into()),
        measures: vec![Measure {
            name: "adherence".into(),
            value: MeasureValue::Number("0.5".into()),
        }],
        findings: vec![],
        by: "Stacey Vetzal".into(),
        at: noon(4),
    });
    let live = world.standing(&rust());
    world.reopen();
    assert_eq!(world.standing(&rust()), live);
    let observation = live.observation.unwrap();
    assert_eq!(observation.note.as_deref(), Some(note));
    assert_eq!(observation.measures[0].words(), "adherence: 0.5");
}

#[test]
fn a_new_observation_never_joins_one_of_another_intent_that_has_its_name() {
    // The name is the one for the general intent, and a person made it of another.
    let mut world = World::records(
        "observation:sample.craftsperson.isolate-functional-core a o:Observation ;
           o:of intent:craftsperson.rust.sparse ; o:inCodebase codebase:sample ;
           o:found o:notBorneOut ; o:note 'Of the other one.' ;
           o:observedAt '2026-12-02T10:00:00Z'^^xsd:dateTime .",
    );
    assert_eq!(world.standing(&sparse()).kind, StandingKind::NotHeld { drifted: false });
    world.apply(looked(general(), Outcome::BorneOut, 4));
    world.reopen();
    let observation = world.standing(&general()).observation.unwrap();
    assert_eq!((observation.outcome, observation.note), (Some(Outcome::BorneOut), None));
    assert_eq!(world.standing(&general()).kind, StandingKind::HeldUnrecorded);
    assert_eq!(world.standing(&sparse()).kind, StandingKind::NoRecord);
}

#[test]
fn an_observation_that_cannot_be_right_is_refused_and_nothing_is_written() {
    let mut world = World::with(&[]);
    let base = |counted: &str, kind: &str, by: &str| Command::RecordObservation {
        intent: rust(),
        outcome: Outcome::BorneOut,
        note: None,
        measures: vec![count(counted, 2)],
        findings: vec![FindingInput {
            kind: kind.into(),
            ..FindingInput::default()
        }],
        by: by.into(),
        at: noon(4),
    };
    assert!(world.refusal(base(" ", "x", "S")).contains("what was counted"));
    assert!(world.refusal(base("crates", " ", "S")).contains("what kind of thing"));
    assert!(world.refusal(base("crates", "x", "")).contains("who looked"));
    let not_one = Command::RemoveObservation {
        observation: rust(),
    };
    assert_eq!(world.refusal(not_one), "That is not an observation.");
    assert_eq!(world.file("observations.ttl"), "");
}

#[test]
fn the_codebase_can_be_named_and_described() {
    let mut world = World::with(&[]);
    world.apply(Command::DescribeCodebase {
        title: "Sample service".into(),
        description: "Prices orders.".into(),
    });
    let codebase = world.model().codebase().unwrap().clone();
    assert_eq!(codebase.title, "Sample service");
    assert_eq!(codebase.description.as_deref(), Some("Prices orders."));
    let text = world.file("codebase.ttl");
    assert_eq!(
        &text[text.find("@prefix").unwrap()..],
        "@prefix i: <https://vetzal.com/ns/intent#> .\n\
         @prefix codebase: <https://vetzal.com/id/codebase/> .\n\
         @prefix dcterms: <http://purl.org/dc/terms/> .\n\n\
         codebase:sample a i:Codebase ;\n    \
         dcterms:title \"Sample service\" ;\n    \
         dcterms:description \"Prices orders.\" .\n"
    );
    let nameless = Command::DescribeCodebase {
        title: " ".into(),
        description: String::new(),
    };
    assert!(world.refusal(nameless).contains("needs a name"));
}

#[test]
fn the_records_of_a_codebase_can_be_read_and_edited_with_no_catalogue() {
    let mut world = World::with(&[]);
    let inputs = Inputs {
        atlas: None,
        editable: false,
        repository: Some(sample()),
    };
    world.store = GraphStore::build(&inputs, environment_on(&world.files)).unwrap();
    assert_eq!(world.store.report().records, 0);
    assert_eq!(world.model().context().atlas_revision, None);
    assert_eq!(world.model().codebase().unwrap().title, "sample");
    let describe = |title: &str| Command::DescribeCodebase {
        title: title.into(),
        description: String::new(),
    };
    world.apply(describe("Sample service"));
    assert_eq!(world.model().codebase().unwrap().title, "Sample service");
    assert!(world.file("codebase.ttl").contains("\"Sample service\""));

    let claim = Command::CreateClaim(Box::new(NewClaim {
        key: "testing/slow-tests".into(),
        kind: ClaimKind::Threat,
        text: "Tests are slow.".into(),
        case_of: vec![],
        cases: vec![],
    }));
    assert_eq!(world.refusal(claim), "No catalogue is open, so there is nowhere to write this.");
}

#[test]
fn one_save_sends_shared_edits_to_the_catalogue_and_local_edits_to_the_codebase() {
    let mut world = World::fixture();
    let mut draft = Draft::default();
    let shared = Command::SetIntentText {
        intent: general(),
        field: IntentField::Strategy,
        text: "Keep decisions pure.".into(),
    };
    stage(&shared, &world.model(), &world.ids, &mut draft).unwrap();
    let model = world.model().with_draft(&draft);
    stage(&adopt(general()), &model, &world.ids, &mut draft).unwrap();
    let before = world.file("observations.ttl");

    let outcome = world.store.commit(&draft).unwrap();
    assert_eq!(outcome.catalogue, ["intents/craftsperson/isolate-functional-core.toml"]);
    assert_eq!(outcome.codebase, [".intent/intents.ttl"]);
    let record = world.files.read(&atlas().join(&outcome.catalogue[0])).unwrap();
    assert!(record.contains("strategy = \"Keep decisions pure.\""), "{record}");
    assert!(!record.contains("local.sample"));
    assert!(!world.file("intents.ttl").contains("Keep decisions pure."));
    // A file nothing changed in is left as it was, byte for byte.
    assert_eq!(world.file("observations.ttl"), before);

    let live = (world.standing(&general()), world.model().intent(&general()).unwrap().strategy);
    world.reopen();
    assert_eq!(
        (world.standing(&general()), world.model().intent(&general()).unwrap().strategy),
        live
    );
}

#[test]
fn the_shared_title_of_an_adopted_intent_is_still_a_shared_edit() {
    let mut world = World::fixture();
    world.apply(Command::SetIntentText {
        intent: rust(),
        field: IntentField::Title,
        text: "Keep the Rust core pure".into(),
    });
    let record = atlas().join("intents/craftsperson/rust/isolate-functional-core.toml");
    let text = world.files.read(&record).unwrap();
    assert!(text.contains("title = \"Keep the Rust core pure\""), "{text}");
    assert_eq!(world.standing(&rust()).title, "Keep the Rust core pure");
}

#[test]
fn a_record_file_that_could_not_be_read_is_never_overwritten() {
    let broken = "# Mine.\nthis is not turtle .\n";
    let mut world = World::with(&[("codebase.ttl", PREFIXES), ("observations.ttl", broken)]);
    let message = world.refusal(looked(general(), Outcome::BorneOut, 2));
    assert!(message.contains(".intent/observations.ttl could not be read"), "{message}");
    assert_eq!(world.file("observations.ttl"), broken);
    assert_eq!(world.standing(&general()).kind, StandingKind::NoRecord);
    // An edit with another home still goes through.
    world.apply(adopt(general()));
    assert_eq!(world.file("observations.ttl"), broken);
}

#[test]
fn a_file_that_is_not_a_record_is_not_read_and_not_touched() {
    const PAGE: &str = "# Guidance\n\n@prefix this is not Turtle .\n";
    let mut world = World::fixture();
    let without = common::quads(&world.store);
    world.files.put(record("guidance.md"), PAGE);

    world.reopen();
    assert_eq!(common::quads(&world.store), without);
    assert!(world.store.report().repository_failures.is_empty());

    world.apply(adopt(sparse()));
    assert!(world.file("intents.ttl").contains("rust.sparse"));
    assert_eq!(world.file("guidance.md"), PAGE);
}

#[test]
fn nothing_is_written_through_a_link_that_leads_out_of_the_records() {
    let folder = sample().join(FOLDER);
    let outside = |stem: &str| {
        format!(
            "'{stem}' is not a file in the repository's .intent folder, so nothing was written."
        )
    };
    let unread = ".intent/intents.ttl could not be read, so it will not be overwritten. Restore it from git first.";
    // The folder, and the file. One target is not there, one is a file that is no
    // record, and one is in the codebase and not among its records.
    for (link, target, refused) in [
        (folder.clone(), "/world/outside", outside("codebase")),
        (folder.clone(), "/world/nowhere", outside("codebase")),
        (folder.join("intents.ttl"), "/world/outside/intents.ttl", outside("intents")),
        (folder.join("intents.ttl"), "/world/outside/new.ttl", unread.to_owned()),
        (folder.join("intents.ttl"), "../src/intents.ttl", outside("intents")),
        (folder.join("intents.ttl"), "guidance.md", outside("intents")),
    ] {
        let files = codebase_with(&[("guidance.md", "# Written by smelt.\n")]);
        files.put("/world/outside/intents.ttl", "# Theirs.\n");
        files.put(sample().join("src/intents.ttl"), "# Not a record.\n");
        files.put_link(&link, target);
        let mut world = World::open(files, FixedRevision::at(Some("abc123")));
        let before = world.files.contents("/");
        let error = world.try_apply(&adopt(rust())).unwrap_err().to_string();
        assert_eq!(error, refused, "{} -> {target}", link.display());
        assert_eq!(world.files.contents("/"), before, "{} -> {target}", link.display());
    }
}

#[test]
fn a_link_that_stays_among_the_records_is_followed_and_stays_a_link() {
    let folder = sample().join(FOLDER);
    let files = codebase_with(&[]);
    files.put(sample().join("records/kept/intents.ttl"), PREFIXES);
    files.put_link(&folder, "records");
    files.put_link(sample().join("records/intents.ttl"), "kept/intents.ttl");
    let mut world = World::open(files, FixedRevision::at(Some("abc123")));
    world.apply(adopt(rust()));
    let kept = sample().join("records/kept/intents.ttl");
    assert_eq!(world.files.resolve(&folder.join("intents.ttl")).unwrap(), kept);
    let text = world.files.read(&kept).unwrap();
    assert!(text.contains("i:stance i:adopted"), "{text}");
}

#[test]
fn a_rewritten_file_keeps_its_header_and_changes_only_the_blocks_that_changed() {
    let mut world = World::fixture();
    let before = world.file("intents.ttl");
    world.apply(Command::SetLocalStrategy {
        intent: sparse(),
        text: "Nothing to do.".into(),
    });
    let after = world.file("intents.ttl");
    assert!(after.starts_with("# What this codebase decided about the shared intents.\n\n@prefix"));
    let changed: Vec<&str> =
        after.lines().filter(|line| !before.lines().any(|l| l == *line)).collect();
    assert_eq!(changed, ["    i:strategy \"Nothing to do.\" ;"]);
    assert!(before.lines().all(|line| after.lines().any(|l| l == line)));
}

// Recording what checks found.

#[test]
fn a_run_of_checks_becomes_one_observation_for_each_intent_it_looked_at() {
    let revision = "fc16afe7a56ec0da3bed2e2bae20588415c45165";
    let mut world = World::standing_as("", code_at(revision));
    let summary = world.observe_fixture();
    assert_eq!((summary.observations, summary.replaced), (5, 0));

    let failed = world.standing(&rust());
    assert_eq!(failed.kind, StandingKind::NotHeld { drifted: false });
    let observation = &failed.observation.as_ref().unwrap();
    assert_eq!(
        observation.sentence(),
        "Not held. Checked by assay 1.2.0 on 4 Dec 2026 at revision fc16afe."
    );
    assert_eq!(observation.revision, Some(Revision::At(revision.into())));
    assert_eq!(observation.atlas_revision, Some(Revision::At("abc123".into())));
    assert_eq!(observation.doubts(), []);
    assert_eq!(observation.required, Some(true));
    assert_eq!(observation.answers.as_deref(), Some("Core crates do not depend on I/O crates."));
    assert_eq!(
        observation.note.as_deref(),
        Some("1 core crate depends on an I/O crate. 2 crates read.")
    );
    // Every signal is one measure, named as the check names it.
    assert_eq!(
        observation.measures,
        [
            count("core crates", 2),
            count("core crates with io dependencies", 1)
        ]
    );
    // It is not held, so each place the check points at is a finding. The
    // first is named by a signal item. The second is only a place.
    let found: Vec<_> = observation
        .findings
        .iter()
        .map(|f| (f.kind.as_str(), f.value.as_deref(), f.place(), f.detail.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            (
                "core crate with io dependencies",
                Some("pricing"),
                Some("crates/pricing/Cargo.toml:14".into()),
                Some("dependency: reqwest")
            ),
            ("location", None, Some("crates/tax/Cargo.toml".into()), None),
        ]
    );
    assert_eq!((summary.measures, summary.findings), (8, 2));
    let apart = world.standing(&sparse());
    assert_eq!(apart.kind, StandingKind::DoesNotApply);
    assert_eq!(apart.observation.as_ref().unwrap().required, Some(false));
    // A check that could not tell keeps its reason and nothing else.
    let unknown = world.standing(&general());
    assert_eq!(unknown.kind, StandingKind::Undetermined);
    assert_eq!(
        unknown.observation.unwrap().note.as_deref(),
        Some("KeyError: 'business_rule_pattern'.")
    );
    // Nobody looked at this one.
    assert_eq!(world.standing(&odd()).kind, StandingKind::NoRecord);

    let text = world.file("observations.ttl");
    assert!(text.contains(
        "observation:sample.craftsperson.rust.prefer-fakes-at-boundaries a o:Observation ;\n"
    ));
    assert!(text.contains("    o:found o:borneOut ;\n"));
    assert!(text.contains("    o:method o:toolRun ;\n"));
    assert!(world.file("records.ttl").contains("Sample service"));
    assert!(
        world
            .file("codebase.ttl")
            .contains("agent:assay a prov:SoftwareAgent ;\n    rdfs:label \"assay 1.2.0\" .\n")
    );
    assert_eq!(text.matches("o:atAtlasRevision \"abc123\" ;").count(), 5);
    assert_eq!(text.matches(&format!("o:atRevision \"{revision}\" ;")).count(), 5);
    // What an intent asked is kept for each intent the atlas has.
    assert_eq!(text.matches("o:intentFingerprint \"sha256:").count(), 3);
    // A held intent keeps what was counted and no places.
    assert!(text.contains("    o:name \"test fakes\" ;\n    o:value 3 .\n"));
    assert!(text.contains("    o:name \"members without lint inheritance\" ;\n    o:value 0 .\n"));
    assert!(!text.contains("FixedClock"), "{text}");
    assert_eq!(text.matches(" a o:Finding ;").count(), 2);
    assert!(no_angle_brackets(&text), "{text}");
}

#[test]
fn what_a_commit_would_write_is_known_before_it_and_writing_nothing_new_names_no_file() {
    let mut world = World::with(&[("codebase.ttl", PREFIXES)]);
    let draft =
        |world: &World| check::draft(&reports(&world.model()), &world.model(), &run(4)).unwrap().0;
    let first = draft(&world);
    let before = world.all_files();
    let planned = world.store.would_write(&first).unwrap();
    assert_eq!(planned.codebase, [".intent/codebase.ttl", ".intent/observations.ttl"]);
    assert_eq!(world.all_files(), before);
    assert_eq!(world.file("observations.ttl"), "");
    assert_eq!(world.store.commit(&first).unwrap(), planned);
    // The same run again would change no file.
    let again = draft(&world);
    let before = world.all_files();
    assert_eq!(world.store.would_write(&again).unwrap(), alloy_graph::Written::default());
    assert_eq!(world.all_files(), before);

    // It fails where the commit would.
    let broken = World::with(&[
        ("codebase.ttl", PREFIXES),
        ("observations.ttl", "not turtle"),
    ]);
    let before = broken.all_files();
    let error = broken.store.would_write(&draft(&broken)).unwrap_err();
    assert_eq!(broken.all_files(), before);
    assert!(error.to_string().contains("could not be read"), "{error}");
}

#[test]
fn a_record_file_that_changed_since_it_was_read_is_not_overwritten() {
    let mut world = World::with(&[]);
    world.apply(adopt(rust()));
    world.reopen();
    let (codebase, intents) = (world.file("codebase.ttl"), world.file("intents.ttl"));

    // Someone else decides something, and then takes the file away.
    let path = record("intents.ttl");
    let theirs = format!("{intents}# From another program.\n");
    world.files.put(&path, theirs.as_str());
    const REFUSAL: &str = ".intent/intents.ttl changed on disk since it was read, so nothing was written. Read it again, then make the change again.";
    assert_eq!(world.refusal(adopt(odd())), REFUSAL);
    assert_eq!(world.file("intents.ttl"), theirs);
    world.files.take_out(&path);
    assert_eq!(world.refusal(adopt(odd())), REFUSAL);
    assert!(!world.files.is_there(&path));
    assert_eq!(world.file("codebase.ttl"), codebase);

    // Once it is read again, the change goes in beside theirs.
    world.files.put(&path, theirs.as_str());
    world.reopen();
    world.apply(adopt(odd()));
    world.reopen();
    assert_eq!(world.standing(&rust()).stance, Some(Decision::Adopted));
    assert_eq!(world.standing(&odd()).stance, Some(Decision::Adopted));
}

#[test]
fn a_refused_edit_of_several_files_writes_none_of_them_and_says_so_beforehand() {
    let mut world = World::with(&[]);
    // The folder had no records when it was read, and another program has
    // described the codebase since.
    let theirs = format!("{PREFIXES}# From another program.\n");
    world.files.put(record("codebase.ttl"), theirs.as_str());
    let before = world.all_files();

    let mut draft = Draft::default();
    stage(&adopt(rust()), &world.model(), &world.ids, &mut draft).unwrap();
    let planned = world.store.would_write(&draft).unwrap_err().to_string();
    let refused = world.store.commit(&draft).unwrap_err().to_string();
    assert!(planned.starts_with(".intent/codebase.ttl changed on disk"), "{planned}");
    assert_eq!(refused, planned);
    assert_eq!(world.all_files(), before);
    assert_eq!(world.file("codebase.ttl"), theirs);
    assert!(!world.files.is_there(&record("intents.ttl")));
}

#[test]
fn a_change_to_a_file_that_an_edit_leaves_alone_does_not_stop_it() {
    let mut world = World::with(&[]);
    world.apply(adopt(rust()));
    world.apply(looked(rust(), Outcome::BorneOut, 5));
    let theirs = format!("{}# From another program.\n", world.file("observations.ttl"));
    world.files.put(record("observations.ttl"), theirs.as_str());
    // Two edits in a row: what this program wrote itself is no surprise.
    world.apply(adopt(odd()));
    world.apply(adopt(sparse()));
    assert_eq!(world.file("observations.ttl"), theirs);
    world.reopen();
    for intent in [rust(), odd(), sparse()] {
        assert_eq!(world.standing(&intent).stance, Some(Decision::Adopted));
    }
}

#[test]
fn a_run_of_every_check_leaves_out_what_was_set_aside_and_never_for_what_a_tool_found() {
    let mut world = World::with(&[]);
    world.observe_fixture();
    // A check found that this does not apply. The code can change, so the
    // check runs again.
    assert_eq!(world.standing(&sparse()).kind, StandingKind::DoesNotApply);
    assert_eq!(world.standing(&sparse()).left_out(), None);
    // A person said it.
    world.apply(looked(sparse(), Outcome::DoesNotApply, 5));
    assert_eq!(world.standing(&sparse()).left_out(), Some(LeftOut::DoesNotApply));

    world.apply(decide(rust(), Decision::Declined, Some("One crate.")));
    world.apply(decide(general(), Decision::Deferred, Some("After the move.")));
    assert_eq!(world.standing(&rust()).left_out(), Some(LeftOut::Declined));
    assert_eq!(world.standing(&general()).left_out(), Some(LeftOut::Deferred));
    world.apply(adopt(odd()));
    assert_eq!(world.standing(&odd()).left_out(), None);
}

/// How many resources of a class the store holds.
fn held(world: &World, class: &str) -> String {
    column(&world.store, &format!("SELECT (COUNT(?x) AS ?n) WHERE {{ ?x a o:{class} }}"))[0].clone()
}

/// Measures and findings that no observation has.
fn orphans(world: &World) -> String {
    column(
        &world.store,
        "SELECT (COUNT(?part) AS ?n) WHERE {
            { ?part a o:Measure } UNION { ?part a o:Finding }
            FILTER NOT EXISTS { ?observation o:hasMeasure|o:hasFinding ?part }
        }",
    )[0]
    .clone()
}

#[test]
fn recording_the_same_run_twice_replaces_and_does_not_duplicate() {
    let mut world = World::with(&[]);
    let first_run = world.observe_fixture();
    assert_eq!((first_run.replaced, first_run.dropped), (0, 0));
    let first = world.file("observations.ttl");
    assert_eq!(held(&world, "Observation"), "5");

    let again = world.observe_fixture();
    assert_eq!((again.replaced, again.dropped), (5, 0));
    assert_eq!(world.file("observations.ttl"), first);
    assert_eq!(held(&world, "Observation"), "5");

    // A changed result replaces the earlier one.
    world.observe(&passing(&world.model()));
    assert_eq!(held(&world, "Observation"), "5");
    assert_eq!(world.standing(&rust()).kind, StandingKind::HeldUnrecorded);
}

#[test]
fn observing_again_at_another_commit_leaves_one_observation_of_each_intent() {
    let mut world = World::standing_as("", code_at("aaaaaaaaaaaaaaaa"));
    let first = world.observe(&passing(&world.model()));
    assert_eq!((first.observations, first.measures, first.findings), (5, 8, 0));
    assert_eq!(world.standing(&rust()).kind, StandingKind::HeldUnrecorded);

    // The same intents at a later commit, where one is no longer held.
    world.move_to("bbbbbbbbbbbbbbbb");
    let second = world.observe_fixture();
    assert_eq!((second.observations, second.replaced, second.dropped), (5, 5, 0));
    let text = world.file("observations.ttl");
    assert_eq!(text.matches("o:atRevision \"bbbbbbbbbbbbbbbb\" ;").count(), 5);
    assert!(!text.contains("aaaaaaaaaaaaaaaa"), "{text}");
    // An observation is named for its codebase and its intent, not for where
    // the codebase stood.
    assert!(text.contains(
        "observation:sample.craftsperson.rust.isolate-functional-core a o:Observation ;\n"
    ));

    // Counted through a store built again from the files.
    world.reopen();
    assert_eq!(held(&world, "Observation"), "5");
    assert_eq!(held(&world, "Measure"), second.measures.to_string());
    assert_eq!(held(&world, "Finding"), second.findings.to_string());
    assert_eq!(orphans(&world), "0");
    assert_eq!(
        column(
            &world.store,
            "SELECT (COUNT(DISTINCT ?intent) AS ?n) WHERE { ?x a o:Observation ; o:of ?intent }"
        ),
        ["5"]
    );

    // The one observation says the intent was held before, and that is all
    // it keeps of the first run.
    let standing = world.standing(&rust());
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: true });
    let latest = standing.observation.unwrap();
    assert_eq!(
        latest.sentence(),
        "Not held. Checked by assay 1.2.0 on 4 Dec 2026 at revision bbbbbbb."
    );
    assert_eq!(text.matches("o:heldBefore true ;").count(), 1);
}

#[test]
fn a_review_and_a_tool_run_of_one_intent_replace_each_other() {
    let mut world = World::with(&[]);
    world.observe_fixture();
    assert_eq!(held(&world, "Finding"), "2");

    // A person looks after the tool. Their review is now the observation.
    world.apply(looked(rust(), Outcome::BorneOut, 5));
    assert_eq!(held(&world, "Observation"), "5");
    assert_eq!((held(&world, "Finding"), orphans(&world)), ("0".into(), "0".into()));
    let reviewed = world.standing(&rust()).observation.unwrap();
    assert_eq!(
        reviewed.sentence(),
        "Held. Reviewed by Stacey Vetzal on 5 Dec 2026 at revision abc123."
    );
    assert!(reviewed.measures.is_empty());

    // The tool looks again, and its run replaces the review.
    let rerun = world.observe_fixture();
    assert_eq!(rerun.replaced, 5);
    assert_eq!(held(&world, "Observation"), "5");
    assert_eq!(orphans(&world), "0");
    assert_eq!(world.standing(&rust()).kind, StandingKind::NotHeld { drifted: true });
}

#[test]
fn an_adoption_read_from_a_check_still_says_so_after_the_check_is_replaced() {
    let mut world = World::with(&[]);
    world.observe(&passing(&world.model()));
    world.apply(adopt(rust()));
    let read_from =
        "    prov:wasDerivedFrom observation:sample.craftsperson.rust.isolate-functional-core .\n";
    let adopted = world.file("intents.ttl");
    assert!(adopted.contains(read_from), "{adopted}");
    let decided =
        "Read from a check that found it held, and confirmed by Stacey Vetzal on 4 Dec 2026.";
    assert_eq!(world.standing(&rust()).decided.as_deref(), Some(decided));

    // The check is replaced by one at a later commit that finds otherwise.
    world.move_to("bbbbbbbbbbbbbbbb");
    world.observe_fixture();
    // The adoption did not change, and what it names is still a record.
    assert_eq!(world.file("intents.ttl"), adopted);
    assert!(ask(
        &world.store,
        "ASK { ?local i:appliesIn ?codebase ; prov:wasDerivedFrom ?observation .
            ?observation a o:Observation ; o:atRevision 'bbbbbbbbbbbbbbbb' }"
    ));
    assert!(!ask(
        &world.store,
        "ASK { ?local i:appliesIn ?codebase ; prov:wasDerivedFrom ?gone .
            FILTER NOT EXISTS { ?gone a o:Observation } }"
    ));
    world.reopen();
    let standing = world.standing(&rust());
    assert_eq!(standing.decided.as_deref(), Some(decided));
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: true });

    // Removing the observation leaves the adoption reading from nothing.
    let observation = standing.observation.unwrap().iri;
    world.apply(Command::RemoveObservation { observation });
    assert!(!world.file("intents.ttl").contains("prov:wasDerivedFrom"));
    assert_eq!(
        world.standing(&rust()).decided.as_deref(),
        Some("Decided by Stacey Vetzal on 4 Dec 2026.")
    );
}

/// Records as they were written before a new observation replaced the
/// earlier one: two runs of two intents, named for the commit of each run,
/// and an adoption read from the first run.
const SEVERAL: &str = "
@prefix prov: <http://www.w3.org/ns/prov#> .
@prefix measure: <https://vetzal.com/id/measure/> .
@prefix finding: <https://vetzal.com/id/finding/> .
observation:sample.aaaaaaaaaaaa.craftsperson.rust.isolate-functional-core a o:Observation ;
    o:of intent:craftsperson.rust.isolate-functional-core ; o:inCodebase codebase:sample ;
    o:atRevision 'aaaaaaaaaaaa' ; o:found o:borneOut ; o:method o:toolRun ;
    o:observedAt '2026-11-20T09:00:00Z'^^xsd:dateTime ;
    o:hasMeasure measure:sample.aaaaaaaaaaaa.craftsperson.rust.isolate-functional-core.1 .
measure:sample.aaaaaaaaaaaa.craftsperson.rust.isolate-functional-core.1 a o:Measure ;
    o:name 'core crates' ; o:value 2 .
observation:sample.bbbbbbbbbbbb.craftsperson.rust.isolate-functional-core a o:Observation ;
    o:of intent:craftsperson.rust.isolate-functional-core ; o:inCodebase codebase:sample ;
    o:atRevision 'bbbbbbbbbbbb' ; o:found o:notBorneOut ; o:method o:toolRun ;
    o:observedAt '2026-12-02T16:30:00Z'^^xsd:dateTime ;
    o:hasFinding finding:sample.bbbbbbbbbbbb.craftsperson.rust.isolate-functional-core.1 .
finding:sample.bbbbbbbbbbbb.craftsperson.rust.isolate-functional-core.1 a o:Finding ;
    o:kind 'location' ; o:path 'crates/pricing/Cargo.toml' .
observation:sample.aaaaaaaaaaaa.craftsperson.isolate-functional-core a o:Observation ;
    o:of intent:craftsperson.isolate-functional-core ; o:inCodebase codebase:sample ;
    o:atRevision 'aaaaaaaaaaaa' ; o:found o:borneOut ; o:method o:toolRun ;
    o:observedAt '2026-11-20T09:00:00Z'^^xsd:dateTime ;
    o:hasMeasure measure:sample.aaaaaaaaaaaa.craftsperson.isolate-functional-core.1 .
measure:sample.aaaaaaaaaaaa.craftsperson.isolate-functional-core.1 a o:Measure ;
    o:name 'core crates' ; o:value 2 .
observation:sample.bbbbbbbbbbbb.craftsperson.isolate-functional-core a o:Observation ;
    o:of intent:craftsperson.isolate-functional-core ; o:inCodebase codebase:sample ;
    o:atRevision 'bbbbbbbbbbbb' ; o:found o:notBorneOut ; o:method o:toolRun ;
    o:observedAt '2026-12-02T16:30:00Z'^^xsd:dateTime .
intent:local.sample.craftsperson.rust.isolate-functional-core a i:Intent ;
    i:appliesIn codebase:sample ; i:specializes intent:craftsperson.rust.isolate-functional-core ;
    i:stance i:adopted ;
    prov:wasDerivedFrom observation:sample.aaaaaaaaaaaa.craftsperson.rust.isolate-functional-core .
intent:local.sample.craftsperson.isolate-functional-core a i:Intent ;
    i:appliesIn codebase:sample ; i:specializes intent:craftsperson.isolate-functional-core ;
    i:stance i:adopted ;
    prov:wasDerivedFrom observation:sample.aaaaaaaaaaaa.craftsperson.isolate-functional-core .
";

#[test]
fn records_with_several_observations_of_an_intent_stand_on_the_latest_of_each() {
    let world = World::records(SEVERAL);
    let standing = world.standing(&rust());
    assert_eq!(
        standing.observation.unwrap().sentence(),
        "Not held. Checked on 2 Dec 2026 at revision bbbbbbb."
    );
    // Read as written, the latest has not been told what the earlier found.
    assert_eq!(standing.kind, StandingKind::NotHeld { drifted: false });
}

#[test]
fn the_next_observation_recorded_reduces_every_intent_to_its_latest() {
    let mut world = World::records(SEVERAL);
    assert_eq!(held(&world, "Observation"), "4");

    // One intent is observed again. The other is not.
    world.apply(looked(rust(), Outcome::NotBorneOut, 5));
    world.reopen();
    assert_eq!(held(&world, "Observation"), "2");
    assert_eq!((held(&world, "Measure"), held(&world, "Finding")), ("0".into(), "0".into()));
    assert_eq!(orphans(&world), "0");
    let text = world.file("records.ttl");
    assert!(!text.contains("aaaaaaaaaaaa"), "{text}");

    // The intent observed again has the new observation, under the name
    // that does not change, and its adoption is read from that.
    let again = world.standing(&rust());
    assert_eq!(
        again.observation.as_ref().unwrap().sentence(),
        "Not held. Reviewed by Stacey Vetzal on 5 Dec 2026 at revision abc123."
    );
    assert!(text.contains(
        "    prov:wasDerivedFrom observation:sample.craftsperson.rust.isolate-functional-core .\n"
    ));
    // The other intent keeps its latest as it was written, and its adoption
    // is read from that.
    let kept = world.standing(&general());
    assert_eq!(
        kept.observation.as_ref().unwrap().sentence(),
        "Not held. Checked on 2 Dec 2026 at revision bbbbbbb."
    );
    assert!(text.contains(
        "    prov:wasDerivedFrom observation:sample.bbbbbbbbbbbb.craftsperson.isolate-functional-core .\n"
    ));
    // Both keep that an observation now removed found the intent held.
    for standing in [again, kept] {
        assert_eq!(standing.kind, StandingKind::NotHeld { drifted: true });
        assert_eq!(standing.decided.as_deref(), Some("Read from a check that found it held."));
    }
    assert!(!ask(
        &world.store,
        "ASK { ?local i:appliesIn ?codebase ; prov:wasDerivedFrom ?gone .
            FILTER NOT EXISTS { ?gone a o:Observation } }"
    ));
}

#[test]
fn a_run_that_looked_at_other_intents_says_how_many_older_observations_it_removed() {
    let mut world = World::records(SEVERAL);
    let only_sparse = found("craftsperson/rust/sparse", Found::Held, json!({}));
    let summary = world.observe(&[only_sparse]);
    assert_eq!((summary.observations, summary.replaced, summary.dropped), (1, 0, 2));
    assert_eq!(held(&world, "Observation"), "3");
    assert_eq!(orphans(&world), "0");
    // A run that looked at nothing changes nothing.
    let (draft, summary) = check::draft(&[], &world.model(), &run(5)).unwrap();
    assert!(draft.is_empty() && summary == Summary::default());
}

#[test]
fn a_run_on_code_not_yet_committed_is_recorded_as_next_after_the_commit() {
    let unsaved = FixedRevision {
        code: Some(Revision::NextAfter("abc123".into())),
        ..FixedRevision::at(Some("abc123"))
    };
    let mut world = World::standing_as("", unsaved);
    world.observe_fixture();
    let observation = world.standing(&rust()).observation.clone().unwrap();
    assert_eq!(observation.revision, Some(Revision::NextAfter("abc123".into())));
    assert_eq!(
        observation.sentence(),
        "Not held. Checked by assay 1.2.0 on 4 Dec 2026 on the next commit after abc123, not yet committed."
    );
    let text = world.file("observations.ttl");
    assert_eq!(text.matches("o:nextAfterRevision \"abc123\" ;").count(), 5);
    assert!(!text.contains("o:atRevision"), "{text}");

    // The same run again changes nothing. A run at the clean commit replaces
    // the run made before the commit existed.
    assert_eq!(world.observe_fixture().replaced, 5);
    assert_eq!(world.file("observations.ttl"), text);
    world.reopen();
    assert_eq!(world.observe_fixture().replaced, 5);
    let text = world.file("observations.ttl");
    assert!(!text.contains("o:nextAfterRevision"), "{text}");
    assert_eq!(text.matches("o:atRevision \"abc123\" ;").count(), 5);
}

// Settling a check made before its commit existed.

const ATLAS_COMMIT: &str = "f7f3ad0064b250ca2072f9a259756cd11ac35bc7";

fn files(code: &str) -> Vec<TreeEntry> {
    vec![
        TreeEntry::new("src/main.rs", code),
        TreeEntry::new("Cargo.toml", "c0ffee"),
        // The codebase's own records are not part of what was looked at.
        TreeEntry::new(".intent/observations.ttl", "whatever-it-was-then"),
    ]
}

/// A repository whose code is on the next commit after abc123, with a
/// run of checks recorded in it.
fn observed_before_its_commit() -> (World, FixedRevision) {
    let pending = FixedRevision {
        code: Some(Revision::NextAfter("abc123".into())),
        on_disk: Some(files("b10b")),
        ..FixedRevision::at(Some("abc123"))
    };
    let mut world = World::standing_as("", pending.clone());
    world.observe_fixture();
    (world, pending)
}

#[test]
fn a_check_on_the_next_commit_keeps_a_fingerprint_and_a_check_at_a_commit_keeps_none() {
    let (world, _) = observed_before_its_commit();
    let text = world.file("observations.ttl");
    assert_eq!(
        text.matches("    o:nextAfterRevision \"abc123\" ;\n    o:treeFingerprint \"sha256:")
            .count(),
        5
    );
    assert!(!text.contains("o:atlasTreeFingerprint"), "the atlas was at a commit");
    let observation = world.standing(&rust()).observation.clone().unwrap();
    assert!(observation.fingerprint.as_deref().is_some_and(|f| f.starts_with("sha256:")));
    assert_eq!(observation.atlas_fingerprint, None);
    // The commit is still to come, so there is nothing to say about it yet.
    assert!(observation.pointer_notes.is_empty());
    assert!(world.store.resolutions().iter().all(|r| r.verdict == Verdict::Pending));
    assert_eq!(world.store.resolutions().len(), 5);
    assert!(world.store.resolve_draft().unwrap().is_empty());
}

#[test]
fn a_pointer_resolves_to_the_one_later_commit_with_the_same_files() {
    let (mut world, pending) = observed_before_its_commit();
    let before = world.all_files();
    // The work is committed as it was checked. A second commit follows it,
    // and an unrelated branch commit has other files.
    let committed = FixedRevision {
        code: Some(Revision::At("ddd444".into())),
        commits: vec![
            ("ccc333", "abc123", files("b10b")),
            ("ddd444", "ccc333", files("f00d")),
            ("eee555", "abc123", files("0ther")),
        ],
        ..pending
    };
    world.reopen_as(committed);
    let resolutions = world.store.resolutions().to_vec();
    assert_eq!(resolutions.len(), 5);
    assert!(resolutions.iter().all(|r| r.verdict == Verdict::Resolved("ccc333".into())));
    assert_eq!(
        resolutions
            .iter()
            .find(|r| r.of == "Isolate the functional core in Rust")
            .unwrap()
            .line(),
        "Isolate the functional core in Rust, the codebase, next after abc123: resolved: at revision ccc333"
    );
    // Looking changes nothing.
    assert_eq!(world.all_files(), before);
    assert_eq!(
        world.standing(&rust()).observation.as_ref().unwrap().pointer_notes,
        ["What was checked in the codebase has since been committed as revision ccc333."]
    );

    let draft = world.store.resolve_draft().unwrap();
    let outcome = world.store.commit(&draft).unwrap();
    assert_eq!(outcome.codebase, [".intent/observations.ttl"]);
    let text = world.file("observations.ttl");
    assert_eq!(text.matches("o:atRevision \"ccc333\" ;").count(), 5);
    assert!(!text.contains("o:nextAfterRevision"), "{text}");
    assert!(!text.contains("o:treeFingerprint"), "{text}");
    let observation = world.standing(&rust()).observation.clone().unwrap();
    assert_eq!(observation.revision, Some(Revision::At("ccc333".into())));
    assert_eq!(observation.fingerprint, None);
    assert!(observation.pointer_notes.is_empty());
    assert!(world.store.resolutions().is_empty());
    assert!(world.store.resolve_draft().unwrap().is_empty());
}

#[test]
fn a_pointer_is_left_alone_when_what_was_committed_differs_or_two_commits_match() {
    let (mut world, pending) = observed_before_its_commit();
    let before = world.all_files();
    let differs = FixedRevision {
        commits: vec![("ccc333", "abc123", files("ed17ed"))],
        ..pending.clone()
    };
    world.reopen_as(differs);
    assert!(world.store.resolutions().iter().all(|r| r.verdict == Verdict::Differs));
    assert!(world.store.resolve_draft().unwrap().is_empty());
    assert_eq!(world.all_files(), before);
    let observation = world.standing(&rust()).observation.clone().unwrap();
    assert_eq!(observation.revision, Some(Revision::NextAfter("abc123".into())));
    assert_eq!(
        observation.pointer_notes,
        [
            "Weaker evidence: what was committed to the codebase after abc123 differs from what was checked."
        ]
    );
    assert_eq!(
        world.store.resolutions()[0].verdict.words(),
        "cannot be resolved: what was committed differs from what was checked"
    );

    let twins = FixedRevision {
        commits: vec![
            ("ccc333", "abc123", files("b10b")),
            ("eee555", "abc123", files("b10b")),
        ],
        ..pending
    };
    world.reopen_as(twins);
    assert!(world.store.resolutions().iter().all(|r| r.verdict == Verdict::Ambiguous));
    assert!(world.store.resolve_draft().unwrap().is_empty());
}

#[test]
fn a_change_to_the_codebases_own_records_does_not_stop_a_pointer_resolving() {
    let (mut world, pending) = observed_before_its_commit();
    let mut with_records = files("b10b");
    with_records[2] = TreeEntry::new(".intent/observations.ttl", "written-by-the-observation");
    with_records.push(TreeEntry::new(".intent/guidance.md", "not-a-record"));
    world.reopen_as(FixedRevision {
        commits: vec![("ccc333", "abc123", with_records)],
        ..pending
    });
    assert!(
        world
            .store
            .resolutions()
            .iter()
            .all(|r| matches!(r.verdict, Verdict::Resolved(_)))
    );
}

/// The files of an atlas: an intent record, a validator, and a page that is
/// not check code.
fn atlas_files(check: &str, page: &str) -> Vec<TreeEntry> {
    vec![
        TreeEntry::new("intents/craftsperson/rust/sparse.toml", "5ba45e"),
        TreeEntry::new("checks/rust/core-has-no-io.py", check),
        TreeEntry::new("conventions/cli-ux.md", page),
    ]
}

#[test]
fn a_check_read_from_an_atlas_not_yet_committed_keeps_its_fingerprint_until_a_commit_matches() {
    let unsaved_atlas = FixedRevision {
        atlas: Some(Revision::NextAfter(ATLAS_COMMIT.into())),
        on_disk: Some(atlas_files("c4ec", "d0c5")),
        ..FixedRevision::at(Some("abc123"))
    };
    let mut world = World::standing_as("", unsaved_atlas.clone());
    world.observe_fixture();
    let text = world.file("observations.ttl");
    assert_eq!(
        text.matches(&format!(
            "    o:nextAfterAtlasRevision \"{ATLAS_COMMIT}\" ;\n    o:atlasTreeFingerprint \"sha256:"
        ))
        .count(),
        5
    );
    assert!(!text.contains("o:treeFingerprint"), "the codebase was at a commit");
    assert!(world.store.resolutions().iter().all(|r| r.tree == Tree::Atlas));
    // A commit whose validator differs from the one that ran does not match.
    world.reopen_as(FixedRevision {
        atlas: Some(Revision::At("ccc333".into())),
        commits: vec![("ccc333", ATLAS_COMMIT, atlas_files("0ther", "d0c5"))],
        ..unsaved_atlas.clone()
    });
    assert!(world.store.resolutions().iter().all(|r| r.verdict == Verdict::Differs));
    let doubts = |world: &World| world.standing(&rust()).observation.unwrap().doubts();
    assert!(doubts(&world).contains(&Doubt::UncommittedCatalogue));
    // Only the validators count, so a later commit with the same ones
    // resolves it, whatever else it changed.
    world.reopen_as(FixedRevision {
        atlas: Some(Revision::At("bbb222".into())),
        commits: vec![("bbb222", ATLAS_COMMIT, atlas_files("c4ec", "ed17ed"))],
        ..unsaved_atlas
    });
    assert_eq!(doubts(&world), [], "the commit that was read is known");
    let draft = world.store.resolve_draft().unwrap();
    world.store.commit(&draft).unwrap();
    let text = world.file("observations.ttl");
    assert_eq!(text.matches("o:atAtlasRevision \"bbb222\" ;").count(), 5);
    assert!(
        !text.contains("nextAfterAtlasRevision") && !text.contains("atlasTreeFingerprint"),
        "{text}"
    );
    let observation = world.standing(&rust()).observation.clone().unwrap();
    assert!(!observation.stale && observation.exact);
}

#[test]
fn an_observation_made_by_hand_on_the_next_commit_keeps_both_fingerprints() {
    let pending = FixedRevision {
        atlas: Some(Revision::NextAfter("aaa111".into())),
        code: Some(Revision::NextAfter("abc123".into())),
        on_disk: Some(files("b10b")),
        ..FixedRevision::default()
    };
    let mut world = World::standing_as("", pending);
    world.apply(looked(rust(), Outcome::BorneOut, 4));
    let text = world.file("observations.ttl");
    assert!(text.contains("    o:nextAfterRevision \"abc123\" ;\n    o:treeFingerprint \"sha256:"));
    assert!(text.contains(
        "    o:nextAfterAtlasRevision \"aaa111\" ;\n    o:atlasTreeFingerprint \"sha256:"
    ));
    let observation = world.standing(&rust()).observation.clone().unwrap();
    // The records folder is left out of the codebase's fingerprint and not
    // out of the atlas's.
    assert_ne!(observation.fingerprint, observation.atlas_fingerprint);
}

#[test]
fn a_tool_that_reports_under_a_new_name_keeps_one_name() {
    let mut world = World::fixture();
    assert!(world.file("codebase.ttl").contains("rdfs:label \"cmv\" ."));
    let named = |by: &str| Run {
        by: by.into(),
        ..run(4)
    };
    let reports = reports(&world.model());
    world.observe_by(&reports, &named("cmv 3.4.0"));
    let written = world.file("codebase.ttl");
    assert!(written.contains("agent:cmv a prov:SoftwareAgent ;\n    rdfs:label \"cmv 3.4.0\" .\n"));
    assert!(!written.contains("\"cmv\""), "{written}");
    // Another tool has a name of its own, and the records of the first stay.
    world.observe_by(&reports[..1], &named("assay 1.2.0"));
    let written = world.file("codebase.ttl");
    assert!(
        written.contains("\"assay 1.2.0\"") && written.contains("\"cmv 3.4.0\""),
        "{written}"
    );
}

#[test]
fn a_run_cannot_be_recorded_with_no_repository_open() {
    let store = common::build_fixture();
    let model = store.domain().unwrap();
    let error = check::draft(&reports(&model), &model, &run(4)).unwrap_err();
    assert!(error.to_string().contains("No repository is open"), "{error}");
}

// Identifiers in what is written out.

#[test]
fn everything_written_out_reads_back_whole_with_no_identifier_in_angle_brackets() {
    let mut world = World::fixture();
    world.observe_fixture();
    world.apply(Command::SetIntentText {
        intent: general(),
        field: IntentField::Strategy,
        text: "Keep decisions pure.".into(),
    });
    world.apply(adopt(general()));
    let mut text = vec![];
    world.store.export(ExportFormat::TriG, &mut text).unwrap();
    let mut read: Vec<String> = RdfParser::from_format(RdfFormat::TriG)
        .for_slice(&text)
        .map(|quad| quad.unwrap().to_string())
        .collect();
    read.sort();
    let held: Vec<String> = quads(&world.store)
        .iter()
        .map(|line| line.trim_end_matches(" .").to_owned())
        .collect();
    assert!(held.len() > 300);
    assert_eq!(read, held);
    assert!(no_angle_brackets(std::str::from_utf8(&text).unwrap()));
}
