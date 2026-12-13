//! The journal, edits, replay and revert.
mod common;
use alloy_graph::{ChangeSet, Draft, Error, Statement, journal};
use common::{INTENT, TITLE, ask, build, column, quads};
use std::fs;

const LABEL: &str = "<http://www.w3.org/2000/01/rdf-schema#label>";
const OLD_TITLE: &str = "\"Isolate the functional core\"";

fn statement(subject: &str, predicate: &str, object: &str) -> Statement {
    Statement::parse(subject, predicate, object).unwrap()
}

fn added_note() -> Draft {
    let mut draft = Draft::default();
    draft.stage_add(statement(INTENT, LABEL, "\"Functional core\"@en"));
    draft.note = "Add a short label".into();
    draft
}

#[test]
fn a_commit_appends_one_journal_line_and_adds_to_the_change_set_graph() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data/journal.jsonl");
    let mut store = build(&path, 1);

    let outcome = store.commit_to_journal(&added_note()).unwrap();

    let written = fs::read_to_string(&path).unwrap();
    assert_eq!(written.lines().count(), 1);
    let line: ChangeSet = serde_json::from_str(written.lines().next().unwrap()).unwrap();
    assert_eq!(Some(&line), outcome.change_set.as_ref());
    assert_eq!(line.agent, "Test Author");
    assert_eq!(line.note.as_deref(), Some("Add a short label"));
    assert_eq!(line.timestamp.to_rfc3339(), "2026-12-01T09:30:00+00:00");
    assert!(outcome.stale.is_empty());

    let graph = format!("https://vetzal.com/id/changeset/{}", line.id);
    assert!(ask(
        &store,
        &format!("ASK {{ GRAPH <{graph}> {{ {INTENT} rdfs:label 'Functional core'@en }} }}")
    ));
    // The union default graph shows authored and imported statements together.
    assert!(ask(
        &store,
        &format!("ASK {{ {INTENT} rdfs:label 'Functional core'@en ; a i:Intent }}")
    ));
}

#[test]
fn a_journal_line_is_plain_json_with_n_triples_terms() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    build(&path, 1).commit_to_journal(&added_note()).unwrap();
    let value: serde_json::Value =
        serde_json::from_str(fs::read_to_string(&path).unwrap().trim()).unwrap();
    assert_eq!(
        value["adds"][0],
        serde_json::json!({ "s": INTENT, "p": LABEL, "o": "\"Functional core\"@en" })
    );
    assert_eq!(value["removes"], serde_json::json!([]));
}

#[test]
fn an_empty_change_set_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut store = build(&path, 1);
    assert!(matches!(store.commit_to_journal(&Draft::default()), Err(Error::EmptyChangeSet)));
    assert!(!path.exists());
    assert!(store.change_sets().is_empty());
}

#[test]
fn a_rebuild_from_the_journal_equals_the_live_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut live = build(&path, 1);
    live.commit_to_journal(&added_note()).unwrap();

    let mut change = Draft::default();
    change.stage_change(
        statement(INTENT, TITLE, OLD_TITLE),
        statement(INTENT, TITLE, "\"Keep the core pure\""),
    );
    live.commit_to_journal(&change).unwrap();

    let mut second = Draft::default();
    second.stage_remove(statement(INTENT, LABEL, "\"Functional core\"@en"));
    second.stage_add(statement(
        "<https://vetzal.com/id/claim/new>",
        "<https://vetzal.com/ns/knowledge#statement>",
        "\"A resource with one statement\"",
    ));
    live.commit_to_journal(&second).unwrap();

    let rebuilt = build(&path, 2);
    assert_eq!(quads(&rebuilt), quads(&live));
    assert_eq!(rebuilt.change_sets(), live.change_sets());
    assert_eq!(rebuilt.report(), live.report());
    assert_eq!(rebuilt.stats().unwrap(), live.stats().unwrap());
}

