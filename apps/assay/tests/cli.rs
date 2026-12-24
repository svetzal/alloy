//! What `assay` does: each command runs against a small catalogue whose checks are
//! scripts, and a codebase in a git repository of its own. All of it is in memory, and
//! each script is a function that does the same. `program.rs` starts the program itself.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{Revision, Scope, files::FileGateway};
use alloy_workbench::{
    Printed,
    computer::{Computer, MemoryComputer},
};
use assay::programs::{Ending, MemoryPrograms, Order};
use common::{CATALOGUE, Desk, WORK, entry, exited, fixture, note, printed};
use serde_json::{Value, json};
use std::{path::Path, time::Duration};

const AUTHOR: &str = "Robin Example";
const CODEBASE: &str = "/work/rate-card";

/// A catalogue and a codebase, each a git repository with one commit, on a computer in
/// memory. A person is in the codebase.
struct World {
    desk: Desk,
}

/// A path of the catalogue, in full.
fn in_catalogue(path: &str) -> String {
    format!("{CATALOGUE}/{path}")
}

/// A path of the codebase, in full.
fn in_codebase(path: &str) -> String {
    format!("{CODEBASE}/{path}")
}

impl World {
    /// A codebase in Rust with no records.
    fn new() -> Self {
        let desk = Desk::new(Some(CATALOGUE));
        desk.put_fixture(CATALOGUE);
        desk.computer.commit(CATALOGUE);
        let world = Self { desk };
        world.write("Cargo.toml", "[package]\n");
        world.write("src/main.rs", "fn main() {\n}\n");
        world.commit_codebase();
        world.computer().set_name_in_git(CODEBASE, AUTHOR);
        world.computer().go_to(CODEBASE);
        world
    }

    /// A codebase in Rust whose records describe it and say nothing else.
    fn described() -> Self {
        let world = Self::new();
        world.ok(&["init", "--name", "Rate card", "--apply"]);
        world
    }

    /// A codebase that adopted some intents before anyone looked.
    fn adopting(intents: &[&str]) -> Self {
        let world = Self::described();
        world.ok(&[&["adopt", "--apply"], intents].concat());
        world
    }

    fn computer(&self) -> &MemoryComputer {
        &self.desk.computer
    }

    /// Commit the codebase, and say what the commit is called.
    fn commit_codebase(&self) -> String {
        self.computer().commit(CODEBASE)
    }

    /// Commit the catalogue, and say what the commit is called.
    fn commit_catalogue(&self) -> String {
        self.computer().commit(CATALOGUE)
    }

    /// The commit that a checkout is at.
    fn head(&self, folder: &str) -> String {
        self.computer().commit_named(Path::new(folder), "HEAD").unwrap()
    }

    /// Add intents to the catalogue, each with more lines for its record, and
    /// commit them.
    fn teach(&self, intents: &[(&str, &str)]) {
        for (key, more) in intents {
            let text = format!("title = \"The {key} intent\"\n{more}\n");
            self.desk.put(in_catalogue(&format!("intents/{key}.toml")), text);
        }
        self.commit_catalogue();
    }

    /// Add an intent for Rust whose check prints this answer.
    fn teach_check(&self, name: &str, answer: &str) {
        let answer = answer.to_owned();
        self.teach_program(name, move |_| printed(answer.as_str()));
    }

    /// Add an intent for Rust whose check is a program that does this.
    fn teach_program(
        &self,
        name: &str,
        act: impl Fn(&Order<'_>) -> Ending + Send + Sync + 'static,
    ) {
        let path = format!("checks/{name}.sh");
        self.desk.put(in_catalogue(&path), "#!/bin/sh\n");
        let evidence = format!(
            "evidence = [{{ type = \"static-check\", language = \"rust\", run = \"{path}\" }}]"
        );
        self.desk.programs.put(path, act);
        self.teach(&[(&format!("team/rust/{name}"), &evidence)]);
    }

    /// Put a pack with one check in the catalogue, in place of the one it has for
    /// the language, and commit it.
    fn write_pack(&self, language: &str, check: &str) {
        let file = in_catalogue(&format!("packs/{language}/pack.toml"));
        self.desk.put(file, format!("[[checks]]\n{check}"));
        self.commit_catalogue();
    }

    fn write(&self, path: &str, text: &str) {
        self.desk.put(in_codebase(path), text);
    }

    /// Take a file or a folder out of the codebase.
    fn remove(&self, path: &str) {
        self.computer().files.take_out(in_codebase(path));
    }

    /// Put the Rust code in these folders, in place of the root.
    fn move_to(&self, folders: &[&str]) {
        for folder in folders {
            self.write(&format!("{folder}/Cargo.toml"), "[package]\n");
        }
        self.remove("Cargo.toml");
        self.remove("src");
    }

    fn run(&self, arguments: &[&str]) -> Printed {
        self.desk.run(arguments)
    }

    fn ok(&self, arguments: &[&str]) -> String {
        self.desk.ok(arguments)
    }

    fn refused(&self, arguments: &[&str]) -> String {
        self.desk.refused(arguments)
    }

    fn json(&self, arguments: &[&str]) -> (u8, Value) {
        self.desk.json(arguments)
    }

    /// Every record file, in one text.
    fn records(&self) -> String {
        let files = &self.computer().files;
        let paths = files.contents(in_codebase(".intent")).into_keys();
        paths
            .map(|path| self.desk.text(Path::new(&in_codebase(".intent")).join(path)))
            .collect()
    }

    /// The records may not say where anything is on this computer.
    fn assert_no_place_is_recorded(&self) {
        let records = self.records();
        assert!(!records.is_empty());
        for place in [WORK, "/cache", MemoryPrograms::SETTINGS_FILE] {
            assert!(!records.contains(place), "{place} is in {records}");
        }
    }
}

/// The intents of a list in a report, as "key: group".
fn groups(report: &Value, list: &str) -> Vec<String> {
    report[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let what = entry.get("group").or(entry.get("why")).unwrap();
            format!("{}: {}", entry["key"].as_str().unwrap(), what.as_str().unwrap())
        })
        .collect()
}

/// The intents that nothing is recorded about, as "key: why".
fn no_record(report: &Value) -> Vec<String> {
    groups(report, "no_record")
}

#[test]
fn a_run_shows_first_what_was_adopted_and_is_not_held() {
    let world = World::adopting(&[
        "rust/passes",
        "fails",
        "crashes",
        "never-applies",
        "unchecked",
    ]);
    let (code, report) = world.json(&["check"]);
    assert_eq!(
        groups(&report, "intents"),
        [
            "team/rust/fails: adopted_not_held",
            "team/rust/crashes: adopted_could_not_tell",
            "team/rust/leaves-the-catalogue: undecided_could_not_tell",
            "team/rust/prints-garbage: undecided_could_not_tell",
            "team/general: undecided_held",
            "team/rust/shows-settings: undecided_held",
            "team/rust/passes: adopted_held",
            "team/rust/never-applies: does_not_apply",
        ]
    );
    assert_eq!(groups(&report, "not_checked"), ["team/unchecked: adopted_not_checked"]);
    // Nothing here was held before.
    assert_eq!((code, &report["exit_code"]), (0, &0.into()));
    assert_eq!((&report["report"], &report["version"]), (&"check".into(), &1.into()));

    let text = world.run(&["check"]).out;
    let at = |words: &str| text.find(words).unwrap_or_else(|| panic!("no {words} in {text}"));
    assert!(at("Adopted, not held yet (1)") < at("Adopted, and the check gave no verdict (1)"));
    assert!(
        at("nobody looked (1)\n  Have no check")
            < at("Not decided, and the check gave no verdict (2)")
    );
    assert!(
        at("Not decided, and the check gave no verdict (2)")
            < at(
                "\n\n1 other adopted intent is held.\n2 other undecided intents are held. To see which, run `assay check --json`.\n1 intent does not apply here.\n\n"
            )
    );
    // What is held is only counted.
    assert!(!text.contains("team/rust/passes"), "{text}");
    assert!(text.contains("The catalogue has no check for it."));
    assert!(text.contains("src/main.rs:3  print macro: println"));
}

const PART: &str = "relations = [{ type = \"specializes\", target = \"team/unchecked\" }]";

/// Add an intent for Rust that specializes the one without a check, whose check prints this.
fn teach_part(world: &World, name: &str, answer: &str) {
    world.teach_check(name, answer);
    let path = in_catalogue(&format!("intents/team/rust/{name}.toml"));
    let text = world.desk.text(&path);
    world.desk.put(path, format!("{text}{PART}\n"));
    world.commit_catalogue();
}

#[test]
fn an_adopted_intent_without_a_check_names_the_ones_through_which_a_part_was_looked_at() {
    let world = World::described();
    world.teach(&[("team/alone", "")]);
    teach_part(&world, "a-holds", HELD);
    teach_part(&world, "b-has-no-fault", NO_FAULT);
    teach_part(&world, "c-fails", NOT_HELD);
    teach_part(&world, "d-breaks", "no answer");
    world.ok(&["adopt", "team/unchecked", "alone", "a-holds", "--apply"]);

    let printed = world.run(&["check"]);
    // The fault is in an intent that nobody adopted, so the code is what it was.
    assert_eq!(printed.code, 0);
    let text = printed.out;
    let nobody = "\nAdopted, with no check for this codebase: nobody looked (1)\n  The team/alone intent\n    team/alone\n    The catalogue has no check for it.\n";
    let part = "\nAdopted, with no check of its own: a part was looked at through others (1)
The others cover only a part. This does not show that any of these is held.
  team/unchecked: team/rust/c-fails (not held), team/rust/b-has-no-fault (nothing found wrong), team/rust/d-breaks (no verdict), team/rust/a-holds (held)
\n";
    assert!(text.contains(&format!("{nobody}{part}")), "{text}");

    let (_, report) = world.json(&["check"]);
    assert_eq!(
        groups(&report, "not_checked"),
        [
            "team/alone: adopted_not_checked",
            "team/unchecked: adopted_not_checked"
        ]
    );
    let [alone, unchecked] = [0, 1].map(|at| &report["not_checked"][at]);
    assert_eq!(alone["looked_at_through"], json!([]));
    assert_eq!(unchecked["standing"], "not_checked");
    assert_eq!(unchecked["why"], "The catalogue has no check for it.");
    let expected = json!([
        {"key": "team/rust/c-fails", "standing": "not_held"},
        {"key": "team/rust/b-has-no-fault", "standing": "could_not_tell"},
        {"key": "team/rust/d-breaks", "standing": "could_not_tell"},
        {"key": "team/rust/a-holds", "standing": "held"},
    ]);
    assert_eq!(unchecked["looked_at_through"], expected);

    // The records alone say nothing of it until the run is recorded.
    let (_, status) = world.json(&["status"]);
    assert_eq!(entry(&status, "team/unchecked")["looked_at_through"], json!([]));
    world.run(&["check", "--apply"]);
    let (_, status) = world.json(&["status"]);
    let unchecked = entry(&status, "team/unchecked");
    assert_eq!(unchecked["looked_at_through"], expected);
    assert_eq!(unchecked["group"], "not_checked");
    let through = "team/rust/c-fails (not held), team/rust/b-has-no-fault (could not tell), team/rust/d-breaks (could not tell), team/rust/a-holds (held)";
    let text = world.ok(&["status"]);
    assert_eq!(text.matches("Only a part was looked at").count(), 1, "{text}");
    assert!(
        text.contains(&format!("    Only a part was looked at, through {through}.\n")),
        "{text}"
    );
    let text = world.ok(&["show", "team/unchecked"]);
    assert!(
        text.contains(&format!(
            "  Only a part of this was looked at, through {through}. That does not show whether it is held.\n"
        )),
        "{text}"
    );
    let (_, shown) = world.json(&["show", "team/unchecked"]);
    assert_eq!(shown["intent"]["looked_at_through"], expected);
}

