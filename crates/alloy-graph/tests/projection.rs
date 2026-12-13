//! The TOML to RDF projection, seen through the store and its SPARQL queries.
mod common;
use alloy_graph::{
    Error, GraphStore,
    projection::{project_atlas, project_record},
};
use common::{INTENT, RUST_INTENT, SPARSE, ask, build, column};

fn store() -> (tempfile::TempDir, GraphStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    (dir, store)
}

#[test]
fn each_readable_record_becomes_one_intent() {
    let (_dir, store) = store();
    let intents = column(&store, "SELECT ?s WHERE { ?s a i:Intent }");
    assert_eq!(intents.len(), 5);
    assert_eq!(store.report().records, 5);
}

#[test]
fn a_record_that_fails_to_parse_is_reported_and_the_rest_still_load() {
    let (_dir, store) = store();
    let failures = &store.report().parse_failures;
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].path, "intents/craftsperson/broken.toml");
    assert!(!failures[0].message.is_empty());
    assert!(!ask(&store, "ASK { <https://vetzal.com/id/intent/craftsperson.broken> ?p ?o }"));
}

#[test]
fn an_unmapped_relation_type_is_reported_and_skipped() {
    let (_dir, store) = store();
    let warnings = &store.report().warnings;
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("contradicts"), "{warnings:?}");
    assert!(ask(
        &store,
        "ASK { <https://vetzal.com/id/intent/craftsperson.odd-relation> a i:Intent }"
    ));
}

#[test]
fn intent_text_fields_become_claims_and_a_capability_the_intent_refers_to() {
    let (_dir, store) = store();
    assert!(ask(
        &store,
        &format!(
            "ASK {{ {INTENT} dcterms:title 'Isolate the functional core' ;
                 i:strategy ?strategy ; i:status 'hypothesized' ;
                 i:pursues [ a i:Capability ; dcterms:description ?capability ] ;
                 i:restsOn [ a k:Threat ;
                     k:statement 'Logic tangled with effects is slow and fragile to test.' ] ;
                 i:restsOn [ a k:Expectation ; k:statement ?expectation ] ;
                 i:accepts [ a k:Tradeoff ; k:statement ?tradeoff ] }}"
        )
    ));
}

#[test]
fn knowledge_never_refers_to_intent() {
    let (_dir, store) = store();
    assert!(!ask(
        &store,
        "ASK { ?s ?p ?o . FILTER(isIRI(?o) && STRSTARTS(STR(?s), STR(k:))
               && STRSTARTS(STR(?o), STR(i:))) }"
    ));
    assert!(!ask(&store, "ASK { ?claim a k:Threat ; ?p ?intent . ?intent a i:Intent }"));
}

#[test]
fn category_and_tags_are_shared_concepts() {
    let (_dir, store) = store();
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT ?label WHERE {{ {INTENT} i:tag [ a skos:Concept ; skos:prefLabel ?label ] }}"
            )
        ),
        ["functional-core", "testing"]
    );
    // Both records name the same category concept, declared once.
    assert_eq!(
        column(
            &store,
            "SELECT (COUNT(?c) AS ?n) WHERE { ?c a skos:Concept ; skos:prefLabel 'architecture' }"
        ),
        ["1"]
    );
    assert_eq!(
        column(
            &store,
            "SELECT (COUNT(?s) AS ?n) WHERE { ?s i:category ?c . ?c skos:prefLabel 'architecture' }"
        ),
        ["2"]
    );
}

#[test]
fn the_record_key_is_the_identity_when_the_toml_id_recurs() {
    let (_dir, store) = store();
    assert_eq!(
        column(
            &store,
            "SELECT ?s WHERE { ?s dcterms:identifier 'fixture.intent.isolate-functional-core' }"
        ),
        [INTENT, RUST_INTENT]
    );
}

#[test]
fn relations_point_at_other_records_by_key() {
    let (_dir, store) = store();
    assert!(ask(&store, &format!("ASK {{ {RUST_INTENT} i:specializes {INTENT} }}")));
    assert!(ask(&store, &format!("ASK {{ {RUST_INTENT} skos:related {SPARSE} }}")));
}

#[test]
fn an_integer_confidence_is_read_as_a_number() {
    let (_dir, store) = store();
    assert!(ask(
        &store,
        &format!(
            "ASK {{ {RUST_INTENT} i:confidence ?c . FILTER(datatype(?c) = xsd:double && ?c = 1.0) }}"
        )
    ));
    assert!(ask(&store, &format!("ASK {{ {INTENT} i:confidence ?c . FILTER(?c = 0.9) }}")));
}

