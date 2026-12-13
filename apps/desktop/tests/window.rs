//! The window, used as a person uses it. What it did is looked for on screen and
//! in the codebase's record files.
mod common;

use common::{AUTHOR, Window, World, commit, repository};
use eframe::egui::accesskit::Role;

const GENERAL: &str = "Isolate the functional core";
const RUST: &str = "Isolate the functional core in Rust";
const SPARSE: &str = "A record with one field";
const DOCUMENTED: &str = "Document public items";
const THREAT: &str = "Logic tangled with effects is slow and fragile to test.";
const WAITING: &str = "1 unsaved change. Nothing is written until you save.";

mod reading {
    use super::*;

    #[test]
    fn the_overview_counts_what_the_catalogue_holds_and_leads_to_what_needs_a_look() {
        let mut window = World::new().window_on_the_catalogue();
        window.expect("What the catalogue holds, and what needs a look.");
        window.expect("5 intents, 8 claims, 1 catalogue record could not be read");
        window.expect("2 intents have no recorded reasons");
        window.expect("No claim is unused.");
        window.click(SPARSE);
        window.expect("No reason recorded yet. Nothing says why this intent exists.");
    }

    #[test]
    fn an_intent_page_reads_as_sections_in_plain_words() {
        let mut window = World::new().window_on_the_catalogue();
        window.go_to("Intents");
        window.expect("Choose an intent");
        window.choose(&format!("{GENERAL}, general"));
        for label in [
            "What we do",
            "Keep decisions in pure functions and push effects to the edges.",
            "What it gives us",
            "Why",
            "What goes wrong otherwise",
            THREAT,
            "What we expect to be true",
            "What it costs",
            "Data must be passed in and out of the core explicitly.",
            "How we know it is held",
            "Core modules import no I/O libraries.",
            "Required",
            "Code review",
            "Examples",
            "Status and confidence",
            "Hypothesized. Found by reading code, conversations or traces, and not yet confirmed by a person.",
            "Confidence: 90%",
            "Related",
            "Where this came from",
            "States the pure core rule.",
            "From the catalogue record craftsperson/isolate-functional-core.",
        ] {
            window.expect(label);
        }
        // What specializes it is a link to that intent.
        window.press(RUST);
        window.expect("Trait boundaries add indirection.");
    }

    #[test]
    fn a_search_narrows_the_list_and_a_filter_narrows_it_further() {
        let mut window = World::new().window_on_the_catalogue();
        window.go_to("Intents");
        window.expect("5 of 5");
        window.fill(Role::TextInput, "Search", "CORE isolate");
        window.expect("2 of 5");
        window.press("No reasons");
        window.expect("0 of 5");
    }

    #[test]
    fn with_no_codebase_open_nothing_about_one_is_shown() {
        let mut window = World::new().window_on_the_catalogue();
        assert!(!window.shows("This codebase"));
        window.open_intent(GENERAL);
        for label in ["In this codebase", "Adopt here", "Record what you found"] {
            assert!(!window.shows(label), "{label}");
        }
    }

    #[test]
    fn a_claim_says_the_same_as_another_and_names_who_rests_on_it() {
        let world = World::new();
        world.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
        let mut window = world.window_on_the_catalogue();
        window.expect("1 group of claims says the same thing more than once");
        window.go_to("Knowledge");
        window.click("Has identical twins");
        window.expect("2 of 9");
        window.choose(&format!("{THREAT}, "));
        window.expect("1 other claim says the same thing, word for word.");
        window.expect("Word for word");
        window.expect("Intents that depend on this");
    }

    #[test]
    fn before_anything_is_read_the_window_says_that_it_is_reading() {
        let world = World::new();
        let mut window = Window::before_reading(
            alloy_desktop::opener(world.places(), false),
            alloy_desktop::CATALOGUE_EDITS,
        );
        window.expect("Reading the catalogue");
        assert!(!window.is_enabled("Read again"));
        window.wait();
        assert!(!window.shows("Reading the catalogue"));
        window.expect("Sample service");
    }

    #[test]
    fn uncommitted_changes_to_the_catalogue_are_shown_and_said() {
        const SAID: &str =
            "The catalogue has changes that are not committed. They are shown here too.";
        let world = World::new();
        repository(&world.catalogue());
        commit(&world.catalogue());
        let mut window = world.window();
        assert!(!window.shows(SAID));
        world.teach("craftsperson/new", "title = \"Name things well\"\n");
        window.press("Read again");
        window.wait();
        window.expect(SAID);
        window.open_intent("Name things well");
    }
}

/// The threats that a broader one gathers are not in the catalogue's files, so
/// they come from a record file here.
mod broader_threats {
    use super::*;

    const BROAD: &str = common::BROAD_THREAT;
    const LEAKS: &str = "Async and I/O types leak into domain functions.";