#[test]
fn what_a_person_found_of_an_intent_is_told_beside_what_was_found_of_a_part() {
    let world = World::new();
    teach_part(&world, "holds", HELD);
    world.write(
        ".intent/records.ttl",
        "@prefix i: <https://vetzal.com/ns/intent#> .
         @prefix o: <https://vetzal.com/ns/observation#> .
         @prefix intent: <https://vetzal.com/id/intent/> .
         @prefix codebase: <https://vetzal.com/id/codebase/> .
         @prefix observation: <https://vetzal.com/id/observation/> .
         codebase:rates a i:Codebase .
         intent:local.rates.unchecked a i:Intent ; i:specializes intent:team.unchecked ;
           i:appliesIn codebase:rates ; i:stance i:adopted .
         observation:seen a o:Observation ; o:of intent:team.unchecked ;
           o:inCodebase codebase:rates ; o:found o:notBorneOut .\n",
    );
    let text = world.run(&["check"]).out;
    assert!(
        text.contains("  team/unchecked: team/rust/holds (held, not decided)\n    Earlier: "),
        "{text}"
    );
}

#[test]
fn a_part_with_a_fault_is_told_before_one_with_none() {
    let world = World::described();
    world.teach(&[("team/a-first", ""), ("team/b-second", "")]);
    for (name, answer) in [("a-first", HELD), ("b-second", NOT_HELD)] {
        world.teach_check(name, answer);
        let path = in_catalogue(&format!("intents/team/rust/{name}.toml"));
        let part = PART.replace("team/unchecked", &format!("team/{name}"));
        world.desk.put(&path, format!("{}{part}\n", world.desk.text(&path)));
    }
    world.commit_catalogue();
    world.ok(&["adopt", "team/a-first", "team/b-second", "--apply"]);
    let text = world.run(&["check"]).out;
    assert!(
        text.contains(
            "  team/b-second: team/rust/b-second (not held)\n  team/a-first: team/rust/a-first (held, not decided)\n"
        ),
        "{text}"
    );
}

/// Runs of the check of one adopted intent, each with what it found, and the exit code of
/// the last. The others are recorded.
fn code_of_the_last(found: &[&Ending]) -> (u8, Value, String) {
    let world = World::described();
    world.teach_check("watched", HELD);
    world.ok(&["adopt", "watched", "--apply"]);
    let finds = |ending: &Ending| {
        let ending = ending.clone();
        world.desk.programs.put("checks/watched.sh", move |_| ending.clone());
    };
    let (last, recorded) = found.split_last().unwrap();
    for ending in recorded {
        finds(ending);
        world.run(&["check", "watched", "--apply"]);
    }
    finds(last);
    let text = world.run(&["check"]).out;
    let (code, report) = world.json(&["check"]);
    assert_eq!(report["exit_code"], code);
    (code, entry(&report, "team/rust/watched").clone(), text)
}

const BROKEN: &str = "\nAdopted, and broken now (1)\nEach was held before, or its last recorded check could not tell. This fails the build.\n  The team/rust/watched intent\n";
const NOT_YET: &str = "\nAdopted, not held yet (1)\nNo record says that any of these was held, as it is asked now. This does not fail the build.\n  The team/rust/watched intent\n";
const LOST: &str = "\nAdopted and held before, and the check gave no verdict (1)\nNobody knows whether each is still held. This fails the build.\n  The team/rust/watched intent\n";

#[test]
fn a_fault_fails_the_run_only_when_it_is_new_to_the_records() {
    let [held, no_fault, fault, never] =
        [HELD, NO_FAULT, NOT_HELD, r#"{"applicable": false}"#].map(printed);
    let crash = exited(1, "", "KeyError\n");
    for (recorded, code) in [
        (&[][..], 0),
        (&[&held], 1),
        // It stays broken however often that is recorded.
        (&[&held, &fault], 1),
        (&[&held, &fault, &fault], 1),
        // That it was held is not forgotten when a later check could not tell.
        (&[&held, &no_fault], 1),
        (&[&held, &crash, &fault], 1),
        (&[&held, &never], 1),
        (&[&fault], 0),
        (&[&fault, &fault], 0),
        (&[&never], 0),
        // A check that only looks for faults never says "held", so a new fault counts.
        (&[&no_fault], 1),
        (&[&crash], 1),
        // It stops counting when somebody records it.
        (&[&no_fault, &fault], 0),
    ] {
        let (found, entry, text) = code_of_the_last(&[recorded, &[&fault]].concat());
        assert_eq!(found, code, "{recorded:?}");
        assert_eq!(entry["group"], "adopted_not_held", "{recorded:?}");
        assert!(text.contains(if code == 1 { BROKEN } else { NOT_YET }), "{recorded:?}: {text}");
        let was_held = recorded.contains(&&held);
        let standing = if was_held { "drifted" } else { "not_held" };
        assert_eq!(entry["standing"], standing, "{recorded:?}");
    }
}

#[test]
fn a_check_with_no_verdict_fails_the_run_only_when_the_intent_was_held_before() {
    let [held, no_fault, fault] = [HELD, NO_FAULT, NOT_HELD].map(printed);
    let crash = exited(1, "", "KeyError\n");
    for (recorded, code) in [
        (&[][..], 0),
        (&[&held], 2),
        (&[&held, &crash], 2),
        (&[&held, &fault], 2),
        (&[&no_fault], 0),
        (&[&crash], 0),
        (&[&fault], 0),
    ] {
        let (found, entry, text) = code_of_the_last(&[recorded, &[&crash]].concat());
        assert_eq!(found, code, "{recorded:?}");
        assert_eq!(entry["group"], "adopted_could_not_tell", "{recorded:?}");
        assert_eq!(text.contains(LOST), code == 2, "{recorded:?}: {text}");
        assert_eq!(
            text.contains("\nAdopted, and the check gave no verdict (1)\nNo record says that any of these was held, as it is asked now. This does not fail the build.\n"),
            code == 0,
            "{recorded:?}: {text}"
        );
    }
    // A verdict that nothing is wrong is a verdict.
    assert_eq!(code_of_the_last(&[&held, &no_fault]).0, 0);
}

#[test]
fn an_intent_that_asks_something_else_now_was_not_held_before() {
    let crash = exited(1, "", "KeyError\n");
    for recorded in [HELD, NO_FAULT] {
        let world = World::described();
        world.teach_check("watched", recorded);
        world.ok(&["adopt", "watched", "--apply"]);
        world.ok(&["check", "watched", "--apply"]);
        let file = in_catalogue("intents/team/rust/watched.toml");
        let text = world.desk.text(&file);
        world.desk.put(file, format!("strategy = \"Do more.\"\n{text}"));
        world.commit_catalogue();
        for ending in [printed(NOT_HELD), crash.clone()] {
            world.desk.programs.put("checks/watched.sh", move |_| ending.clone());
            assert_eq!(world.run(&["check", "watched"]).code, 0, "{recorded}");
        }
    }
}

#[test]
fn a_new_project_that_adopts_everything_does_not_fail_its_first_run() {
    let world = World::described();
    world.ok(&["adopt", "--all", "--apply"]);
    let text = world.ok(&["check"]);
    assert!(text.contains("\nAdopted, not held yet (1)\n"), "{text}");
    assert!(text.contains("\nAdopted, and the check gave no verdict (3)\n"), "{text}");
    world.ok(&["check", "--apply"]);
}

#[test]
fn only_what_the_codebase_adopted_decides_the_exit_code() {
    let crash = exited(1, "", "KeyError\n");
    for (adopted, code) in [
        (&[][..], 0),
        (&["broken"], 1),
        (&["lost"], 2),
        // That one is not held is known, whatever could not be told.
        (&["lost", "broken"], 1),
    ] {
        let world = World::described();
        world.teach_check("broken", HELD);
        world.teach_check("lost", HELD);
        world.ok(&["check", "--apply"]);
        if !adopted.is_empty() {
            world.ok(&[&["adopt", "--apply"], adopted].concat());
        }
        world.desk.programs.put("checks/broken.sh", |_| printed(NOT_HELD));
        let crash = crash.clone();
        world.desk.programs.put("checks/lost.sh", move |_| crash.clone());
        assert_eq!(world.run(&["check"]).code, code, "{adopted:?}");
    }
}

/// The answer of a check that found a fault.
const NOT_HELD: &str = r#"{"applicable": true, "followed": false, "evidence": ["It prints"]}"#;

/// The answer of a check that found nothing wrong and cannot show more.
const NO_FAULT: &str = r#"{"applicable": true, "followed": null, "signals": {"files_read": 12}, "evidence": ["No print macro is used, and that does not show tracing"], "locations": []}"#;

#[test]
fn a_check_that_finds_no_fault_could_not_tell_and_does_not_fail_the_run() {
    let world = World::described();
    world.teach_check("no-fault", NO_FAULT);
    world.ok(&["adopt", "no-fault", "--apply"]);
    let (code, report) = world.json(&["check", "--apply"]);
    assert_eq!((code, &report["exit_code"]), (0, &0.into()));
    let found = entry(&report, "team/rust/no-fault");
    assert_eq!(found["group"], "adopted_could_not_tell");
    assert_eq!(found["gave_verdict"], true);

    let (_, status) = world.json(&["status"]);
    let recorded = entry(&status, "team/rust/no-fault");
    assert_eq!(recorded["standing"], "could_not_tell");
    assert_eq!(recorded["group"], "needs_attention");
    assert_eq!(recorded["observation"]["found"], "could_not_tell");
    assert_eq!(
        recorded["observation"]["measures"],
        serde_json::json!([{"name": "files read", "value": 12}])
    );
    let note = "No print macro is used, and that does not show tracing.";
    assert_eq!(recorded["observation"]["note"], note);

    let text = world.ok(&["check", "no-fault"]);
    assert!(
        text.contains(&format!(
            "Adopted, and nothing was found wrong (1)\n  The team/rust/no-fault intent\n    team/rust/no-fault\n    {note}\n    Counted files read: 12.\n"
        )),
        "{text}"
    );
    let text = world.ok(&["status"]);
    assert!(
        text.contains("    The latest check could not tell whether this is held here.\n")
            && text.contains(&format!("    Counted files read: 12.\n    {note}\n")),
        "{text}"
    );

    // A check that gave no verdict is told apart.
    world.ok(&["adopt", "crashes", "--apply"]);
    let (_, report) = world.json(&["check"]);
    assert_eq!(entry(&report, "team/rust/crashes")["gave_verdict"], false);
    let text = world.run(&["check"]).out;
    assert!(text.contains("    No verdict. KeyError: no pattern"), "{text}");
    assert!(
        text.contains("\nNothing was found wrong in 1 other adopted intent. A check can look for faults in it but cannot show that it is held.\n"),
        "{text}"
    );
    assert!(!text.contains("team/rust/no-fault"), "{text}");
}

#[test]
fn what_a_person_has_to_judge_is_shown_with_its_places_and_not_recorded() {
    let world = World::described();
    world.move_to(&["apps/price"]);
    world.teach_program("asks", |order| {
        let answer = r#"{
          "applicable": true, "followed": null, "evidence": ["No fault was found"],
          "to_judge": [{ "text": "Is this input bounded?", "locations": [
            { "path": "$2/src/a.rs", "line": 1 }, { "path": "src/a.rs", "line": 2 },
            { "path": "src/a.rs", "line": 3 }, { "path": "src/a.rs", "line": 4 },
            { "path": "src/a.rs", "line": 5 }, { "path": "src/b.rs" }
          ]}]
        }"#;
        printed(answer.replace("$2", order.project.to_str().unwrap()))
    });
    let (_, report) = world.json(&["check", "--apply"]);
    let place = |path: &str, line: Option<u32>| serde_json::json!({"path": path, "line": line});
    let mut places: Vec<Value> =
        (1..=5).map(|line| place("apps/price/src/a.rs", Some(line))).collect();
    places.push(place("apps/price/src/b.rs", None));
    assert_eq!(
        entry(&report, "team/rust/asks")["to_judge"],
        serde_json::json!([{"text": "Is this input bounded?", "locations": places}])
    );
    assert_eq!(entry(&report, "team/rust/passes")["to_judge"], serde_json::json!([]));
    assert!(!world.records().contains("Is this input bounded?"));

    let text = world.ok(&["check"]);
    assert!(
        text.contains(
            "
For a person to judge (1)
  The team/rust/asks intent
    team/rust/asks
    Is this input bounded?
      apps/price/src/a.rs:1
      apps/price/src/a.rs:2
      apps/price/src/a.rs:3
      apps/price/src/a.rs:4
      apps/price/src/a.rs:5
      and 1 more. To see all of them, run `assay check team/rust/asks`.

"
        ),
        "{text}"
    );
    let text = world.ok(&["check", "team/rust/asks"]);
    assert!(
        text.contains("      apps/price/src/a.rs:5\n      apps/price/src/b.rs\n"),
        "{text}"
    );
}

