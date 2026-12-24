//! Which error comes from which failure, and what led to it. A front end prints an
//! error with its sources, so each test here looks at all that a person reads.
#![expect(clippy::unwrap_used, reason = "a helper of a test stops it by failing")]
use alloy_graph::{DomainModel, Draft, Statement, vocab};
use alloy_workbench::{
    Answer, Common, Error, NameError, Names, Places, Printed, Reading, Session, Settings,
    SettingsProblem,
    catalogue::{Catalogue, State},
    computer::{Computer, MemoryComputer},
    session::{NO_RECORDS, codebase, records_alone},
};
use std::{error::Error as _, io, path::Path, sync::Arc};

const CATALOGUE: &str = "/work/catalogue";
const CODEBASE: &str = "/work/rates";
const KEYS: [&str; 3] = [
    "team/go/name-tests",
    "team/rust/name-tests",
    "team/rust/prefer-fakes",
];

/// A catalogue with one intent and a codebase with no records.
fn computer() -> MemoryComputer {
    let computer = MemoryComputer::default();
    let intent = Path::new(CATALOGUE).join("intents/team/small-modules.toml");
    computer.files.put(intent, "title = \"Keep modules small\"");
    computer.files.put_folder(CODEBASE);
    computer
}

fn places() -> Places {
    Places {
        repo: Some(CODEBASE.into()),
        catalogue: Some(CATALOGUE.into()),
    }
}

fn open(places: Places, computer: &MemoryComputer) -> Result<Session, Error> {
    let common = Common {
        places,
        catalogue_revision: None,
        working_files: true,
        json: false,
    };
    let computer: Arc<dyn Computer> = Arc::new(computer.clone());
    Session::open(&common, &computer)
}

fn open_commit(named: &str, computer: &MemoryComputer) -> Result<Catalogue, Error> {
    let computer: Arc<dyn Computer> = Arc::new(computer.clone());
    Catalogue::open(Path::new(CATALOGUE), &State::Commit(named.into()), &computer)
}

fn named_model() -> DomainModel {
    let mut draft = Draft::default();
    for key in KEYS {
        let intent = vocab::instance(vocab::Kind::Intent, &[key]);
        let statement = Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"));
        draft.stage_add(statement.unwrap());
    }
    DomainModel::default().with_draft(&draft)
}

/// What is wrong with these settings, and what a person reads about it.
fn settings_refused(text: &str) -> (SettingsProblem, String) {
    let computer = MemoryComputer::default();
    computer.files.put("/work/rates/assay.toml", text);
    let read = || Settings::read(&computer.files, Path::new(CODEBASE), &named_model());
    let said = said(read().unwrap_err());
    match read().unwrap_err() {
        Error::Settings(problem) => (problem, said),
        other => unreachable!("reading settings fails only for the settings, not with {other:?}"),
    }
}

/// What a command line prints for an error.
fn said(error: impl Into<Box<dyn std::error::Error>>) -> String {
    Printed::of(Err::<Answer, _>(error)).err
}

#[test]
fn a_folder_that_cannot_be_read_says_which_and_keeps_what_the_computer_said() {
    let nowhere = || Some("/nowhere".into());
    for (places, folder, next) in [
        (
            Places {
                repo: nowhere(),
                ..places()
            },
            "the folder /nowhere",
            "Name the folder of the codebase with --repo DIR",
        ),
        (
            Places {
                catalogue: nowhere(),
                ..places()
            },
            "the catalogue folder /nowhere",
            "Name a checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one",
        ),
    ] {
        let error = open(places, &computer()).err().unwrap();
        assert!(matches!(&error, Error::Folder { folder: named, .. } if named == folder));
        assert_eq!(error.to_string(), format!("{folder} cannot be read. {next}"));
        let source = error.source().unwrap().downcast_ref::<io::Error>().unwrap();
        assert_eq!(source.kind(), io::ErrorKind::NotFound);
        let source = source.to_string();
        assert_eq!(said(error), format!("error: {folder} cannot be read. {next}: {source}\n"));
    }
}

