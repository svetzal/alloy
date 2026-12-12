//! The intents for a codebase that nothing is recorded about.
mod common;

use alloy_graph::{
    DomainModel, GraphStore, Inputs,
    domain::{NoRecordReason, WithoutRecord},
    ecosystems,
    vocab::{self, Kind},
};
use common::{environment, fixture_repo};
use std::{collections::BTreeSet, fs, path::Path};

/// A check of an intent for one language.
fn check(language: &str) -> String {
    format!(
        "evidence = [{{ type = \"static-check\", language = \"{language}\", run = \"checks/x\" }}]"
    )
}

fn specializes(key: &str) -> String {
    format!("relations = [{{ type = \"specializes\", target = \"{key}\" }}]")
}

/// A catalogue of these records in `folder`.
fn catalogue(folder: &Path, records: &[(&str, &str)]) {
    for (key, text) in records {
        let file = folder.join("intents").join(format!("{key}.toml"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("title = \"{key}\"\n{text}\n")).unwrap();
    }
}

fn model(catalogue: &Path, repository: &Path) -> DomainModel {
    let inputs = Inputs {
        atlas: catalogue.into(),
        journal: None,
        repository: Some(repository.into()),
    };
    GraphStore::build(&inputs, environment(1)).unwrap().domain().unwrap()
}

/// The model of a catalogue of these records, and a codebase with no records.
fn model_of(records: &[(&str, &str)]) -> DomainModel {
    let (atlas, repository) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    catalogue(atlas.path(), records);
    model(atlas.path(), repository.path())
}

fn names(ecosystems: &[&str]) -> BTreeSet<String> {
    ecosystems.iter().map(|name| (*name).to_owned()).collect()
}

fn keys(model: &DomainModel, ecosystems: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = model
        .intents_for(&names(ecosystems))
        .into_iter()
        .map(|row| vocab::key(&row.iri, Kind::Intent).unwrap())
        .collect();
    keys.sort();
    keys
}

fn told(found: &[WithoutRecord]) -> Vec<(String, NoRecordReason)> {
    found
        .iter()
        .map(|one| (vocab::key(&one.intent, Kind::Intent).unwrap(), one.why))
        .collect()
}

#[test]
fn an_intent_is_for_a_codebase_that_has_every_ecosystem_it_is_nested_in() {
    let model = model_of(&[
        ("team/general", ""),
        ("team/elixir/otp", ""),
        ("team/elixir/phoenix/streams", ""),
        ("team/rust/traits", ""),
    ]);
    assert_eq!(keys(&model, &["elixir"]), ["team/elixir/otp", "team/general"]);
    assert_eq!(
        keys(&model, &["elixir", "phoenix"]),
        [
            "team/elixir/otp",
            "team/elixir/phoenix/streams",
            "team/general"
        ]
    );
    assert_eq!(keys(&model, &["go"]), ["team/general"]);
}

#[test]
fn a_general_intent_gives_way_only_to_one_for_the_codebase() {
    let model = model_of(&[
        ("team/isolate", ""),
        ("team/rust/isolate", &specializes("team/isolate")),
        ("team/elixir/otp", ""),
        ("team/elixir/phoenix/otp", &specializes("team/elixir/otp")),
    ]);
    assert_eq!(keys(&model, &["rust"]), ["team/rust/isolate"]);
    assert_eq!(keys(&model, &["go"]), ["team/isolate"]);
    // Only a general intent gives way.
    assert_eq!(
        keys(&model, &["elixir", "phoenix"]),
        ["team/elixir/otp", "team/elixir/phoenix/otp", "team/isolate"]
    );
}

#[test]
fn a_check_counts_only_for_an_ecosystem_of_the_codebase() {
    let model = model_of(&[
        ("team/a", &check("rust")),
        ("team/b", "evidence = [{ type = \"review\", language = \"rust\" }]"),
        // A run of every check runs this one, so it is listed although the
        // Rust intent stands for it.
        ("team/c", &check("rust")),
        ("team/rust/c", &specializes("team/c")),
    ]);
    use NoRecordReason::{NoCheck, NoResult};
    let found = |ecosystem: &str| told(&model.without_record(&names(&[ecosystem])));
    assert_eq!(
        found("rust"),
        [
            ("team/b".to_owned(), NoCheck),
            ("team/rust/c".into(), NoCheck),
            ("team/a".into(), NoResult),
            ("team/c".into(), NoResult),
        ]
    );
    assert_eq!(
        found("go"),
        [
            ("team/a".to_owned(), NoCheck),
            ("team/b".into(), NoCheck),
            ("team/c".into(), NoCheck),
        ]
    );
    assert_eq!(model.checked_languages(), names(&["rust"]));
}

#[test]
fn an_intent_with_a_decision_or_an_observation_is_not_without_a_record() {
    // The fixture repository has a record about every intent of its catalogue.
    let model = model(&common::atlas(), &fixture_repo());
    assert!(!keys(&model, &["rust"]).is_empty());
    assert_eq!(told(&model.without_record(&names(&["rust"]))), []);
}

/// The ecosystems of a codebase with these files, for a catalogue that declares
/// this, or why they are not known.
fn detected(declared: &str, files: &[(&str, &str)]) -> Result<Vec<String>, String> {
    let (atlas, root) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    catalogue(atlas.path(), &[("team/a", &check("cobol"))]);
    fs::write(atlas.path().join(ecosystems::FILE), declared).unwrap();
    for (name, text) in files {
        fs::write(root.path().join(name), text).unwrap();
    }
    let model = model(atlas.path(), root.path());
    ecosystems::of_codebase(atlas.path(), root.path(), &model)
        .map(|found| found.into_iter().collect())
        .map_err(|error| error.to_string())
}

const DECLARED: &str = "
[elixir]
signatures = [{ file = 'mix.exs' }]
[phoenix]
implies = ['elixir']
signatures = [{ file = 'mix.exs', contains = ':phoenix' }]
[csharp]
signatures = [{ glob = '*.sln' }]
";

#[test]
fn ecosystems_are_recognized_by_a_file_its_text_or_a_pattern() {
    let found = |files| detected(DECLARED, files).unwrap();
    assert_eq!(found(&[("mix.exs", "deps")]), ["elixir"]);
    assert_eq!(found(&[("mix.exs", "{:phoenix}")]), ["elixir", "phoenix"]);
    assert_eq!(found(&[("rate.sln", "")]), ["csharp"]);
}

#[test]
fn ecosystems_a_person_named_stand_in_place_of_what_is_recognized() {
    let named = |settings| detected(DECLARED, &[("mix.exs", ""), ("assay.toml", settings)]);
    assert_eq!(named("ecosystems = ['phoenix']").unwrap(), ["elixir", "phoenix"]);
    // One that only a check names is known too.
    assert_eq!(named("ecosystems = ['cobol']").unwrap(), ["cobol"]);
    assert_eq!(named("[check.a]\nx = 1").unwrap(), ["elixir"]);
    assert_eq!(
        named("ecosystems = ['perl']").unwrap_err(),
        "assay.toml names the ecosystem 'perl', which the catalogue does not have. It has: cobol, csharp, elixir, phoenix"
    );
    assert!(named("ecosystems = 3").unwrap_err().starts_with("assay.toml cannot be used: "));
}

#[test]
fn ecosystems_that_cannot_be_known_say_why() {
    for (declared, why) in [
        (DECLARED, "does not recognize what this codebase is written in"),
        ("[a]\nimplies = ['b']\nsignatures = []", "a implies b, which is not declared"),
        (
            "[a]\nsignatures = [{ file = '../x' }]",
            "a: the file '../x' is not a path inside",
        ),
        ("[a]\nsignatures = [{ glob = '[' }]", "a: the glob '[' is not valid"),
        ("[a]\nsignatures = [{ contains = 'x' }]", "a: a signature is a file"),
        ("not toml", "ecosystems.toml of the catalogue cannot be used: "),
    ] {
        let error = detected(declared, &[]).unwrap_err();
        assert!(error.contains(why), "{error}");
    }
}
