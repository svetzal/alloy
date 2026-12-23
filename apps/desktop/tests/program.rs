//! The app on a real computer. What it shows and saves is tested in `window.rs`, and how
//! it starts in `start.rs`, both in memory. What is here is what only the program itself,
//! git and a disk can show.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_desktop::{Cli, opener};
use alloy_workbench::{
    Places,
    computer::{Computer, ThisComputer},
};
use common::{AUTHOR, Window, catalogue_files, codebase_files, empty_computer};
use eframe::egui::accesskit::Role;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
    sync::Arc,
};

/// Run git in a folder, without the settings of whoever runs the tests.
fn git(folder: &Path, arguments: &[&str]) -> String {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(variable);
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn commit(folder: &Path) {
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "Change"]);
}

/// Put these files in a git repository with one commit.
fn repository(folder: &Path, files: impl Iterator<Item = (&'static str, &'static str)>) {
    for (path, text) in files {
        let file = folder.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    git(folder, &["init", "--quiet", "--initial-branch=main"]);
    git(folder, &["config", "user.name", AUTHOR]);
    git(folder, &["config", "user.email", "test@example.com"]);
    commit(folder);
}

#[test]
#[ignore = "integration: git and the file system"]
fn an_edit_and_a_decision_are_saved_in_real_repositories_and_read_again() {
    const GENERAL: &str = "Isolate the functional core";
    const NEW: &str = "Keep the core pure";
    const RECORD: &str = "intents/craftsperson/isolate-functional-core.toml";
    const SAID: &str = "The catalogue has changes that are not committed. They are shown here too.";
    let folder = tempfile::tempdir().unwrap();
    let work = folder.path().canonicalize().unwrap();
    let (catalogue, codebase) = (work.join("catalogue"), work.join("sample"));
    repository(&catalogue, catalogue_files());
    repository(&codebase, codebase_files());
    let before = fs::read_to_string(catalogue.join(RECORD)).unwrap();

    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::with_cache(work.join("cache")));
    let cli = Cli {
        places: Places {
            repo: Some(codebase.clone()),
            catalogue: Some(catalogue.clone()),
        },
        no_repo: false,
    };
    let mut window = Window::open(opener(cli, &computer).unwrap(), empty_computer().clock());
    window.expect("Sample service");
    assert!(!window.shows(SAID));
    window.open_intent(GENERAL);
    window.click("Record as adopted");
    window.click_first("Edit");
    window.fill(Role::MultilineTextInput, "Title", NEW);
    window.click("Done");
    window.wait();
    // The files are named, and none is written.
    window.expect_part(RECORD);
    assert_eq!(git(&catalogue, &["status", "--porcelain"]), "");
    assert_eq!(git(&codebase, &["status", "--porcelain"]), "");

    window.save("Save 2 changes");
    window.expect(SAID);
    window.expect("Adopted and held here.");
    assert_eq!(
        fs::read_to_string(catalogue.join(RECORD)).unwrap(),
        before.replace(GENERAL, NEW)
    );
    assert_eq!(git(&catalogue, &["status", "--porcelain"]), format!(" M {RECORD}\n"));
    assert_eq!(
        git(&codebase, &["status", "--porcelain"]),
        " M .intent/codebase.ttl\n M .intent/intents.ttl\n"
    );
    let records = fs::read_to_string(codebase.join(".intent/intents.ttl")).unwrap();
    assert!(records.contains("prov:wasAttributedTo agent:test-author"), "{records}");

    commit(&catalogue);
    window.press("Read again");
    window.wait();
    assert!(!window.shows(SAID));
    window.expect(NEW);
    window.expect("Adopted and held here.");
}

fn start(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_alloy-desktop"))
        .args(arguments)
        .env_remove("ALLOY_CATALOGUE_DIR")
        .output()
        .unwrap()
}

#[test]
#[ignore = "integration: the program"]
fn the_program_opens_no_window_without_a_catalogue_and_ends_with_2() {
    let output = start(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.starts_with("error: no catalogue is named."), "{said}");
    assert!(said.contains("--catalogue"), "{said}");
    assert!(said.contains("ALLOY_CATALOGUE_DIR"), "{said}");
}

#[test]
#[ignore = "integration: the program"]
fn the_program_refuses_a_codebase_that_is_named_and_refused_at_once() {
    let output = start(&["--repo", ".", "--no-repo"]);
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("cannot be used with '--no-repo'"), "{said}");
}
