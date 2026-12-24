//! The window, used as a person uses it. What it did is looked for on screen and
//! in the files of the catalogue and the codebase, which are in memory. `program.rs` does
//! some of it on a disk.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use common::{AUTHOR, Window, World};
use eframe::egui::accesskit::Role;

const GENERAL: &str = "Isolate the functional core";
const RUST: &str = "Isolate the functional core in Rust";
const SPARSE: &str = "A record with one field";
const DOCUMENTED: &str = "Document public items";
const THREAT: &str = "Logic tangled with effects is slow and fragile to test.";
const WAITING: &str = "1 unsaved change. Nothing is written until you save.";

/// Change the title on the page of an intent.
fn retitle(window: &mut Window, title: &str) {
    use egui_kittest::kittest::Queryable;
    window.harness.get_all_by_label("Edit").next().unwrap().scroll_to_me();
    window.settle();
    window.harness.get_all_by_label("Edit").next().unwrap().click();
    window.settle();
    window.fill(Role::MultilineTextInput, "Title", title);
    window.click("Done");
    window.wait();
}

mod reading {
    use super::*;

    #[test]
    fn the_overview_counts_what_the_catalogue_holds_and_leads_to_what_needs_a_look() {
        let mut window = World::new().window_on_the_catalogue();
        window.expect("What the catalogue holds, and what needs a look.");
        window.expect("5 intents, 8 claims, 1 part of the catalogue left out");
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

    const PART: &str = "A part was looked at through others";

    #[test]
    fn a_general_intent_names_the_ones_through_which_a_part_was_looked_at() {
        let world = World::new();
        world.write_in_rust();
        let mut window = world.window();
        window.open_intent(GENERAL);
        for label in [
            PART,
            "These intents cover only a part of this one. How they stand does not show that it is held.",
            // Only the intent for Rust drifted.
            "Drifted",
        ] {
            window.expect(label);
        }
        // How the intent itself stands is what it was.
        window.expect("Held here. Not yet recorded as adopted.");
        window.press(RUST);
        window.expect("Trait boundaries add indirection.");
        assert!(!window.shows(PART));
    }

    #[test]
    fn it_is_said_when_nobody_knows_what_the_codebase_is_written_in() {
        let mut window = World::new().window();
        window.open_intent(GENERAL);
        window.expect_part("Whether a part of this was looked at is not known. ");
        assert!(!window.shows(PART));
        window.open_intent(SPARSE);
        assert!(!window.texts().iter().any(|text| text.starts_with("Whether a part of this")));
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
    fn a_filter_on_an_ecosystem_includes_the_ones_inside_it() {
        let world = World::new();
        world.teach("craftsperson/elixir/supervise", "title = \"Supervise\"\n");
        world.teach("craftsperson/elixir/phoenix/streams", "title = \"Use streams\"\n");
        let mut window = world.window_on_the_catalogue();
        window.go_to("Intents");
        window.expect("7 of 7");
        window.click("Ecosystem");
        window.click("elixir");
        window.expect("2 of 7");
        window.click("Ecosystem");
        window.click("elixir / phoenix");
        window.expect("1 of 7");
        window.expect_part("Use streams, ");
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
        let mut window = world.window_before_reading();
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
        world.commit_catalogue();
        let mut window = world.window();
        assert!(!window.shows(SAID));
        world.teach("craftsperson/new", "title = \"Name things well\"\n");
        window.press("Read again");
        window.wait();
        window.expect(SAID);
        window.open_intent("Name things well");
    }
}

/// What the first page finds in the catalogue and the codebase, and where it leads.
mod overview {
    use super::*;
    use eframe::egui::accesskit::Toggled;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// The texts of the page from top to bottom, each once. The lines that a text in view
    /// is drawn on are left out.
    fn read_down(window: &Window) -> Vec<String> {
        window
            .harness
            .root()
            .children_recursive()
            .map(|node| node.accesskit_node())
            .filter(|node| node.role() != Role::TextRun)
            .filter_map(|node| node.label().or_else(|| node.value()))
            .collect()
    }

    /// What the page says after one text and before another.
    #[track_caller]
    fn between(window: &Window, from: &str, to: &str) -> Vec<String> {
        window.expect(from);
        window.expect(to);
        let texts = read_down(window).into_iter().skip_while(|text| text != from).skip(1);
        texts.take_while(|text| text != to).collect()
    }

    /// The small world, and seven of everything that the page looks for, which is more
    /// than it lists.
    fn crowded() -> World {
        let world = World::new();
        let mut records = String::from(
            "@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix o: <https://vetzal.com/ns/observation#> .
@prefix claim: <https://vetzal.com/id/claim/> .
@prefix codebase: <https://vetzal.com/id/codebase/> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
",
        );
        for n in 1..=7 {
            world.teach(&format!("craftsperson/plain-{n}"), &format!("title = \"Plain {n}\"\n"));
            let used = format!("threat = {{ claim = \"shared/used-{n}\" }}\n");
            world.teach(&format!("craftsperson/old-{n}"), &format!("title = \"Old {n}\"\n{used}"));
            world.teach(
                &format!("craftsperson/new-{n}"),
                &format!(
                    "title = \"New {n}\"\n{used}expectation = \"Alike {n}.\"
relations = [{{ type = \"supersedes\", target = \"craftsperson/old-{n}\" }}]\n"
                ),
            );
            world.teach(
                &format!("craftsperson/child-{n}"),
                &format!(
                    "title = \"Child {n}\"\nexpectation = \"alike {n}\"
relations = [{{ type = \"specializes\", target = \"craftsperson/old-{n}\" }}]\n"
                ),
            );
            for name in ["used", "unused"] {
                world.put(
                    world.claim_file(&format!("shared/{name}-{n}")),
                    format!("kind = \"threat\"\ntext = \"Claim {n} is {name}.\"\n"),
                );
            }
            records.push_str(&format!(
                "claim:craftsperson.child-{n}.expectation k:contestedBy \"Not seen.\" .
observation:child-{n} a o:Observation ; o:of intent:craftsperson.child-{n} ;
  o:inCodebase codebase:sample ; o:found o:notBorneOut ;
  o:observedAt \"2026-11-20T09:00:00Z\"^^xsd:dateTime .
"
            ));
        }
        world.put(world.record_file("crowd.ttl"), records);
        world
    }

    /// Follow one of the links with this text, counted from the top of the page.
    fn follow(window: &mut Window, label: &str, index: usize) {
        window.harness.get_all_by_label(label).nth(index).unwrap().scroll_to_me();
        window.settle();
        window.harness.get_all_by_label(label).nth(index).unwrap().click();
        window.settle();
    }

    /// Which of these filters of a list are on.
    fn filters_on<'a>(window: &Window, filters: &[&'a str]) -> Vec<&'a str> {
        let on = |filter: &&str| {
            let chip = window.harness.get_by_role_and_label(Role::Button, filter);
            chip.accesskit_node().toggled() == Some(Toggled::True)
        };
        filters.iter().copied().filter(on).collect()
    }

    #[test]
    fn what_is_in_order_is_named_and_nothing_is_flagged() {
        let world = World::new();
        world.take_out(world.codebase().join(".intent"));
        world.take_out(world.intent_file("craftsperson/rust/sparse"));
        world.take_out(world.intent_file("craftsperson/odd-relation"));
        let window = world.window();
        assert!(!window.shows("Check"));
        let texts = read_down(&window).into_iter();
        let said: Vec<String> =
            texts.skip_while(|text| text != "Nothing to do here").skip(1).take(6).collect();
        assert_eq!(
            said,
            [
                "Nothing in this codebase needs attention.",
                "Every intent has a recorded reason.",
                "No intent rests on a contested claim.",
                "No intent specializes a replaced intent.",
                "No claim is unused.",
                "No two claims say the same thing.",
            ]
        );
    }

    #[test]
    fn a_check_made_with_older_check_code_is_said_after_how_the_intent_stands() {
        let world = World::new();
        world.commit_catalogue();
        world.take_out(world.record_file("intents.ttl"));
        world.put(
            world.record_file("observations.ttl"),
            "@prefix o: <https://vetzal.com/ns/observation#> .
@prefix codebase: <https://vetzal.com/id/codebase/> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
observation:a a o:Observation ; o:of intent:craftsperson.isolate-functional-core ;
  o:inCodebase codebase:sample ; o:found o:borneOut ; o:atAtlasRevision \"older999\" ;
  o:observedAt \"2026-11-20T09:00:00Z\"^^xsd:dateTime .
",
        );
        let mut window = world.window();
        assert_eq!(
            between(
                &window,
                "1 intent needs attention in Sample service",
                "2 intents have no recorded reasons"
            ),
            [
                "Check",
                "Checked before the intent changed, not held, drifted, not settled by the latest check, held but not recorded as adopted, or checked with older check code.",
                GENERAL,
                "Held here. Not yet recorded as adopted. Checked with older check code.",
            ]
        );
        window.click(GENERAL);
        window.expect("In this codebase");
    }

    #[test]
    fn an_intent_on_a_contested_claim_is_named_with_the_claim() {
        let world = World::new();
        world.put(
            world.record_file("doubt.ttl"),
            "@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix claim: <https://vetzal.com/id/claim/> .
claim:craftsperson.isolate-functional-core.threat k:contestedBy \"It was fast here.\" .
",
        );
        let mut window = world.window();
        assert_eq!(
            between(&window, "1 intent rests on a contested claim", "Nothing to do here"),
            [
                "Check",
                "Something gives a reason to doubt a claim these depend on.",
                GENERAL,
                &format!("rests on '{THREAT}'"),
            ]
        );
        assert!(!window.shows("No intent rests on a contested claim."));
        window.click(GENERAL);
        window.expect("Contested reason");
    }

    #[test]
    fn a_replaced_intent_is_named_with_what_still_specializes_it() {
        let world = World::new();
        world.teach(
            "craftsperson/new",
            "title = \"Keep the core pure\"\nthreat = \"Rules hide in handlers.\"
relations = [{ type = \"supersedes\", target = \"craftsperson/isolate-functional-core\" }]\n",
        );
        let mut window = world.window_on_the_catalogue();
        assert_eq!(
            between(&window, "1 replaced intent is still specialized", "Nothing to do here"),
            [
                "Check",
                "What specializes them was not moved to the replacement. Consider moving it.",
                GENERAL,
                &format!("is still specialized by '{RUST}'"),
            ]
        );
        window.click(GENERAL);
        window.expect("This intent has been replaced");
    }

    #[test]
    fn claims_are_flagged_when_unused_or_alike_and_named_when_shared() {
        let world = World::new();
        world.teach_claims();
        world.put(
            world.claim_file("comprehension/names"),
            "kind = \"threat\"\ntext = \"A name says something else.\"\n",
        );
        let shared = "threat = { claim = \"comprehension/purpose\" }";
        let alike = "expectation = \"more people will call this code than wrote it\"";
        for name in ["one", "two"] {
            world.teach(
                &format!("craftsperson/{name}"),
                &format!("title = \"Rule {name}\"\n{shared}\n"),
            );
        }
        world.teach("craftsperson/three", &format!("title = \"Rule three\"\n{alike}\n"));
        let mut window = world.window_on_the_catalogue();
        let purpose = "A reader cannot tell what the code is for.";
        assert_eq!(
            between(&window, "1 claim is not used by any intent", "Nothing to do here"),
            [
                "No intent rests on them or accepts them.",
                "A name says something else.",
                "1 group of claims says the same thing more than once",
                "Each may be one idea recorded several times.",
                "More people will call this code than wrote it.",
                "2 claims, almost the same words",
                "1 claim is shared by several intents",
                "Nothing is wrong. Weakening one of these affects every intent that uses it.",
                purpose,
                "used by 2 intents",
            ]
        );
        window.click(purpose);
        window.expect("Intents that depend on this");
        window.expect("Rule one");
    }

    #[test]
    fn a_long_check_lists_the_first_few_and_the_checks_keep_their_order() {
        let window = crowded().window();
        let headings = [
            "10 intents need attention in Sample service",
            "9 intents have no recorded reasons",
            "7 intents rest on a contested claim",
            "7 replaced intents are still specialized",
            "7 claims are not used by any intent",
            "7 groups of claims say the same thing more than once",
            "7 claims are shared by several intents",
        ];
        let texts = read_down(&window);
        let found: Vec<&str> = texts
            .iter()
            .map(String::as_str)
            .filter(|text| headings.contains(text) || text.starts_with("Show them all"))
            .collect();
        let expected: Vec<&str> = headings
            .into_iter()
            .zip([
                "Show them all in This codebase",
                "Show them all in Intents",
                "Show them all in Intents",
                "Show them all in Intents",
                "Show them all in Knowledge",
                "Show them all in Knowledge",
                "Show them all in Knowledge",
            ])
            .flat_map(|(heading, link)| [heading, link])
            .collect();
        assert_eq!(found, expected);
        assert_eq!(texts.iter().filter(|text| text.starts_with("rests on '")).count(), 6);
        assert!(!window.shows("Nothing to do here"));
    }

    #[test]
    fn the_rest_of_each_check_is_one_click_away() {
        const INTENTS: [&str; 3] = ["No reasons", "Contested reason", "Replaced"];
        const CLAIMS: [&str; 3] = ["Unused", "Has identical twins", "Shared"];
        let world = crowded();
        for (index, filter) in INTENTS.into_iter().enumerate() {
            let mut window = world.window();
            follow(&mut window, "Show them all in Intents", index);
            window.expect("Choose an intent");
            assert_eq!(filters_on(&window, &INTENTS), [filter]);
        }
        for (index, filter) in CLAIMS.into_iter().enumerate() {
            let mut window = world.window();
            follow(&mut window, "Show them all in Knowledge", index);
            assert_eq!(filters_on(&window, &CLAIMS), [filter]);
        }
        let mut window = world.window();
        window.click("Show them all in This codebase");
        window.expect("Declined, put off or retired");
    }
}

/// Which folders the window says that it reads.
mod folders {
    use super::*;
    use alloy_workbench::{Places, computer::Computer};
    use eframe::egui;
    use egui_kittest::kittest::Queryable;
    use std::path::Path;

    const NONE: &str = "No codebase is open";

    /// Nobody has a home folder on the computer of these tests, so folders are shown in
    /// full.
    fn intents_from(folder: &Path) -> String {
        format!("Intents from {}", folder.display())
    }

    fn codebase(folder: &Path) -> String {
        format!("Codebase {}", folder.display())
    }

    #[test]
    fn the_catalogue_alone_names_its_folder_and_says_that_no_codebase_is_open() {
        let world = World::new();
        let mut window = world.window_on_the_catalogue();
        for page in ["Overview", "Intents", "Knowledge"] {
            window.go_to(page);
            window.expect(&intents_from(&world.catalogue()));
            window.expect(NONE);
        }
    }

    #[test]
    fn with_a_codebase_both_folders_are_named() {
        let world = World::new();
        let window = world.window();
        window.expect(&intents_from(&world.catalogue()));
        window.expect(&codebase(&world.codebase()));
        assert!(!window.shows(NONE));
    }

    #[test]
    fn the_folders_that_could_not_be_read_are_named() {
        let world = World::new();
        world.take_out(world.catalogue().join("intents"));
        let window = world.window();
        window.expect("Nothing could be read");
        window.expect(&intents_from(&world.catalogue()));
        window.expect(&codebase(&world.codebase()));
    }

    #[test]
    fn folders_that_are_not_there_are_named_too() {
        let world = World::new();
        let (no_catalogue, no_codebase) = (world.path().join("typo"), world.path().join("gone"));
        let places = Places {
            repo: Some(no_codebase.clone()),
            catalogue: Some(no_catalogue.clone()),
        };
        let window = world.open(places, false);
        window.expect("Nothing could be read");
        window.expect(&format!("Intents from {}", no_catalogue.display()));
        window.expect(&format!("Codebase {}", no_codebase.display()));
    }

    #[test]
    fn a_save_after_which_nothing_can_be_read_still_names_the_folders() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        world.take_out(world.catalogue().join("intents"));
        window.save("Save 1 change");
        window.expect("Your changes were saved, and then nothing could be read");
        window.expect(&intents_from(&world.catalogue()));
        window.expect(&codebase(&world.codebase()));
    }

    /// Changes are saved to the folder that was read, so that is the one to name.
    #[test]
    fn a_link_is_followed_and_one_that_leads_elsewhere_later_is_told_apart() {
        let world = World::new();
        let (link, empty) = (world.path().join("current"), world.path().join("empty"));
        world.computer.files.put_link(&link, world.catalogue());
        world.computer.files.put_folder(&empty);
        let places = Places {
            repo: None,
            catalogue: Some(link.clone()),
        };
        let mut window = world.open(places, true);
        window.expect(&intents_from(&world.catalogue()));

        world.computer.files.put_link(&link, &empty);
        window.press("Read again");
        window.wait();
        window.expect("Nothing could be read");
        window.expect(&intents_from(&world.catalogue()));
        window.expect_part(&format!("This was tried: {}. {NONE}.", intents_from(&empty)));
    }

    #[test]
    fn long_paths_leave_room_for_the_rest_in_the_smallest_window() {
        const SAID: &str =
            "The catalogue has changes that are not committed. They are shown here too.";
        let world = World::at_long_paths();
        let folders = [
            intents_from(&world.catalogue()),
            codebase(&world.codebase()),
        ];
        let size = egui::vec2(900.0, 560.0);
        let mut window = Window::build(
            world.opener(world.places(), false),
            world.computer.clock(),
            size,
            |builder| builder,
        );
        window.wait();
        let [catalogue, codebase, counts, note] = [
            &folders[0],
            &folders[1],
            "5 intents, 9 claims, 1 part of the catalogue left out",
            SAID,
        ]
        .map(|label| window.harness.get_by_label(label).rect());
        for rect in [catalogue, codebase, counts, note] {
            assert!(
                egui::Rect::from_min_size(egui::Pos2::ZERO, size).contains_rect(rect),
                "{rect}"
            );
        }
        assert!(catalogue.right() < codebase.left(), "{catalogue} {codebase}");
        for above in [counts, note] {
            assert!(above.bottom() <= catalogue.top(), "{above} {catalogue}");
        }
        // Each still has room for its last folders.
        assert!(catalogue.width() > 300.0 && codebase.width() > 300.0, "{catalogue} {codebase}");

        // The whole path is on hover.
        let whole = folders[0].trim_start_matches("Intents from ");
        assert!(!window.shows(whole));
        window.harness.hover_at(catalogue.center());
        window.harness.run_steps(60);
        window.expect(whole);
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
        window.settle();
        window.expect(GENERAL);
        // A record of the codebase holds this one, so nothing in the catalogue
        // can be a case of it.
        assert!(!window.shows("Add a case"));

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
    fn a_link_that_the_codebase_recorded_is_taken_out_of_its_records() {
        let world = world();
        let mut window = world.window();
        window.open_claim(LEAKS);
        window.click("Remove");
        window.expect("Nothing says that this is a case of a broader threat.");
        window.save("Save 1 change");
        let records = world.record("threats.ttl");
        assert_eq!(records.matches("k:caseOf").count(), 1, "{records}");
        window.open_claim(BROAD);
        window.expect("1 intent guards against this, itself or through a case.");
    }

    #[test]
    fn only_a_threat_can_be_part_of_a_broader_one_and_only_a_shared_one_has_cases() {
        let mut window = World::new().window();
        window.open_claim(THREAT);
        window.expect("Nothing says that this is a case of a broader threat.");
        assert!(!window.shows("Ways this comes about"));
        window.open_claim("Trait boundaries add indirection.");
        window.expect("Intents that accept this cost");
        for title in ["Part of a broader threat", "Ways this comes about"] {
            assert!(!window.shows(title), "{title}");
        }
    }
}

/// Claims that have a file of their own in the catalogue.
mod shared_claims {
    use super::*;
    use eframe::egui::accesskit::Role::{MultilineTextInput, TextInput};

    const PURPOSE: &str = "A reader cannot tell what the code is for.";
    const BROAD: &str = "Code that is hard to understand is hard to change.";
    const LEAKS: &str = "Async and I/O types leak into domain functions.";
    const GENERAL_FILE: &str = "craftsperson/isolate-functional-core";
    const RUST_FILE: &str = "craftsperson/rust/isolate-functional-core";
    const AGAIN_FILE: &str = "craftsperson/again";

    /// The catalogue with two threats that stand on their own, one a case of the
    /// other, and an intent that says the same as the general one.
    fn world() -> World {
        let world = World::new();
        world.teach(AGAIN_FILE, &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
        world.teach_claims();
        world
    }

    const HELD: &str = "Held here. Not yet recorded as adopted.";

    /// Check the general intent as it is now, and save that. The check in the
    /// fixture does not say which words it was made on.
    fn check(window: &mut Window) {
        window.open_intent(GENERAL);
        window.click("Record what you found");
        window.click("Held");
        window.click("Record it");
        window.save("Save 1 change");
        window.expect(HELD);
    }

    #[test]
    fn a_threat_becomes_a_case_of_a_broader_one_and_stops_being_one() {
        let world = world();
        let before = world.intent(GENERAL_FILE);
        let mut window = world.window_on_the_catalogue();
        window.open_claim(THREAT);
        window.click("Choose a broader threat");
        // A threat in the words of one intent cannot have cases.
        assert!(!window.texts().iter().any(|text| text.starts_with(&format!("{LEAKS}, In '"))));
        window.fill(TextInput, "Search claims", "hard change");
        window.choose(&format!("{BROAD}, Stands on its own"));
        window.expect("Choose another broader threat");
        window.save("Save 1 change");
        assert_eq!(
            world.intent(GENERAL_FILE),
            common::after_line(
                &before,
                "threat = ",
                "threat_case_of = [\"comprehension/understanding\"]"
            )
        );
        window.press(BROAD);
        window.expect("Ways this comes about");

        window.open_claim(THREAT);
        window.click("Remove");
        window.expect("Nothing says that this is a case of a broader threat.");
        window.save("Save 1 change");
        assert_eq!(world.intent(GENERAL_FILE), before);
    }

    #[test]
    fn a_new_broader_threat_is_made_where_one_is_chosen() {
        let world = world();
        let mut window = world.window_on_the_catalogue();
        window.open_claim(THREAT);
        window.click("Choose a broader threat");
        window.click("Make a new one");
        window.click("Create the claim");
        window.expect("That cannot be done");
        window.fill(MultilineTextInput, "What it says", "The tests of the code cost too much.");
        window.expect("The file is claims/comprehension/tests-code-cost-too-much.toml.");
        window.fill(TextInput, "Folder", "testing");
        window.fill(TextInput, "Name of the file", "cost");
        window.expect("The file is claims/testing/cost.toml.");
        window.click("Create the claim");
        // The page of the case shows its broader threat.
        window.expect("Choose another broader threat");
        window.expect("The tests of the code cost too much.");
        window.save("Save 2 changes");
        assert_eq!(
            world.claim("testing/cost"),
            "kind = \"threat\"\ntext = \"The tests of the code cost too much.\"\n"
        );
        assert!(world.intent(GENERAL_FILE).contains("threat_case_of = [\"testing/cost\"]"));
    }

    #[test]
    fn a_broad_threat_gets_a_case_and_loses_it() {
        let world = world();
        let mut window = world.window_on_the_catalogue();
        window.open_claim(PURPOSE);
        window.expect("No threat is said to be a case of this one yet.");
        window.click("Add a case");
        // What it is a case of itself cannot be a case of it.
        assert!(!window.texts().iter().any(|text| text.starts_with(&format!("{BROAD}, Stands"))));
        window.choose(&format!("{LEAKS}, In '{RUST}'"));
        window.expect("1 intent guards against this, itself or through a case.");
        window.expect("1 intent guards against it");
        window.save("Save 1 change");
        assert!(
            world.intent(RUST_FILE).contains("threat_case_of = [\"comprehension/purpose\"]"),
            "{}",
            world.intent(RUST_FILE)
        );

        // The last Remove of the page is that of the case.
        window.click("Remove");
        window.expect("No threat is said to be a case of this one yet.");
        window.save("Save 1 change");
        assert!(!world.intent(RUST_FILE).contains("threat_case_of"));
    }

    #[test]
    fn a_new_claim_is_found_among_those_that_stand_on_their_own_and_removed() {
        let world = world();
        let mut window = world.window_on_the_catalogue();
        window.go_to("Knowledge");
        window.click("New claim");
        window.click("What we expect to be true");
        window.fill(MultilineTextInput, "What it says", "Every team will own two services.");
        window.click("Create the claim");
        // Its page is open, and it is in the list.
        window.expect("No intent rests on this.");
        window.click("Stands on its own");
        window.expect("3 of 12");
        window.save("Save 1 change");
        assert_eq!(
            world.claim("comprehension/every-team-own-two-services"),
            "kind = \"expectation\"\ntext = \"Every team will own two services.\"\n"
        );
        window.click("Remove this claim");
        window.expect("2 of 11");
        window.save("Save 1 change");
        assert!(!world.is_there(world.claim_file("comprehension/every-team-own-two-services")));
        // A threat with a case is in use.
        window.open_claim(BROAD);
        assert!(!window.shows("Remove this claim"));
    }

    #[test]
    fn the_words_of_an_intent_are_shared_with_the_ones_that_say_the_same() {
        let world = world();
        let mut window = world.window();
        check(&mut window);
        // Its threat comes before its expectation and its cost.
        window.click_first("Share these words");
        window.expect("Who else says this");
        window.expect("Again");
        window.expect("Word for word");
        window.expect("The file is claims/comprehension/logic-tangled-effects-slow-fragile.toml.");
        window.click("Share them");
        window.expect("Shared with 1 other intent");
        // The check was made on the same words.
        window.expect(HELD);
        window.save("Save 2 changes");
        const USED: &str =
            "threat = { claim = \"comprehension/logic-tangled-effects-slow-fragile\" }";
        assert!(world.intent(GENERAL_FILE).contains(USED), "{}", world.intent(GENERAL_FILE));
        assert!(world.intent(AGAIN_FILE).contains(USED));
        let claim = world.claim("comprehension/logic-tangled-effects-slow-fragile");
        assert_eq!(claim.matches("[[reworded]]").count(), 2, "{claim}");

        // Its words are those of two intents, and the window says so before they
        // change.
        window.click_first("Use our own words");
        window.click("Cancel");
        window.open_claim(THREAT);
        assert!(!window.texts().iter().any(|text| text.contains("has to check it again")));
        window.click("Edit");
        window.expect(
            "2 intents use this claim. A change is a change for all of them, and a codebase that checked one of them has to check it again.",
        );
    }

    #[test]
    fn an_intent_that_is_not_chosen_keeps_its_own_words() {
        let world = world();
        let before = world.intent(AGAIN_FILE);
        let mut window = world.window_on_the_catalogue();
        window.open_claim(THREAT);
        window.click("Share these words");
        // The name of the intent that the box belongs to.
        let other = if window.shows("Again") {
            "Again"
        } else {
            GENERAL
        };
        window.click(other);
        window.click("Share them");
        // The page of the claim that now has the words is open.
        window.expect("Ways this comes about");
        window.save("Save 2 changes");
        assert_eq!(world.intent(AGAIN_FILE), before);
    }

    #[test]
    fn an_intent_uses_a_shared_claim_and_goes_back_to_its_own_words() {
        let world = world();
        let before = world.intent(GENERAL_FILE);
        let mut window = world.window();
        check(&mut window);
        window.click("Use a shared claim");
        window.expect_part("Pick one only when it means the same.");
        window.expect_part("a codebase that checked the intent on its own words stays checked.");
        window.choose(&format!("{PURPOSE}, Stands on its own"));
        window.expect(PURPOSE);
        assert!(!window.shows(THREAT));
        // The check was made on the old words, and still counts.
        window.expect(HELD);
        window.save("Save 1 change");
        assert_eq!(
            world.intent(GENERAL_FILE),
            common::replace_line(
                &before,
                "threat = ",
                "threat = { claim = \"comprehension/purpose\" }"
            )
        );
        assert!(world.claim("comprehension/purpose").contains(&format!("was = \"{THREAT}\"")));

        window.click("Use our own words");
        assert_eq!(window.value(MultilineTextInput, "What it says"), THREAT);
        window.click("Use these words");
        window.expect(THREAT);
        window.expect(HELD);
        window.save("Save 1 change");
        // It stays a case of what the claim is a case of.
        assert_eq!(
            world.intent(GENERAL_FILE),
            common::after_line(
                &before,
                "threat = ",
                "threat_case_of = [\"comprehension/understanding\"]"
            )
        );
        assert!(!world.claim("comprehension/purpose").contains("[[reworded]]"));
    }

    #[test]
    fn new_words_of_a_shared_claim_ask_for_a_new_check() {
        let world = world();
        let mut window = world.window();
        check(&mut window);
        window.click("Use a shared claim");
        window.choose(PURPOSE);
        window.expect(HELD);
        window.open_claim(PURPOSE);
        window.click("Edit");
        window.fill(MultilineTextInput, "Wording", "Nobody can say what the code does.");
        window.click("Done");
        window.open_intent(GENERAL);
        window.expect_part("The intent has changed since this was checked.");
    }

    #[test]
    fn what_an_intent_does_not_say_can_be_said_with_a_shared_claim() {
        let world = world();
        let mut window = world.window_on_the_catalogue();
        window.open_intent(SPARSE);
        // Only threats stand on their own here.
        assert_eq!(window.count("Use a shared claim"), 1);
        window.click("Use a shared claim");
        window.expect("The intent does not say this yet. Pick the claim that says it.");
        window.choose(PURPOSE);
        window.expect("Use our own words");
        window.save("Save 1 change");
        assert_eq!(
            world.intent("craftsperson/rust/sparse"),
            "title = \"A record with one field\"\nthreat = { claim = \"comprehension/purpose\" }\n"
        );
        assert!(!world.claim("comprehension/purpose").contains("[[reworded]]"));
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
            "Declined, put off or retired",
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
        let before = world.everything();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.expect("Held here. Not yet recorded as adopted.");
        window.click("Record as adopted");
        window.expect("Adopted and held here.");
        window.expect(&format!("Adopted '{GENERAL}' in this codebase."));
        window.expect(WAITING);
        assert_eq!(world.everything(), before);

        window.save("Save 1 change");
        assert!(!window.shows(WAITING));
        window.expect_part(
            "Saved. In this codebase: .intent/codebase.ttl, .intent/intents.ttl. 5 intents",
        );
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
    fn an_intent_that_was_held_before_it_was_retired_is_not_offered_for_adoption() {
        let world = World::new();
        let key = "craftsperson/isolate-functional-core";
        world.teach(key, &world.intent(key).replace("\"hypothesized\"", "\"superseded\""));
        let mut window = world.window();
        window.expect("2 intents need attention in Sample service");
        window.go_to("This codebase");
        const SAID: &str = "Held here. Its status says that it should no longer guide work, and this codebase has not adopted it.";
        window.expect(SAID);
        window.expect("Retired");
        assert!(!window.shows("Record as adopted"));

        // Its own page is where a person can still choose it, as `assay adopt INTENT` does.
        window.open_intent(GENERAL);
        window.expect(SAID);
        assert!(!window.shows("Record as adopted"));
        window.click("Adopt here");
        window.expect("Adopted and held here.");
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
    fn taking_up_a_declined_intent_shows_which_reason_goes_before_it_is_saved() {
        const AGAINST: &str = "We ship no business rules.";
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Not for this codebase");
        window.fill(Role::MultilineTextInput, "Why", AGAINST);
        window.click("Record the decision");
        window.save("Save 2 changes");
        assert!(world.record("intents.ttl").contains(AGAINST));

        window.click("Adopt here");
        window.expect(&format!("Removed the reason '{AGAINST}' from '{GENERAL}'."));
        assert!(!window.shows(AGAINST));
        window.save("Save 2 changes");
        assert!(!world.record("intents.ttl").contains(AGAINST));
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
    fn what_was_counted_and_where_it_was_seen_are_recorded_and_can_be_taken_back() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(SPARSE);
        window.click("Record what you found");
        window.click("Add a count");
        window.fill(Role::TextInput, "What you counted", "a mistake");
        window.click("Remove");
        assert!(!window.shows("What you counted"));
        window.click("Add a count");
        window.fill(Role::TextInput, "What you counted", "record types");
        window.click("Add a place");
        window.fill(Role::TextInput, "What", "a mistake");
        window.click("Remove");
        assert!(!window.shows("Kind of thing"));
        // The count is still there.
        assert_eq!(window.value(Role::TextInput, "What you counted"), "record types");
        window.click("Add a place");
        window.fill(Role::TextInput, "Kind of thing", "record");
        window.fill(Role::TextInput, "What", " parcel ");
        window.click("Record it");
        window.expect("What was counted");
        window.expect("record types");

        window.save("Save 1 change");
        let observations = world.record("observations.ttl");
        for line in [
            "o:name \"record types\"",
            "o:kind \"record\"",
            "o:value \"parcel\"",
        ] {
            assert!(observations.contains(line), "{line} in {observations}");
        }
        // A box that was left empty says nothing.
        assert_eq!(observations.matches("o:path").count(), 2, "{observations}");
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
        world.take_out(world.codebase().join(".intent"));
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
        let before = world.everything();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.expect(WAITING);
        window.click("Discard");
        assert!(!window.shows(WAITING));
        window.expect("Held here. Not yet recorded as adopted.");
        assert_eq!(world.everything(), before);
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
        world.put(world.record_file("intents.ttl"), &theirs);
        let before = world.everything();

        window.save("Save 1 change");
        window.expect("Your changes were not saved");
        window.expect(
            ".intent/intents.ttl changed on disk since it was read, so nothing was written. Read it again, then make the change again.",
        );
        assert_eq!(world.everything(), before);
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
        world.rename(&intents, &aside);
        let mut window = world.window();
        window.expect("Nothing could be read");
        window.expect("The catalogue has no intents folder, so it is not a catalogue of intents. Name a checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one");
        assert!(!window.is_enabled("Intents"));
        world.rename(&aside, &intents);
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
        world.put(world.record_file("intents.ttl"), "not turtle");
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
        world.take_out(world.catalogue().join("intents"));
        window.save("Save 1 change");
        window.expect("Your changes were saved, and then nothing could be read");
        assert!(world.record("intents.ttl").contains("agent:test-author"));
    }
}

/// Changes to the files of the catalogue.
mod catalogue_edits {
    use super::*;

    const GENERAL_FILE: &str = "craftsperson/isolate-functional-core";
    const DOCUMENTED_FILE: &str = "craftsperson/document-public-items";
    const CORE_FILE: &str = "In the catalogue: intents/craftsperson/isolate-functional-core.toml.";

    #[test]
    fn a_title_is_edited_in_place_and_saved_in_its_own_file() {
        let world = World::new();
        let (before, untouched) = (world.intent(GENERAL_FILE), world.everything());
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        retitle(&mut window, "Keep the core pure");
        window.expect("Keep the core pure");
        window.expect("Not saved yet");
        window.expect(WAITING);
        // The bar says where it goes, and nothing is written yet.
        window.expect(CORE_FILE);
        assert_eq!(world.everything(), untouched);

        window.click("Review and save");
        window.wait();
        window.expect("In the catalogue");
        window.expect("intents/craftsperson/isolate-functional-core.toml");
        assert!(!window.shows("In this codebase"));
        window.expect_part("Commit them in git, in the repository of the catalogue.");
        assert_eq!(world.everything(), untouched);
        window.click("Save 1 change");
        window.wait();
        window.expect_part(&format!("Saved. {CORE_FILE} 5 intents"));
        assert!(!window.shows(WAITING));
        assert!(!window.shows("Not saved yet"));
        assert_eq!(world.intent(GENERAL_FILE), before.replace(GENERAL, "Keep the core pure"));
    }

    /// `program.rs` does the same on a disk, with git.
    #[test]
    fn what_was_saved_in_the_catalogue_shows_as_not_committed_until_it_is() {
        const SAID: &str =
            "The catalogue has changes that are not committed. They are shown here too.";
        let world = World::new();
        world.commit_catalogue();
        let mut window = world.window();
        window.open_intent(GENERAL);
        retitle(&mut window, "Keep the core pure");
        assert!(!window.shows(SAID));
        window.save("Save 1 change");
        window.expect(SAID);

        world.commit_catalogue();
        window.press("Read again");
        window.wait();
        assert!(!window.shows(SAID));
        window.expect("Keep the core pure");
    }

    #[test]
    fn one_save_writes_to_the_catalogue_and_to_the_codebase() {
        let world = World::new();
        let before = world.everything();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        retitle(&mut window, "Keep the core pure");
        window.expect(CORE_FILE);
        window.expect("In this codebase: .intent/codebase.ttl, .intent/intents.ttl.");
        window.click("Review and save");
        window.wait();
        for label in [
            "In the catalogue",
            "intents/craftsperson/isolate-functional-core.toml",
            "In this codebase",
            ".intent/intents.ttl",
        ] {
            window.expect(label);
        }
        window.expect_part("Commit the files in git in both of them.");
        assert_eq!(world.everything(), before);
        window.click("Save 2 changes");
        window.wait();
        window.expect("Adopted and held here.");
        assert!(world.intent(GENERAL_FILE).contains("title = \"Keep the core pure\""));
        assert!(world.record("intents.ttl").contains("agent:test-author"));
    }

    #[test]
    fn a_change_of_what_an_intent_asks_shows_at_once_that_it_has_to_be_checked_again() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record what you found");
        window.click("Record it");
        window.save("Save 1 change");
        assert!(!window.shows("Intent changed"));
        window.open_claim(THREAT);
        window.click("Edit");
        window.fill(Role::MultilineTextInput, "Wording", "Tangled logic is slow to test.");
        window.click("Done");
        window.open_intent(GENERAL);
        window.expect("Intent changed");
        window.save("Save 1 change");
        window.expect("Intent changed");
        window.expect("Tangled logic is slow to test.");
        assert!(
            world
                .intent(GENERAL_FILE)
                .contains("\nthreat = \"Tangled logic is slow to test.\"\n")
        );
    }

    #[test]
    fn the_threat_and_the_cost_are_edited_on_the_page_of_the_intent() {
        use egui_kittest::kittest::Queryable;
        let world = World::new();
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        // The title, the strategy, the capability, the threat, the expectation,
        // the cost and the evidence, from top to bottom.
        assert_eq!(window.count("Edit"), 7);
        for (index, name, text) in [
            (3, "What goes wrong otherwise", "Tangled logic is slow."),
            (5, "The cost", "More arguments."),
        ] {
            window.harness.get_all_by_label("Edit").nth(index).unwrap().scroll_to_me();
            window.settle();
            window.harness.get_all_by_label("Edit").nth(index).unwrap().click();
            window.settle();
            window.fill(Role::MultilineTextInput, name, text);
            window.click("Done");
            window.expect(text);
        }
        window.save("Save 2 changes");
        let text = world.intent(GENERAL_FILE);
        assert!(text.contains("\nthreat = \"Tangled logic is slow.\"\n"), "{text}");
        assert!(text.contains("\ntradeoff = \"More arguments.\"\n"), "{text}");
    }

    #[test]
    fn what_an_intent_does_not_say_yet_can_be_said() {
        let world = World::new();
        let mut window = world.window_on_the_catalogue();
        window.open_intent(SPARSE);
        assert_eq!(window.count("Say it"), 3);
        window.expect("No strategy recorded yet.");
        for (text, shown) in [
            ("Every gateway needs a fake.", 2),
            ("There will be more gateways.", 1),
            ("A gateway goes untested.", 0),
        ] {
            window.click("Say it");
            window.click("Add it");
            window.expect("The text of a claim cannot be empty.");
            window.fill(Role::MultilineTextInput, "What it says", text);
            window.click("Add it");
            window.expect(text);
            assert_eq!(window.count("Say it"), shown);
        }
        window.save("Save 3 changes");
        let text = world.intent("craftsperson/rust/sparse");
        assert!(text.contains("threat = \"A gateway goes untested.\"\n"), "{text}");
        assert!(text.contains("expectation = \"There will be more gateways.\"\n"), "{text}");
        assert!(text.contains("tradeoff = \"Every gateway needs a fake.\"\n"), "{text}");
    }

    #[test]
    fn evidence_is_added_changed_and_removed() {
        let world = World::new();
        let before = world.intent(DOCUMENTED_FILE);
        let mut window = world.window_on_the_catalogue();
        window.open_intent(DOCUMENTED);
        window.click("Add evidence");
        assert_eq!(
            window.value(
                Role::TextInput,
                "Kind of evidence, such as review, test, gate or static-check"
            ),
            "review"
        );
        window.fill(Role::MultilineTextInput, "What must be shown", "A reader says so.");
        window.click("Optional");
        window.click("Add the evidence");
        window.expect("A reader says so.");
        window.click("Edit");
        window.fill(Role::MultilineTextInput, "What must be shown", "Two readers say so.");
        window.click("Change the evidence");
        window.expect("Two readers say so.");
        window.save("Save 1 change");
        let added = world.intent(DOCUMENTED_FILE);
        assert!(
            added.contains(
                "{ type = \"review\", description = \"Two readers say so.\", required = false }"
            ),
            "{added}"
        );
        window.click("Remove");
        window.save("Save 1 change");
        assert_eq!(world.intent(DOCUMENTED_FILE), before);
    }

    #[test]
    fn the_rules_of_a_linter_are_shown_and_stay_when_the_words_change() {
        let world = World::new();
        let rules =
            "language = \"rust\", tool = \"clippy\", rules = [\"unwrap_used\", \"panic\"] }";
        world.teach(
            "another/first",
            &format!(
                "title = \"First\"\nevidence = [{{ type = \"lint\", description = \"Nothing panics.\", {rules}]\n"
            ),
        );
        let mut window = world.window_on_the_catalogue();
        window.open_intent("First");
        window.expect("Checked by rules of clippy: panic, unwrap_used");
        window.click("Edit");
        window.fill(Role::MultilineTextInput, "What must be shown", "Nothing stops it.");
        window.click("Change the evidence");
        window.save("Save 1 change");
        let saved = world.intent("another/first");
        assert!(saved.contains(&format!("\"Nothing stops it.\", {rules}")), "{saved}");
    }

    #[test]
    fn the_check_of_a_language_pack_is_shown_and_not_offered_for_change() {
        let world = World::new();
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        let controls = |window: &mut Window| ["Edit", "Remove"].map(|label| window.count(label));
        let before = controls(&mut window);
        let folder = world.catalogue().join("packs/rust");
        let check = "type = \"static-check\"\nrun = \"checks/core.sh\"\ndescription = \"The core reads no files.\"";
        world.put(
            folder.join("pack.toml"),
            format!("[[checks]]\nintent = \"craftsperson/isolate-functional-core\"\n{check}\n"),
        );
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        window.expect("The core reads no files.");
        window.expect("This check is from the rust pack.");
        assert_eq!(controls(&mut window), before);

        // The rest of the intent is changed as before.
        retitle(&mut window, "Keep the core pure");
        window.save("Save 1 change");
        window.expect("This check is from the rust pack.");
        assert!(world.intent(GENERAL_FILE).contains("title = \"Keep the core pure\""));
    }

    #[test]
    fn what_cannot_be_saved_is_said_before_anyone_tries() {
        let world = World::new();
        let before = world.everything();
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        window.click("Remove");
        window.wait();
        window.expect("This cannot be saved as it is.");
        window.expect_part("would have no evidence, and a record needs that.");
        assert!(!window.is_enabled("Review and save"));
        // Another piece of evidence puts it right.
        window.click("Add evidence");
        window.fill(Role::MultilineTextInput, "What must be shown", "A test fails.");
        window.click("Add the evidence");
        window.wait();
        assert!(window.is_enabled("Review and save"));
        assert!(!window.shows("This cannot be saved as it is."));
        assert_eq!(world.everything(), before);
        window.save("Save 2 changes");
        assert!(world.intent(GENERAL_FILE).contains("description = \"A test fails.\""));
        window.expect("A test fails.");
    }

    #[test]
    fn the_relations_are_set_and_taken_away_on_the_page() {
        let world = World::new();
        let (general, documented) = (world.intent(GENERAL_FILE), world.intent(DOCUMENTED_FILE));
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        window.click("Choose what it specializes");
        window.choose(&format!("{DOCUMENTED}, general"));
        window.expect("Specializes");
        window.click("Mark as related");
        window.choose(&format!("{SPARSE}, rust"));
        window.expect("Related to");
        window.click("Replace this intent");
        window.choose(&format!("{DOCUMENTED}, general"));
        window.expect("Replaced by");
        window.expect("This intent has been replaced");
        window.save("Save 3 changes");
        let text = world.intent(GENERAL_FILE);
        for relation in [
            "{ type = \"specializes\", target = \"craftsperson/document-public-items\" }",
            "{ type = \"related-to\", target = \"craftsperson/rust/sparse\" }",
        ] {
            assert!(text.contains(relation), "{text}");
        }
        // The new one says which it replaces.
        assert!(world.intent(DOCUMENTED_FILE).contains(
            "{ type = \"supersedes\", target = \"craftsperson/isolate-functional-core\" }"
        ));

        // The last Remove is of the replacement, then of the related one.
        window.click("Remove");
        window.click("Remove");
        window.click("Clear");
        window.save("Save 3 changes");
        assert_eq!(world.intent(GENERAL_FILE), general);
        assert_eq!(world.intent(DOCUMENTED_FILE), documented);
    }

    #[test]
    fn the_status_changes_and_the_confidence_stays_exactly_as_it_is() {
        let world = World::new();
        let exact =
            world.intent(GENERAL_FILE).replace("confidence = 0.9\n", "confidence = 0.875\n");
        world.teach(GENERAL_FILE, &exact);
        let mut window = world.window_on_the_catalogue();
        window.open_intent(GENERAL);
        window.click("Change");
        // A record that has a status keeps one.
        window.click("Status");
        assert!(!window.shows("Not said"));
        window.click("Accepted");
        window.click("Save");
        window.save("Save 1 change");
        assert_eq!(
            world.intent(GENERAL_FILE),
            exact.replace("status = \"hypothesized\"", "status = \"accepted\"")
        );
    }

    #[test]
    fn a_new_intent_gets_a_file_of_its_own_and_can_be_adopted_in_the_same_save() {
        let world = World::new();
        let mut window = world.window();
        window.go_to("Intents");
        window.click("New intent");
        window.click("Create the intent");
        window.expect("That cannot be done");
        window.fill(Role::TextInput, "Title", "Keep modules small");
        // The name of the file follows the title until it is changed.
        assert_eq!(window.value(Role::TextInput, "Name of the file"), "keep-modules-small");
        window.expect(
            "The file is intents/craftsperson/keep-modules-small.toml, and the id is fixture.intent.keep-modules-small.",
        );
        window.fill(Role::TextInput, "Name of the file", "small-modules");
        window.fill(Role::TextInput, "Title", "Keep modules small and clear");
        assert_eq!(window.value(Role::TextInput, "Name of the file"), "small-modules");
        window.click("Ecosystem");
        window.click("rust");
        window.expect_part("The file is intents/craftsperson/rust/small-modules.toml");
        window.click("Category");
        window.click("architecture");
        for (name, text) in [
            ("What we do", "Split a module that has two reasons to change."),
            ("What it gives us", "Anyone can find their way around."),
            ("What goes wrong otherwise", "A large module hides its mistakes."),
            ("What we expect to be true", "Modules are read more than written."),
            ("What it costs", "There are more files."),
        ] {
            window.click("Create the intent");
            window.expect_part(" cannot be empty.");
            window.fill(Role::MultilineTextInput, name, text);
        }
        window.fill(Role::MultilineTextInput, "What must be shown", "A reviewer agrees.");
        window.click("Create the intent");
        window.expect("Created the intent 'Keep modules small and clear'.");
        window.expect("Added in this window. Not saved yet.");
        window.click("Adopt here");
        window.wait();
        window.expect("In the catalogue: intents/craftsperson/rust/small-modules.toml.");
        window.save("Save 2 changes");

        window.expect("Adopted here. Nobody has checked it yet.");
        window.expect("From the catalogue record craftsperson/rust/small-modules.");
        assert_eq!(
            world.intent("craftsperson/rust/small-modules"),
            "id = \"fixture.intent.small-modules\"
title = \"Keep modules small and clear\"
category = \"architecture\"
status = \"proposed\"
capability = \"Anyone can find their way around.\"
threat = \"A large module hides its mistakes.\"
expectation = \"Modules are read more than written.\"
strategy = \"Split a module that has two reasons to change.\"
evidence = [{ type = \"review\", description = \"A reviewer agrees.\", required = true }]
tradeoff = \"There are more files.\"
"
        );
    }

    #[test]
    fn a_new_intent_for_a_pack_with_records_gets_its_file_there() {
        let world = World::new();
        world.computer.files.put_folder(world.catalogue().join("packs/rust/intents"));
        let mut window = world.window_on_the_catalogue();
        window.go_to("Intents");
        window.click("New intent");
        window.fill(Role::TextInput, "Title", "Keep modules small");
        window.expect_part("The file is intents/craftsperson/keep-modules-small.toml");
        window.click("Ecosystem");
        window.click("rust");
        window.expect_part(
            "The file is packs/rust/intents/craftsperson/rust/keep-modules-small.toml, and the id is ",
        );
    }

    #[test]
    fn a_new_intent_for_a_nested_ecosystem_gets_its_file_inside_the_one_around_it() {
        let world = World::new();
        world.teach("craftsperson/elixir/phoenix/streams", "title = \"Use streams\"\n");
        let mut window = world.window_on_the_catalogue();
        window.go_to("Intents");
        window.click("New intent");
        window.fill(Role::TextInput, "Title", "Keep pages small");
        window.click("Category");
        window.click("architecture");
        window.click("Ecosystem");
        window.click("elixir / phoenix");
        window.expect_part("The file is intents/craftsperson/elixir/phoenix/keep-pages-small.toml");
        for name in [
            "What we do",
            "What it gives us",
            "What goes wrong otherwise",
            "What we expect to be true",
            "What it costs",
            "What must be shown",
        ] {
            window.fill(Role::MultilineTextInput, name, "Something.");
        }
        window.click("Create the intent");
        window.wait();
        window.save("Save 1 change");
        let made = world.intent("craftsperson/elixir/phoenix/keep-pages-small");
        assert!(made.contains("title = \"Keep pages small\"\n"), "{made}");
    }

    #[test]
    fn a_new_intent_is_dropped_with_the_changes_and_its_name_must_be_free() {
        let world = World::new();
        // The fixtures have no second collection. With one, it is asked for.
        world.teach("another/first", "title = \"First\"\n");
        let before = world.everything();
        let mut window = world.window_on_the_catalogue();
        window.go_to("Intents");
        window.click("New intent");
        window.fill(Role::TextInput, "Title", "Document public items");
        window.click("Category");
        window.click("Another one");
        window.fill(Role::TextInput, "Name of the category", "writing");
        for name in [
            "What we do",
            "What it gives us",
            "What goes wrong otherwise",
            "What we expect to be true",
            "What it costs",
            "What must be shown",
        ] {
            window.fill(Role::MultilineTextInput, name, "Something.");
        }
        window.click("Create the intent");
        window.expect_part("say which collection it is in");
        window.fill(Role::TextInput, "Collection", "craftsperson");
        window.click("Create the intent");
        window.expect(
            "The catalogue has intents/craftsperson/document-public-items.toml already. Choose another name for the file.",
        );
        window.fill(Role::TextInput, "Name of the file", "document-everything");
        window.click("Create the intent");
        window.expect("Created the intent 'Document public items'.");
        window.expect("writing");
        window.click("Discard");
        window.expect("Choose an intent");
        assert!(!world.is_there(world.intent_file("craftsperson/document-everything")));
        assert_eq!(world.everything(), before);
    }

    #[test]
    fn a_catalogue_file_that_changed_on_disk_is_not_overwritten() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        retitle(&mut window, "Keep the core pure");
        window.click("Record as adopted");
        window.wait();
        let theirs = format!("# From another program.\n{}", world.intent(GENERAL_FILE));
        world.teach(GENERAL_FILE, &theirs);
        let before = world.everything();

        const SAID: &str = "intents/craftsperson/isolate-functional-core.toml changed on disk since it was read, so nothing was written. Read it again, then make the change again.";
        window.click("Review and save");
        window.click("Save 2 changes");
        window.wait();
        window.expect("Your changes were not saved");
        window.expect(SAID);
        assert_eq!(world.intent(GENERAL_FILE), theirs);
        assert_eq!(world.everything(), before);
        window.expect("2 unsaved changes. Nothing is written until you save.");

        window.click("Discard");
        window.press("Read again");
        window.wait();
        retitle(&mut window, "Keep the core pure");
        window.save("Save 1 change");
        assert!(!window.shows("Your changes were not saved"));
        assert_eq!(world.intent(GENERAL_FILE), theirs.replace(GENERAL, "Keep the core pure"));
    }

    #[test]
    fn the_save_dialog_looks_at_the_files_again() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        retitle(&mut window, "Keep the core pure");
        world.take_out(world.intent_file(GENERAL_FILE));
        let before = world.everything();
        window.click("Review and save");
        window.wait();
        window.expect("This cannot be saved as it is");
        window.expect_part("changed on disk since it was read");
        assert!(!window.shows("Save 1 change"));
        assert_eq!(world.everything(), before);
    }

    /// The edits that a file of the catalogue has no place for, and that this
    /// page once had.
    #[test]
    fn nothing_is_offered_that_a_file_has_no_place_for() {
        let world = World::new();
        world.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
        world.gather_threats();
        let mut window = world.window();
        let mut seen = vec![];
        for title in [GENERAL, RUST, SPARSE] {
            window.open_intent(title);
            seen.extend(window.texts());
        }
        for claim in [
            common::BROAD_THREAT,
            THREAT,
            "Trait boundaries add indirection.",
        ] {
            window.open_claim(claim);
            seen.extend(window.texts());
            // What is there is shown, and a claim has its words to change.
            assert_eq!(window.count("Edit"), 1, "{claim}");
            assert!(!window.shows("Contested by"), "{claim}");
        }
        for label in ["Supported by", "Part of a broader threat", "Word for word"] {
            assert!(seen.iter().any(|text| text == label), "{label}");
        }
        for label in [
            "Use an existing reason",
            "Accept an existing cost",
            "Stop accepting",
            "Merge into...",
            "Merge into this one",
            "Mark as the same",
            "Add a broader threat",
            "Add a case",
            "Add support",
            "This is contested",
        ] {
            assert!(!seen.iter().any(|text| text == label), "{label}");
        }
    }

    #[test]
    fn a_claim_of_the_codebase_is_edited_in_the_codebase() {
        const OWN: &str = "This service has one record type, so the rule has nothing to act on.";
        let world = World::new();
        let mut window = world.window();
        window.open_claim(OWN);
        window.click("Edit");
        window.fill(Role::MultilineTextInput, "Wording", "There is one record type.");
        window.click("Done");
        window.save("Save 1 change");
        window.expect_part("Saved. In this codebase: .intent/intents.ttl. 5 intents");
        let records = world.record("intents.ttl");
        assert!(records.contains("k:statement \"There is one record type.\""), "{records}");
        assert!(!records.contains(OWN));
    }
}

mod closing {
    use super::*;
    use eframe::egui::ViewportCommand::Close;

    const ASKED: &str = "Close Alloy?";

    fn edited(world: &World) -> Window {
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Record as adopted");
        window.wait();
        window
    }

    #[test]
    fn a_window_with_nothing_to_lose_closes_at_once() {
        let mut window = World::new().window();
        assert!(window.close());
        assert!(!window.shows(ASKED));
        // Reading can be left at any time.
        window.press("Read again");
        assert!(window.close());
    }

    #[test]
    fn unsaved_changes_are_asked_about_and_can_be_kept() {
        let world = World::new();
        let before = world.everything();
        let mut window = edited(&world);
        assert!(!window.close());
        window.expect(ASKED);
        window.expect("You have 1 change that is not saved.");
        window.click("Keep editing");
        assert!(!window.shows(ASKED));
        window.expect(WAITING);
        assert!(!window.told_to(&Close));
        // It asks every time.
        assert!(!window.close());
        window.expect(ASKED);

        window.click("Close without saving");
        assert!(window.told_to(&Close));
        assert!(window.close());
        assert_eq!(world.everything(), before);
    }

    #[test]
    fn saving_comes_before_closing() {
        let world = World::new();
        let (before, records) = (world.everything(), world.records());
        let mut window = edited(&world);
        window.close();
        window.click("Save and close");
        // The worker has not saved yet, so the window waits for it.
        assert!(!window.told_to(&Close));
        assert!(!window.close());
        assert_eq!(world.everything(), before);
        window.wait();
        assert!(window.told_to(&Close));
        assert!(window.close());
        assert_ne!(world.records(), records);
    }

    #[test]
    fn a_window_stays_open_when_the_changes_cannot_be_saved() {
        let world = World::new();
        let mut window = edited(&world);
        window.close();
        world.put(world.record_file("intents.ttl"), "# Theirs.\n");
        let before = world.everything();
        window.click("Save and close");
        window.wait();
        assert!(!window.told_to(&Close));
        window.expect("Your changes were not saved");
        window.expect(WAITING);
        // Now it is known before it is tried.
        window.close();
        window.wait();
        window.expect("This cannot be saved as it is");
        assert!(!window.shows("Save and close"));
        assert_eq!(world.everything(), before);
    }

    #[test]
    fn closing_while_changes_are_saved_waits_for_the_save() {
        let world = World::new();
        let mut window = edited(&world);
        window.click("Review and save");
        window.click("Save 1 change");
        assert!(!window.close());
        assert!(!window.shows(ASKED));
        window.wait();
        assert!(window.told_to(&Close));
    }

    #[test]
    fn what_is_being_typed_is_asked_about_too() {
        const TYPING: &str =
            "What you are typing is not part of a change yet, and is lost when you close.";
        let world = World::new();
        let before = world.everything();
        let mut window = world.window();
        window.open_intent(GENERAL);
        window.click("Add evidence");
        assert!(!window.close());
        window.expect(TYPING);
        assert!(!window.shows("Save and close"));
        window.click("Keep editing");
        // The dialog is still there with what was typed.
        window.expect("Add the evidence");
        window.click("Cancel");
        assert!(window.close());
        assert_eq!(world.everything(), before);
    }

    #[test]
    fn the_keys_for_quit_ask_to_close() {
        use eframe::egui::{Key, Modifiers};
        let mut window = World::new().window();
        window.harness.key_press_modifiers(Modifiers::COMMAND, Key::Q);
        window.harness.step();
        assert!(window.told_to(&Close));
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
        let general = [GENERAL, "Keep the core pure"];
        let general = general.into_iter().find(|title| {
            window.go_to("Intents");
            window.texts().iter().any(|text| text.starts_with(&format!("{title}, ")))
        });
        for title in [
            general.unwrap(),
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
    fn neither_do_the_dialogs_that_change_the_catalogue() {
        let world = World::new();
        let mut window = world.window();
        window.open_intent(GENERAL);
        retitle(&mut window, "Keep the core pure");
        window.click("Remove");
        window.wait();
        let mut seen = everything(
            &mut window,
            &[
                "New intent",
                "Set the status",
                "Choose what it specializes",
                "Say it",
                "Add evidence",
                "Mark as related",
                "Replace this intent",
            ],
        );
        assert!(seen.iter().any(|text| text.contains("a record needs that")));
        window.close();
        seen.extend(window.texts());
        assert!(seen.len() > 1000, "the pages should expose their text, not {}", seen.len());
        assert_plain(&seen);
    }

    #[test]
    fn neither_do_the_dialogs_about_shared_claims() {
        let world = World::new();
        world.teach("craftsperson/again", &format!("title = \"Again\"\nthreat = \"{THREAT}\"\n"));
        world.teach_claims();
        let mut window = world.window();
        window.open_intent(RUST);
        window.click("Use a shared claim");
        window.choose("A reader cannot tell what the code is for.");
        let mut seen = everything(
            &mut window,
            &[
                "New claim",
                "Choose a broader threat",
                "Choose another broader threat",
                "Add a case",
                "Share these words",
                "Use a shared claim",
                "Use another shared claim",
                "Use our own words",
            ],
        );
        for heading in [
            "Choose a broader threat",
            "Add a case",
            "New claim",
            "Share these words",
            "Use a shared claim",
            "Use our own words",
        ] {
            assert!(seen.iter().any(|text| text == heading), "{heading}");
        }
        window.open_claim(THREAT);
        window.click("Choose a broader threat");
        window.click("Make a new one");
        seen.extend(window.texts());
        assert!(seen.len() > 1000, "the pages should expose their text, not {}", seen.len());
        assert_plain(&seen);
    }
}
