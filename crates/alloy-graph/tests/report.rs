//! The report of one codebase that a page shows.
mod common;

use alloy_graph::{
    Environment, Error, Revision,
    domain::{
        Decision, Doubt, Measure, MeasureValue, NoRecordReason, Outcome, StandingGroup,
        StandingState,
    },
    ecosystems, read_codebase,
    report::{CodebaseReport, FINDINGS_LISTED, IntentReport, OwnTerms, WithoutRecordReport},
    repository::FOLDER,
};
use chrono::{NaiveDate, TimeZone, Utc};
use common::{FixedRevision, atlas, copy_atlas, copy_repo, environment, fixture_repo, repo_with};
use std::path::Path;

const CODEBASE: &str = "
@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix i: <https://vetzal.com/ns/intent#> .
@prefix o: <https://vetzal.com/ns/observation#> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix claim: <https://vetzal.com/id/claim/> .
@prefix codebase: <https://vetzal.com/id/codebase/> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix finding: <https://vetzal.com/id/finding/> .
@prefix agent: <https://vetzal.com/id/agent/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
@prefix dcterms: <http://purl.org/dc/terms/> .
codebase:sample a i:Codebase ; dcterms:title 'Sample service' .
";

fn read(catalogue: &Path, repository: &Path) -> Result<CodebaseReport, Error> {
    read_codebase(catalogue, repository, environment(1))
}

fn read_records(turtle: &str) -> CodebaseReport {
    let dir = tempfile::tempdir().unwrap();
    let root = repo_with(dir.path(), &[("records.ttl", &format!("{CODEBASE}{turtle}"))]);
    read(&atlas(), &root).unwrap()
}

fn find<'a>(report: &'a CodebaseReport, key: &str) -> &'a IntentReport {
    report.intents.iter().find(|intent| intent.key == key).unwrap()
}

fn refusal(catalogue: &Path, repository: &Path) -> String {
    read(catalogue, repository).unwrap_err().to_string()
}

#[test]
fn every_intent_with_a_decision_or_an_observation_is_reported() {
    let report = read(&atlas(), &fixture_repo()).unwrap();
    assert_eq!(report.name, "Sample service");
    assert_eq!(
        report.description.as_deref(),
        Some("A small service that exists to show how intents stand in a codebase.")
    );
    assert_eq!(report.revision, Some(Revision::At("abc123".into())));
    let rows: Vec<_> = report.intents.iter().map(|i| (i.key.as_str(), i.state, i.group)).collect();
    assert_eq!(
        rows,
        [
            (
                "craftsperson/document-public-items",
                StandingState::IntentChanged,
                StandingGroup::NeedsAttention
            ),
            (
                "craftsperson/isolate-functional-core",
                StandingState::HeldUnrecorded,
                StandingGroup::NeedsAttention
            ),
            (
                "craftsperson/rust/isolate-functional-core",
                StandingState::Drifted,
                StandingGroup::NeedsAttention
            ),
            ("craftsperson/odd-relation", StandingState::NotChecked, StandingGroup::Planned),
            ("craftsperson/rust/sparse", StandingState::Declined, StandingGroup::SetAside),
        ]
    );
    // One record of the fixture catalogue is broken. It does not stop the
    // rest, and it is named.
    assert_eq!(report.unreadable_catalogue_records, ["intents/craftsperson/broken.toml"]);
}

#[test]
fn an_intent_carries_what_it_asks_what_was_decided_and_what_was_found() {
    let report = read(&atlas(), &fixture_repo()).unwrap();
    let intent = find(&report, "craftsperson/rust/isolate-functional-core");
    assert_eq!(intent.title, "Isolate the functional core in Rust");
    assert!(intent.known);
    assert_eq!(
        intent.capability.as_deref(),
        Some("Rust business rules can be tested without real input or output.")
    );
    assert_eq!(
        intent.strategy.as_deref(),
        Some("Put gateways behind traits and keep the core free of them.")
    );
    assert_eq!(intent.threats, ["Async and I/O types leak into domain functions."]);
    assert_eq!(intent.expectations, ["Rust services will keep adding integrations."]);
    assert_eq!(intent.tradeoffs, ["Trait boundaries add indirection."]);
    assert_eq!(
        intent.own,
        OwnTerms {
            strategy: Some(
                "Keep the pricing rules in the pricing crate, which depends on no I/O crate."
                    .into()
            ),
            paths: vec!["crates/pricing".into()],
            ..OwnTerms::default()
        }
    );
    assert_eq!(intent.decision.choice, Some(Decision::Adopted));
    assert_eq!(intent.decision.by.as_deref(), Some("Stacey Vetzal"));
    assert_eq!(intent.decision.on, NaiveDate::from_ymd_opt(2026, 11, 18));
    assert_eq!(
        intent.sentence,
        "Drifted. It was held here before, and the latest check found it is not."
    );

    let found = intent.observation.as_ref().unwrap();
    assert_eq!(found.outcome, Some(Outcome::NotBorneOut));
    assert_eq!(found.at, Utc.with_ymd_and_hms(2026, 12, 2, 16, 30, 0).single());
    assert_eq!(found.verifier.as_deref(), Some("cmv"));
    assert_eq!(found.verifier_version, None);
    assert_eq!(found.revision.as_ref().map(Revision::short), Some("2222222"));
    assert_eq!(found.note.as_deref(), Some("1 core crate depends on an I/O crate."));
    assert_eq!(found.doubts, [Doubt::UncommittedCatalogue]);
    assert_eq!(
        found.measures[0],
        Measure {
            name: "core crates".into(),
            value: MeasureValue::Count(2)
        }
    );
    assert_eq!(found.findings_total, 2);
    assert_eq!(found.findings[0].path.as_deref(), Some("crates/pricing/Cargo.toml"));
    assert_eq!(found.findings[0].line, Some(14));
}