    fn world() -> World {
        let world = World::new();
        world.gather_threats();
        world
    }

    #[test]
    fn a_broad_threat_names_its_cases_and_how_the_codebase_stands_behind_them() {
        let mut window = world().window();
        window.go_to("Knowledge");
        window.click("Broad");
        window.expect("1 of 10");
        window.choose(BROAD);
        window.expect("Ways this comes about");
        window.expect("2 intents guard against this, itself or through its cases.");
        window.expect("In this codebase: 2 need attention.");
        window.expect("From this codebase's own records.");
        // A case with one intent behind it does not repeat the line.
        assert_eq!(window.count("1 intent guards against it"), 2);
        // The intents themselves are behind one line until asked for.
        assert!(!window.shows(GENERAL));
        window.click("Show 2 intents");
        window.harness.run();
        window.expect(GENERAL);
        // Nothing here is broader than this one, so nothing is said about it.
        assert!(!window.shows("Part of a broader threat"));

        window.press(LEAKS);
        window.expect("Part of a broader threat");
        assert!(!window.shows("Ways this comes about"));
        window.press(BROAD);

        // Adopting what was found held moves one of them.
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.open_claim(BROAD);
        window.expect("In this codebase: 1 needs attention, 1 adopted and held.");
    }

    #[test]
    fn a_threat_that_is_no_case_and_has_none_says_nothing_about_it() {
        let mut window = World::new().window();
        window.open_claim(THREAT);
        window.expect("Intents that depend on this");
        for title in ["Part of a broader threat", "Ways this comes about"] {
            assert!(!window.shows(title), "{title}");
        }
    }
}

mod deciding {
    use super::*;

    #[test]
    fn the_codebase_page_groups_intents_by_how_they_stand() {
        let mut window = World::new().window();
        // The shell names the codebase, and the Overview leads with it.
        window.expect("3 intents need attention in Sample service");
        window.go_to("This codebase");
        for label in [
            "Needs attention",
            "Intent changed",
            "The intent has changed since this was checked. It was held under the earlier intent and has not been checked against the current one.",
            "Held. Checked by cmv on 20 Nov 2026 at revision 1111111.",
            "Held, not recorded",
            "Drifted",
            "Not held. Checked by cmv on 2 Dec 2026 at revision 2222222.",
            "1 core crate depends on an I/O crate.",
            "Held. Reviewed by Stacey Vetzal on 3 Dec 2026 on the next commit after 2222222, not yet committed.",
            "Core crate with an I/O dependency: pricing, in crates/pricing/Cargo.toml:14 (depends on reqwest). And 1 more.",
            "Adopted, not yet checked",
            "Adopted here. Nobody has checked it yet.",
            "Declined or put off",
            "What we expect here: This service has one record type, so the rule has nothing to act on.",
            "Applies to crates/pricing.",
            "Adopted and held",
        ] {
            window.expect(label);
        }
        window.press(RUST);
        for label in [
            "In this codebase",
            "Drifted. It was held here before, and the latest check found it is not.",
            "Decided by Stacey Vetzal on 18 Nov 2026.",
            "How we do it here",
            "Not held. Checked by cmv on 2 Dec 2026 at revision 2222222.",
            "core crate with an I/O dependency",
            "depends on reqwest",
            "Catalogue not yet committed",
            "Weaker evidence: the catalogue had uncommitted changes after abc123, and this check cannot be matched to a commit.",
        ] {
            window.expect(label);
        }
        // The one check on record is the latest, with the places it points at
        // and what it counted.
        for label in [
            "Show 2 findings",
            "What was counted",
            "core crates with an I/O dependency",
        ] {
            assert_eq!(window.count(label), 1, "{label}");
        }
    }

    #[test]
    fn what_a_check_found_held_is_recorded_as_adopted_with_who_decided_and_when() {
        let world = World::new();
        let before = world.records();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.expect("Held here. Not yet recorded as adopted.");
        window.click("Record as adopted");
        window.expect("Adopted and held here.");
        window.expect(&format!("Adopted '{GENERAL}' in this codebase."));
        window.expect(WAITING);
        assert_eq!(world.records(), before);

        window.save("Save 1 change");
        assert!(!window.shows(WAITING));
        window.expect_part("Saved in .intent/codebase.ttl, .intent/intents.ttl.");
        window.expect(&format!(
            "Read from a check that found it held, and confirmed by {AUTHOR} on 1 Dec 2026."
        ));
        assert!(!window.shows("Record as adopted"));

        // Another window reads the same from the files.
        let mut other = world.window();
        other.open_intent(GENERAL);
        other.expect("Adopted and held here.");
        let intents = world.record("intents.ttl");
        assert!(intents.contains("prov:wasAttributedTo agent:test-author"), "{intents}");
        assert!(intents.contains("dcterms:date \"2026-12-01\"^^xsd:date"), "{intents}");
    }

