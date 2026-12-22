//! Opening a commit of a catalogue, from a checkout and a cache in temporary
//! folders.
#![expect(clippy::unwrap_used, reason = "a helper of a test stops it by failing")]
use alloy_workbench::catalogue::{Catalogue, State};
use std::{fs, path::Path, process::Command, sync::Barrier, thread};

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
    let together = Barrier::new(RUNS);

    let run = || {
        together.wait();
        let state = State::Commit("HEAD".into());
        let catalogue =
            Catalogue::open(checkout.path(), &state, || Ok(cache.path().to_owned())).unwrap();
        // What one run opened must stay there while the others open it.
        fs::read_dir(catalogue.folder.join("intents")).unwrap().count()
    };
    let found: Vec<usize> = thread::scope(|scope| {
        let runs: Vec<_> = (0..RUNS).map(|_| scope.spawn(run)).collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(found, [RECORDS; RUNS]);
}
