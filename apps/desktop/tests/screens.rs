//! Renders the window to PNG files, so the design can be looked at without a
//! screen capture.
//!
//! ```text
//! cargo test -p alloy-desktop --test screens -- --ignored
//! ```
//!
//! The files go to `target/screens/`. The fixtures are always rendered. Name a
//! catalogue in `ALLOY_SCREENS_CATALOGUE` and a codebase in `ALLOY_SCREENS_REPO`
//! to render those too. Nothing is saved to either.
mod common;

use alloy_desktop::{CATALOGUE_EDITS, CatalogueEdits, Opener, opener};
use alloy_workbench::Places;
use common::{BROAD_THREAT, Window, World, commit, repository};
use eframe::egui::{self, accesskit::Role};
use std::path::{Path, PathBuf};

const GENERAL: &str = "Isolate the functional core";
const RUST: &str = "Isolate the functional core in Rust";
const SPARSE: &str = "A record with one field";
const DOCUMENTED: &str = "Document public items";
const THREAT: &str = "Logic tangled with effects is slow and fragile to test.";

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/screens")
}

/// Render what the window shows after some steps, in light and in dark.
fn shot(
    name: &str,
    height: f32,
    edits: CatalogueEdits,
    open: impl Fn() -> Opener,
    steps: impl Fn(&mut Window),
) {
    for theme in ["Light", "Dark"] {
        let mut window =
            Window::build(open(), edits, egui::vec2(1400.0, height), |builder| builder.wgpu());
        window.wait();
        window.click(&format!("Appearance: {theme}"));
        steps(&mut window);
        // Leave the pointer where it makes no hint appear.
        window.harness.hover_at(egui::pos2(1.0, 1.0));
        window.harness.run();
        let path = folder().join(format!("{name}-{}.png", theme.to_lowercase()));
        window.harness.render().unwrap().save(&path).unwrap();
        println!("{}", path.display());
    }
}

#[test]
#[ignore = "writes PNG files to target/screens and needs a GPU"]
fn render_screens() {
    std::fs::create_dir_all(folder()).unwrap();
    let world = World::new();
    world.gather_threats();
    world.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
    repository(&world.catalogue());
    commit(&world.catalogue());
    world.teach("craftsperson/new", "title = \"Name things well\"\n");

    let both = || opener(world.places(), false);
    let alone = || opener(world.places(), true);
    let shown = |name: &str, height: f32, steps: &dyn Fn(&mut Window)| {
        shot(name, height, CATALOGUE_EDITS, both, steps);
    };
    shown("overview", 1100.0, &|_| {});
    shown("codebase", 1700.0, &|window| window.go_to("This codebase"));
    shown("codebase-describe", 900.0, &|window| {
        window.go_to("This codebase");
        window.click("Change the description");
    });
    shown("intent-held-not-recorded", 2000.0, &|window| window.open_intent(GENERAL));
    shown("intent-drifted", 2000.0, &|window| window.open_intent(RUST));
    shown("intent-changed", 900.0, &|window| window.open_intent(DOCUMENTED));
    shown("intent-declined", 900.0, &|window| window.open_intent(SPARSE));
    shown("intent-unsaved", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Record as adopted");
    });
    shown("save", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.open_intent(RUST);
        window.click("Record a cost of our own");
        window.fill(Role::MultilineTextInput, "The cost", "Two crates to release.");
        window.click("Record the cost");
        window.click("Review and save");
    });
    shown("record-what-you-found", 900.0, &|window| {
        window.open_intent(RUST);
        window.click("Record what you found");
    });
    shown("not-for-this-codebase", 900.0, &|window| {
        window.open_intent(GENERAL);
        window.click("Not for this codebase");
        window.click("Record the decision");
    });
    shown("claim", 1100.0, &|window| window.open_claim(THREAT));
    shown("broad-threat", 900.0, &|window| window.open_claim(BROAD_THREAT));
    shown("twins", 900.0, &|window| {
        window.go_to("Knowledge");
        window.click("Has identical twins");
    });
    shot("catalogue-alone", 900.0, CATALOGUE_EDITS, alone, |_| {});
    shot("catalogue-alone-intent", 900.0, CATALOGUE_EDITS, alone, |window| {
        window.open_intent(GENERAL);
    });
    shot(
        "nothing-read",
        900.0,
        CATALOGUE_EDITS,
        || {
            let nowhere = Places {
                repo: None,
                catalogue: Some(world.path().to_path_buf()),
            };
            opener(nowhere, true)
        },
        |_| {},
    );
    // What the app does not offer yet.
    shot("offered-intent", 2000.0, CatalogueEdits::Offered, alone, |window| {
        window.open_intent(GENERAL);
    });
    shot("offered-claim", 1400.0, CatalogueEdits::Offered, alone, |window| {
        window.open_claim(THREAT);
    });

    let Some(catalogue) = std::env::var_os("ALLOY_SCREENS_CATALOGUE").map(PathBuf::from) else {
        return;
    };
    let repo = std::env::var_os("ALLOY_SCREENS_REPO").map(PathBuf::from);
    let real = || {
        let places = Places {
            repo: repo.clone(),
            catalogue: Some(catalogue.clone()),
        };
        opener(places, repo.is_none())
    };
    let shown = |name: &str, height: f32, steps: &dyn Fn(&mut Window)| {
        shot(name, height, CATALOGUE_EDITS, real, steps);
    };
    shown("real-overview", 1500.0, &|_| {});
    shown("real-intent", 2600.0, &|window| {
        window.go_to("Intents");
        window.fill(Role::TextInput, "Search", "functional core");
        window.choose("Isolate");
    });
    shown("real-intents", 900.0, &|window| window.go_to("Intents"));
    shown("real-claims", 900.0, &|window| {
        window.go_to("Knowledge");
        window.click("Has identical twins");
    });
    if repo.is_some() {
        shown("real-codebase", 2600.0, &|window| window.go_to("This codebase"));
    }
}