    #[test]
    fn deciding_against_an_intent_asks_why_and_refuses_an_empty_reason() {
        let mut window = World::new().window();
        window.open_intent(GENERAL);
        window.click("Not for this codebase");
        window.click("Record the decision");
        window.expect("That cannot be done");
        assert!(!window.shows(WAITING));
        window.fill(Role::MultilineTextInput, "Why", "We ship no business rules.");
        window.click("Record the decision");
        window.expect("This codebase decided against it.");
        window.expect("We ship no business rules.");
        window.expect(&format!("Decided against '{GENERAL}' in this codebase."));
        // It can be taken up again, and the action to decline is gone.
        window.expect("Adopt here");
        assert!(!window.shows("Not for this codebase"));
    }

    #[test]
    fn an_intent_is_put_off_with_what_would_bring_it_back() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Later");
        window.fill(Role::MultilineTextInput, "Why", "After the move to one service.");
        window.click("Put it off");
        window.save("Save 2 changes");
        window.expect("Put off for later in this codebase.");
        assert!(world.record("intents.ttl").contains("After the move to one service."));
    }

    #[test]
    fn what_a_person_found_is_recorded_with_their_name_and_the_day() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(SPARSE);
        window.expect("Nobody has recorded a check of this here yet.");
        window.click("Record what you found");
        window.click("Does not apply");
        window.fill(Role::MultilineTextInput, "A note", "There is one record type.");
        window.click("Record it");
        window.expect(&format!("Recorded that '{SPARSE}' does not apply here."));
        window.expect(&format!("Does not apply. Reviewed by {AUTHOR} on 1 Dec 2026."));
        window.expect("There is one record type.");

        window.save("Save 1 change");
        let observations = world.record("observations.ttl");
        assert!(observations.contains("o:found o:doesNotApply"), "{observations}");
        assert!(observations.contains("o:note \"There is one record type.\""), "{observations}");
        assert!(world.record("codebase.ttl").contains("rdfs:label \"Test Author\""));
    }

    #[test]
    fn what_a_person_found_takes_the_place_of_the_check_already_recorded() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(RUST);
        let earlier = "Not held. Checked by cmv on 2 Dec 2026 at revision 2222222.";
        window.expect(earlier);
        window.click("Record what you found");
        // The dialog says what the new observation replaces.
        window.expect_part(&format!("It takes the place of what is recorded now: {earlier}"));
        window.click("Record it");
        window.expect(&format!("Recorded that '{RUST}' is held here."));
        assert!(!window.shows(earlier));
        assert!(!window.shows("Show 2 findings"));
        window.expect(&format!("Held. Reviewed by {AUTHOR} on 1 Dec 2026."));
        window.expect("Adopted and held here.");

        window.save("Save 1 change");
        // Nothing of the check it replaced is left. The check of another intent
        // keeps what it counted.
        let observations = world.record("observations.ttl");
        assert_eq!(observations.matches(" a o:Observation ;").count(), 3, "{observations}");
        assert!(!observations.contains("o:Finding"), "{observations}");
        assert!(!observations.contains("measure:sample.craftsperson.rust"), "{observations}");
        assert_eq!(observations.matches(" a o:Measure ;").count(), 2, "{observations}");
    }

    #[test]
    fn an_intent_changed_since_its_check_says_so_until_it_is_checked_again() {
        let mut window = World::new().window();
        window.open_intent(DOCUMENTED);
        window.expect("Intent changed");
        // What was found then is still shown, marked as of the earlier intent.
        window.expect("Held. Checked by cmv on 20 Nov 2026 at revision 1111111.");
        window.expect("Checked before the intent changed");

        window.click("Record what you found");
        window.click("Record it");
        window.save("Save 1 change");
        window.expect("Adopted and held here.");
        assert!(!window.shows("Intent changed"));
        assert!(!window.shows("Checked before the intent changed"));
    }

    #[test]
    fn a_codebase_states_its_own_terms_for_an_intent() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(RUST);
        window.expect("crates/pricing");
        for (action, name, text, confirm, shown) in [
            (
                "Say what we expect here",
                "What it says",
                "Pricing rules change every quarter.",
                "Add it",
                "What we expect here",
            ),
            (
                "Record a cost of our own",
                "The cost",
                "Two crates to release.",
                "Record the cost",
                "What it costs us here",
            ),
            (
                "Say how we do it here",
                "What we do here",
                "Keep the rules in two crates.",
                "Save it",
                "How we do it here",
            ),
        ] {
            window.click(action);
            window.fill(Role::MultilineTextInput, name, text);
            window.click(confirm);
            window.expect(shown);
            window.expect(text);
        }
        // The dialog opens on the paths recorded, one to a line.
        window.click("Say where it applies here");
        assert_eq!(window.value(Role::MultilineTextInput, "Paths"), "crates/pricing");
        window.fill(Role::MultilineTextInput, "Paths", "crates/pricing\ncrates/billing");
        window.click("Save it");
        window.expect("crates/billing");

        window.save("Save 4 changes");
        let intents = world.record("intents.ttl");
        for text in [
            "i:scopePath \"crates/billing\" ,\n        \"crates/pricing\" ;",
            "a k:Expectation ;\n    k:statement \"Pricing rules change every quarter.\" .",
            "a k:Tradeoff ;\n    k:statement \"Two crates to release.\" .",
            "i:strategy \"Keep the rules in two crates.\" ;",
        ] {
            assert!(intents.contains(text), "{text} is not in {intents}");
        }
    }

    #[test]
    fn what_was_just_written_can_be_changed_again_before_it_is_saved() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(RUST);
        for text in ["First wording.", "Second wording."] {
            window.click("Say how we do it here");
            window.fill(Role::MultilineTextInput, "What we do here", text);
            window.click("Save it");
            window.expect(text);
        }
        assert!(!window.shows("First wording."));
        window.save("Save 1 change");
        let intents = world.record("intents.ttl");
        assert!(intents.contains("i:strategy \"Second wording.\""), "{intents}");
        assert!(!intents.contains("First wording."), "{intents}");
    }

    #[test]
    fn the_codebase_is_described_from_its_page() {
        let world = World::new();
        let mut window = world.window();
        window.go_to("This codebase");
        window.click("Change the description");
        assert_eq!(window.value(Role::TextInput, "Name"), "Sample service");
        window.fill(Role::TextInput, "Name", "Rate card");
        window.fill(Role::MultilineTextInput, "What it is", "Works out what a shipment costs.");
        window.click("Use this description");
        window.save("Save 1 change");
        window.expect("Rate card");
        window.expect("Works out what a shipment costs.");
        let codebase = world.record("codebase.ttl");
        assert!(codebase.contains("dcterms:title \"Rate card\""), "{codebase}");
        assert!(codebase.contains("\"Works out what a shipment costs.\""), "{codebase}");
    }

    #[test]
    fn a_codebase_without_records_gets_them_with_the_first_change() {
        let world = World::new();
        std::fs::remove_dir_all(world.codebase().join(".intent")).unwrap();
        let mut window = world.window();
        window.go_to("This codebase");
        window.expect_part("It has no records yet.");
        window.open_intent(GENERAL);
        window.click("Adopt here");
        window.save("Save 1 change");
        window.go_to("This codebase");
        window.expect("Adopted here. Nobody has checked it yet.");
        window.expect("Change the description");
        assert!(world.record("codebase.ttl").contains("dcterms:title \"sample\""));
    }

    #[test]
    fn discarding_drops_the_unsaved_changes_and_writes_nothing() {
        let world = World::new();
        let before = world.records();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.expect(WAITING);
        window.click("Discard");
        assert!(!window.shows(WAITING));
        window.expect("Held here. Not yet recorded as adopted.");
        assert_eq!(world.records(), before);
    }

    #[test]
    fn nothing_can_be_changed_while_changes_are_being_saved() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.click("Review and save");
        window.click("Save 1 change");
        // The worker has not answered. A decision made now would be lost when it
        // does, so none can be made.
        assert!(!window.is_enabled("Later"));
        assert!(!window.is_enabled("Read again"));
        window.wait();
        assert!(window.is_enabled("Later"));
    }
}

