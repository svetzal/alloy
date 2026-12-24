//! How long it takes to read a catalogue, which every command does first.
//!
//! The catalogue is made here and is in memory, so what is measured is the work of this
//! library alone: no disk and no git. It has as many records as a large real one, and
//! each has as much in it as those have on average.
use alloy_graph::projection::project_atlas;
use criterion::{Criterion, criterion_group, criterion_main};
use std::time::Duration;

include!("../tests/common/example.rs");

/// The records of a large catalogue.
const RECORDS: usize = 600;

/// The languages with a pack. A record in seven is a general one.
const PACKS: [&str; 6] = ["elixir", "go", "kotlin", "python", "rust", "swift"];

/// A sentence of about the length that people write, different for each record.
fn sentence(about: &str, record: usize) -> String {
    format!(
        "The {about} of rule {record} says in plain words what a reader has to know before they change the code, and what follows when they do not."
    )
}

fn record(number: usize) -> String {
    let mut text = format!(
        "id = \"bench.intent.rule-{number}\"\ntitle = \"Keep rule {number}\"\ncategory = \"category-{}\"\n",
        number % 12
    );
    let tags = (0..5).map(|tag| format!("\"tag-{}\"", (number * 7 + tag) % 150));
    text.push_str(&format!("tags = [{}]\n", tags.collect::<Vec<_>>().join(", ")));
    if number > PACKS.len() {
        // One of the first general records, which are at the multiples of seven.
        let general = number % 80 / (PACKS.len() + 1) * (PACKS.len() + 1);
        text.push_str(&format!(
            "relations = [\n  {{ type = \"specializes\", target = \"team/rule-{general}\" }},\n]\n"
        ));
    }
    text.push_str("status = \"accepted\"\nconfidence = 0.9\n");
    for field in [
        "capability",
        "threat",
        "expectation",
        "strategy",
        "tradeoff",
    ] {
        text.push_str(&format!("{field} = \"{}\"\n", sentence(field, number)));
    }
    let [shown, source] = ["evidence", "source"].map(|part| sentence(part, number));
    text.push_str(&format!(
        "evidence = [{{ type = \"review\", description = \"{shown}\", required = true }}]
scope = {{ project = \"*\", paths = [\"src/**\"] }}
sources = [{{ type = \"document\", ref = \"docs/rule-{number}.md\", summary = \"{source}\", confidence = 1.0 }}]

[examples.rust]
good = '''
fn rate_{number}(weight: Grams, zone: Zone) -> Result<Money, RateError> {{
    let band = bands().find(|band| band.holds(weight)).ok_or(RateError::TooHeavy)?;
    Ok(band.price_in(zone))
}}
'''
bad = '''
fn rate_{number}(weight: f64, zone: &str) -> f64 {{
    if weight < 500.0 && zone == \"near\" {{ 4.5 }} else {{ panic!(\"no rate\") }}
}}
'''
"
    ));
    text
}

/// A catalogue with its general records at the root and the others in language packs.
fn catalogue() -> MemoryFiles {
    MemoryFiles::new((0..RECORDS).map(|number| {
        let path = match number % (PACKS.len() + 1) {
            0 => format!("/catalogue/intents/team/rule-{number}.toml"),
            other => {
                let pack = PACKS[other - 1];
                format!("/catalogue/packs/{pack}/intents/team/{pack}/rule-{number}.toml")
            }
        };
        (path, record(number))
    }))
}

fn open(files: &MemoryFiles) -> GraphStore {
    let inputs = Inputs {
        atlas: Some("/catalogue".into()),
        editable: false,
        repository: None,
    };
    let env = Environment {
        clock: Box::new(Stopped),
        revisions: Box::new(NoHistory),
        files: Box::new(files.clone()),
    };
    GraphStore::build(&inputs, env).expect("the catalogue is in memory")
}

fn reading(c: &mut Criterion) {
    let files = catalogue();
    let store = open(&files);
    let report = store.report();
    assert_eq!(report.records, RECORDS, "{:?}", report.parse_failures);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    let mut group = c.benchmark_group("reading");
    // The files to statements. Building the store does this first.
    group.bench_function("project_atlas", |b| {
        b.iter(|| project_atlas(&files, Path::new("/catalogue")).expect("it is in memory"));
    });
    group.bench_function("GraphStore::build", |b| b.iter(|| open(&files)));
    // A command does this twice: once in the build, and once for its own model.
    group.bench_function("GraphStore::domain", |b| {
        b.iter(|| store.domain().expect("the store is in memory"));
    });
    group.finish();
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(50)
        .warm_up_time(Duration::from_secs(2))
        .measurement_time(Duration::from_secs(8));
    targets = reading
}
criterion_main!(benches);