#[test]
fn changing_a_literal_is_one_change_set_with_a_remove_and_an_add() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = build(&dir.path().join("journal.jsonl"), 1);
    let mut draft = Draft::default();
    draft.stage_change(
        statement(INTENT, TITLE, OLD_TITLE),
        statement(INTENT, TITLE, "\"Keep the core pure\""),
    );
    let outcome = store.commit_to_journal(&draft).unwrap();
    assert_eq!(outcome.change_set.as_ref().unwrap().removes.len(), 1);
    assert_eq!(outcome.change_set.as_ref().unwrap().adds.len(), 1);
    assert_eq!(
        column(&store, &format!("SELECT ?title WHERE {{ {INTENT} dcterms:title ?title }}")),
        ["Keep the core pure"]
    );
}

#[test]
fn removing_an_imported_statement_survives_a_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut store = build(&path, 1);
    let mut draft = Draft::default();
    draft.stage_remove(statement(INTENT, TITLE, OLD_TITLE));
    let outcome = store.commit_to_journal(&draft).unwrap();
    assert!(outcome.stale.is_empty());
    assert!(!ask(&store, &format!("ASK {{ {INTENT} dcterms:title ?t }}")));

    let rebuilt = build(&path, 2);
    assert!(!ask(&rebuilt, &format!("ASK {{ {INTENT} dcterms:title ?t }}")));
    assert!(rebuilt.report().stale_removes.is_empty());
    // The rest of the imported record is untouched.
    assert!(ask(&rebuilt, &format!("ASK {{ {INTENT} i:strategy ?s }}")));
}

#[test]
fn a_remove_deletes_the_statement_from_every_graph_that_holds_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = build(&dir.path().join("journal.jsonl"), 1);
    // Assert the imported title a second time, in a change set graph.
    let mut again = Draft::default();
    again.stage_add(statement(INTENT, TITLE, OLD_TITLE));
    store.commit_to_journal(&again).unwrap();
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT (COUNT(?g) AS ?n) WHERE {{ GRAPH ?g {{ {INTENT} dcterms:title ?t }} }}"
            )
        ),
        ["2"]
    );

    let mut remove = Draft::default();
    remove.stage_remove(statement(INTENT, TITLE, OLD_TITLE));
    let id = store.commit_to_journal(&remove).unwrap().change_set.unwrap().id;
    assert!(!ask(&store, &format!("ASK {{ GRAPH ?g {{ {INTENT} dcterms:title ?t }} }}")));
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT (COUNT(?g) AS ?n) WHERE {{
                   <https://vetzal.com/id/changeset/{id}> i:removed [ i:removedFrom ?g ] }}"
            )
        ),
        ["2"]
    );
}

#[test]
fn a_stale_remove_at_replay_is_reported_and_is_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let gone = statement(INTENT, TITLE, "\"A title the atlas no longer has\"");
    let change_set = ChangeSet {
        id: uuid::Uuid::from_u128(7),
        timestamp: "2026-11-30T12:00:00Z".parse().unwrap(),
        agent: "Earlier Author".into(),
        note: None,
        adds: vec![statement(INTENT, LABEL, "\"Still applied\"")],
        removes: vec![gone.clone()],
    };
    journal::append(&path, &change_set).unwrap();

    let store = build(&path, 1);

    let stale = &store.report().stale_removes;
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].change_set, change_set.id);
    assert_eq!(stale[0].statement, gone);
    assert_eq!(store.stats().unwrap().stale_removes, 1);
    // The rest of the change set still applies, and the imported title stays.
    assert!(ask(&store, &format!("ASK {{ {INTENT} rdfs:label 'Still applied' }}")));
    assert!(ask(
        &store,
        &format!("ASK {{ {INTENT} dcterms:title 'Isolate the functional core' }}")
    ));
    // The stale removal is recorded without a graph it was removed from.
    assert!(ask(
        &store,
        "ASK { ?cs i:removed ?r . ?r rdf:object 'A title the atlas no longer has' .
               FILTER NOT EXISTS { ?r i:removedFrom ?g } }"
    ));
}