#[test]
fn a_null_verdict_that_does_not_say_why_is_no_verdict() {
    let world = World::described();
    world.teach_check("silent", r#"{"applicable": true, "followed": null, "evidence": []}"#);
    world.ok(&["adopt", "silent", "--apply"]);
    let (_, report) = world.json(&["check", "silent"]);
    assert_eq!(entry(&report, "team/rust/silent")["gave_verdict"], false);
    assert_eq!(
        note(&report, "team/rust/silent"),
        "The check could not tell, and did not say why."
    );
}

/// The first line of a count of the intents nothing is recorded about.
const NO_CHECK_COUNT: &str = "more intents for this codebase have no check and no decision. List them with `assay status --all`.";

#[test]
fn every_way_an_intent_can_stand_has_its_own_word() {
    // The word, what was decided, what was found, and what else the
    // observation says.
    let ways = [
        ("held", "adopted", "borneOut", ""),
        ("held_undecided", "", "borneOut", ""),
        ("not_held", "adopted", "notBorneOut", ""),
        ("drifted", "adopted", "notBorneOut", "o:heldBefore true ;"),
        ("could_not_tell", "adopted", "undetermined", ""),
        ("not_checked", "adopted", "", ""),
        ("intent_changed", "adopted", "borneOut", "o:intentFingerprint 'sha256:0' ;"),
        ("deferred", "deferred", "", ""),
        ("declined", "declined", "", ""),
        ("does_not_apply", "", "doesNotApply", ""),
        ("no_record", "", "", ""),
    ];
    let world = World::new();
    let keys = ways.map(|(word, ..)| format!("team/stands-{word}"));
    world.teach(&keys.each_ref().map(|key| (key.as_str(), "")));
    let mut records = String::from(
        "@prefix i: <https://vetzal.com/ns/intent#> .
         @prefix o: <https://vetzal.com/ns/observation#> .
         @prefix intent: <https://vetzal.com/id/intent/> .
         @prefix codebase: <https://vetzal.com/id/codebase/> .
         @prefix observation: <https://vetzal.com/id/observation/> .
         codebase:rates a i:Codebase .\n",
    );
    for (word, decided, found, more) in ways {
        if !decided.is_empty() {
            records.push_str(&format!(
                "intent:local.rates.{word} a i:Intent ; i:specializes intent:team.stands-{word} ;
                   i:appliesIn codebase:rates ; i:stance i:{decided} .\n"
            ));
        }
        if !found.is_empty() {
            records.push_str(&format!(
                "observation:{word} a o:Observation ; o:of intent:team.stands-{word} ;
                   o:inCodebase codebase:rates ; {more} o:found o:{found} .\n"
            ));
        }
    }
    world.write(".intent/records.ttl", &records);

    for ((word, ..), key) in ways.iter().zip(&keys) {
        let (_, shown) = world.json(&["show", key]);
        assert_eq!(shown["intent"]["standing"], *word, "{key}");
    }
}

#[test]
fn what_nothing_checks_and_nobody_decided_about_is_counted_and_listed() {
    let world = World::described();
    world.teach(&[
        ("team/broad", "category = \"delivery\""),
        ("team/narrowed", ""),
        (
            "team/rust/narrow",
            "relations = [{ type = \"specializes\", target = \"team/narrowed\" }]",
        ),
        (
            "team/python/other",
            "relations = [{ type = \"specializes\", target = \"team/broad\" }]",
        ),
    ]);
    world.ok(&["check", "--apply"]);

    let (_, status) = world.json(&["status"]);
    assert_eq!(
        status["no_record"],
        serde_json::json!([
            {"key": "team/broad", "title": "The team/broad intent", "category": "delivery", "why": "no_check"},
            {"key": "team/unchecked", "title": "Have no check", "category": "testing", "why": "no_check"},
            {"key": "team/rust/narrow", "title": "The team/rust/narrow intent", "category": null, "why": "no_check"},
        ])
    );
    assert_eq!(status["version"], 1);
    assert_eq!(world.json(&["check"]).1["no_record"], status["no_record"]);

    for command in ["status", "check"] {
        let text = world.ok(&[command]);
        assert!(text.ends_with(&format!("\n\n3 {NO_CHECK_COUNT}\n")), "{text}");
        assert!(!text.contains("team/broad"), "{text}");
    }
    let text = world.ok(&["status", "--all"]);
    assert!(
        text.ends_with(
            "\n\nNo check and no decision (3)
  Delivery
    The team/broad intent
      team/broad
  Testing
    Have no check
      team/unchecked
  No category
    The team/rust/narrow intent
      team/rust/narrow
"
        ),
        "{text}"
    );
    assert!(!text.contains("status --all"), "{text}");

    // A decision is a record.
    world.ok(&["adopt", "broad", "narrow", "--apply"]);
    world.ok(&["defer", "unchecked", "--reason", "Next year.", "--apply"]);
    assert!(no_record(&world.json(&["status"]).1).is_empty());
    assert!(!world.ok(&["status"]).contains("no decision"));
}

#[test]
fn a_check_with_no_result_recorded_is_said_until_one_is() {
    let world = World::described();
    let (_, status) = world.json(&["status"]);
    assert_eq!(
        no_record(&status),
        [
            "team/unchecked: no_check",
            "team/rust/crashes: no_result",
            "team/rust/fails: no_result",
            "team/rust/leaves-the-catalogue: no_result",
            "team/rust/never-applies: no_result",
            "team/rust/passes: no_result",
            "team/rust/prints-garbage: no_result",
            "team/general: no_result",
            "team/rust/shows-settings: no_result",
        ]
    );
    let text = world.ok(&["status"]);
    assert!(
        text.ends_with(
            "\n1 more intent for this codebase has no check and no decision. List it with `assay status --all`.
8 more intents have a check, with no result recorded here and no decision. Record what the checks find with `assay check --apply`.\n"
        ),
        "{text}"
    );
    assert!(
        world
            .ok(&["status", "--all"])
            .contains("A check with no result recorded here, and no decision (8)\n  Testing\n")
    );

    // A run says it only of what it did not look at.
    let (_, report) = world.json(&["check", "rust/passes"]);
    assert!(!no_record(&report).contains(&"team/rust/passes: no_result".into()));
    assert_eq!(no_record(&report).len(), 8);
    assert_eq!(no_record(&world.json(&["check"]).1), ["team/unchecked: no_check"]);

    world.ok(&["check", "--apply"]);
    assert_eq!(no_record(&world.json(&["status"]).1), ["team/unchecked: no_check"]);
}

/// A record of an intent that has a check for Rust, with this status.
fn checked_with_status(status: &str) -> String {
    format!(
        "status = \"{status}\"\nevidence = [{{ language = \"rust\", run = \"checks/pass.sh\" }}]"
    )
}

#[test]
fn an_intent_that_should_no_longer_guide_work_is_not_checked_unless_it_is_named_or_adopted() {
    let world = World::described();
    let missing = no_record(&world.json(&["status"]).1);
    let of_python =
        "status = \"deprecated\"\nevidence = [{ language = \"python\", run = \"checks/pass.sh\" }]";
    world.teach(&[
        ("team/contradicted", &checked_with_status("contradicted")),
        ("team/declined", &checked_with_status("deprecated")),
        ("team/deferred", &checked_with_status("deprecated")),
        ("team/deprecated", &checked_with_status("deprecated")),
        ("team/rust/superseded", &checked_with_status("superseded")),
        // Nothing here checks these, so they are not said to be left out.
        ("team/of-python", of_python),
        ("team/unchecked-too", "status = \"deprecated\""),
    ]);
    // Nothing is missing when nobody decides about one.
    assert_eq!(no_record(&world.json(&["status"]).1), missing);
    world.ok(&[
        "decline",
        "team/declined",
        "--reason",
        "Not here.",
        "--apply",
    ]);
    world.ok(&[
        "defer",
        "team/deferred",
        "--reason",
        "Next year.",
        "--apply",
    ]);

    let (_, report) = world.json(&["check", "--apply"]);
    assert_eq!(
        groups(&report, "left_out"),
        [
            "team/contradicted: retired",
            "team/declined: declined",
            "team/deferred: deferred",
            "team/deprecated: retired",
            "team/rust/superseded: retired",
        ]
    );
    let looked_at = groups(&report, "intents");
    assert!(!looked_at.iter().any(|one| one.contains("team/deprecated")), "{looked_at:?}");
    assert!(!world.records().contains("deprecated"));
    let text = world.ok(&["check"]);
    assert!(text.contains("\nNot checked: 1 declined, 1 put off, 3 retired.\n"), "{text}");

    // A person who names one asks for it.
    let (_, report) = world.json(&["check", "team/deprecated"]);
    assert_eq!(groups(&report, "intents"), ["team/deprecated: undecided_held"]);
    // One that was adopted is a promise of this codebase.
    world.ok(&["adopt", "team/deprecated", "--apply"]);
    let (_, report) = world.json(&["check"]);
    assert_eq!(entry(&report, "team/deprecated")["group"], "adopted_held");
    assert_eq!(groups(&report, "left_out").len(), 4);
}

#[test]
fn an_intent_that_should_no_longer_guide_work_is_adopted_only_by_name() {
    let world = World::described();
    world.teach(&[("team/old", &checked_with_status("active"))]);
    world.ok(&["check", "team/old", "--apply"]);
    let (_, report) = world.json(&["adopt", "--held"]);
    assert_eq!(changed(&report), ["team/old"]);

    world.teach(&[("team/old", &checked_with_status("superseded"))]);
    let (_, report) = world.json(&["adopt", "--held"]);
    assert_eq!(changed(&report), [""; 0]);
    let text = world.ok(&["adopt", "--held"]);
    assert_eq!(
        text,
        "There is nothing to adopt. No check found an intent held here that is not decided about and that should still guide work.\n"
    );
    let (_, report) = world.json(&["adopt", "--all"]);
    assert_eq!(changed(&report), FOR_RUST);
    let (_, report) = world.json(&["adopt", "team/old"]);
    assert_eq!(changed(&report), ["team/old"]);
}

#[test]
fn an_intent_that_was_checked_before_it_was_retired_needs_no_attention() {
    let world = World::described();
    let record = |status: &str, check: &str| {
        format!(
            "status = \"{status}\"\nevidence = [{{ language = \"rust\", run = \"checks/{check}.sh\" }}]"
        )
    };
    let teach = |status: &str| {
        world.teach(&[
            ("team/was-held", &record(status, "pass")),
            ("team/was-not-held", &record(status, "fail")),
        ]);
    };
    teach("active");
    world.ok(&["check", "team/was-held", "team/was-not-held", "--apply"]);
    let group =
        |key: &str| entry(&world.json(&["status"]).1, key)["group"].as_str().unwrap().to_owned();
    assert_eq!(group("team/was-held"), "needs_attention");

    teach("deprecated");
    for key in ["team/was-held", "team/was-not-held"] {
        assert_eq!(group(key), "set_aside", "{key}");
    }
    let text = world.ok(&["status"]);
    const RETIRED: &str = "Its status says that it should no longer guide work, and this codebase has not adopted it.";
    assert!(text.contains("\nDeclined, put off or retired (2)\n"), "{text}");
    assert!(text.contains(&format!("    Held here. {RETIRED}\n")), "{text}");
    assert!(text.contains(&format!("    Not held here. {RETIRED}\n")), "{text}");
    assert!(!text.contains("Needs attention"), "{text}");
    assert_eq!(changed(&world.json(&["adopt", "--held"]).1), [""; 0]);

    // Whoever names it can still adopt it, and then it counts like any other.
    world.ok(&["adopt", "team/was-held", "--apply"]);
    assert_eq!(group("team/was-held"), "held");
}

#[test]
fn status_is_told_whatever_the_codebase_is_written_in() {
    let world = World::adopting(&["fails"]);
    world.remove("Cargo.toml");
    let output = world.run(&["status", "--all"]);
    assert_eq!(output.code, 0);
    assert!(output.out.contains("team/rust/fails"));
    let notice = output.err;
    assert!(
        notice.contains("Which other intents are for this codebase is not known")
            && notice.contains("ecosystems = [\"rust\"]"),
        "{notice}"
    );
    let (_, status) = world.json(&["status"]);
    assert_eq!(status["no_record"], Value::Null);
    assert_eq!(entry(&status, "team/rust/fails")["looked_at_through"], Value::Null);
    let (_, shown) = world.json(&["show", "fails"]);
    assert_eq!(shown["intent"]["looked_at_through"], Value::Null);

    world.write("assay.toml", "ecosystems = [\"python\"]\n");
    assert_eq!(
        no_record(&world.json(&["status"]).1),
        [
            "team/unchecked: no_check",
            "team/python/passes: no_result",
            "team/general: no_result"
        ]
    );
}

#[test]
fn nothing_is_written_until_it_is_asked_for() {
    let world = World::described();
    let before = world.records();
    for plan in [
        &["check"][..],
        &["adopt", "rust/passes"],
        &["decline", "fails", "--reason", "Not here."],
        &["init", "--name", "Another name"],
    ] {
        let output = world.run(plan);
        assert_eq!(output.code, 0);
        assert!(output.err.contains("run it again with --apply"), "{plan:?}");
        assert!(output.out.contains(".intent/"), "{plan:?}");
        assert_eq!(world.records(), before, "{plan:?}");
    }
    // Nothing but the records differs from what was committed.
    let stands = |folder: &str, scope| {
        world.computer().revisions().revision(Path::new(folder), scope).unwrap()
    };
    let at = |folder: &str| Revision::At(world.head(folder));
    assert_eq!(stands(CODEBASE, Scope::Without(".intent")), at(CODEBASE));
    assert_eq!(stands(CODEBASE, Scope::Whole), Revision::NextAfter(world.head(CODEBASE)));
    assert_eq!(stands(CATALOGUE, Scope::Whole), at(CATALOGUE));
}

#[test]
fn recording_the_same_run_twice_changes_only_the_time() {
    let world = World::adopting(&["fails"]);
    let without_times = |records: &str| -> String {
        records
            .lines()
            .filter(|line| !line.contains("observedAt"))
            .map(|l| format!("{l}\n"))
            .collect()
    };
    world.ok(&["check", "--apply"]);
    let first = world.records();
    let later = "2026-12-05T08:00:00Z".parse().unwrap();
    world.computer().set_time(later);
    world.ok(&["check", "--apply"]);
    let second = world.records();
    assert_eq!(without_times(&second), without_times(&first));
    assert!(first.contains("observedAt") && !first.contains("2026-12-05T08:00:00Z"));
    assert!(second.contains("2026-12-05T08:00:00Z") && !second.contains("2026-12-04T12:00:00Z"));

    let (_, status) = world.json(&["status"]);
    let observation = &entry(&status, "team/rust/fails")["observation"];
    assert_eq!(observation["found"], "not_held");
    assert_eq!(observation["by"], concat!("assay ", env!("CARGO_PKG_VERSION")));
    assert_eq!(observation["findings"][0]["path"], "src/main.rs");
    assert_eq!(observation["findings"][0]["line"], 3);
    assert_eq!(observation["measures"][0]["name"], "print macros");
    assert_eq!(observation["doubts"].as_array().unwrap().len(), 0);
}

#[test]
fn times_are_recorded_and_shown_in_utc_to_the_second_and_decisions_by_their_date_in_utc() {
    let world = World::described();
    // Three hours before UTC it is still 5 December.
    world
        .computer()
        .set_time("2026-12-05T21:00:07.999999999-03:00".parse().unwrap());
    world.ok(&["adopt", "general", "--apply"]);
    world.ok(&["check", "general", "--apply"]);
    let records = world.records();
    assert!(
        records.contains("o:observedAt \"2026-12-06T00:00:07Z\"^^xsd:dateTime"),
        "{records}"
    );
    assert!(records.contains("dcterms:date \"2026-12-06\"^^xsd:date"), "{records}");
    let status = world.json(&["status"]).1;
    let general = entry(&status, "team/general");
    assert_eq!(general["observation"]["at"], "2026-12-06T00:00:07Z");
    assert_eq!(general["decision"]["on"], "2026-12-06");

    // A record written by hand can have another offset and a fraction of a second.
    let path = in_codebase(".intent/observations.ttl");
    let text = world.desk.text(&path);
    world.write(
        ".intent/observations.ttl",
        &text.replace("2026-12-06T00:00:07Z", "2026-12-06T23:30:59.75-05:00"),
    );
    let status = world.json(&["status"]).1;
    assert_eq!(entry(&status, "team/general")["observation"]["at"], "2026-12-07T04:30:59Z");
}

#[test]
fn a_run_records_where_the_codebase_and_the_catalogue_stood() {
    let world = World::described();
    let (code, catalogue) = (world.commit_codebase(), world.head(CATALOGUE));
    world.ok(&["check", "--apply"]);
    // A change to the records is not a change to the code.
    world.ok(&["check", "--apply"]);
    let seen =
        |world: &World| entry(&world.json(&["status"]).1, "team/general")["observation"].clone();
    assert_eq!(seen(&world)["revision"]["at"], code);
    assert_eq!(seen(&world)["catalogue_revision"]["at"], catalogue);

    world.write("src/main.rs", "fn main() {\n    run();\n}\n");
    world.ok(&["check", "--apply"]);
    assert_eq!(seen(&world)["revision"]["next_after"], code);
    let committed = world.commit_codebase();
    let settled = world.ok(&["resolve"]);
    assert!(settled.contains("8 of 8 pointers can be settled"), "{settled}");
    assert_eq!(seen(&world)["revision"]["next_after"], code);
    world.ok(&["resolve", "--apply"]);
    assert_eq!(seen(&world)["revision"]["at"], committed);
    assert!(world.ok(&["resolve"]).contains("There is nothing to settle"));
}

#[test]
fn the_catalogue_is_read_from_its_commit_unless_its_files_are_asked_for() {
    let world = World::described();
    let first = world.head(CATALOGUE);
    world
        .desk
        .put(in_catalogue("packs/rust/checks/passes.sh"), fixture("checks/fail.sh"));

    let standing = |arguments: &[&str]| {
        let (_, report) = world.json(&[&["check", "rust/passes"], arguments].concat());
        let observation = entry(&report, "team/rust/passes")["observation"].clone();
        (observation["found"].clone(), observation["catalogue_revision"].clone())
    };
    assert_eq!(standing(&[]), ("held".into(), serde_json::json!({"at": first})));
    let output = world.run(&["check"]);
    assert!(output.err.contains("not committed. They were not used"));
    assert_eq!(
        standing(&["--working-files"]),
        ("not_held".into(), serde_json::json!({"next_after": first}))
    );

    let second = world.commit_catalogue();
    assert_eq!(standing(&[]), ("not_held".into(), serde_json::json!({"at": second})));
    assert_eq!(
        standing(&["--catalogue-revision", &first[..7]]),
        ("held".into(), serde_json::json!({"at": first}))
    );
    assert!(
        world
            .refused(&["check", "--catalogue-revision", "v9"])
            .contains("no commit 'v9'")
    );
}

#[test]
fn a_reason_that_intents_share_reads_as_one_in_their_own_words() {
    let world = World::described();
    let words = "Nobody can tell what went wrong.";
    let review =
        "evidence = [{ type = \"static-check\", language = \"rust\", run = \"checks/pass.sh\" }]";
    let teach = |threat: &str| {
        world.teach(&[("team/rust/told", &format!("{threat}\n{review}"))]);
    };
    teach(&format!("threat = \"{words}\""));
    world.ok(&["check", "--apply"]);
    let standing = |world: &World| {
        let (_, report) = world.json(&["status"]);
        report["intents"].clone()
    };
    let before = (world.ok(&["show", "told"]), standing(&world));
    assert!(before.0.contains(words), "{}", before.0);

    let claim = |text: &str| {
        let file = in_catalogue("claims/telling/nobody-can-tell.toml");
        let entry = format!(
            "[[reworded]]\nintent = \"team/rust/told\"\nwas = \"{words}\"\nas = \"{words}\"\n"
        );
        world.desk.put(file, format!("kind = \"threat\"\ntext = \"{text}\"\n\n{entry}"));
    };
    claim(words);
    // A claim file is a part of the catalogue that is read from its commit.
    let output = world.run(&["status"]);
    assert!(output.err.contains("changes that are not committed"), "{output:?}");
    teach("threat = { claim = \"telling/nobody-can-tell\" }");
    assert_eq!((world.ok(&["show", "told"]), standing(&world)), before);

    claim("Nobody can tell anything.");
    world.commit_catalogue();
    assert!(world.ok(&["show", "told"]).contains("Nobody can tell anything."));
    assert_ne!(standing(&world), before.1);
}

#[test]
fn a_catalogue_that_is_not_a_checkout_needs_working_files() {
    let world = World::described();
    let plain = "/work/plain";
    world.desk.put_fixture(plain);
    let error = world.refused(&["check", "--catalogue", plain]);
    assert!(error.contains("add --working-files"), "{error}");
    world.ok(&["check", "--catalogue", plain, "--working-files"]);
}

#[test]
fn a_missing_catalogue_says_how_to_name_one() {
    let mut world = World::described();
    world.desk.catalogue = None;
    assert!(world.refused(&["status"]).contains("--catalogue DIR"));
}

#[test]
fn what_cannot_be_opened_says_what_to_name_in_its_place() {
    let world = World::described();
    world.write("notes.md", "Ours");
    let file = in_codebase("notes.md");
    assert_eq!(
        world.refused(&["status", "--repo", &file]),
        format!("error: {file} is not a folder. Name the folder of the codebase with --repo DIR\n")
    );
    let said = world.refused(&["status", "--repo", "/nowhere"]);
    assert!(
        said.starts_with(
            "error: the folder /nowhere cannot be read. Name the folder of the codebase with --repo DIR: "
        ),
        "{said}"
    );
    let said = world.refused(&["status", "--catalogue", "/nowhere"]);
    assert!(
        said.starts_with("error: the catalogue folder /nowhere cannot be read. Name a checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one: "),
        "{said}"
    );

    let files = &world.computer().files;
    files.put("/work/empty/README.md", "Nothing yet.");
    let empty = ["status", "--catalogue", "/work/empty"];
    let on_disk = [&empty[..], &["--working-files"]].concat();
    const NO_FOLDER: &str = "error: the catalogue has no intents folder, so it is not a catalogue of intents. Name a checkout of the catalogue with --catalogue DIR, or set ALLOY_CATALOGUE_DIR to one";
    const UNREADABLE: &str = "error: the catalogue has no intent that can be read. To see what is wrong with its files, run: assay validate --catalogue DIR";
    // What is not committed can be what is missing.
    const COMMITTED: &str =
        ". Only what is committed was read. To read the files as they are, add --working-files";
    world.computer().commit("/work/empty");
    assert_eq!(world.refused(&empty), format!("{NO_FOLDER}{COMMITTED}\n"));
    assert_eq!(world.refused(&on_disk), format!("{NO_FOLDER}\n"));
    files.put("/work/empty/intents/team/broken.toml", "title = ");
    world.computer().commit("/work/empty");
    assert_eq!(world.refused(&empty), format!("{UNREADABLE}{COMMITTED}\n"));
    assert_eq!(world.refused(&on_disk), format!("{UNREADABLE}\n"));
}

#[test]
fn what_was_set_aside_is_not_checked_unless_it_is_named() {
    let world = World::described();
    world.ok(&[
        "decline",
        "fails",
        "--reason",
        "It is run by hand.",
        "--apply",
    ]);
    world.ok(&["defer", "crashes", "--reason", "Next year.", "--apply"]);
    let (code, report) = world.json(&["check"]);
    assert_eq!(code, 0);
    assert_eq!(
        groups(&report, "left_out"),
        ["team/rust/crashes: deferred", "team/rust/fails: declined"]
    );
    assert!(!groups(&report, "intents").iter().any(|entry| entry.contains("fails")));

    let (code, report) = world.json(&["check", "fails"]);
    assert_eq!(groups(&report, "intents"), ["team/rust/fails: set_aside"]);
    assert_eq!(code, 0);
}

#[test]
fn a_check_that_gives_no_verdict_says_why_without_naming_this_computer() {
    let world = World::described();
    let (_, report) = world.json(&["check", "--apply"]);
    assert_eq!(
        note(&report, "team/rust/crashes"),
        "KeyError: no pattern for src/main.rs in the settings."
    );
    assert!(
        note(&report, "team/rust/prints-garbage").starts_with("The check did not print a verdict")
    );
    assert_eq!(
        note(&report, "team/rust/leaves-the-catalogue"),
        "The check ../outside.sh is not a path inside the catalogue."
    );
    world.assert_no_place_is_recorded();
}

#[test]
fn what_a_check_says_of_the_home_folder_does_not_name_it() {
    let world = World::described();
    world.computer().set_user("robin", "/home/robin");
    world.teach_check(
        "homely",
        r#"{"applicable": true, "followed": true, "evidence": ["It read /home/robin/.config"]}"#,
    );
    let (_, report) = world.json(&["check", "homely", "--apply"]);
    assert_eq!(note(&report, "team/rust/homely"), "It read ~/.config.");
    assert!(!world.records().contains("/home/robin"));
}

#[test]
fn a_check_that_never_ends_is_stopped() {
    let world = World::new();
    world.write("go.mod", "module rate\n");
    // It is given the time that a person named, and takes all of it.
    let takes = |seconds: u64| {
        world.desk.programs.put("checks/hang.sh", move |order| {
            assert_eq!(order.time_limit, Duration::from_secs(seconds));
            Ending::Stopped
        });
    };
    takes(1);
    let (code, report) = world.json(&["check", "hangs", "--timeout", "1"]);
    assert_eq!(code, 0);
    assert_eq!(entry(&report, "team/go/hangs")["gave_verdict"], false);
    assert_eq!(
        note(&report, "team/go/hangs"),
        "The check took longer than 1 second and was stopped."
    );
    takes(90);
    let (_, report) = world.json(&["check", "hangs", "--timeout", "90"]);
    assert_eq!(
        note(&report, "team/go/hangs"),
        "The check took longer than 90 seconds and was stopped."
    );
}

/// The answer of a check that found the intent held.
const HELD: &str = r#"{"applicable": true, "followed": true}"#;

#[test]
fn a_check_that_fails_without_a_reason_gives_its_exit_code() {
    let world = World::new();
    let found = |ending: Ending| {
        world.teach_program("stumbles", move |_| ending.clone());
        let (_, report) = world.json(&["check", "stumbles"]);
        assert_eq!(entry(&report, "team/rust/stumbles")["gave_verdict"], false);
        note(&report, "team/rust/stumbles").to_owned()
    };
    // What it printed is no verdict, because it did not end well.
    assert_eq!(
        found(exited(3, HELD, "")),
        "The check ended with exit code 3 and gave no reason."
    );
    let by_a_signal = Ending::Exited {
        code: None,
        output: Some(HELD.into()),
        errors: String::new(),
    };
    assert_eq!(found(by_a_signal), "The check was ended by a signal and gave no reason.");
}

#[test]
fn a_check_that_prints_too_much_gives_no_verdict() {
    let world = World::new();
    world.teach_program("floods", |_| Ending::Exited {
        code: Some(0),
        output: None,
        errors: String::new(),
    });
    let (_, report) = world.json(&["check", "floods"]);
    assert_eq!(entry(&report, "team/rust/floods")["gave_verdict"], false);
    assert_eq!(note(&report, "team/rust/floods"), "The check printed more than 16 MB.");
}

#[test]
fn a_check_that_cannot_be_started_says_so() {
    let world = World::new();
    // The words of a system can have a place of this computer in them.
    world.teach_program("unstartable", |order| {
        Ending::NotStarted(format!("{} has no interpreter", order.program.display()))
    });
    let (_, report) = world.json(&["check", "unstartable"]);
    assert_eq!(entry(&report, "team/rust/unstartable")["gave_verdict"], false);
    assert_eq!(
        note(&report, "team/rust/unstartable"),
        "The check checks/unstartable.sh could not be started: checks/unstartable.sh has no interpreter."
    );

    world
        .computer()
        .files
        .set_executable(in_catalogue("checks/unstartable.sh"), false);
    world.commit_catalogue();
    let (_, report) = world.json(&["check", "unstartable"]);
    assert_eq!(
        note(&report, "team/rust/unstartable"),
        "The check checks/unstartable.sh could not be started: permission denied."
    );
}

#[test]
fn a_check_is_given_what_the_settings_say() {
    let world = World::described();
    world.write(
        "assay.toml",
        "[check.shows-settings]\npattern = \"rate\"\nnames = [1, 2, 3]\nstrict = true\n",
    );
    let (_, report) = world.json(&["check", "shows-settings"]);
    let measures = &entry(&report, "team/rust/shows-settings")["observation"]["measures"];
    // Text counts nothing, so `pattern` has no measure.
    assert_eq!(
        *measures,
        serde_json::json!([{"name": "names", "value": 3}, {"name": "strict", "value": true}])
    );
    assert!(world.ok(&["show", "shows-settings"]).contains("pattern = \"rate\""));
}

#[test]
fn settings_that_make_no_sense_are_refused_by_name() {
    let world = World::described();
    for (settings, words) in [
        ("[check.pases]\nx = 1\n", "'pases'"),
        ("[check.pases]\nx = 1\n", "team/rust/passes"),
        ("[checks.fails]\nx = 1\n", "checks"),
        ("ecosystems = [\"cobol\"]\n", "'cobol'"),
        ("leave_out = [\"prototypes\"]\n", "'prototypes', which does not exist"),
        (
            "leave_out = [\"src\"]\necosystems = [\"rust\"]\n",
            "both ecosystems and leave_out",
        ),
        ("[check.fails]\n[check.\"team/rust/fails\"]\n", "another table"),
    ] {
        world.write("assay.toml", settings);
        let error = world.refused(&["check"]);
        assert!(error.contains("assay.toml") && error.contains(words), "{error}");
    }
}

#[test]
fn the_ecosystems_come_from_the_catalogue_or_from_the_settings() {
    let world = World::described();
    let ecosystems = |world: &World| world.json(&["check"]).1["ecosystems"].clone();
    assert_eq!(ecosystems(&world), serde_json::json!(["rust"]));
    world.write("uv.lock", "");
    assert_eq!(ecosystems(&world), serde_json::json!(["python", "rust", "uv"]));
    // One intent with a check for each language is held only when both say so.
    let (_, report) = world.json(&["check", "general"]);
    assert_eq!(entry(&report, "team/general")["group"], "undecided_not_held");

    world.write("assay.toml", "ecosystems = [\"uv\"]\n");
    assert_eq!(ecosystems(&world), serde_json::json!(["python", "uv"]));

    world.remove("assay.toml");
    world.remove("uv.lock");
    world.remove("Cargo.toml");
    assert!(world.refused(&["check"]).contains("ecosystems = [\"rust\"]"));
    // Reading about an intent does not need to know.
    assert!(world.ok(&["show", "fails"]).contains("Whether it runs here is not known"));
}

#[test]
fn a_codebase_with_no_ecosystems_on_purpose_has_the_general_intents_and_no_checks() {
    let world = World::described();
    world.write("assay.toml", "ecosystems = []\n");
    let (code, report) = world.json(&["check"]);
    assert_eq!(code, 0);
    assert_eq!(report["ecosystems"], serde_json::json!([]));
    assert_eq!(report["projects"], serde_json::json!([{"folder": ".", "ecosystems": []}]));
    assert_eq!(report["intents"], serde_json::json!([]));
    let text = world.ok(&["check"]);
    assert!(text.contains("\nChecked 0 intents for no ecosystem, "), "{text}");
    let general = ["team/unchecked: no_check", "team/general: no_check"];
    assert_eq!(no_record(&report), general);
    assert_eq!(no_record(&world.json(&["status"]).1), general);
}

#[test]
fn each_project_is_checked_for_what_it_is_written_in() {
    let world = World::described();
    world.write("crates/price/Cargo.toml", "[package]\n");
    world.write("apps/report/uv.lock", "");
    world.write("prototypes/go.mod", "module old\n");
    world.write("assay.toml", "leave_out = [\"prototypes\"]\n");
    let (_, report) = world.json(&["check"]);
    assert_eq!(report["ecosystems"], serde_json::json!(["python", "rust", "uv"]));
    assert_eq!(
        report["projects"],
        serde_json::json!([
            {"folder": ".", "ecosystems": ["rust"]},
            {"folder": "apps/report", "ecosystems": ["python", "uv"]},
        ])
    );
    // It is held in Rust at the root, and not in Python.
    let general = entry(&report, "team/general");
    assert_eq!(general["group"], "undecided_not_held");
    assert_eq!(general["observation"]["note"], "In apps/report: 1 print macro is used.");
    assert_eq!(general["observation"]["findings"][0]["path"], "apps/report/src/main.rs");
    assert_eq!(entry(&report, "team/python/passes")["group"], "undecided_held");
    // Only the root was asked this.
    assert_eq!(note(&report, "team/rust/fails"), "1 print macro is used.");

    let text = world.ok(&["check"]);
    assert!(
        text.starts_with("Rate card\nChecked 9 intents, on the next commit after "),
        "{text}"
    );
    assert!(
        text.contains("\nLooked in:\n  The root: rust\n  apps/report: python, uv\n\n"),
        "{text}"
    );
    assert!(
        world
            .ok(&["show", "general"])
            .contains("for python, from the python pack. It runs here.")
    );
    assert!(
        no_record(&world.json(&["status"]).1).contains(&"team/python/passes: no_result".into())
    );
}

#[test]
fn one_project_at_the_root_is_told_in_one_line() {
    let text = World::described().ok(&["check"]);
    assert!(text.starts_with("Rate card\nChecked 8 intents for rust, at "), "{text}");
    assert!(!text.contains("Looked in"), "{text}");
}

#[test]
fn places_in_a_project_below_the_root_are_told_from_the_root() {
    let world = World::described();
    world.move_to(&["apps/price"]);
    // It names its places in full, which a check should not do, and in part.
    world.teach_program("places", |order| {
        let answer = r#"{
          "applicable": true, "followed": false,
          "signals": { "print_macros": [
            { "macro": "print", "where": "$2/src/a.rs:3" }, { "macro": "dbg", "where": "src/b.rs:4" }
          ] },
          "evidence": ["$2/src/a.rs prints, in $2"],
          "locations": [{ "path": "$2/src/a.rs", "line": 3 }, { "path": "src/b.rs", "line": 4 }]
        }"#;
        printed(answer.replace("$2", order.project.to_str().unwrap()))
    });
    let (_, report) = world.json(&["check", "places", "--apply"]);
    let found = &entry(&report, "team/rust/places")["observation"];
    let finding = |path, line, value| {
        serde_json::json!({
            "kind": "print macro", "value": value, "path": path, "line": line, "detail": null
        })
    };
    assert_eq!(
        found["findings"],
        serde_json::json!([
            finding("apps/price/src/a.rs", 3, "print"),
            finding("apps/price/src/b.rs", 4, "dbg"),
        ])
    );
    assert_eq!(found["note"], "In apps/price: src/a.rs prints, in apps/price.");
    world.assert_no_place_is_recorded();
    let text = world.ok(&["check", "places"]);
    assert!(text.contains("\nLooked in:\n  apps/price: rust\n"), "{text}");

    // A check that gives no verdict does not name this computer either.
    let (_, report) = world.json(&["check", "crashes"]);
    assert_eq!(
        note(&report, "team/rust/crashes"),
        "In apps/price: KeyError: no pattern for src/main.rs in the settings."
    );
}