mod reading_again {
    use super::*;

    const FIRST: &str = "Save or discard your changes first.";

    #[test]
    fn what_others_changed_on_disk_is_shown_when_it_is_read_again() {
        let world = World::new();
        let (mut window, mut other) = (world.window(), world.window());
        window.open_intent(GENERAL);
        other.open_intent(GENERAL);
        other.click("Record as adopted");
        other.save("Save 1 change");
        world.teach("craftsperson/new", "title = \"Name things well\"\n");

        window.expect("Held here. Not yet recorded as adopted.");
        window.press("Read again");
        window.wait();
        // The page that was open stays open.
        window.expect("Adopted and held here.");
        window.expect("6 of 6");
    }

    #[test]
    fn it_is_not_offered_while_changes_wait_and_the_window_says_why() {
        let mut window = World::new().window();
        assert!(window.is_enabled("Read again"));
        assert!(!window.shows(FIRST));
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        assert!(!window.is_enabled("Read again"));
        window.expect(FIRST);
        window.click("Discard");
        assert!(window.is_enabled("Read again"));
        assert!(!window.shows(FIRST));
    }

    #[test]
    fn records_that_changed_on_disk_are_not_overwritten_and_the_changes_stay() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        let theirs = format!("{}# From another program.\n", world.record("intents.ttl"));
        std::fs::write(world.record_file("intents.ttl"), &theirs).unwrap();
        let before = world.records();