#[test]
fn the_reason_for_a_decision_against_an_intent_is_the_codebases_own() {
    let report = read(&atlas(), &fixture_repo()).unwrap();
    let declined = find(&report, "craftsperson/rust/sparse");
    assert_eq!(declined.decision.choice, Some(Decision::Declined));
    assert!(declined.expectations.is_empty());
    assert_eq!(
        declined.own.expectations,
        ["This service has one record type, so the rule has nothing to act on."]
    );
    assert_eq!(declined.observation, None);
}

#[test]
fn an_intent_nobody_decided_about_has_no_decision() {
    let report = read(&atlas(), &fixture_repo()).unwrap();
    let decision = &find(&report, "craftsperson/isolate-functional-core").decision;
    assert_eq!((decision.choice, &decision.by, decision.on), (None, &None, None));
    assert_eq!(decision.sentence, None);
}

#[test]
fn a_check_of_an_intent_that_changed_since_is_in_doubt() {
    let report = read(&atlas(), &fixture_repo()).unwrap();
    let changed = find(&report, "craftsperson/document-public-items");
    let doubts = &changed.observation.as_ref().unwrap().doubts;
    assert!(doubts.contains(&Doubt::IntentChanged), "{doubts:?}");
}

#[test]
fn a_check_made_with_older_check_code_is_in_doubt_and_the_standing_says_so() {
    let env = Environment {
        revisions: Box::new(FixedRevision::at(Some("def456"))),
        ..environment(1)
    };
    let report = read_codebase(&atlas(), &fixture_repo(), env).unwrap();
    let older = find(&report, "craftsperson/rust/isolate-functional-core");
    assert_eq!(
        older.sentence,
        "Drifted. It was held here before, and the latest check found it is not. Checked with older check code."
    );
    assert_eq!(
        older.observation.as_ref().unwrap().doubts,
        [Doubt::OlderCheckCode, Doubt::UncommittedCatalogue]
    );
}

#[test]
fn a_tools_version_is_given_apart_from_its_name() {
    let report = read_records(
        "observation:a a o:Observation ; o:of intent:craftsperson.rust.sparse ;
           o:inCodebase codebase:sample ; o:found o:borneOut ; o:method o:toolRun ;
           o:observedBy agent:cmv ; o:observedAt '2026-12-02T16:30:00Z'^^xsd:dateTime .
         agent:cmv rdfs:label 'cmv 3.4.0' .",
    );
    let found = find(&report, "craftsperson/rust/sparse").observation.as_ref().unwrap();
    assert_eq!(found.verifier.as_deref(), Some("cmv"));
    assert_eq!(found.verifier_version.as_deref(), Some("3.4.0"));
    assert!(found.doubts.is_empty(), "{:?}", found.doubts);
}

#[test]
fn only_the_first_findings_are_listed_and_all_are_counted() {
    let findings: String = (1..=23)
        .map(|n| {
            format!(
                "observation:a o:hasFinding finding:a.{n} .
                 finding:a.{n} a o:Finding ; o:kind 'place' ; o:path 'src/lib.rs' ; o:line {n} .\n"
            )
        })
        .collect();
    let report = read_records(&format!(
        "observation:a a o:Observation ; o:of intent:craftsperson.rust.sparse ;
           o:inCodebase codebase:sample ; o:found o:notBorneOut .\n{findings}"
    ));
    let found = find(&report, "craftsperson/rust/sparse").observation.as_ref().unwrap();
    assert_eq!(found.findings_total, 23);
    let lines: Vec<_> = found.findings.iter().filter_map(|finding| finding.line).collect();
    assert_eq!(lines, (1..=20).collect::<Vec<_>>());
    assert_eq!(found.findings.len(), FINDINGS_LISTED);
}

