//! Provenance, union querying and the views a front end shows.
mod common;
use alloy_graph::{
    Draft, Error, Statement,
    model::NamedNode,
    store::{ExportFormat, Provenance, QueryOutcome},
    vocab,
};
use common::{INTENT, TITLE, ask, build, column};

fn node(text: &str) -> NamedNode {
    NamedNode::new(text.trim_matches(['<', '>'])).unwrap()
}

#[test]
fn import_provenance_is_reachable_by_sparql() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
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
    let dir = tempfile::tempdir().unwrap();
    let mut env = common::environment(1);
    env.revisions = Box::new(common::FixedRevision::at(None));
    let store =
        alloy_graph::GraphStore::build(&common::inputs(&dir.path().join("journal.jsonl")), env)
            .unwrap();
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
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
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
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    assert!(matches!(store.query("SELEKT nothing"), Err(Error::Query(_))));
}

#[test]
fn a_construct_returns_triples() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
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
fn stats_count_resources_by_class() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    let stats = store.stats().unwrap();
    assert_eq!(stats.resources_by_class["i:Intent"], 5);
    assert_eq!(stats.resources_by_class["k:Threat"], 3);
    assert_eq!(stats.resources_by_class["i:Capability"], 3);
    assert_eq!(stats.records, 5);
    assert_eq!(stats.parse_failures, 1);
    assert_eq!(stats.change_sets, 0);
    // Five record graphs, the concepts graph, the ontology graph and the provenance graph.
    assert_eq!(stats.named_graphs, 8);
    assert!(stats.statements > 100);
}

#[test]
fn describing_a_resource_groups_statements_and_explains_where_each_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = build(&dir.path().join("journal.jsonl"), 1);
    let mut draft = Draft::default();
    draft.stage_add(
        Statement::parse(INTENT, "<http://www.w3.org/2000/01/rdf-schema#comment>", "\"Mine\"")
            .unwrap(),
    );
    draft.note = "A comment".into();
    store.commit_to_journal(&draft).unwrap();

    let view = store.describe(&node(INTENT)).unwrap();
    assert_eq!(view.resource.label, "Isolate the functional core");
    assert_eq!(view.types.iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), ["Intent"]);
    assert_eq!(view.outgoing[0].predicate.iri, vocab::rdf("type"));

    let group = |iri: NamedNode| view.outgoing.iter().find(|g| g.predicate.iri == iri).unwrap();
    // Ontology properties show their label, others a compact name.
    let rests_on = group(vocab::i("restsOn"));
    assert_eq!(rests_on.predicate.label, "rests on");
    assert_eq!(rests_on.statements.len(), 2);
    assert!(rests_on.statements.iter().any(|s| {
        s.object_label.as_deref() == Some("Logic tangled with effects is slow and fragile to test.")
    }));
    assert_eq!(group(vocab::dcterms("title")).predicate.label, "dcterms:title");
    assert_eq!(
        group(vocab::dcterms("title")).statements[0].provenance,
        [Provenance::Imported {
            graph: vocab::import_graph("craftsperson/isolate-functional-core"),
            source: Some("intents/craftsperson/isolate-functional-core.toml".into()),
        }]
    );
    match &group(vocab::rdfs("comment")).statements[0].provenance[..] {
        [
            Provenance::Authored {
                agent, time, note, ..
            },
        ] => {
            assert_eq!(agent, "Test Author");
            assert_eq!(time, "2026-12-01T09:30:00Z");
            assert_eq!(note.as_deref(), Some("A comment"));
        }
        other => panic!("unexpected provenance {other:?}"),
    }
    // The Rust record specializes this one.
    assert!(view.incoming.iter().any(|incoming| {
        incoming.predicate_label == "specializes"
            && incoming.subject_label == "Isolate the functional core in Rust"
    }));

    let concept = store
        .describe(&vocab::instance(vocab::Kind::Concept, &["category", "architecture"]))
        .unwrap();
    assert!(concept.outgoing.iter().all(|g| {
        g.statements
            .iter()
            .all(|s| matches!(s.provenance[..], [Provenance::Imported { source: None, .. }]))
    }));
    assert_eq!(concept.incoming.len(), 2);

    let class = store.describe(&vocab::i("Intent")).unwrap();
    assert!(
        class
            .outgoing
            .iter()
            .all(|g| g.statements.iter().all(|s| s.provenance == [Provenance::Ontology]))
    );
}

