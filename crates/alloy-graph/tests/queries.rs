//! Provenance, union querying and the views a front end shows.
mod common;
use alloy_graph::{
    Draft, Error, Statement,
    store::{ExportFormat, QueryOutcome},
    vocab,
};
use common::{INTENT, TITLE, ask, build, build_fixture, column};

#[test]
fn import_provenance_is_reachable_by_sparql() {
    let store = build_fixture(1);
    let rows = store
        .query(&format!(
            "SELECT ?threat ?file ?revision ?time WHERE {{
               GRAPH ?g {{ {INTENT} i:restsOn ?claim . ?claim a k:Threat ; k:statement ?threat }}
               ?g a prov:Entity ; i:sourcePath ?file ; prov:wasGeneratedBy ?activity .
               ?activity a prov:Activity ; o:atRevision ?revision ; prov:startedAtTime ?time }}"
        ))
        .unwrap();
    let QueryOutcome::Solutions { variables, rows } = rows else {
        panic!("expected solutions");
    };
    assert_eq!(variables, ["threat", "file", "revision", "time"]);
    assert_eq!(rows.len(), 1);
    let cells: Vec<String> = rows[0]
        .iter()
        .map(|cell| match cell {
            Some(alloy_graph::model::Term::Literal(literal)) => literal.value().to_owned(),
            other => panic!("unexpected cell {other:?}"),
        })
        .collect();
    assert_eq!(
        cells,
        [
            "Logic tangled with effects is slow and fragile to test.",
            "intents/craftsperson/isolate-functional-core.toml",
            "abc123",
            "2026-12-01T09:30:00Z"
        ]
    );
}

#[test]
fn a_missing_atlas_revision_is_left_out() {
    let mut env = common::environment(1);
    env.revisions = Box::new(common::FixedRevision::at(None));
    let store = alloy_graph::GraphStore::build(&common::fixture(), env).unwrap();
    assert!(ask(&store, "ASK { ?activity a prov:Activity ; prov:startedAtTime ?t }"));
    assert!(!ask(&store, "ASK { ?activity o:atRevision ?r }"));
}

#[test]
fn change_set_provenance_is_reachable_by_sparql() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = build(&dir.path().join("journal.jsonl"), 1);
    let mut draft = Draft::default();
    draft.stage_change(
        Statement::parse(INTENT, TITLE, "\"Isolate the functional core\"").unwrap(),
        Statement::parse(INTENT, TITLE, "\"Keep the core pure\"").unwrap(),
    );
    draft.note = "Shorter title".into();
    store.commit_to_journal(&draft).unwrap();

    assert!(ask(
        &store,
        &format!(
            "ASK {{
               GRAPH ?cs {{ {INTENT} dcterms:title 'Keep the core pure' }}
               ?cs a i:ChangeSet, prov:Entity ;
                   prov:wasAttributedTo [ a prov:Agent ; rdfs:label 'Test Author' ] ;
                   prov:generatedAtTime '2026-12-01T09:30:00Z'^^xsd:dateTime ;
                   rdfs:comment 'Shorter title' ;
                   i:removed [ a rdf:Statement ; rdf:subject {INTENT} ;
                       rdf:predicate dcterms:title ; rdf:object 'Isolate the functional core' ;
                       i:removedFrom <https://vetzal.com/id/graph/import.craftsperson.isolate-functional-core> ] }}"
        )
    ));
}

#[test]
fn the_default_graph_is_the_union_unless_the_query_names_a_dataset() {
    let store = build_fixture(1);
    // The intent is in an import graph and the class label is in the ontology graph.
    assert!(ask(
        &store,
        &format!("ASK {{ {INTENT} a ?class . ?class rdfs:label 'Intent' }}")
    ));
    assert!(!ask(
        &store,
        &format!("ASK FROM <https://vetzal.com/id/graph/ontology> {{ {INTENT} a ?class }}")
    ));
}

#[test]
fn a_query_that_does_not_parse_is_a_query_error() {
    let store = build_fixture(1);
    assert!(matches!(store.query("SELEKT nothing"), Err(Error::Query(_))));
}

#[test]
fn a_construct_returns_triples() {
    let store = build_fixture(1);
    let outcome = store
        .query(&format!(
            "CONSTRUCT {{ {INTENT} rdfs:label ?t }} WHERE {{ {INTENT} dcterms:title ?t }}"
        ))
        .unwrap();
    let QueryOutcome::Graph(triples) = outcome else {
        panic!("expected a graph");
    };
    assert_eq!(triples.len(), 1);
    assert_eq!(triples[0].predicate, vocab::rdfs("label"));
}

#[test]
fn export_writes_every_graph_in_both_formats() {
    let store = build_fixture(1);
    let mut nquads = vec![];
    store.export(ExportFormat::NQuads, &mut nquads).unwrap();
    let nquads = String::from_utf8(nquads).unwrap();
    assert!(nquads.contains("<https://vetzal.com/id/graph/provenance>"));

    let mut trig = vec![];
    store.export(ExportFormat::TriG, &mut trig).unwrap();
    let trig = String::from_utf8(trig).unwrap();
    assert!(trig.contains("@prefix k: <https://vetzal.com/ns/knowledge#>"));
    assert_eq!(
        column(&store, "SELECT (COUNT(*) AS ?n) WHERE { GRAPH ?g { ?s ?p ?o } }")[0]
            .parse::<usize>()
            .unwrap(),
        nquads.lines().count()
    );
}