/// Add an intent for Rust that asks for these rules of a linter.
fn teach_rules(world: &World, name: &str, tool: &str, rules: &[&str]) {
    let evidence = format!(
        "evidence = [{{ type = \"lint\", language = \"rust\", tool = \"{tool}\", rules = {rules:?}, description = \"Nothing stops the process.\", required = true }}]"
    );
    world.teach(&[(&format!("team/rust/{name}"), &evidence)]);
}

#[test]
fn rules_of_a_linter_are_looked_for_in_the_settings_and_recorded_like_any_check() {
    let world = World::described();
    teach_rules(&world, "lint", "clippy", &["unwrap_used", "panic"]);
    world.ok(&["adopt", "lint", "--apply"]);
    world.write("Cargo.toml", "[package]\n[lints.clippy]\nunwrap_used = \"allow\"\n");
    let (code, report) = world.json(&["check", "lint", "--apply"]);
    let lint = entry(&report, "team/rust/lint");
    assert_eq!((code, &lint["group"]), (0, &"adopted_not_held".into()));
    assert_eq!(
        lint["observation"]["note"],
        "Cargo.toml switches off unwrap_used with \"allow\". Change that to \"warn\" or \"deny\". Cargo.toml does not set panic. Add panic = \"warn\" under [lints.clippy]."
    );
    assert_eq!(
        lint["observation"]["findings"],
        serde_json::json!([
            {"kind": "rule not set", "value": "panic", "path": "Cargo.toml", "line": null, "detail": null},
            {"kind": "allowed rule", "value": "unwrap_used", "path": "Cargo.toml", "line": 3, "detail": null},
        ])
    );

    world.write(
        "Cargo.toml",
        "[package]\n[lints.clippy]\nunwrap_used = \"warn\"\npanic = \"deny\"\n",
    );
    let judged = |world: &World| {
        let (code, report) = world.json(&["check", "lint", "--apply"]);
        let lint = entry(&report, "team/rust/lint");
        assert_eq!((code, &lint["group"]), (0, &"adopted_could_not_tell".into()));
        assert_eq!(lint["gave_verdict"], true);
        lint["to_judge"].clone()
    };
    assert!(
        judged(&world)[0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Does something run Clippy"),
    );
    world.write(".github/workflows/ci.yml", "steps:\n  - run: cargo clippy\n");
    assert_eq!(
        judged(&world)[0]["locations"],
        serde_json::json!([{"path": ".github/workflows/ci.yml", "line": 2}])
    );
    world.write(".hone-gates.json", "{\"command\": \"cargo clippy -- -D warnings\"}");
    assert_eq!(judged(&world), serde_json::json!([]));
}

#[test]
fn lints_of_rustc_are_looked_for_in_the_settings_and_in_what_the_edition_has_on() {
    let world = World::described();
    teach_rules(&world, "lint", "rustc", &["unsafe_op_in_unsafe_fn"]);
    world.write(".hone-gates.json", "{\"command\": \"cargo clippy -- -D warnings\"}");
    let look = |manifest: &str| {
        world.write("Cargo.toml", manifest);
        let (_, report) = world.json(&["check", "lint", "--apply"]);
        entry(&report, "team/rust/lint").clone()
    };
    let lint = look("[package]\nedition = \"2021\"\n");
    assert_eq!(
        lint["observation"]["findings"],
        serde_json::json!([{"kind": "rule not set", "value": "unsafe_op_in_unsafe_fn", "path": "Cargo.toml", "line": null, "detail": null}])
    );
    for manifest in [
        "[package]\nedition = \"2024\"\n",
        "[package]\nedition = \"2021\"\n[lints.rust]\nunsafe_op_in_unsafe_fn = \"warn\"\n",
    ] {
        let lint = look(manifest);
        assert_eq!(lint["observation"]["found"], "could_not_tell", "{manifest}");
        assert_eq!(
            (&lint["gave_verdict"], &lint["to_judge"]),
            (&true.into(), &serde_json::json!([]))
        );
    }
}

#[test]
fn the_settings_of_a_project_below_the_root_are_told_from_the_root() {
    let world = World::described();
    world.move_to(&["apps/price", "tools"]);
    teach_rules(&world, "lint", "clippy", &["panic"]);
    world.write("tools/Cargo.toml", "[package]\n[lints.clippy]\npanic = \"deny\"\n");
    let (_, report) = world.json(&["check", "lint"]);
    assert_eq!(
        note(&report, "team/rust/lint"),
        "In apps/price: apps/price/Cargo.toml does not set panic. Add panic = \"warn\" under [lints.clippy]."
    );
    let findings = &entry(&report, "team/rust/lint")["observation"]["findings"];
    assert_eq!(findings[0]["path"], "apps/price/Cargo.toml");

    world.write("apps/price/Cargo.toml", "[package\n");
    let (_, report) = world.json(&["check", "lint", "--apply"]);
    assert_eq!(entry(&report, "team/rust/lint")["gave_verdict"], false);
    let said = note(&report, "team/rust/lint");
    assert!(
        said.starts_with("In apps/price: apps/price/Cargo.toml cannot be used: "),
        "{said}"
    );
    world.assert_no_place_is_recorded();
}

#[test]
fn a_codebase_with_no_package_has_no_settings_to_look_at() {
    let world = World::described();
    world.write("Cargo.toml", "[workspace]\nmembers = []\n");
    teach_rules(&world, "lint", "clippy", &["panic"]);
    let (_, report) = world.json(&["check", "lint"]);
    assert_eq!(entry(&report, "team/rust/lint")["group"], "does_not_apply");
}

#[test]
fn rules_of_credo_are_looked_for_in_the_files_that_credo_puts_together() {
    let world = World::described();
    world.teach(&[(
        "team/elixir/names",
        "evidence = [{ type = \"lint\", language = \"elixir\", tool = \"credo\", rules = [\"Credo.Check.Readability.PredicateFunctionNames\"] }]",
    )]);
    world.write("mix.exs", "defmodule Rates do\n  defp deps, do: []\nend\n");
    let look = |expected: &str| {
        let (_, report) = world.json(&["check", "names", "--apply"]);
        let names = entry(&report, "team/elixir/names").clone();
        assert_eq!(names["observation"]["found"], expected);
        names
    };
    let names = look("not_held");
    assert_eq!(
        names["observation"]["findings"],
        serde_json::json!([{"kind": "missing dependency", "value": "credo", "path": "mix.exs", "line": null, "detail": null}])
    );

    let settings = |checks: &str| {
        format!("%{{\n  configs: [\n    %{{name: \"default\", checks: {checks}}}\n  ]\n}}\n")
    };
    let rule = "Credo.Check.Readability.PredicateFunctionNames";
    world.write(".credo.exs", &settings(&format!("%{{enabled: [{{{rule}, []}}]}}")));
    world.write(".github/workflows/ci.yml", "steps:\n  - run: mix credo --strict\n");
    let names = look("could_not_tell");
    assert_eq!(
        (&names["gave_verdict"], &names["to_judge"]),
        (&true.into(), &serde_json::json!([]))
    );

    world.write("config/.credo.exs", &settings(&format!("[{{{rule}, false}}]")));
    let names = look("not_held");
    assert_eq!(
        names["observation"]["findings"],
        serde_json::json!([{"kind": "disabled rule", "value": rule, "path": "config/.credo.exs", "line": 3, "detail": null}])
    );
}

#[test]
fn rules_of_biome_are_looked_for_in_its_settings_and_in_the_scripts_of_a_package() {
    let world = World::described();
    let known = fixture("ecosystems.toml");
    let typescript = "\n[typescript]\nsignatures = [{ file = \"tsconfig.json\" }]\n";
    world.desk.put(in_catalogue("ecosystems.toml"), format!("{known}{typescript}"));
    let rule = "suspicious/noExplicitAny";
    let evidence = format!(
        "evidence = [{{ type = \"lint\", language = \"typescript\", tool = \"biome\", rules = [\"{rule}\"] }}]"
    );
    world.teach(&[("team/typescript/any", &evidence)]);
    world.write("web/tsconfig.json", "{}");
    world.write("web/package.json", "{\"scripts\": {\"lint\": \"biome check .\"}}");
    let look = |expected: &str| {
        let (_, report) = world.json(&["check", "any", "--apply"]);
        let any = entry(&report, "team/typescript/any").clone();
        assert_eq!(any["observation"]["found"], expected);
        any
    };
    let any = look("not_held");
    assert_eq!(
        any["observation"]["findings"],
        serde_json::json!([{"kind": "missing dependency", "value": "@biomejs/biome", "path": "web/package.json", "line": null, "detail": null}])
    );

    // The file it extends has a name of its own, and a folder that is hidden.
    let level = |level: &str| {
        format!(
            "{{\"linter\": {{\"rules\": {{\"suspicious\": {{\"noExplicitAny\": \"{level}\"}}}}}}}}"
        )
    };
    world.write("web/biome.jsonc", "{\"extends\": [\"../.config/shared.json\"]} // ours\n");
    world.write(".config/shared.json", &level("off"));
    let any = look("not_held");
    assert_eq!(
        any["observation"]["findings"],
        serde_json::json!([{"kind": "disabled rule", "value": rule, "path": ".config/shared.json", "line": null, "detail": null}])
    );

    world.write(".config/shared.json", &level("warn"));
    world.write(".github/workflows/ci.yml", "steps:\n  - run: bun run lint\n");
    let any = look("could_not_tell");
    assert_eq!(any["gave_verdict"], true);
    assert_eq!(any["to_judge"].as_array().unwrap().len(), 1);
    assert!(
        any["to_judge"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Does a warning from Biome")
    );
    assert_eq!(
        any["to_judge"][0]["locations"],
        serde_json::json!([{"path": ".github/workflows/ci.yml", "line": 2}])
    );

    world.write(".config/shared.json", &level("error"));
    assert_eq!(look("could_not_tell")["to_judge"], serde_json::json!([]));

    world.write("web/biome.jsonc", "{\"extends\": [\"@acme/lint/biome\"]}");
    let any = look("could_not_tell");
    assert_eq!(any["gave_verdict"], false);
    assert_eq!(
        any["observation"]["note"],
        "In web: web/biome.jsonc cannot be used: it extends '@acme/lint/biome', which is no file of the codebase. What is in a package cannot be read."
    );
}

#[test]
fn rules_of_ruff_are_looked_for_in_its_settings_and_in_the_files_they_extend() {
    let world = World::described();
    world.teach(&[(
        "team/python/any",
        "evidence = [{ type = \"lint\", language = \"python\", tool = \"ruff\", rules = [\"ANN401\"] }]",
    )]);
    let look = |expected: &str| {
        let (_, report) = world.json(&["check", "any", "--apply"]);
        let any = entry(&report, "team/python/any").clone();
        assert_eq!(any["observation"]["found"], expected);
        any
    };
    world.write("jobs/pyproject.toml", "[project]\nname = \"jobs\"\n");
    assert_eq!(
        look("not_held")["observation"]["findings"],
        serde_json::json!([{"kind": "missing dependency", "value": "ruff", "path": "jobs/pyproject.toml", "line": null, "detail": null}])
    );

    // The settings are around the project, and extend one file after another. The last
    // is in a folder that is hidden.
    world.write("ruff.toml", "extend = \"shared.toml\"\n");
    world.write("shared.toml", "extend = \".config/ours.toml\"\n");
    world.write(".config/ours.toml", "[lint]\nselect = [\"ANN\"]\nignore = [\"ANN401\"]\n");
    assert_eq!(
        look("not_held")["observation"]["findings"],
        serde_json::json!([{"kind": "disabled rule", "value": "ANN401", "path": ".config/ours.toml", "line": 3, "detail": null}])
    );

    world.write(".config/ours.toml", "lint.select = [\"ANN\"]\n");
    let any = look("could_not_tell");
    assert_eq!(any["gave_verdict"], true);
    assert_eq!(any["to_judge"].as_array().unwrap().len(), 1);

    world.write(".pre-commit-config.yaml", "repos:\n  - hooks:\n      - id: ruff-check\n");
    world.write(".hone-gates.json", "{\"command\": \"uv run pre-commit run --all-files\"}");
    assert_eq!(look("could_not_tell")["to_judge"], serde_json::json!([]));

    world.write("shared.toml", "extend = \"ruff.toml\"\n");
    let any = look("could_not_tell");
    assert_eq!(any["gave_verdict"], false);
    assert_eq!(
        any["observation"]["note"],
        "In jobs: ruff.toml cannot be used: it extends itself, through other files."
    );
}

#[test]
fn a_linter_that_assay_cannot_read_gives_no_verdict() {
    let world = World::described();
    teach_rules(&world, "lint", "rubocop", &["Lint/Debugger"]);
    let (_, report) = world.json(&["check", "lint"]);
    assert_eq!(entry(&report, "team/rust/lint")["gave_verdict"], false);
    assert_eq!(
        note(&report, "team/rust/lint"),
        "assay cannot read the settings of 'rubocop'. It can read those of: biome, clippy, credo, ruff, rustc."
    );
}

#[test]
fn a_program_and_the_rules_of_a_linter_check_one_intent_together() {
    let world = World::described();
    let both = |program: &str| {
        let evidence = format!(
            "evidence = [{{ language = \"rust\", run = \"checks/{program}.sh\" }}, {{ language = \"rust\", tool = \"clippy\", rules = [\"panic\"] }}]"
        );
        world.teach(&[("team/rust/both", &evidence)]);
        let (_, report) = world.json(&["check", "both"]);
        let both = entry(&report, "team/rust/both");
        (both["observation"]["found"].clone(), both["to_judge"].as_array().unwrap().len())
    };
    // The rule is not set.
    assert_eq!(both("pass"), ("not_held".into(), 0));
    world.write("Cargo.toml", "[package]\n[lints.clippy]\npanic = \"deny\"\n");
    assert_eq!(both("fail"), ("not_held".into(), 0));
    // Settings never show that the code holds the intent, so both together do
    // not either.
    assert_eq!(both("pass"), ("could_not_tell".into(), 1));
}

#[test]
fn an_intent_shows_the_rules_that_check_it() {
    let world = World::described();
    teach_rules(&world, "lint", "clippy", &["unwrap_used", "panic"]);
    let text = world.ok(&["show", "lint"]);
    assert!(
        text.contains(
            "  Nothing stops the process.\n    Required. Checked by reading whether the settings of clippy switch on panic, unwrap_used, for rust. It runs here.\n"
        ),
        "{text}"
    );
    let (_, report) = world.json(&["show", "lint"]);
    assert_eq!(report["version"], 1);
    assert_eq!(
        report["intent"]["evidence"],
        serde_json::json!([{
            "description": "Nothing stops the process.",
            "kind": "Lint",
            "required": true,
            "language": "rust",
            "run": null,
            "tool": "clippy",
            "rules": ["panic", "unwrap_used"],
            "runs_here": true,
            "pack": null,
        }])
    );
}

#[test]
fn a_check_of_a_language_pack_says_which_pack_it_is_from() {
    let world = World::described();
    let text = world.ok(&["show", "general"]);
    assert!(
        text.contains(
            "  In Rust.\n    Required. Checked by checks/pass.sh, for rust, from the rust pack. It runs here.\n"
        ),
        "{text}"
    );
    let (_, report) = world.json(&["show", "general"]);
    let packs: Vec<&Value> = report["intent"]["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["pack"])
        .collect();
    assert_eq!(packs, [&Value::Null, &"python".into(), &"rust".into()]);
}

#[test]
fn a_new_pack_makes_earlier_checks_older_and_changes_no_intent() {
    let world = World::adopting(&["general", "rust/passes"]);
    world.ok(&["check", "--apply"]);
    let how = |world: &World, key: &str| {
        let (_, report) = world.json(&["status"]);
        let entry = entry(&report, key);
        (entry["standing"].clone(), entry["needs_recheck"].clone())
    };
    let intents = ["team/general", "team/rust/passes"];
    for key in intents {
        assert_eq!(how(&world, key), ("held".into(), false.into()));
    }
    world.write_pack("ruby", "intent = \"team/general\"\nrun = \"checks/fail.sh\"\n");
    for key in intents {
        assert_eq!(how(&world, key), ("held".into(), true.into()));
    }
    // Nothing here is in Ruby, so the next run finds the same.
    world.ok(&["check", "--apply"]);
    for key in intents {
        assert_eq!(how(&world, key), ("held".into(), false.into()));
    }
}

#[test]
fn what_an_older_check_found_not_to_apply_is_listed_with_what_needs_attention() {
    let world = World::described();
    world.ok(&["check", "never-applies", "--apply"]);
    let group = |world: &World| {
        entry(&world.json(&["status"]).1, "team/rust/never-applies")["group"].clone()
    };
    assert_eq!(group(&world), "does_not_apply");
    assert!(world.ok(&["status"]).contains("\nDoes not apply here (1)\n"));

    world.write_pack("ruby", "intent = \"team/general\"\nrun = \"checks/fail.sh\"\n");
    assert_eq!(group(&world), "needs_attention");
    let text = world.ok(&["status"]);
    assert!(text.contains("\nNeeds attention (1)\n"), "{text}");
    assert!(
        text.contains("Does not apply to this codebase. Checked with older check code.\n"),
        "{text}"
    );
    assert!(!text.contains("Does not apply here"), "{text}");

    // The next run looks again.
    world.ok(&["check", "never-applies", "--apply"]);
    assert_eq!(group(&world), "does_not_apply");
}

#[test]
fn every_check_that_a_pack_has_of_an_intent_runs() {
    let world = World::described();
    let found = |second: &str| {
        let check = |run| format!("intent = \"team/unchecked\"\nrun = \"{run}\"\n");
        let both = [check("checks/pass.sh"), check(second)].join("[[checks]]\n");
        world.write_pack("rust", &both);
        let (_, report) = world.json(&["check", "unchecked"]);
        entry(&report, "team/unchecked")["standing"].clone()
    };
    assert_eq!(found("checks/pass.sh"), "held_undecided");
    assert_eq!(found("checks/fail.sh"), "not_held");
}

#[test]
fn a_general_intent_that_names_a_language_itself_is_checked_as_before() {
    let world = World::described();
    world.teach(&[(
        "team/older",
        "evidence = [{ language = \"rust\", run = \"checks/pass.sh\" }, { language = \"go\", run = \"checks/fail.sh\" }]",
    )]);
    let (_, report) = world.json(&["check", "older"]);
    assert_eq!(entry(&report, "team/older")["group"], "undecided_held");
    assert!(
        world
            .ok(&["show", "older"])
            .contains("Checked by checks/pass.sh, for rust. It runs here.")
    );
}

#[test]
fn a_part_of_a_pack_that_is_left_out_is_said() {
    let world = World::described();
    world.write_pack("rust", "intent = \"team/gone\"\nrun = \"checks/pass.sh\"\n");
    let output = world.run(&["status"]);
    assert_eq!(output.code, 0);
    let told = output.err;
    assert!(
        told.contains(
            "packs/rust/pack.toml: checks[1].intent is left out. The catalogue has no intent 'team/gone'."
        ),
        "{told}"
    );
}

#[test]
fn an_intent_is_held_only_when_every_project_holds_it() {
    let world = World::described();
    world.move_to(&["a", "b", "c"]);
    let files = world.computer().files.clone();
    world.teach_program("quiet", move |order| {
        printed(if files.is_there(&order.project.join("loud.rs")) {
            r#"{"applicable": true, "followed": false, "signals": {"prints": [{"where": "loud.rs:1"}], "files": 2, "traced": false}, "evidence": ["it prints", "Twice."], "locations": [{"path": "loud.rs", "line": 1}]}"#
        } else {
            r#"{"applicable": true, "followed": true, "signals": {"prints": [], "files": 1, "traced": true}, "evidence": ["nothing prints"]}"#
        })
    });
    let found = |world: &World| {
        let (_, report) = world.json(&["check", "quiet"]);
        let found = entry(&report, "team/rust/quiet")["observation"].clone();
        let paths = found["findings"].as_array().unwrap().iter();
        let paths: Vec<String> =
            paths.map(|finding| finding["path"].as_str().unwrap().to_owned()).collect();
        (found["found"].clone(), found["note"].clone(), found["measures"].clone(), paths)
    };
    let measures = |files: u32, prints: u32, traced: bool| {
        serde_json::json!([
            {"name": "files", "value": files},
            {"name": "prints", "value": prints},
            {"name": "traced", "value": traced},
        ])
    };
    assert_eq!(
        found(&world),
        (
            "held".into(),
            "In a: nothing prints. In b: nothing prints. In c: nothing prints.".into(),
            measures(3, 0, true),
            vec![]
        )
    );
    // The one that does not hold it decides, and is all that is told.
    world.write("b/loud.rs", "");
    assert_eq!(
        found(&world),
        (
            "not_held".into(),
            "In b: it prints. Twice.".into(),
            measures(2, 1, false),
            vec!["b/loud.rs".into()]
        )
    );
    world.write("c/loud.rs", "");
    assert_eq!(
        found(&world),
        (
            "not_held".into(),
            "In b: it prints. Twice. In c: it prints. Twice.".into(),
            measures(4, 2, false),
            vec!["b/loud.rs".into(), "c/loud.rs".into()]
        )
    );
}

#[test]
fn an_intent_is_found_by_its_last_part_when_only_one_has_it() {
    let world = World::described();
    assert!(world.ok(&["show", "fails"]).contains("team/rust/fails"));
    let error = world.refused(&["show", "passes"]);
    assert!(
        error.contains("team/python/passes") && error.contains("team/rust/passes"),
        "{error}"
    );
    assert!(world.refused(&["check", "fals"]).contains("Did you mean:\n  team/rust/fails"));
    assert!(world.refused(&["check", "hangs"]).contains("only for go"));
}

#[test]
fn a_decision_is_recorded_with_its_reason_and_who_made_it() {
    let world = World::described();
    world.ok(&["check", "--apply"]);
    let text = world.ok(&["adopt", "--held", "--apply"]);
    assert!(text.contains("team/rust/passes") && text.contains("team/general"), "{text}");
    assert!(!text.contains("team/rust/fails"));
    world.ok(&[
        "decline",
        "fails",
        "--reason",
        "It is run by hand.",
        "--apply",
    ]);

    let (_, status) = world.json(&["status"]);
    let passes = entry(&status, "team/rust/passes");
    assert_eq!(
        (&passes["standing"], &passes["decision"]["by"]),
        (&"held".into(), &AUTHOR.into())
    );
    let fails = entry(&status, "team/rust/fails");
    assert_eq!(fails["decision"]["choice"], "declined");
    assert_eq!(fails["expectations"], serde_json::json!(["It is run by hand."]));

    assert!(world.ok(&["adopt", "rust/passes", "--apply"]).contains("is already adopted"));
    assert!(world.ok(&["adopt", "--held"]).contains("not decided about"));
    assert!(world.refused(&["decline", "crashes"]).contains("--reason"));
}

#[test]
fn a_reversed_decision_says_what_is_no_longer_expected_before_it_is_recorded() {
    let world = World::described();
    world.ok(&[
        "decline",
        "fails",
        "--reason",
        "It is run by hand",
        "--apply",
    ]);

    let plan = world.ok(&["adopt", "fails"]);
    assert!(plan.contains("    No longer expected here: It is run by hand.\n"), "{plan}");
    let (_, report) = world.json(&["adopt", "fails"]);
    let one = &report["changed"][0];
    assert_eq!(one["no_longer_expected"], serde_json::json!(["It is run by hand"]));
    assert_eq!(one["expectations"], serde_json::json!([]));

    world.ok(&["adopt", "fails", "--apply"]);
    assert!(!world.records().contains("It is run by hand"));
    assert!(!world.ok(&["show", "fails"]).contains("It is run by hand"));
}

#[test]
fn a_reason_that_still_holds_is_not_said_to_be_dropped() {
    let world = World::described();
    world.ok(&["defer", "fails", "--reason", "Next year.", "--apply"]);
    // Another reason for the same decision, and then the same words for another decision.
    for arguments in [
        ["defer", "fails", "--reason", "It is run by hand."],
        ["decline", "fails", "--reason", "Next year."],
    ] {
        assert!(!world.ok(&arguments).contains("No longer expected"), "{arguments:?}");
        let (_, report) = world.json(&arguments);
        assert_eq!(report["changed"][0]["no_longer_expected"], serde_json::json!([]));
    }
}

/// The keys that a decision changes, or would change, sorted.
fn changed(report: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = report["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["key"].as_str().unwrap())
        .collect();
    keys.sort_unstable();
    keys
}

/// The intents of the small catalogue that are for a codebase in Rust.
const FOR_RUST: [&str; 9] = [
    "team/general",
    "team/rust/crashes",
    "team/rust/fails",
    "team/rust/leaves-the-catalogue",
    "team/rust/never-applies",
    "team/rust/passes",
    "team/rust/prints-garbage",
    "team/rust/shows-settings",
    "team/unchecked",
];

#[test]
fn a_new_project_sees_every_intent_for_it_and_then_adopts_them_all() {
    let world = World::described();
    let before = world.records();
    let output = world.run(&["adopt", "--all"]);
    assert_eq!(output.code, 0);
    let plan = output.out;
    assert!(
        plan.starts_with(
            "Would adopt 9 intents, as decided by Robin Example. 8 have a check here.\n\n"
        ),
        "{plan}"
    );
    for key in FOR_RUST {
        assert_eq!(plan.matches(&format!("\n    {key}\n")).count(), 1, "{key}: {plan}");
    }
    assert!(
        plan.ends_with(
            "\n9 intents in all.\nTo turn one down, now or later: assay decline KEY --reason \"Why it does not fit\" --apply\nWould write .intent/codebase.ttl, .intent/intents.ttl.\n"
        ),
        "{plan}"
    );
    assert!(!plan.contains("Before:"), "{plan}");
    assert_eq!(output.err, "Nothing was written. To write this, run it again with --apply.\n");
    assert_eq!(world.records(), before);

    assert_eq!(
        world.ok(&["adopt", "--all", "--apply"]),
        "Adopted 9 intents, as decided by Robin Example. 8 have a check here.\nTo turn one down, now or later: assay decline KEY --reason \"Why it does not fit\" --apply\nWrote .intent/codebase.ttl, .intent/intents.ttl.\n\nNext:\n  assay check    see which of them the code holds\n  smelt write    see the guidance for coding agents\n"
    );
    let (_, status) = world.json(&["status"]);
    for key in FOR_RUST {
        assert_eq!(entry(&status, key)["decision"]["choice"], "adopted", "{key}");
    }
    assert_eq!(no_record(&status), [""; 0]);
}

#[test]
fn a_plan_for_every_intent_has_them_by_category() {
    let world = World::described();
    world.teach(&[
        ("team/late", "category = \"code_review\""),
        ("team/early", "category = \"architecture\""),
        ("team/later", "category = \"code_review\""),
    ]);
    let plan = world.ok(&["adopt", "--all"]);
    assert!(
        plan.contains(
            "\n\nArchitecture (1)\n  The team/early intent\n    team/early\n\nCode review (2)\n  The team/late intent\n    team/late\n  The team/later intent\n    team/later\n\nTesting (9)\n"
        ),
        "{plan}"
    );
}

#[test]
fn adopting_all_leaves_every_decision_as_it_was() {
    let world = World::adopting(&["general"]);
    world.ok(&[
        "decline",
        "fails",
        "--reason",
        "It is run by hand.",
        "--apply",
    ]);
    world.ok(&[
        "defer",
        "crashes",
        "--reason",
        "After the release.",
        "--apply",
    ]);
    world.ok(&["check", "--apply"]);
    let decided = ["team/general", "team/rust/fails", "team/rust/crashes"];
    let kept = |world: &World| {
        let (_, status) = world.json(&["status"]);
        decided.map(|key| {
            let one = entry(&status, key);
            (one["decision"].clone(), one["expectations"].clone())
        })
    };
    let before = kept(&world);

    let (code, report) = world.json(&["adopt", "--all", "--reason", "Our standard.", "--apply"]);

    assert_eq!(code, 0);
    let expected: Vec<&str> = FOR_RUST.into_iter().filter(|key| !decided.contains(key)).collect();
    assert_eq!(changed(&report), expected);
    assert_eq!((&report["report"], &report["applied"]), (&"adopted".into(), &true.into()));
    assert_eq!(report["unchanged"], serde_json::json!([]));
    assert_eq!(kept(&world), before);
    // A check that has nothing to say about the code decided nothing.
    let (_, status) = world.json(&["status"]);
    let never = entry(&status, "team/rust/never-applies");
    assert_eq!(never["decision"]["choice"], "adopted");
    assert_eq!(never["expectations"], serde_json::json!(["Our standard."]));
}

#[test]
fn turning_down_the_intent_for_the_language_offers_the_general_one() {
    let world = World::described();
    world.teach(&[
        ("team/isolate", ""),
        (
            "team/rust/isolate",
            "relations = [{ type = \"specializes\", target = \"team/isolate\" }]",
        ),
    ]);
    world.ok(&["adopt", "--all", "--apply"]);
    let (_, status) = world.json(&["status"]);
    assert_eq!(entry(&status, "team/rust/isolate")["decision"]["choice"], "adopted");
    assert_eq!(no_record(&status), [""; 0]);

    let decline = [
        "decline",
        "rust/isolate",
        "--reason",
        "It does not fit.",
        "--apply",
    ];
    world.ok(&decline);

    assert_eq!(no_record(&world.json(&["status"]).1), ["team/isolate: no_check"]);
    let (_, report) = world.json(&["adopt", "--all", "--apply"]);
    assert_eq!(changed(&report), ["team/isolate"]);
    let (_, status) = world.json(&["status"]);
    assert_eq!(entry(&status, "team/rust/isolate")["decision"]["choice"], "declined");
    assert_eq!(no_record(&status), [""; 0]);
}

#[test]
fn a_catalogue_that_grew_adds_only_what_is_new() {
    let world = World::described();
    world.ok(&["adopt", "--all", "--apply"]);
    let before = world.records();
    for arguments in [&["adopt", "--all"][..], &["adopt", "--all", "--apply"]] {
        let output = world.run(arguments);
        assert_eq!(output.code, 0);
        assert_eq!(
            output.out,
            "Nothing is left to adopt. Each intent for this codebase has a decision, or a person said that it does not apply.\n"
        );
        assert_eq!(output.err, "");
    }
    assert_eq!(world.records(), before);
    world.teach(&[("team/rust/new", "")]);
    let (_, report) = world.json(&["adopt", "--all"]);
    assert_eq!(changed(&report), ["team/rust/new"]);
    assert!(
        world.ok(&["adopt", "--all"]).starts_with(
            "Would adopt 1 intent, as decided by Robin Example. It has no check here.\n"
        )
    );
}

#[test]
fn a_project_with_no_code_yet_gets_the_general_intents_and_is_told() {
    let world = World::described();
    world.remove("Cargo.toml");
    let output = world.run(&["adopt", "--all", "--json"]);
    assert_eq!(output.code, 0);
    let report: Value = serde_json::from_str(&output.out).unwrap();
    assert_eq!(changed(&report), ["team/general", "team/unchecked"]);
    let told = output.err;
    assert!(
        told.starts_with(
            "Only the general intents are here: the catalogue does not recognize what this codebase is written in"
        ) && told.contains("Cargo.toml or mix.exs")
            && told.contains("run this again"),
        "{told}"
    );
    // No other command can run yet, so none is named.
    assert!(!world.ok(&["adopt", "--all", "--apply"]).contains("Next:"));
    // With code there, the intents of its language are what is new.
    world.write("Cargo.toml", "[package]\n");
    let (_, report) = world.json(&["adopt", "--all"]);
    let language: Vec<&str> =
        FOR_RUST.into_iter().filter(|key| key.starts_with("team/rust/")).collect();
    assert_eq!(changed(&report), language);
    world.remove("Cargo.toml");
    // Settings that cannot be used are a mistake to correct, not an empty project.
    world.write("assay.toml", "ecosystems = [\"rusty\"]\n");
    assert!(world.refused(&["adopt", "--all"]).contains("rusty"));
}

#[test]
fn adopting_all_goes_with_no_names_and_not_with_held() {
    let world = World::described();
    for others in [&["passes"][..], &["--held"]] {
        let error = world.refused(&[&["adopt", "--all"], others].concat());
        assert!(error.contains("cannot be used with"), "{error}");
    }
    assert!(world.refused(&["adopt"]).contains("required"));
    // Nothing can be recorded about a codebase that is not described.
    assert!(World::new().refused(&["adopt", "--all"]).contains("assay init"));
}

#[test]
fn a_codebase_states_its_own_terms_for_what_it_decided_about() {
    let world = World::described();
    let terms = [
        "specialize",
        "fails",
        "--expectation",
        "Prices change weekly.",
        "--path",
        "src",
        "--apply",
    ];
    assert!(world.refused(&terms).contains("assay adopt team/rust/fails --apply"));
    world.ok(&["adopt", "fails", "--apply"]);
    world.ok(&terms);
    let fails = |world: &World| entry(&world.json(&["status"]).1, "team/rust/fails").clone();
    assert_eq!(fails(&world)["expectations"], serde_json::json!(["Prices change weekly."]));
    assert_eq!(fails(&world)["paths"], serde_json::json!(["src"]));
    let before = world.records();
    assert!(world.ok(&terms).contains("Nothing changes"));
    assert_eq!(world.records(), before);
    world.ok(&["specialize", "fails", "--no-paths", "--apply"]);
    assert_eq!(fails(&world)["paths"], serde_json::json!([]));
}

#[test]
fn a_codebase_with_no_records_can_be_checked_and_not_recorded() {
    let world = World::new();
    let output = world.run(&["check"]);
    assert_eq!(output.code, 0);
    assert!(output.err.contains("assay init --name"));
    for write in [&["check", "--apply"][..], &["adopt", "fails", "--apply"]] {
        assert!(world.refused(write).contains("assay init --name"), "{write:?}");
    }
    assert!(!world.computer().files.is_there(Path::new(&in_codebase(".intent"))));

    world.ok(&["init", "--description", "Works out a price.", "--apply"]);
    assert!(world.records().starts_with('#'));
    world.ok(&["init", "--name", "Rate card", "--apply"]);
    let (_, status) = world.json(&["status"]);
    assert_eq!(status["codebase"]["name"], "Rate card");
    assert_eq!(status["codebase"]["description"], "Works out a price.");
}

#[test]
fn nothing_is_recorded_of_code_that_changed_while_the_checks_ran() {
    let world = World::described();
    world.write("Gemfile", "");
    world.commit_codebase();
    let mut expected = world.desk.everything();
    let stopped = world.desk.run_freely(&["check", "--apply"]);
    assert_eq!((stopped.code, stopped.out.as_str()), (2, ""));
    assert!(stopped.err.contains("changed while the checks ran"), "{}", stopped.err);
    // The check changed this one, and nothing else is different.
    assert_eq!(world.desk.text(in_codebase("src/main.rs")), "changed\n");
    let changed = Path::new("rate-card/src/main.rs");
    let now = world.desk.everything();
    expected.insert(changed.into(), now[changed].clone());
    assert!(now == expected, "a record was written");

    // A person who only looks is told, and sees what was found.
    world.write("src/main.rs", "fn main() {\n}\n");
    let told = world.desk.run_freely(&["check"]);
    assert_eq!(told.code, 0);
    assert!(
        told.err
            .starts_with("The codebase or the catalogue changed while the checks ran"),
        "{}",
        told.err
    );
}

#[test]
fn a_record_that_cannot_be_read_stops_every_command() {
    let world = World::described();
    world.write(".intent/codebase.ttl", "not turtle");
    for command in ["status", "check", "init"] {
        assert!(world.refused(&[command]).contains(".intent/codebase.ttl"), "{command}");
    }
}

#[test]
fn outside_a_repository_the_codebase_must_be_named() {
    let world = World::described();
    world.computer().files.put_folder("/work/elsewhere");
    world.computer().go_to("/work/elsewhere");
    assert!(world.refused(&["status"]).contains("--repo DIR"));
    let (_, report) = world.json(&["check", "--repo", CODEBASE]);
    assert_eq!(report["codebase"]["revision"]["at"], world.head(CODEBASE));
}

#[test]
fn every_command_says_how_it_is_used() {
    let world = World::new();
    for command in [
        "check",
        "status",
        "show",
        "adopt",
        "decline",
        "defer",
        "specialize",
        "init",
        "resolve",
        "validate",
    ] {
        assert!(world.ok(&[command, "--help"]).contains("Examples:\n  assay "), "{command}");
    }
    assert!(world.ok(&["completions", "zsh"]).contains("_assay"));
}
