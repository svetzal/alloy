//! How the app starts: what it opens for the folder it was started in, and what
//! it says when it cannot start.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_desktop::opener;
use alloy_workbench::Places;
use common::{Window, World, repository};
use std::process::{Command, Output};

const PAGE: &str = "This codebase";

/// The one test that changes the folder of the process. Keep it the only one in
/// this file that reads it.
#[test]
fn without_a_named_codebase_the_one_of_the_current_folder_is_opened_if_it_has_records() {
    let world = World::new();
    let (nowhere, unrecorded) = (world.path().join("nowhere"), world.path().join("unrecorded"));
    let inside = world.codebase().join("crates");
    for folder in [&nowhere, &unrecorded, &inside] {
        std::fs::create_dir_all(folder).unwrap();
    }
    repository(&unrecorded);
    for (folder, opened) in [(nowhere, false), (unrecorded, false), (inside, true)] {
        std::env::set_current_dir(&folder).unwrap();
        let places = Places {
            repo: None,
            catalogue: Some(world.catalogue()),
        };
        let window = Window::open(opener(places, false));
        window.expect("What the catalogue holds, and what needs a look.");
        assert_eq!(window.shows(PAGE), opened, "{}", folder.display());
        assert_eq!(window.shows("Sample service"), opened, "{}", folder.display());
    }
}

fn start(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_alloy-desktop"))
        .args(arguments)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env_remove("ALLOY_CATALOGUE_DIR")
        .output()
        .unwrap()
}

#[test]
fn without_a_catalogue_it_opens_no_window_and_says_how_to_name_one() {
    let output = start(&[]);
    assert!(!output.status.success());
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("--catalogue"), "{said}");
    assert!(said.contains("ALLOY_CATALOGUE_DIR"), "{said}");
}

#[test]
fn a_codebase_cannot_be_named_and_refused_at_once() {
    let output = start(&["--repo", ".", "--no-repo"]);
    assert_eq!(output.status.code(), Some(2));
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("cannot be used with '--no-repo'"), "{said}");
}
