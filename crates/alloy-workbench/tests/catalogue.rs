//! Opening a catalogue: in memory, and on purpose with git and a cache on disk.
#![expect(clippy::unwrap_used, reason = "a helper of a test stops it by failing")]
use alloy_graph::Revision;
use alloy_workbench::{
    Error,
    catalogue::{Catalogue, State},
    computer::{Computer, MemoryComputer, ThisComputer},
};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::{Arc, Barrier},
    thread,
};

#[test]
fn a_commit_is_read_without_the_changes_after_it_and_a_person_is_told() {
    let memory = MemoryComputer::default();
    memory.files.put("/work/catalogue/intents/a.toml", "Then");
    memory.files.put("/work/catalogue/README.md", "Then");
    let computer: Arc<dyn Computer> = Arc::new(memory.clone());
    let open = |state: &State| Catalogue::open(Path::new("/work/catalogue"), state, &computer);
    let refused = |state: &State| open(state).err().unwrap().to_string();
    let head = State::Commit("HEAD".into());

    let error = refused(&head);
    assert!(error.starts_with("/work/catalogue is not a git checkout"), "{error}");
    assert_eq!(open(&State::WorkingFiles).unwrap().revision(), None);
    memory.start_checkout("/work/catalogue");
    assert_eq!(refused(&head), "the catalogue in /work/catalogue has no commit 'HEAD'");

    let commit = memory.commit("/work/catalogue");
    // This file decides nothing about what is read.
    memory.files.put("/work/catalogue/README.md", "Now");
    assert_eq!(open(&head).unwrap().left_out_notice(), None);
    memory.files.put("/work/catalogue/intents/a.toml", "Now");
    let committed = open(&head).unwrap();
    let edited = open(&State::WorkingFiles).unwrap();

    let read = |catalogue: &Catalogue| {
        computer.files().read(&catalogue.folder.join("intents/a.toml")).unwrap()
    };
    assert_eq!((read(&committed).as_str(), read(&edited).as_str()), ("Then", "Now"));
    assert_eq!(committed.checkout(), Path::new("/work/catalogue"));
    assert_eq!(committed.revision(), Some(Revision::At(commit.clone())));
    assert_eq!(edited.revision(), Some(Revision::NextAfter(commit)));
    assert!(committed.left_out_notice().unwrap().contains("--working-files"));
    assert_eq!(edited.left_out_notice(), None);
    assert!(committed.has_uncommitted_changes() && edited.has_uncommitted_changes());
}

#[test]
fn a_catalogue_that_is_not_there_is_refused_by_name() {
    let computer: Arc<dyn Computer> = Arc::new(MemoryComputer::default());
    let opened = Catalogue::open(Path::new("/nowhere"), &State::WorkingFiles, &computer);
    let error = opened.err().unwrap().to_string();
    assert!(error.starts_with("the catalogue folder /nowhere cannot be read. "), "{error}");
}

fn git(folder: &Path, arguments: &[&str]) {
    let mut command = Command::new("git");
    command
        .args(["-c", "user.name=A", "-c", "user.email=a@example.com"])
        .args(arguments)
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(variable);
    }
    assert!(command.output().unwrap().status.success(), "git {arguments:?}");
}

#[test]
#[ignore = "integration: git and the file system"]
fn runs_that_start_together_all_get_the_whole_catalogue() {
    const RUNS: usize = 8;
    const RECORDS: usize = 200;
    let checkout = tempfile::tempdir().unwrap();
    let intents = checkout.path().join("intents");
    fs::create_dir(&intents).unwrap();
    for record in 0..RECORDS {
        fs::write(intents.join(format!("{record}.toml")), format!("title = '{record}'")).unwrap();
    }
    git(checkout.path(), &["init", "-q"]);
    git(checkout.path(), &["add", "intents"]);
    git(checkout.path(), &["commit", "-qm", "Records"]);
    let cache = tempfile::tempdir().unwrap();
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::with_cache(cache.path()));
    let together = Barrier::new(RUNS);

    let run = || {
        together.wait();
        let state = State::Commit("HEAD".into());
        let catalogue = Catalogue::open(checkout.path(), &state, &computer).unwrap();
        // What one run opened must stay there while the others open it.
        fs::read_dir(catalogue.folder.join("intents")).unwrap().count()
    };
    let found: Vec<usize> = thread::scope(|scope| {
        let runs: Vec<_> = (0..RUNS).map(|_| scope.spawn(run)).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(found, [RECORDS; RUNS]);
}

#[test]
#[ignore = "integration: git and the file system"]
fn a_cache_that_cannot_be_written_is_an_error_with_what_the_disk_said() {
    let checkout = tempfile::tempdir().unwrap();
    fs::write(checkout.path().join("ecosystems.toml"), "").unwrap();
    git(checkout.path(), &["init", "-q"]);
    git(checkout.path(), &["add", "ecosystems.toml"]);
    git(checkout.path(), &["commit", "-qm", "Languages"]);
    // A file is where the folder for copies would go.
    let cache = checkout.path().join("ecosystems.toml");
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::with_cache(&cache));

    let opened = Catalogue::open(checkout.path(), &State::Commit("HEAD".into()), &computer);
    let error = opened.err().unwrap();
    assert!(matches!(&error, Error::Cache { folder, .. } if folder.starts_with(&cache)));
    assert!(std::error::Error::source(&error).unwrap().is::<std::io::Error>());
}
