//! Renders the window to PNG files, so the design can be looked at without a
//! screen capture.
//!
//! ```text
//! cargo test -p alloy-desktop --test screens -- --ignored
//! ```
//!
//! The files go to `target/screens/`. The fixtures are always rendered, on a computer in
//! memory. Name a catalogue on disk in `ALLOY_SCREENS_CATALOGUE` and a codebase in `ALLOY_SCREENS_REPO`
//! to render those too. Nothing is saved to either.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_desktop::{Cli, Opener, opener};
use alloy_workbench::{
    Places,
    computer::{Computer, ThisComputer},
};
use common::{BROAD_THREAT, Window, World, empty_computer};
use eframe::egui::{self, accesskit::Role};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

const GENERAL: &str = "Isolate the functional core";
const RUST: &str = "Isolate the functional core in Rust";
const SPARSE: &str = "A record with one field";
const DOCUMENTED: &str = "Document public items";
const PURPOSE: &str = "A reader cannot tell what the code is for.";
const THREAT: &str = "Logic tangled with effects is slow and fragile to test.";

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/screens")
}

/// Render what the window shows after some steps, in light and in dark.
fn shot(name: &str, height: f32, open: impl Fn() -> Opener, steps: impl Fn(&mut Window)) {
    shot_of_size(name, egui::vec2(1400.0, height), open, steps);
}

fn shot_of_size(
    name: &str,
    size: egui::Vec2,
    open: impl Fn() -> Opener,
    steps: impl Fn(&mut Window),
) {
    std::fs::create_dir_all(folder()).unwrap();
    for theme in ["Light", "Dark"] {
        // The clock stands still, also for a catalogue on disk, so a screen is the same
        // on every day.
        let clock = empty_computer().clock();
        let mut window = Window::build(open(), clock, size, |builder| builder.wgpu());
        window.wait();
        window.click(&format!("Appearance: {theme}"));
        steps(&mut window);
        // Leave the pointer where it makes no hint appear.
        window.harness.hover_at(egui::pos2(1.0, 1.0));
        window.settle();
        let path = folder().join(format!("{name}-{}.png", theme.to_lowercase()));
        window.harness.render().unwrap().save(&path).unwrap();
        println!("{}", path.display());
    }
}

/// Press one of the Edit actions of a page, counted from its top.
fn edit(window: &mut Window, index: usize) {
    use egui_kittest::kittest::Queryable;
    for press in [false, true] {
        let action = window.harness.get_all_by_label("Edit").nth(index).unwrap();
        if press {
            action.click();
        } else {
            action.scroll_to_me();
        }
        window.settle();
    }
}

/// A codebase with records, and a catalogue with an intent that is not committed.
fn recorded() -> World {
    let world = World::new();
    world.gather_threats();
    world.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
    world.commit_catalogue();
    world.teach("craftsperson/new", "title = \"Name things well\"\n");
    world
}

/// What is done in the window before a screen is rendered.
type Steps<'a> = &'a dyn Fn(&mut Window);