        window.save("Save 1 change");
        window.expect("Your changes were not saved");
        window.expect(
            ".intent/intents.ttl changed on disk since it was read, so nothing was written. Read it again, then make the change again.",
        );
        assert_eq!(world.records(), before);
        window.expect(WAITING);

        window.click("Discard");
        window.press("Read again");
        window.wait();
        window.click("Record as adopted");
        window.save("Save 1 change");
        assert!(!window.shows("Your changes were not saved"));
        window.expect("Adopted and held here.");
    }

    #[test]
    fn a_catalogue_that_cannot_be_read_says_why_and_can_be_tried_again() {
        let world = World::new();
        let (intents, aside) = (world.catalogue().join("intents"), world.path().join("aside"));
        std::fs::rename(&intents, &aside).unwrap();
        let mut window = world.window();
        window.expect("Nothing could be read");
        window.expect("The catalogue has no intents folder, so it is not a catalogue of intents");
        assert!(!window.is_enabled("Intents"));
        std::fs::rename(&aside, &intents).unwrap();
        window.press("Read again");
        window.wait();
        assert!(!window.shows("Nothing could be read"));
        window.expect("What the catalogue holds, and what needs a look.");
    }

    #[test]
    fn what_was_read_stays_on_screen_when_it_cannot_be_read_again() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        std::fs::write(world.record_file("intents.ttl"), "not turtle").unwrap();
        window.press("Read again");
        window.wait();
        window.expect("Nothing could be read");
        window.expect_part("The record .intent/intents.ttl cannot be read:");
        window.expect("Held here. Not yet recorded as adopted.");
        window.expect_part("as read earlier");
    }

    #[test]
    fn saving_shows_what_others_changed_too() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        world.teach("craftsperson/new", "title = \"Name things well\"\n");
        window.save("Save 1 change");
        window.expect("6 of 6");
    }

    #[test]
    fn a_catalogue_that_breaks_before_a_save_does_not_hide_that_it_was_saved() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        std::fs::remove_dir_all(world.catalogue().join("intents")).unwrap();
        window.save("Save 1 change");
        window.expect("Your changes were saved, and then nothing could be read");
        assert!(world.record("intents.ttl").contains("agent:test-author"));
    }
}

/// The changes to the catalogue, which the app does not offer yet.
mod catalogue_edits {
    use super::*;
    use alloy_desktop::CatalogueEdits;

    /// What offers to change an intent, on the page of one.
    const OF_AN_INTENT: [&str; 12] = [
        "New intent",
        "Edit",
        "Change",
        "Stop accepting",
        "Remove",
        "Choose what it specializes",
        "Add a reason",
        "Use an existing reason",
        "Record a cost",
        "Accept an existing cost",
        "Add evidence",
        "Mark as related",
    ];
    /// What offers to change a claim, on the page of a threat with a twin.
    const OF_A_CLAIM: [&str; 10] = [
        "New claim",
        "Edit",
        "Any kind",
        "Mark as the same",
        "Merge into this one",
        "Merge into...",
        "Add a broader threat",
        "Add a case",
        "Add support",
        "This is contested",
    ];

    fn twins() -> World {
        let world = World::new();
        world.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
        world
    }

    fn missing(window: &Window, labels: &[&str]) -> Vec<String> {
        labels
            .iter()
            .filter(|label| !window.shows(label))
            .map(|label| (*label).to_owned())
            .collect()
    }

    #[test]
    fn the_app_as_shipped_offers_none_of_them() {
        // The same pages with the edits offered show every one, so the names
        // here are the names on screen.
        let world = twins();
        let mut offering = world.window_offering_edits();
        let mut shipped = Window::open(
            alloy_desktop::opener(world.places(), true),
            alloy_desktop::CATALOGUE_EDITS,
        );
        for window in [&mut offering, &mut shipped] {
            window.open_intent(GENERAL);
        }
        assert_eq!(missing(&offering, &OF_AN_INTENT), Vec::<String>::new());
        assert_eq!(missing(&shipped, &OF_AN_INTENT), OF_AN_INTENT);
        offering.expect("Replace this intent");
        assert!(!shipped.shows("Replace this intent"));
        for window in [&mut offering, &mut shipped] {
            window.open_intent(SPARSE);
        }
        for label in ["Add one", "Set the status"] {
            offering.expect(label);
            assert!(!shipped.shows(label), "{label}");
        }

        for window in [&mut offering, &mut shipped] {
            window.open_claim(THREAT);
        }
        assert_eq!(missing(&offering, &OF_A_CLAIM[..2]), Vec::<String>::new());
        assert_eq!(missing(&offering, &OF_A_CLAIM[3..]), Vec::<String>::new());
        for label in OF_A_CLAIM.iter().filter(|label| **label != "Any kind") {
            assert!(!shipped.shows(label), "{label}");
        }
    }