#[test]
fn evidence_sources_scope_and_examples_are_projected() {
    let (_dir, store) = store();
    assert!(ask(
        &store,
        &format!(
            "ASK {{ {RUST_INTENT} i:requiresEvidence [ a i:EvidenceRequirement ;
                 i:evidenceType 'static-check' ; i:evidenceRequired true ;
                 i:evidenceLanguage 'rust' ; i:evidenceRun 'checks/rust/core-has-no-io.py' ] }}"
        )
    ));
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT ?type WHERE {{ {INTENT} prov:wasDerivedFrom [ a i:Source ; i:sourceType ?type ; i:sourceRef ?ref ; i:sourceSummary ?s ; i:sourceConfidence ?c ] }}"
            )
        ),
        ["document", "field_observation"]
    );
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT ?path WHERE {{ {INTENT} i:scopeProject 'fixture' ; i:scopePath ?path }}"
            )
        ),
        ["docs/core.md", "docs/shell.md"]
    );
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT ?language WHERE {{ {INTENT} i:hasExample [ a i:Example ; i:exampleLanguage ?language ; i:exampleGood ?good ] }}"
            )
        ),
        ["python", "rust"]
    );
    // The python example has no bad half, and that is not an error.
    assert_eq!(
        column(
            &store,
            &format!(
                "SELECT ?language WHERE {{ {INTENT} i:hasExample [ i:exampleLanguage ?language ; i:exampleBad ?bad ] }}"
            )
        ),
        ["rust"]
    );
}

#[test]
fn a_sparse_record_has_only_the_statements_it_gave() {
    let (_dir, store) = store();
    assert_eq!(
        column(&store, &format!("SELECT ?p WHERE {{ {SPARSE} ?p ?o }}")),
        [
            "<http://purl.org/dc/terms/title>",
            "<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>"
        ]
    );
}

#[test]
fn each_record_has_its_own_named_graph() {
    let (_dir, store) = store();
    assert!(ask(
        &store,
        &format!(
            "ASK {{ GRAPH <https://vetzal.com/id/graph/import.craftsperson.rust.isolate-functional-core>
                 {{ {RUST_INTENT} a i:Intent }} }}"
        )
    ));
    assert!(!ask(
        &store,
        &format!(
            "ASK {{ GRAPH <https://vetzal.com/id/graph/import.craftsperson.isolate-functional-core>
                 {{ {RUST_INTENT} a i:Intent }} }}"
        )
    ));
}

#[test]
fn projection_is_deterministic_and_uses_no_blank_nodes() {
    let first = project_atlas(&common::atlas()).unwrap();
    let second = project_atlas(&common::atlas()).unwrap();
    assert_eq!(first, second);
    assert!(!first.quads.is_empty());
    assert!(first.quads.iter().all(|quad| !quad.to_string().contains("_:")));

    let text = "title = 'T'\ntags = ['b', 'a']\nthreat = 'X'\n";
    assert_eq!(project_record("c/x", text), project_record("c/x", text));
}

#[test]
fn a_record_whose_key_or_tag_cannot_be_an_identifier_fails_with_a_reason() {
    let error = project_record("c/has space", "title = 'T'\n").unwrap_err();
    assert!(error.contains("c/has space") && error.contains("identifier"), "{error}");
    let error = project_record("c/x", "title = 'T'\ntags = ['two words']\n").unwrap_err();
    assert!(error.contains("two words"), "{error}");
    let error = project_record("c/dotted.name", "title = 'T'\n").unwrap_err();
    assert!(error.contains("dotted.name"), "{error}");
}

#[test]
fn an_import_graph_records_the_source_path_as_text_not_as_a_resource() {
    let (_dir, store) = store();
    assert!(ask(
        &store,
        "ASK { <https://vetzal.com/id/graph/import.craftsperson.rust.sparse> a prov:Entity ;
             i:sourcePath 'intents/craftsperson/rust/sparse.toml' ;
             prov:wasGeneratedBy <https://vetzal.com/id/activity/import> }"
    ));
    assert!(!ask(&store, "ASK { ?graph i:sourcePath ?path ; prov:wasDerivedFrom ?file }"));
}

#[test]
fn a_field_of_the_wrong_type_fails_the_record() {
    let error = project_record("c/x", "title = 5\n").unwrap_err();
    assert!(error.contains("title") || error.contains("string"), "{error}");
}

#[test]
fn a_missing_atlas_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let result = GraphStore::build(
        &alloy_graph::Inputs {
            atlas: dir.path().join("nowhere"),
            journal: Some(dir.path().join("journal.jsonl")),
            editable: false,
            repository: None,
        },
        common::environment(1),
    );
    assert!(matches!(result, Err(Error::Io { .. })));
}