#[test]
fn describing_a_resource_nothing_is_said_about_gives_an_empty_view() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    let view = store.describe(&node("<https://vetzal.com/id/resource/nothing>")).unwrap();
    assert!(view.outgoing.is_empty() && view.incoming.is_empty() && view.types.is_empty());
    assert_eq!(view.resource.label, "resource:nothing");
}

#[test]
fn the_catalog_lists_resources_classes_with_subclasses_and_properties() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = build(&dir.path().join("journal.jsonl"), 1);
    let created = store.new_resource(&vocab::k("Threat"), "Tests that sleep are flaky").unwrap();
    assert_eq!(created.len(), 2);
    let new_iri = created[0].subject.clone();
    assert!(new_iri.as_str().starts_with("https://vetzal.com/id/claim/"));
    let mut draft = Draft::default();
    for statement in created {
        draft.stage_add(statement);
    }
    store.commit_to_journal(&draft).unwrap();

    let catalog = store.catalog().unwrap();
    let claim = catalog.classes.iter().find(|c| c.class.iri == vocab::k("Claim")).unwrap();
    assert_eq!(claim.class.label, "Claim");
    for sub in ["Claim", "Threat", "Expectation", "Tradeoff"] {
        assert!(claim.closure.contains(&vocab::k(sub)), "{sub}");
    }
    assert!(catalog.classes.iter().any(|c| c.class.iri == vocab::skos("Concept")));

    let new = catalog.resources.iter().find(|r| r.iri == new_iri).unwrap();
    assert_eq!(new.label, "Tests that sleep are flaky");
    assert_eq!(new.types, [vocab::k("Threat")]);
    // Provenance records are not listed as resources.
    assert!(!catalog.resources.iter().any(|r| r.iri.as_str().contains("/changeset/")));
    assert!(
        catalog
            .properties
            .iter()
            .any(|p| p.iri == vocab::i("restsOn") && p.label == "rests on")
    );
    assert!(catalog.properties.iter().any(|p| p.iri == vocab::dcterms("title")));
}

#[test]
fn a_new_resource_without_a_label_is_a_single_statement() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    let created = store.new_resource(&vocab::i("Intent"), "  ").unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].predicate, vocab::rdf("type"));
}

#[test]
fn export_writes_every_graph_in_both_formats() {
    let dir = tempfile::tempdir().unwrap();
    let store = build(&dir.path().join("journal.jsonl"), 1);
    let mut nquads = vec![];
    store.export(ExportFormat::NQuads, &mut nquads).unwrap();
    let nquads = String::from_utf8(nquads).unwrap();
    assert_eq!(nquads.lines().count(), store.stats().unwrap().statements);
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

#[test]
fn a_statement_held_by_two_graphs_matches_twice_in_the_union() {
    // The union default graph does not merge duplicates. Queries that count
    // must use DISTINCT, and the app shows such a statement once with two
    // provenance badges.
    let dir = tempfile::tempdir().unwrap();
    let mut store = build(&dir.path().join("journal.jsonl"), 1);
    let mut draft = Draft::default();
    draft.stage_add(Statement::parse(INTENT, TITLE, "\"Isolate the functional core\"").unwrap());
    store.commit_to_journal(&draft).unwrap();
    let count = |select: &str| {
        column(
            &store,
            &format!("SELECT ({select} AS ?n) WHERE {{ {INTENT} dcterms:title ?t }}"),
        )
    };
    assert_eq!(count("COUNT(?t)"), ["2"]);
    assert_eq!(count("COUNT(DISTINCT ?t)"), ["1"]);
    let view = store.describe(&node(INTENT)).unwrap();
    let title = view
        .outgoing
        .iter()
        .find(|g| g.predicate.iri == vocab::dcterms("title"))
        .unwrap();
    assert_eq!(title.statements.len(), 1);
    assert_eq!(title.statements[0].provenance.len(), 2);
}