    #[test]
    fn the_page_of_a_claim_as_shipped_offers_no_change_to_it() {
        let world = World::new();
        world.gather_threats();
        let open = || alloy_desktop::opener(world.places(), false);
        let mut offering = Window::open(open(), CatalogueEdits::Offered);
        let mut shipped = Window::open(open(), alloy_desktop::CATALOGUE_EDITS);
        // A broad threat, one of its cases, and a claim that is no threat.
        shipped.open_claim(common::BROAD_THREAT);
        shipped.expect("Supported by");
        shipped.expect("Two teams said so.");
        for (claim, offers) in [
            (common::BROAD_THREAT, vec!["Remove", "Add a case", "Add support", "Threat"]),
            (
                THREAT,
                vec![
                    "Remove",
                    "Add a broader threat",
                    "This is contested",
                    "Threat",
                ],
            ),
            (
                "Trait boundaries add indirection.",
                vec!["Merge into...", "Add support", "Cost"],
            ),
        ] {
            offering.open_claim(claim);
            shipped.open_claim(claim);
            for offer in offers {
                assert!(offering.texts().iter().any(|text| text == offer), "{claim}: {offer}");
                assert!(!shipped.texts().iter().any(|text| text == offer), "{claim}: {offer}");
            }
            // With nothing recorded there is no section to show.
            offering.expect("Contested by");
            assert!(!shipped.shows("Contested by"), "{claim}");
            assert!(!shipped.texts().iter().any(|text| text.contains("To change it")));
        }
    }