#[test]
fn a_codebase_that_was_not_found_differs_from_one_that_was_not_opened() {
    let computer = computer();
    computer.files.put("/work/notes.md", "");
    for repo in [None, Some("/work/notes.md".into())] {
        let error = Places { repo, ..places() }.codebase(&computer).unwrap_err();
        assert!(matches!(error, Error::CodebaseNotFound(_)), "{error:?}");
    }
    assert!(matches!(codebase(&DomainModel::default()), Err(Error::NoCodebase)));

    let opened: Arc<dyn Computer> = Arc::new(computer);
    let alone = Reading::of_working_files(&places(), true, &opened).session.unwrap();
    assert!(matches!(alone.root(), Err(Error::NoCodebase)));
    assert!(matches!(alone.author(), Err(Error::NoCodebase)));
}

#[test]
fn a_catalogue_can_be_unnamed_or_have_no_such_commit_or_hold_no_intents() {
    let unnamed = Places {
        catalogue: None,
        ..places()
    };
    assert!(matches!(open(unnamed, &computer()), Err(Error::NoCatalogue)));

    let computer = computer();
    assert!(matches!(open_commit("HEAD", &computer), Err(Error::NoCommit(_))));
    computer.commit(CATALOGUE);
    assert!(open_commit("HEAD", &computer).is_ok());
    assert!(matches!(open_commit("v9", &computer), Err(Error::NoCommit(_))));

    let empty = MemoryComputer::default();
    empty.files.put_folder(CATALOGUE);
    empty.files.put_folder(CODEBASE);
    assert!(matches!(open(places(), &empty), Err(Error::NotACatalogue(_))));
    empty.files.put_folder(Path::new(CATALOGUE).join("intents"));
    assert!(matches!(open(places(), &empty), Err(Error::NotACatalogue(_))));
}

#[test]
fn a_decision_needs_records_and_a_name() {
    let session = open(places(), &computer()).unwrap();
    let error = session.needs_records().unwrap_err();
    assert!(matches!(error, Error::NoRecords));
    assert_eq!(error.to_string(), NO_RECORDS);
    assert!(matches!(session.author(), Err(Error::NoAuthor)));
}

#[test]
fn a_record_that_cannot_be_read_is_named() {
    let computer = computer();
    computer.files.put("/work/rates/.intent/intents.ttl", "This is no record.");
    let error = records_alone(Path::new(CODEBASE), &computer).err().unwrap();
    assert!(
        matches!(&error, Error::Record { path, .. } if path == ".intent/intents.ttl"),
        "{error:?}"
    );
}

#[test]
fn what_the_graph_refuses_reads_the_same_from_here() {
    let session = open(places(), &computer()).unwrap();
    let error = session.projects().unwrap_err();
    let Error::Graph(inner) = &error else {
        unreachable!("the graph finds the projects, and not {error:?}");
    };
    assert!(matches!(inner, alloy_graph::Error::NotRecognized(_)));
    assert_eq!(error.to_string(), inner.to_string());
    assert!(error.source().is_none());

    let refused = || alloy_graph::Error::Io {
        path: "a.toml".into(),
        source: io::ErrorKind::PermissionDenied.into(),
    };
    assert!(Error::from(refused()).source().unwrap().is::<io::Error>());
    assert_eq!(said(Error::from(refused())), said(refused()));
}

#[test]
fn settings_that_cannot_be_used_keep_what_is_wrong_with_them() {
    let (problem, text) = settings_refused("[check");
    assert!(matches!(problem, SettingsProblem::Malformed(_)));
    assert_eq!(text, format!("error: assay.toml cannot be used: {problem}\n"));

    let (problem, text) = settings_refused("[check.name-tests]");
    assert!(matches!(problem, SettingsProblem::Name(NameError::Ambiguous { .. })));
    assert_eq!(
        text,
        "error: assay.toml cannot be used: 'name-tests' is the end of more than one intent. Name one in full:\n  team/go/name-tests\n  team/rust/name-tests\n"
    );

    let (problem, text) =
        settings_refused("[check.prefer-fakes]\n[check.\"team/rust/prefer-fakes\"]");
    assert!(
        matches!(problem, SettingsProblem::Repeated { name } if name == "team/rust/prefer-fakes")
    );
    assert_eq!(
        text,
        "error: assay.toml cannot be used: [check.\"team/rust/prefer-fakes\"] is for an intent that has another table\n"
    );
}

