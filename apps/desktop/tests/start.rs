//! How the app starts: what it opens for the folder it was started in and for its
//! options, and what it says when it cannot start. `program.rs` starts the program itself.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_desktop::{Cli, opener};
use alloy_workbench::{Answer, Places, Printed, computer::Computer};
use clap::Parser;
use common::{Window, World, empty_computer};
use std::{path::PathBuf, sync::Arc};

const PAGE: &str = "This codebase";

#[test]
fn without_a_named_codebase_the_one_of_the_current_folder_is_opened_if_it_has_records() {
    let world = World::new();
    let (nowhere, unrecorded) = (world.path().join("nowhere"), world.path().join("unrecorded"));
    let inside = world.codebase().join("crates");
    for folder in [&nowhere, &unrecorded, &inside] {
        world.computer.files.put_folder(folder);
    }
    world.computer.start_checkout(&unrecorded);
    for (folder, opened) in [(nowhere, false), (unrecorded, false), (inside, true)] {
        world.computer.go_to(&folder);
        let places = Places {
            repo: None,
            catalogue: Some(world.catalogue()),
        };
        let window = world.open(places, false);
        window.expect("What the catalogue holds, and what needs a look.");
        assert_eq!(window.shows(PAGE), opened, "{}", folder.display());
        assert_eq!(window.shows("Sample service"), opened, "{}", folder.display());
    }
}

/// What the program makes of these options, whatever the environment names. When it
/// refuses them, what it prints and the code it ends with.
fn read(options: &[&str]) -> Result<Cli, Printed> {
    let line = [&["alloy-desktop"], options].concat();
    let mut cli = Cli::try_parse_from(line).map_err(|error| Printed {
        out: String::new(),
        err: error.render().to_string(),
        code: error.exit_code().try_into().unwrap(),
    })?;
    if !options.contains(&"--catalogue") {
        cli.places.catalogue = None;
    }
    Ok(cli)
}

#[test]
fn without_a_catalogue_it_opens_no_window_and_says_how_to_name_one() {
    let refused = opener(read(&[]).unwrap(), &World::new().computer()).map(|_| Answer::default());
    let printed = Printed::of(refused);
    assert_eq!(printed.code, 2);
    assert_eq!(printed.out, "");
    assert_eq!(
        printed.err,
        "error: no catalogue is named. Give a git checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one\n"
    );
}

#[test]
fn a_codebase_cannot_be_named_and_refused_at_once() {
    let printed = read(&["--repo", ".", "--no-repo"]).unwrap_err();
    assert_eq!(printed.code, 2);
    assert!(printed.err.contains("cannot be used with '--no-repo'"), "{}", printed.err);
}

#[test]
fn the_options_say_what_is_opened() {
    let world = World::new();
    world.computer.go_to(world.codebase());
    let catalogue = ["--catalogue", "/work/catalogue"];
    for (more, opened) in [
        (&["--repo", "/work/sample"][..], true),
        (&[], true),
        (&["--no-repo"], false),
    ] {
        let cli = read(&[&catalogue, more].concat()).unwrap();
        assert_eq!(cli.places.catalogue, Some(PathBuf::from("/work/catalogue")));
        let window = world.open(cli.places, cli.no_repo);
        window.expect("Intents from /work/catalogue");
        assert_eq!(window.shows("Codebase /work/sample"), opened, "{more:?}");
        assert_eq!(window.shows(PAGE), opened, "{more:?}");
    }
}

/// A person can put the folder right and read again, so the window opens.
#[test]
fn a_catalogue_that_is_named_and_not_there_still_opens_a_window() {
    let computer: Arc<dyn Computer> = Arc::new(empty_computer());
    let cli = read(&["--catalogue", "/work/typo", "--no-repo"]).unwrap();
    let window = Window::open(opener(cli, &computer).unwrap(), computer.clock());
    window.expect("Nothing could be read");
    window.expect("Intents from /work/typo");
}