    #[test]
    fn a_reason_is_added_by_linking_a_claim_that_already_exists() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.click("Use an existing reason");
        window.fill(Role::TextInput, "Search what claims say", "tangled");
        window.choose(THREAT);
        // The page shows the reason at once, and the bar says what is waiting.
        window.expect(THREAT);
        window.expect("Shared with 1 other intent");
        window.expect(WAITING);
        window.expect(&format!("Linked '{SPARSE}' to the reason '{THREAT}'"));
        window.click("Remove");
        assert!(!window.shows(WAITING));
    }

    #[test]
    fn a_new_reason_that_is_recorded_already_is_offered_instead() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.click("Add a reason");
        window.click("Add the reason");
        window.expect("That cannot be done");
        window.expect("The text of a claim cannot be empty.");
        window.fill(Role::MultilineTextInput, "The reason", "tangled logic");
        window.expect("Already recorded. Use one of these instead?");
        window.press(THREAT);
        window.expect(&format!("Linked '{SPARSE}' to the reason '{THREAT}'"));
    }

    #[test]
    fn a_cost_is_recorded_and_another_is_accepted() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.click("Record a cost");
        window.fill(Role::MultilineTextInput, "The cost", "Every gateway needs a fake.");
        window.click("Record the cost");
        window.expect("Every gateway needs a fake.");
        window.click("Accept an existing cost");
        window.choose("Data must be passed in and out of the core explicitly., ");
        assert_eq!(window.count("Stop accepting"), 2);
    }

    #[test]
    fn evidence_is_added_and_changed() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.click("Add evidence");
        window.fill(Role::MultilineTextInput, "What must be shown", "A test fails.");
        window.click("Add the evidence");
        window.expect("A test fails.");
        window.expect("Required");
        window.click("Edit");
        window.click("Required. Without it the intent is not held.");
        window.click("Change the evidence");
        window.expect("Optional");
    }

    #[test]
    fn two_identical_claims_are_merged_from_the_page_of_one() {
        let mut window = twins().window_offering_edits();
        window.open_claim(THREAT);
        window.click("Merge into this one");
        window.expect(&format!("Merged an identical claim into '{THREAT}'"));
        window.expect("No other claim says the same thing.");
        window.expect("8 of 8");
        window.expect("Again");
        window.expect(GENERAL);
    }

    #[test]
    fn merging_says_what_it_means_for_checks_made_before_it() {
        for (field, meaning) in [
            (
                "threat",
                "A codebase that checked an intent under the old wording stays checked.",
            ),
            ("expectation", "codebases that checked them have to check again."),
        ] {
            let world = World::new();
            world.teach(
                "craftsperson/again",
                &format!("title = \"Again\"\n{field} = \"{THREAT}\"\n"),
            );
            let mut window = world.window_offering_edits();
            window.go_to("Knowledge");
            window.choose(&format!("{THREAT}, Threat"));
            use egui_kittest::kittest::Queryable;
            window.harness.get_by_label("Merge into this one").scroll_to_me();
            window.harness.run();
            window.harness.get_by_label("Merge into this one").hover();
            // The hint comes after a short rest of the pointer.
            window.harness.run_steps(120);
            window.expect_part(meaning);
        }
    }

    #[test]
    fn a_threat_is_marked_as_a_case_of_a_broader_one_and_unmarked() {
        const BROAD: &str = "Async and I/O types leak into domain functions.";
        let mut window = World::new().window_offering_edits();
        window.open_claim(THREAT);
        window.expect("Not marked as a case of a broader threat.");
        window.click("Add a broader threat");
        window.expect("Pick the threat that this one is a way to bring about.");
        window.choose(&format!("{BROAD}, Threat"));
        window.expect(&format!("Marked '{THREAT}' as a case of '{BROAD}'"));
        window.press(BROAD);
        window.expect("2 intents guard against this, itself or through its cases.");
        window.expect("1 intent guards against it");
        window.click("Remove");
        window.expect("No other threat is marked as a case of this one.");
        assert!(!window.shows(WAITING));
    }

    #[test]
    fn a_claim_is_contested_with_a_note_and_its_intents_say_so() {
        let mut window = World::new().window_offering_edits();
        window.open_claim(THREAT);
        window.click("This is contested");
        window.fill(Role::MultilineTextInput, "A note about the source", "Fast fakes are cheap.");
        window.click("Record the contest");
        window.expect("Fast fakes are cheap.");
        window.open_intent(GENERAL);
        window.expect("Rests on a contested reason");
    }

    #[test]
    fn text_is_edited_in_place_and_marked_until_it_is_saved() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.expect("No strategy recorded yet.");
        use egui_kittest::kittest::Queryable;
        window.harness.get_all_by_label("Add one").next().unwrap().click();
        window.harness.run();
        // What is being typed would be lost too.
        assert!(!window.is_enabled("Read again"));
        window.fill(Role::MultilineTextInput, "What we do", "Write one field at a time.");
        window.click("Done");
        window.expect("Write one field at a time.");
        window.expect("Not saved yet");
        window.expect(&format!("Set the strategy of '{SPARSE}'."));
    }

    #[test]
    fn a_new_intent_opens_its_page_and_goes_when_it_is_discarded() {
        let mut window = World::new().window_offering_edits();
        window.go_to("Intents");
        window.click("New intent");
        window.fill(Role::TextInput, "Title", "Keep modules small");
        window.click("Create the intent");
        window.expect("Nothing says what this gives us yet.");
        window.expect("No status or confidence recorded yet.");
        window.expect("Added in this window. Not saved yet.");
        window.expect("Created the intent 'Keep modules small'.");
        window.click("Discard");
        window.expect("Choose an intent");
    }

    #[test]
    fn a_new_claim_opens_its_page() {
        let mut window = World::new().window_offering_edits();
        window.go_to("Knowledge");
        window.click("New claim");
        window.fill(Role::MultilineTextInput, "What it says", "Small modules are easy to review.");
        window.click("Create the claim");
        window.expect("9 of 9");
        window.expect("No intent rests on this.");
    }

    #[test]
    fn the_status_and_the_relations_of_an_intent_are_set_from_its_page() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.click("Set the status");
        window.click("Record a confidence");
        window.click("Save");
        window.expect("Confidence: 50%");
        for (action, relation) in [
            ("Choose what it specializes", "Specializes"),
            ("Mark as related", "Related to"),
            ("Replace this intent", "Replaced by"),
        ] {
            window.click(action);
            window.choose(&format!("{DOCUMENTED}, general"));
            window.expect(relation);
        }
        window.expect("This intent has been replaced");
    }
}

mod words {
    use super::*;
    use alloy_graph::vocab;

    /// True when the text holds a prefixed name such as `i:restsOn`.
    fn has_prefixed_name(text: &str) -> bool {
        vocab::PREFIXES.iter().any(|(prefix, _)| {
            let marker = format!("{prefix}:");
            text.match_indices(&marker).any(|(at, _)| {
                let before = text[..at].chars().next_back();
                let after = text[at + marker.len()..].chars().next();
                before.is_none_or(|c| !c.is_alphanumeric())
                    && after.is_some_and(char::is_alphanumeric)
            })
        })
    }

    /// What is wrong with the words of a text: an address, a prefixed name, a
    /// word for how things are stored, or the old name of the catalogue.
    fn fault(text: &str) -> Option<String> {
        let lower = text.to_lowercase();
        // A note may say "HTTP". An address has a scheme.
        if lower.contains("://") {
            return Some("an address".into());
        }
        if has_prefixed_name(text) {
            return Some("a prefixed name".into());
        }
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let line = format!(" {} ", words.join(" "));
        [
            "triple",
            "statement",
            "graph",
            "change set",
            "datatype",
            "iri",
            "atlas",
            "journal",
            "predicate",
            "sparql",
            "turtle",
        ]
        .into_iter()
        .find(|word| line.contains(&format!(" {word} ")) || line.contains(&format!(" {word}s ")))
        .map(|word| format!("the word '{word}'"))
    }