#[test]
fn a_stale_remove_in_a_live_commit_is_reported_the_same_way() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut store = build(&path, 1);
    let mut draft = Draft::default();
    draft.stage_remove(statement(INTENT, TITLE, "\"Never there\""));
    let outcome = store.commit_to_journal(&draft).unwrap();
    assert_eq!(outcome.stale.len(), 1);
    assert_eq!(build(&path, 2).report(), store.report());
}

#[test]
fn reverting_stages_the_inverse_and_never_rewrites_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    let mut store = build(&path, 1);
    let mut draft = Draft::default();
    draft.stage_change(
        statement(INTENT, TITLE, OLD_TITLE),
        statement(INTENT, TITLE, "\"Keep the core pure\""),
    );
    let id = store.commit_to_journal(&draft).unwrap().change_set.unwrap().id;
    let before = fs::read_to_string(&path).unwrap();

    let revert = store.revert_draft(&id).unwrap();
    // Staging alone changes nothing.
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    assert_eq!(revert.adds(), [statement(INTENT, TITLE, OLD_TITLE)]);
    assert_eq!(revert.removes(), [statement(INTENT, TITLE, "\"Keep the core pure\"")]);

    let outcome = store.commit_to_journal(&revert).unwrap();
    assert!(outcome.stale.is_empty());
    let after = fs::read_to_string(&path).unwrap();
    assert!(after.starts_with(&before));
    assert_eq!(after.lines().count(), 2);
    assert_eq!(
        column(&store, &format!("SELECT ?title WHERE {{ {INTENT} dcterms:title ?title }}")),
        ["Isolate the functional core"]
    );
    assert_eq!(quads(&build(&path, 2)), quads(&store));
}

#[test]
fn reverting_an_unknown_change_set_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    let id = uuid::Uuid::from_u128(99);
    assert!(matches!(store.revert_draft(&id), Err(Error::UnknownChangeSet(found)) if found == id));
}

#[test]
fn a_malformed_journal_line_names_its_line_number() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal.jsonl");
    build(&path, 1).commit_to_journal(&added_note()).unwrap();
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str("\n{\"id\": \"not a change set\"}\n");
    fs::write(&path, text).unwrap();

    match alloy_graph::GraphStore::build(&common::inputs(&path), common::environment(2)) {
        Err(Error::Journal { line, .. }) => assert_eq!(line, 3),
        other => panic!("expected a journal error, got {:?}", other.map(|_| ())),
    }
}

#[test]
fn a_journal_statement_with_a_blank_node_is_refused() {
    let line = r#"{"id":"00000000-0000-0000-0000-000000000001","timestamp":"2026-11-30T12:00:00Z","agent":"A","adds":[{"s":"<http://example.com/s>","p":"<http://example.com/p>","o":"_:b1"}],"removes":[]}"#;
    let error = serde_json::from_str::<ChangeSet>(line).unwrap_err();
    assert!(error.to_string().contains("IRI or a literal"), "{error}");
}

#[test]
fn a_missing_journal_is_an_empty_journal() {
    let dir = tempfile::tempdir().unwrap();
    assert!(journal::read(&dir.path().join("none.jsonl")).unwrap().is_empty());
}

#[test]
fn with_no_journal_open_an_edit_that_needs_one_is_refused_and_changes_nothing() {
    let inputs = alloy_graph::Inputs {
        journal: None,
        editable: false,
        ..common::inputs(std::path::Path::new(""))
    };
    let mut store = alloy_graph::GraphStore::build(&inputs, common::environment(1)).unwrap();
    let before = quads(&store);
    match store.commit_to_journal(&added_note()) {
        Err(Error::Command(message)) => {
            assert_eq!(message, "No journal is open, so there is nowhere to write this.");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(quads(&store), before);
}