#[test]
fn an_intent_the_catalogue_does_not_have_keeps_its_decision_and_what_was_found() {
    let report = read_records(
        "intent:local.sample.craftsperson.gone a i:Intent ; i:stance i:adopted ;
           i:specializes intent:craftsperson.gone ; i:appliesIn codebase:sample .
         observation:a a o:Observation ; o:of intent:craftsperson.gone ;
           o:inCodebase codebase:sample ; o:found o:notBorneOut .",
    );
    let gone = find(&report, "craftsperson/gone");
    assert!(!gone.known);
    assert_eq!(gone.title, "craftsperson/gone");
    assert_eq!(gone.capability, None);
    assert_eq!(gone.state, StandingState::NotHeld);
    assert_eq!(gone.observation.as_ref().unwrap().outcome, Some(Outcome::NotBorneOut));
}

#[test]
fn a_codebase_with_no_decisions_and_no_observations_has_no_intents() {
    let report = read_records("");
    assert_eq!(report.name, "Sample service");
    assert!(report.intents.is_empty());
}

#[test]
fn the_intents_for_the_codebase_that_nothing_is_recorded_about_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (catalogue, root) = (copy_atlas(dir.path()), copy_repo(dir.path()));
    let add = |path: std::path::PathBuf, text: &str| std::fs::write(path, text).unwrap();
    add(
        catalogue.join(ecosystems::FILE),
        "[rust]\nsignatures = [{ file = 'Cargo.toml' }]",
    );
    add(
        catalogue.join("intents/craftsperson/new.toml"),
        "title = 'Try something new'\ncategory = 'delivery'",
    );
    add(
        catalogue.join("intents/craftsperson/rust/checked.toml"),
        "title = 'Check it'\nevidence = [{ type = 'static-check', language = 'rust', run = 'checks/x' }]",
    );
    // Without a file that says what it is written in, the rest is still told.
    let report = read(&catalogue, &root).unwrap();
    assert_eq!(report.intents.len(), 5);
    let why = report.without_record.unwrap_err();
    assert!(why.contains("does not recognize what this codebase is written in"), "{why}");
    assert!(why.ends_with("at the root of the codebase."), "{why}");

    add(root.join("Cargo.toml"), "");
    assert_eq!(
        read(&catalogue, &root).unwrap().without_record.unwrap(),
        [
            WithoutRecordReport {
                key: "craftsperson/new".into(),
                title: "Try something new".into(),
                category: Some("delivery".into()),
                why: NoRecordReason::NoCheck,
            },
            WithoutRecordReport {
                key: "craftsperson/rust/checked".into(),
                title: "Check it".into(),
                category: None,
                why: NoRecordReason::NoResult,
            },
        ]
    );
}

#[test]
fn a_missing_folder_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nowhere");
    assert_eq!(
        refusal(&missing, &fixture_repo()),
        format!("The catalogue folder {} does not exist.", missing.display())
    );
    assert_eq!(
        refusal(&atlas(), &missing),
        format!("The repository folder {} does not exist.", missing.display())
    );
}

#[test]
fn a_repository_without_records_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let expected = format!(
        "The repository {} has no records: there are no record files in .intent.",
        dir.path().display()
    );
    assert_eq!(refusal(&atlas(), dir.path()), expected);
    std::fs::create_dir(dir.path().join(FOLDER)).unwrap();
    assert_eq!(refusal(&atlas(), dir.path()), expected);
}

#[test]
fn records_that_are_not_valid_turtle_are_refused_and_named() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo_with(dir.path(), &[("codebase.ttl", CODEBASE), ("intents.ttl", "not turtle")]);
    let message = refusal(&atlas(), &root);
    assert!(
        message
            .starts_with("The repository has records that cannot be read: .intent/intents.ttl ("),
        "{message}"
    );
}

#[test]
fn a_catalogue_with_no_readable_intent_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let expected = format!(
        "The catalogue folder {} has no intent that can be read. Intents are the TOML files in its intents folder.",
        dir.path().display()
    );
    assert_eq!(refusal(dir.path(), &fixture_repo()), expected);
    std::fs::create_dir(dir.path().join("intents")).unwrap();
    std::fs::write(dir.path().join("intents/bad.toml"), "title = ").unwrap();
    assert_eq!(refusal(dir.path(), &fixture_repo()), expected);
}