/// Render what the window shows of a codebase and its catalogue, each time from a new
/// window.
fn shots(world: &World) -> impl Fn(&str, f32, Steps<'_>) {
    |name, height, steps| shot(name, height, || world.opener(world.places(), false), steps)
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_the_overview_and_the_codebase() {
    let world = recorded();
    let shown = shots(&world);
    shown("overview", 1100.0, &|_| {});
    shown("codebase", 1700.0, &|window| window.go_to("This codebase"));
    shown("codebase-describe", 900.0, &|window| {
        window.go_to("This codebase");
        window.click("Change the description");
    });
    shown("not-for-this-codebase", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Not for this codebase");
        window.click("Record the decision");
    });
    shown("record-what-you-found", 900.0, &|window| {
        window.open_intent(RUST);
        window.click("Record what you found");
    });
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_intents() {
    let world = recorded();
    let shown = shots(&world);
    shown("intent-held-not-recorded", 2000.0, &|window| window.open_intent(GENERAL));
    shown("intent-drifted", 2000.0, &|window| window.open_intent(RUST));
    shown("intent-changed", 900.0, &|window| window.open_intent(DOCUMENTED));
    shown("intent-declined", 900.0, &|window| window.open_intent(SPARSE));
    shown("intent-unsaved", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Record as adopted");
    });
    shown("intent-says-little", 1500.0, &|window| window.open_intent(SPARSE));
    world.write_in_rust();
    shown("intent-looked-at-in-part", 1200.0, &|window| window.open_intent(GENERAL));
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_claims() {
    let world = recorded();
    let shown = shots(&world);
    shown("claim", 1100.0, &|window| window.open_claim(THREAT));
    shown("broad-threat", 900.0, &|window| window.open_claim(BROAD_THREAT));
    shown("twins", 900.0, &|window| {
        window.go_to("Knowledge");
        window.click("Has identical twins");
    });
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_edits_of_the_catalogue() {
    let world = recorded();
    let shown = shots(&world);
    shown("edit-text", 1300.0, &|window| {
        window.open_intent(GENERAL);
        edit(window, 3);
    });
    shown("new-intent", 1400.0, &|window| {
        window.go_to("Intents");
        window.click("New intent");
        window.fill(Role::TextInput, "Title", "Keep modules small");
        window.click("Create the intent");
    });
    let nested = World::new();
    nested.teach("craftsperson/elixir/supervise", "title = \"Supervise\"\n");
    nested.teach("craftsperson/elixir/phoenix/streams", "title = \"Use streams\"\n");
    let shown_nested = shots(&nested);
    shown_nested("new-intent-ecosystems", 900.0, &|window| {
        window.go_to("Intents");
        window.click("New intent");
        window.click("Ecosystem");
        window.click("elixir / phoenix");
        window.click("Ecosystem");
    });
    shown_nested("intents-ecosystems", 900.0, &|window| {
        window.go_to("Intents");
        window.click("Ecosystem");
        window.click("elixir / phoenix");
        window.click("Ecosystem");
    });
    shown("new-intent-small-window", 700.0, &|window| {
        window.go_to("Intents");
        window.click("New intent");
    });
    shown("edit-evidence", 900.0, &|window| {
        window.open_intent(GENERAL);
        edit(window, 6);
    });
    shown("edit-status", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Change");
    });
    shown("relations", 2000.0, &|window| {
        window.open_intent(DOCUMENTED);
        window.click("Mark as related");
        window.choose(SPARSE);
        window.click("Replace this intent");
        window.choose(RUST);
        window.wait();
    });
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_saving_and_closing() {
    let world = recorded();
    let shown = shots(&world);
    let both_homes = |window: &mut Window| {
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        edit(window, 3);
        window.fill(
            Role::MultilineTextInput,
            "What goes wrong otherwise",
            "Logic is hard to test.",
        );
        window.click("Done");
        window.wait();
    };
    shown("save", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.open_intent(RUST);
        window.click("Record a cost of our own");
        window.fill(Role::MultilineTextInput, "The cost", "Two crates to release.");
        window.click("Record the cost");
        window.click("Review and save");
    });
    shown("unsaved-in-both", 900.0, &both_homes);
    shown("save-both", 900.0, &|window| {
        both_homes(window);
        window.click("Review and save");
        window.wait();
    });
    shown("closing", 900.0, &|window| {
        both_homes(window);
        window.close();
    });
    shown("cannot-be-saved", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Remove");
        window.wait();
    });
    shown("cannot-be-saved-closing", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Remove");
        window.wait();
        window.close();
    });
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_without_a_codebase_or_a_catalogue() {
    let world = recorded();
    let alone = || world.opener(world.places(), true);
    shot("catalogue-alone", 900.0, alone, |_| {});
    shot("catalogue-alone-intent", 900.0, alone, |window| {
        window.open_intent(GENERAL);
    });
    shot(
        "nothing-read",
        900.0,
        || {
            let nowhere = Places {
                repo: None,
                catalogue: Some(world.path().to_path_buf()),
            };
            world.opener(nowhere, true)
        },
        |_| {},
    );
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_claims_on_their_own() {
    let linked = World::new();
    linked.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
    linked.teach_claims();
    let shown = shots(&linked);
    shown("claims-on-their-own", 900.0, &|window| {
        window.go_to("Knowledge");
        window.click("Stands on its own");
        window.open_claim(PURPOSE);
    });
    shown("choose-a-broader-threat", 900.0, &|window| {
        window.open_claim(THREAT);
        window.click("Choose a broader threat");
    });
    shown("new-broader-threat", 900.0, &|window| {
        window.open_claim(THREAT);
        window.click("Choose a broader threat");
        window.click("Make a new one");
        let said = "The tests of the code cost too much.";
        window.fill(Role::MultilineTextInput, "What it says", said);
    });
    shown("new-claim", 900.0, &|window| {
        window.go_to("Knowledge");
        window.click("New claim");
        window.click("Create the claim");
    });
    shown("share-these-words", 900.0, &|window| {
        window.open_claim(THREAT);
        window.click("Share these words");
    });
    shown("use-a-shared-claim", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Use a shared claim");
    });
    let uses_a_claim = |window: &mut Window| {
        window.open_intent(GENERAL);
        window.click("Use a shared claim");
        window.choose(PURPOSE);
    };
    shown("intent-with-a-shared-claim", 2000.0, &uses_a_claim);
    shown("use-our-own-words", 900.0, &|window| {
        uses_a_claim(window);
        window.click("Use our own words");
    });
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_long_paths_in_the_smallest_window() {
    let far = World::at_long_paths();
    let smallest = egui::vec2(900.0, 560.0);
    shot_of_size("long-paths", smallest, || far.opener(far.places(), false), |_| {});
}

#[test]
#[ignore = "integration: a GPU and the file system"]
fn render_a_catalogue_on_disk() {
    let Some(catalogue) = std::env::var_os("ALLOY_SCREENS_CATALOGUE").map(PathBuf::from) else {
        return;
    };
    let repo = std::env::var_os("ALLOY_SCREENS_REPO").map(PathBuf::from);
    let computer: Arc<dyn Computer> = Arc::new(ThisComputer::default());
    let real = || {
        let places = Places {
            repo: repo.clone(),
            catalogue: Some(catalogue.clone()),
        };
        let cli = Cli {
            places,
            no_repo: repo.is_none(),
        };
        opener(cli, &computer).unwrap()
    };
    let shown = |name: &str, height: f32, steps: Steps<'_>| {
        shot(name, height, real, steps);
    };
    shown("real-overview", 1500.0, &|_| {});
    shown("real-intent", 2600.0, &|window| {
        window.go_to("Intents");
        window.fill(Role::TextInput, "Search", "functional core");
        window.choose("Isolate");
    });
    shown("real-edit", 1100.0, &|window| {
        window.go_to("Intents");
        window.fill(Role::TextInput, "Search", "functional core");
        window.choose("Isolate");
        edit(window, 1);
        window.click("Done");
        edit(window, 3);
        window.fill(
            Role::MultilineTextInput,
            "What goes wrong otherwise",
            "Logic is hard to test.",
        );
        window.click("Done");
        window.wait();
        window.click("Review and save");
        window.wait();
    });
    shown("real-new-intent", 1400.0, &|window| {
        window.go_to("Intents");
        window.click("New intent");
        window.fill(Role::TextInput, "Title", "Keep modules small");
        window.click("Ecosystem");
        window.choose("rust");
    });
    shown("real-intents", 900.0, &|window| window.go_to("Intents"));
    shown("real-claims", 900.0, &|window| {
        window.go_to("Knowledge");
        window.click("Has identical twins");
    });
    if catalogue.join("claims").is_dir() {
        // The first claim with a file of its own that passes these filters.
        let first = |window: &mut Window, filters: &[&str]| {
            window.go_to("Knowledge");
            for filter in filters {
                window.click(filter);
            }
            let rows = window.texts();
            let row = rows.iter().find(|text| text.contains(" · stands on its own"));
            window.choose(row.unwrap());
        };
        shown("real-broad-threat", 1600.0, &|window| {
            first(window, &["Stands on its own", "Broad"]);
        });
        shown("real-add-a-case", 1100.0, &|window| {
            first(window, &["Stands on its own", "Broad"]);
            window.click("Add a case");
        });
        shown("real-shared-claim", 1400.0, &|window| {
            first(window, &["Stands on its own", "Shared"]);
            window.click("Edit");
        });
        let user = |window: &mut Window| {
            first(window, &["Stands on its own", "Shared"]);
            let texts = window.texts();
            let heading = texts.iter().rposition(|text| text == "Intents that depend on this");
            window.press(&texts[heading.unwrap() + 1]);
        };
        shown("real-intent-with-a-shared-claim", 1800.0, &user);
        shown("real-use-another-shared-claim", 1100.0, &|window| {
            user(window);
            window.click("Use another shared claim");
        });
        shown("real-share-these-words", 1100.0, &|window| {
            window.go_to("Knowledge");
            window.click("Has identical twins");
            let rows = window.texts();
            window.choose(rows.iter().find(|text| text.ends_with(" the same")).unwrap());
            window.click("Share these words");
        });
    }
    if repo.is_some() {
        shown("real-codebase", 2600.0, &|window| window.go_to("This codebase"));
    }
}