#[test]
fn a_commit_with_no_files_is_no_catalogue_to_read() {
    let computer = MemoryComputer::default();
    computer.files.put_folder(CATALOGUE);
    computer.commit(CATALOGUE);
    let error = open_commit("HEAD", &computer).err().unwrap();
    assert!(matches!(error, Error::NoCommit(_)), "{error:?}");
    assert_eq!(
        error.to_string(),
        "the files of 'HEAD' in /work/catalogue cannot be read from git"
    );
}

#[test]
fn a_reading_that_failed_says_where_it_looked() {
    let computer = computer();
    computer.files.put("/work/rates/.intent/intents.ttl", "");
    computer.start_checkout(CODEBASE);
    computer.go_to(CODEBASE);
    let shared: Arc<dyn Computer> = Arc::new(computer);
    let nowhere = |repo| Places {
        repo,
        catalogue: Some("/nowhere".into()),
    };
    for (repo, no_repo, codebase, unread) in [
        (None, false, Some(CODEBASE), "the catalogue folder /nowhere"),
        (Some("/work/other".into()), false, Some("/work/other"), "the folder /work/other"),
        (Some(CODEBASE.into()), true, None, "the catalogue folder /nowhere"),
    ] {
        let reading = Reading::of_working_files(&nowhere(repo), no_repo, &shared);
        let error = reading.session.err().unwrap();
        assert!(error.to_string().starts_with(&format!("{unread} cannot be read. ")), "{error}");
        let looked = |folder: Option<alloy_workbench::Folder>| folder.map(|one| one.short);
        assert_eq!(looked(reading.folders.catalogue).as_deref(), Some("/nowhere"));
        assert_eq!(looked(reading.folders.codebase).as_deref(), codebase);
    }
}

#[test]
fn a_check_is_given_each_sort_of_setting_as_it_is_written() {
    let files = MemoryComputer::default().files;
    files.put(
        "/work/rates/assay.toml",
        "[check.prefer-fakes]
name = \"rates\"
most = 3
share = 0.5
strict = true
since = 2026-12-04
folders = [\"src\", \"tests\"]
limits = { pricing = 2 }
",
    );
    let model = named_model();
    let settings = Settings::read(&files, Path::new(CODEBASE), &model).unwrap();
    let intent = vocab::instance(vocab::Kind::Intent, &["team/rust/prefer-fakes"]);
    assert_eq!(
        serde_json::Value::Object(settings.of(&intent)),
        serde_json::json!({
            "name": "rates",
            "most": 3,
            "share": 0.5,
            "strict": true,
            "since": "2026-12-04",
            "folders": ["src", "tests"],
            "limits": {"pricing": 2},
        })
    );
}

#[test]
fn settings_that_cannot_be_read_keep_what_the_computer_said() {
    let computer = MemoryComputer::default();
    computer.files.put_folder("/work/rates/assay.toml");
    let read = Settings::read(&computer.files, Path::new(CODEBASE), &DomainModel::default());
    let error = read.unwrap_err();
    assert!(matches!(error, Error::Settings(SettingsProblem::Unreadable(_))), "{error:?}");
    assert_eq!(error.to_string(), "assay.toml cannot be used");
    assert!(error.source().is_some());
}

#[test]
fn a_name_that_leads_to_no_one_intent_comes_with_the_keys_to_choose_from() {
    let names = Names::of(&named_model());
    let refused = |typed: &str| names.find(typed).unwrap_err();
    assert_eq!(
        refused("/name-tests/"),
        NameError::Ambiguous {
            typed: "name-tests".into(),
            keys: vec!["team/go/name-tests".into(), "team/rust/name-tests".into()],
        }
    );
    assert_eq!(
        refused("prefer-fake"),
        NameError::Unknown {
            typed: "prefer-fake".into(),
            alike: vec!["team/rust/prefer-fakes".into()],
        }
    );
    assert_eq!(
        refused("zzz").to_string(),
        "no intent is called 'zzz'. To see the intents with a record here, run: assay status"
    );
}

#[test]
fn a_copy_that_cannot_be_written_names_the_cache_and_keeps_what_the_computer_said() {
    let error = Error::Cache {
        folder: "/cache/assay/catalogues".into(),
        source: io::ErrorKind::StorageFull.into(),
    };
    assert_eq!(
        said(error),
        "error: the catalogue cannot be written to the cache in /cache/assay/catalogues: no storage space\n"
    );
}