    #[track_caller]
    fn assert_plain(seen: &[String]) {
        for text in seen {
            assert_eq!(fault(text), None, "{text}");
        }
    }

    #[test]
    fn the_check_of_words_knows_a_fault_from_ordinary_words() {
        for (text, wrong) in [
            ("see i:restsOn", "a prefixed name"),
            ("intent:craftsperson.rust.x", "a prefixed name"),
            ("(finding:a.1)", "a prefixed name"),
            ("https://example.com", "an address"),
            ("Two Statements about it", "the word 'statement'"),
            ("What the atlas holds", "the word 'atlas'"),
        ] {
            assert_eq!(fault(text).as_deref(), Some(wrong), "{text}");
        }
        for text in [
            "core crate: pricing, in crates/pricing/Cargo.toml:14",
            "She said: yes",
            "Note: fine",
            "A paragraph about it",
        ] {
            assert_eq!(fault(text), None, "{text}");
        }
    }

    /// Look at every page of the window, and at each dialog that a page opens.
    fn everything(window: &mut Window, dialogs: &[&str]) -> Vec<String> {
        let mut seen = vec![];
        for page in ["Overview", "This codebase"] {
            if page == "Overview" || window.shows(page) {
                window.go_to(page);
                seen.extend(window.texts());
            }
        }
        for title in [
            GENERAL,
            RUST,
            SPARSE,
            DOCUMENTED,
            "A record with an unmapped relation",
        ] {
            window.open_intent(title);
            seen.extend(window.texts());
            for dialog in dialogs
                .iter()
                .filter(|dialog| window.shows(dialog))
                .copied()
                .collect::<Vec<_>>()
            {
                window.click(dialog);
                assert!(window.shows("Cancel"), "'{dialog}' opens a dialog");
                seen.extend(window.texts());
                window.click("Cancel");
            }
        }
        let claims: Vec<String> = {
            window.go_to("Knowledge");
            window.texts().into_iter().filter(|text| text.contains(" · used by ")).collect()
        };
        assert!(claims.len() > 7, "{claims:?}");
        for claim in claims {
            window.go_to("Knowledge");
            window.choose(&claim);
            seen.extend(window.texts());
            for dialog in dialogs
                .iter()
                .filter(|dialog| window.shows(dialog))
                .copied()
                .collect::<Vec<_>>()
            {
                window.click(dialog);
                assert!(window.shows("Cancel"), "'{dialog}' opens a dialog");
                seen.extend(window.texts());
                window.click("Cancel");
            }
        }
        seen
    }

    #[test]
    fn no_page_and_no_dialog_shows_how_things_are_stored() {
        let mut window = World::new().window();
        // An unsaved decision, so the bar and its sentence are on show too.
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        let mut seen = everything(
            &mut window,
            &[
                "Record what you found",
                "Not for this codebase",
                "Later",
                "Say how we do it here",
                "Say what we expect here",
                "Say where it applies here",
                "Record a cost of our own",
            ],
        );
        window.click("Review and save");
        seen.extend(window.texts());
        window.click("Keep editing");
        window.go_to("This codebase");
        window.click("Change the description");
        seen.extend(window.texts());
        window.click("Cancel");
        window.save("Save 1 change");
        seen.extend(window.texts());
        assert!(seen.len() > 1000, "the pages should expose their text, not {}", seen.len());
        assert!(seen.iter().any(|text| text == "crates/pricing/Cargo.toml:14"));
        assert_plain(&seen);
    }

    #[test]
    fn neither_do_the_pages_that_offer_to_change_the_catalogue() {
        let mut window = World::new().window_offering_edits();
        window.open_intent(SPARSE);
        window.click("Record a cost");
        window.fill(Role::MultilineTextInput, "The cost", "Every gateway needs a fake.");
        window.click("Record the cost");
        let seen = everything(
            &mut window,
            &[
                "New intent",
                "New claim",
                "Set the status",
                "Choose what it specializes",
                "Add a reason",
                "Use an existing reason",
                "Record a cost",
                "Accept an existing cost",
                "Add evidence",
                "Mark as related",
                "Replace this intent",
                "Merge into...",
                "Add a broader threat",
                "Add a case",
                "Add support",
                "This is contested",
            ],
        );
        assert!(seen.len() > 1000, "the pages should expose their text, not {}", seen.len());
        assert_plain(&seen);
    }
}
