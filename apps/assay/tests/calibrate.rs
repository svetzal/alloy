//! What `assay calibrate` finds in the language packs of a catalogue, run as the person
//! who writes a check runs it. All of it is in memory.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::files::FileGateway;
use alloy_workbench::Printed;
use assay::programs::{Ending, MemoryPrograms};
use common::{CATALOGUE, Desk, exited, printed};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

const NO_FAULT: &str =
    r#"{"applicable": true, "followed": null, "evidence": ["No fault."], "locations": []}"#;
const FAULT: &str = r#"{"applicable": true, "followed": false, "evidence": ["1 fault"], "locations": [{"path": "a.rs", "line": 2}]}"#;
const NOT_THERE: &str = r#"{"applicable": false}"#;
const RUN: &str = "packs/rust/checks/plain.sh";
const EXPECTED: &str = "packs/rust/fixtures/small/expected.json";

/// A catalogue with one check for Rust, `plain`, which is proven. What a check prints for
/// an arm is in a file `prints` in that arm.
struct Catalogue {
    desk: Desk,
}

impl Catalogue {
    fn new() -> Self {
        let desk = Desk::new(None);
        desk.computer.go_to(CATALOGUE);
        let catalogue = Self { desk };
        catalogue.write("intents/team/general.toml", "");
        catalogue.add_check(RUN);
        catalogue.arm("small/pass", NO_FAULT);
        catalogue.arm("small/fail", FAULT);
        catalogue.expect(&json!({
            "pass": {"applicable": true, "followed": null},
            "fail": {"applicable": true, "followed": false},
        }));
        catalogue
    }

    fn at(&self, path: &str) -> PathBuf {
        Path::new(CATALOGUE).join(path)
    }

    fn write(&self, path: &str, text: impl Into<Vec<u8>>) {
        self.desk.put(self.at(path), text);
    }

    fn remove(&self, path: &str) {
        self.desk.computer.files.take_out(self.at(path));
    }

    /// Add a check that prints what the arm says.
    fn add_check(&self, run: &str) {
        self.write(run, "#!/bin/sh\n");
        let files = self.desk.computer.files.clone();
        self.act(run, move |arm, _| printed(files.read_bytes(&arm.join("prints")).unwrap()));
    }

    /// Say what a check does with an arm. It is told how many runs came before.
    fn act(&self, run: &str, act: impl Fn(&Path, usize) -> Ending + Send + Sync + 'static) {
        let runs = AtomicUsize::new(0);
        self.desk
            .programs
            .put(run, move |order| act(order.project, runs.fetch_add(1, Ordering::Relaxed)));
    }

    /// Say what the check does when it runs on one arm, and leave the others.
    fn act_on(&self, name: &'static str, act: impl Fn(usize) -> Ending + Send + Sync + 'static) {
        let files = self.desk.computer.files.clone();
        let runs = AtomicUsize::new(0);
        self.act(RUN, move |arm, _| {
            if arm.ends_with(name) {
                act(runs.fetch_add(1, Ordering::Relaxed))
            } else {
                printed(files.read_bytes(&arm.join("prints")).unwrap())
            }
        });
    }

    /// Put an arm of a fixture set of the Rust pack here, with what a check prints for it.
    fn arm(&self, place: &str, prints: &str) {
        self.write(&format!("packs/rust/fixtures/{place}/prints"), prints);
    }

    /// Say what the check has to answer for each arm.
    fn expect(&self, arms: &Value) {
        self.write(EXPECTED, json!({"validators": {"plain": arms}}).to_string());
    }

    /// The command. It may change no file.
    fn run(&self, arguments: &[&str]) -> Printed {
        self.desk.run(&[&["calibrate"], arguments].concat())
    }

    fn report(&self, arguments: &[&str]) -> Value {
        let printed = self.run(&[arguments, &["--json"]].concat());
        let report: Value = serde_json::from_str(&printed.out)
            .unwrap_or_else(|error| panic!("{error}: {}", printed.err));
        assert_eq!(report["exit_code"], printed.code);
        let rows = report["rows"].as_array().unwrap();
        let all_ok = rows.iter().all(|row| row["ok"] == true);
        assert_eq!(report["calibrated"], all_ok);
        assert_eq!(printed.code, u8::from(!all_ok));
        report
    }

    /// Each row as `check fixture/arm: expected -> found`.
    fn rows(&self, arguments: &[&str]) -> Vec<String> {
        let report = self.report(arguments);
        let word = |value: &Value| value.as_str().unwrap_or("-").to_owned();
        let rows = report["rows"].as_array().unwrap().iter().map(|row| {
            format!(
                "{}/{} {}/{}: {} -> {}",
                word(&row["language"]),
                word(&row["check"]),
                word(&row["fixture"]),
                word(&row["arm"]),
                word(&row["expected"]),
                word(&row["found"])
            )
        });
        rows.collect()
    }

    /// Every problem, after the arm or the fixture set that it is about.
    fn problems(&self) -> Vec<String> {
        let report = self.report(&[]);
        let mut problems = vec![];
        for row in report["rows"].as_array().unwrap() {
            let place = row["arm"].as_str().or(row["fixture"].as_str()).unwrap_or("check");
            for problem in row["problems"].as_array().unwrap() {
                problems.push(format!("{place}: {}", problem.as_str().unwrap()));
            }
        }
        problems
    }

    /// The one problem there is.
    fn problem(&self) -> String {
        let problems = self.problems();
        let [problem] = &problems[..] else {
            panic!("not one problem: {problems:?}");
        };
        problem.clone()
    }
}

#[test]
fn a_check_that_finds_what_its_fixtures_say_is_in_order() {
    let catalogue = Catalogue::new();
    let printed = catalogue.run(&[]);
    assert_eq!(printed.code, 0);
    assert_eq!(
        printed.out,
        "Read the files on disk in /work/catalogue.\n\nNothing is wrong in 2 rows. Tried 1 check of 1 language pack.\n"
    );
    let report = catalogue.report(&[]);
    assert_eq!(report["report"], "calibrate");
    assert_eq!(report["tried"], json!({"checks": 1, "packs": 1}));
    assert_eq!(
        report["rows"],
        json!([
            {
                "language": "rust", "check": "plain", "run": RUN, "fixture": "small",
                "arm": "fail", "expected": "not_held", "found": "not_held",
                "identical": true, "ok": true, "problems": [],
            },
            {
                "language": "rust", "check": "plain", "run": RUN, "fixture": "small",
                "arm": "pass", "expected": "no_fault", "found": "no_fault",
                "identical": true, "ok": true, "problems": [],
            },
        ])
    );
}

#[test]
fn a_check_runs_twice_as_in_a_real_run_with_the_settings_of_the_set() {
    let catalogue = Catalogue::new();
    catalogue.write(
        EXPECTED,
        json!({
            "check_config": {"package": "rates"},
            "validators": {"plain": {"pass": {"applicable": false}}},
        })
        .to_string(),
    );
    let orders = Arc::new(Mutex::new(vec![]));
    let seen = orders.clone();
    catalogue.desk.programs.put(RUN, move |order| {
        seen.lock().unwrap().push((
            order.program.to_owned(),
            order.project.to_owned(),
            order.catalogue.to_owned(),
            order.settings.to_owned(),
            order.time_limit.as_secs(),
        ));
        printed(NOT_THERE)
    });
    catalogue.run(&["--timeout", "7"]);
    let expected = (
        catalogue.at(RUN),
        catalogue.at("packs/rust/fixtures/small/pass"),
        PathBuf::from(CATALOGUE),
        r#"{"package":"rates"}"#.to_owned(),
        7,
    );
    assert_eq!(*orders.lock().unwrap(), [expected.clone(), expected]);
}

#[test]
fn only_the_fields_that_a_fixture_names_are_compared() {
    let catalogue = Catalogue::new();
    let expect_of_fail = |fields: Value| {
        catalogue.expect(&json!({"pass": {"applicable": true, "followed": null}, "fail": fields}));
    };
    let place = json!([{"path": "a.rs", "line": 2}]);
    expect_of_fail(json!({"applicable": true, "followed": false, "locations": place}));
    assert_eq!(catalogue.problems(), [""; 0]);

    expect_of_fail(json!({
        "applicable": true, "followed": false, "evidence": ["2 faults"], "signals": null,
    }));
    assert_eq!(
        catalogue.problems(),
        [
            r#"fail: evidence: expected ["2 faults"], and it printed ["1 fault"]."#,
            // One that is left out is not null.
            "fail: signals: expected null, and it did not print this field.",
        ]
    );
}

#[test]
fn another_verdict_than_the_expected_one_is_wrong() {
    let catalogue = Catalogue::new();
    catalogue.arm("small/fail", NO_FAULT);
    assert_eq!(catalogue.problem(), "fail: followed: expected false, and it printed null.");
    assert_eq!(
        catalogue.rows(&[]),
        [
            "rust/plain small/fail: not_held -> no_fault",
            "rust/plain small/pass: no_fault -> no_fault",
        ]
    );
}

#[test]
fn an_answer_that_changes_from_run_to_run_is_wrong() {
    const CHANGES: &str = "It did not print the same when it ran a second time.";
    let catalogue = Catalogue::new();
    // The same verdict, in other bytes.
    catalogue.act_on("fail", |run| printed(format!("{FAULT}{}", " ".repeat(run))));
    assert!(catalogue.problem().starts_with(&format!("fail: {CHANGES}")));
    let report = catalogue.report(&[]);
    assert_eq!(report["rows"][0]["found"], "not_held");

    catalogue.act_on("fail", |run| exited(i32::from(run == 1), FAULT, ""));
    assert_eq!(catalogue.report(&[])["rows"][0]["identical"], false);
}

#[test]
fn what_a_check_with_a_verdict_says_on_standard_error_can_change() {
    let catalogue = Catalogue::new();
    catalogue.act_on("fail", |run| exited(0, FAULT, format!("Took {run} ms")));
    assert_eq!(catalogue.problems(), [""; 0]);
}

#[test]
fn a_check_that_gives_no_verdict_is_wrong_and_runs_once() {
    let catalogue = Catalogue::new();
    let after = |ending: Ending| {
        catalogue.act_on("fail", move |run| {
            assert_eq!(run, 0, "it ran again");
            ending.clone()
        });
        let report = catalogue.report(&["--timeout", "3"]);
        let row = &report["rows"][0];
        assert_eq!((&row["found"], &row["identical"]), (&json!("no_verdict"), &Value::Null));
        row["problems"][0].as_str().unwrap().to_owned()
    };
    for (ending, why) in [
        (exited(1, "", "\nNo parser\nmore"), "No parser."),
        (exited(1, FAULT, ""), "The check ended with exit code 1 and gave no reason."),
        (Ending::Stopped, "The check took longer than 3 seconds and was stopped."),
        (
            Ending::NotStarted("bad format".into()),
            "The check packs/rust/checks/plain.sh could not be started: bad format.",
        ),
        (
            printed(r#"{"applicable": true}"#),
            "The check did not say whether the code holds the intent.",
        ),
        (
            printed(
                r#"{"applicable": true, "followed": null, "evidence": [" "], "locations": []}"#,
            ),
            "The check could not tell, and did not say why.",
        ),
    ] {
        assert_eq!(after(ending), format!("It gave no verdict. {why}"));
    }
    assert!(
        after(printed("fine"))
            .starts_with("It gave no verdict. The check did not print a verdict: ")
    );
}

#[test]
fn a_null_verdict_keeps_the_rules_of_the_protocol() {
    const PLACES: &str =
        "pass: locations: a verdict of null points at no fault, so it needs \"locations\": [].";
    const TO_JUDGE: &str = "pass: to_judge: each item needs a text and at least one location.";
    let catalogue = Catalogue::new();
    let answer = |more: &str| {
        let answer =
            format!(r#"{{"applicable": true, "followed": null, "evidence": ["Fine."]{more}}}"#);
        catalogue.arm("small/pass", &answer);
        catalogue.problems()
    };
    assert_eq!(answer(""), [PLACES]);
    assert_eq!(answer(r#", "locations": [{"path": "a.rs"}]"#), [PLACES]);
    let to_judge = |item: &str| answer(&format!(r#", "locations": [], "to_judge": [{item}]"#));
    assert_eq!(to_judge(r#"{"text": "Is it?", "locations": [{"path": "a.rs"}]}"#), [""; 0]);
    assert_eq!(to_judge(r#"{"text": " ", "locations": [{"path": "a.rs"}]}"#), [TO_JUDGE]);
    assert_eq!(to_judge(r#"{"text": "Is it?", "locations": []}"#), [TO_JUDGE]);
    assert_eq!(to_judge(r#"{"text": "Is it?"}"#), [TO_JUDGE]);
}

#[test]
fn only_a_null_verdict_leaves_something_to_judge() {
    let catalogue = Catalogue::new();
    catalogue.arm("small/fail", r#"{"applicable": true, "followed": false, "to_judge": []}"#);
    assert_eq!(
        catalogue.problem(),
        "fail: to_judge: only a verdict of null leaves something to judge. Leave the field out."
    );
}

/// A catalogue whose check has a third arm, where it has to refuse with this line.
fn with_refusal(ending: impl Fn(usize) -> Ending + Send + Sync + 'static) -> Catalogue {
    let catalogue = Catalogue::new();
    catalogue.expect(&json!({
        "pass": {"applicable": true, "followed": null},
        "fail": {"applicable": true, "followed": false},
        "undecided": {"unchecked": "Set the package."},
    }));
    catalogue.arm("small/undecided", "");
    catalogue.act_on("undecided", ending);
    catalogue
}

#[test]
fn a_check_can_be_expected_to_refuse() {
    let catalogue = with_refusal(|_| exited(2, "", "Set the package.\nmore\n"));
    assert_eq!(catalogue.rows(&[])[2], "rust/plain small/undecided: no_verdict -> no_verdict");
    assert_eq!(catalogue.problems(), [""; 0]);
    // A signal can end it too.
    let ended = Ending::Exited {
        code: None,
        output: Some(vec![]),
        errors: "Set the package.".into(),
    };
    assert_eq!(with_refusal(move |_| ended.clone()).problems(), [""; 0]);
}

#[test]
fn a_refusal_has_the_line_the_exit_code_and_no_output() {
    let line = "Set the package.\n";
    let first = "undecided: The first line on standard error: expected \"Set the package.\", and it printed";
    for (ending, problem) in [
        (exited(1, "", "Set a package.\n"), format!("{first} \"Set a package.\".")),
        (exited(1, "", format!("\n{line}")), format!("{first} \"\".")),
        (exited(1, "", format!(" {line}")), format!("{first} \" Set the package.\".")),
        (exited(1, "", ""), format!("{first} nothing there.")),
        (
            exited(0, "", line),
            "undecided: It was expected to give no verdict, and ended with exit code 0. It has to end with another one.".into(),
        ),
        (
            exited(1, FAULT, line),
            "undecided: It was expected to give no verdict, and wrote to standard output. That is for a verdict alone.".into(),
        ),
        (
            Ending::Stopped,
            "undecided: The check took longer than 120 seconds and was stopped.".into(),
        ),
    ] {
        assert_eq!(with_refusal(move |_| ending.clone()).problem(), problem);
    }
}

#[test]
fn a_refusal_is_the_same_both_times() {
    for changes in [
        (|run| exited(1, "", format!("Set the package.\n{run}"))) as fn(usize) -> Ending,
        |run| exited(if run == 0 { 1 } else { 2 }, "", "Set the package."),
    ] {
        let problem = with_refusal(changes).problem();
        assert!(problem.contains("did not print the same"), "{problem}");
    }
}

#[test]
fn the_file_with_the_settings_has_no_say_in_whether_two_runs_are_the_same() {
    // The gateway names one file each time. A real one names another for each run, which
    // `program.rs` shows. What is compared has no such name in it.
    let file = MemoryPrograms::SETTINGS_FILE;
    let catalogue = with_refusal(move |_| exited(1, "", format!("Nothing is in {file}")));
    assert!(catalogue.problem().ends_with("and it printed \"Nothing is in the settings\"."));
}

#[test]
fn an_arm_without_a_folder_is_wrong_and_proves_nothing() {
    let catalogue = Catalogue::new();
    catalogue.remove("packs/rust/fixtures/small/fail");
    assert_eq!(
        catalogue.problems(),
        [
            "fail: packs/rust/fixtures/small/expected.json names this arm, and it has no folder.",
            "check: Its fixtures do not prove that it can both pass and fail. Add an arm that it refutes, with \"followed\" as false.",
        ]
    );
}

#[test]
fn a_check_without_fixtures_is_wrong() {
    let catalogue = Catalogue::new();
    // Without its expected.json, a folder is no fixture set.
    catalogue.remove(EXPECTED);
    assert_eq!(
        catalogue.problem(),
        "check: It has no fixtures. Name it in an expected.json in a folder of packs/rust/fixtures, with an arm that it accepts and one that it refutes."
    );
}

#[test]
fn fixtures_expect_a_check_both_to_accept_and_to_refute() {
    let catalogue = Catalogue::new();
    let needs = |arms: Value| {
        catalogue.expect(&arms);
        let problem = catalogue.problem();
        let (_, needs) = problem.split_once("Add an arm that it ").unwrap();
        needs.to_owned()
    };
    let (pass, fail) = (
        json!({"applicable": true, "followed": null}),
        json!({"applicable": true, "followed": false}),
    );
    assert_eq!(needs(json!({"pass": pass})), "refutes, with \"followed\" as false.");
    assert_eq!(needs(json!({"fail": fail})), "accepts, with \"followed\" as true or null.");
    // One that does not apply is neither, and nor is one that names no verdict.
    let neither = "accepts, with \"followed\" as true or null, and one that it refutes, with \"followed\" as false.";
    catalogue.arm("small/absent", NOT_THERE);
    assert_eq!(needs(json!({"absent": {"applicable": false}})), neither);
    assert_eq!(needs(json!({"fail": {"applicable": true}})), neither);

    // They can be in several sets, and `true` is an arm that it accepts too.
    catalogue.expect(&json!({"fail": fail}));
    catalogue.arm("other/pass", r#"{"applicable": true, "followed": true}"#);
    catalogue.write(
        "packs/rust/fixtures/other/expected.json",
        json!({"validators": {"plain": {"pass": {"followed": true, "applicable": true}}}})
            .to_string(),
    );
    assert_eq!(catalogue.problems(), [""; 0]);
}

#[test]
fn a_fixture_that_names_no_check_is_wrong() {
    let problem = "small: packs/rust/fixtures/small/expected.json names this check, and packs/rust/checks has no executable file of that name.";
    let catalogue = Catalogue::new();
    let expected = catalogue.desk.text(catalogue.at(EXPECTED));
    catalogue.write(
        EXPECTED,
        expected
            .replacen('{', r#"{"check_config": {}, "#, 1)
            .replace(r#""plain""#, r#""gone": {"pass": {"applicable": false}}, "plain""#),
    );
    assert_eq!(catalogue.problem(), problem);
    // It is so too when the pack has no check at all, or one that cannot be run.
    let catalogue = Catalogue::new();
    catalogue.desk.computer.files.set_executable(catalogue.at(RUN), false);
    assert_eq!(catalogue.problem(), problem);
}

#[test]
fn an_expected_json_that_cannot_be_read_is_wrong_and_the_rest_is_tried() {
    let catalogue = Catalogue::new();
    // What proves this one could be in the set that cannot be read.
    catalogue.add_check("packs/rust/checks/other.sh");
    for (text, why) in [
        ("{", "EOF"),
        (r#"{"validators": []}"#, "invalid type"),
        (r#"{"check_config": []}"#, "invalid type"),
        (
            r#"{"validators": {"plain": {"pass": {"unchecked": 5}}}}"#,
            "\"unchecked\" is not a text",
        ),
    ] {
        catalogue.write("packs/rust/fixtures/broken/expected.json", text);
        let problem = catalogue.problem();
        assert!(
            problem
                .starts_with("broken: packs/rust/fixtures/broken/expected.json cannot be read: ")
                && problem.contains(why),
            "{problem}"
        );
    }
    assert_eq!(catalogue.rows(&[]).len(), 3);
    let said = catalogue.run(&[]).out;
    assert!(said.contains("rust fixtures\n  broken\n    packs/rust/"), "{said}");
}

#[test]
fn every_executable_file_directly_in_the_checks_of_a_pack_is_tried() {
    let catalogue = Catalogue::new();
    // Neither of these is a check.
    catalogue.write("packs/rust/checks/lib/shared.sh", "");
    catalogue.write("packs/rust/checks/notes.md", "");
    catalogue.write("packs/go/intents/team/go/a.toml", "");
    // Two files with one name are two checks.
    catalogue.write("packs/rust/checks/plain.py", "");
    catalogue
        .desk
        .computer
        .files
        .set_executable(catalogue.at("packs/rust/checks/plain.py"), true);
    catalogue.act("packs/rust/checks/plain.py", |_, _| printed(NO_FAULT));
    let report = catalogue.report(&[]);
    assert_eq!(report["tried"], json!({"checks": 2, "packs": 1}));
    let rows = report["rows"].as_array().unwrap().iter();
    let ran: Vec<String> =
        rows.map(|row| format!("{} {} {}", row["run"], row["arm"], row["ok"])).collect();
    assert_eq!(
        ran,
        [
            r#""packs/rust/checks/plain.py" "fail" false"#,
            r#""packs/rust/checks/plain.py" "pass" true"#,
            r#""packs/rust/checks/plain.sh" "fail" true"#,
            r#""packs/rust/checks/plain.sh" "pass" true"#,
        ]
    );
}

#[test]
fn a_check_that_is_a_link_out_of_the_catalogue_does_not_run() {
    let catalogue = Catalogue::new();
    catalogue.desk.put("/work/elsewhere/plain.sh", "");
    catalogue.remove(RUN);
    catalogue
        .desk
        .computer
        .files
        .put_link(catalogue.at(RUN), "/work/elsewhere/plain.sh");
    let why = "The check packs/rust/checks/plain.sh is not a file inside the catalogue.";
    assert_eq!(catalogue.problems(), [format!("fail: {why}"), format!("pass: {why}")]);
}

/// A second pack, whose one check has the name of the one for Rust, and one more for Rust.
fn with_more_checks() -> Catalogue {
    let catalogue = Catalogue::new();
    catalogue.add_check("packs/rust/checks/other.sh");
    catalogue.add_check("packs/go/checks/plain.sh");
    catalogue
}

#[test]
fn checks_can_be_named_by_language_and_by_name() {
    let catalogue = with_more_checks();
    let (go, other) = ("go/plain -/-: - -> -", "rust/other -/-: - -> -");
    let plain = [
        "rust/plain small/fail: not_held -> not_held",
        "rust/plain small/pass: no_fault -> no_fault",
    ];
    for (arguments, expected) in [
        (&[][..], vec![go, plain[0], plain[1], other]),
        (&["plain"], vec![go, plain[0], plain[1]]),
        (&["rust/plain"], plain.to_vec()),
        (&["other", "go/plain"], vec![go, other]),
        (&["--language", "go"], vec![go]),
        (&["--language", "rust", "plain"], plain.to_vec()),
        (&["--language", "rust", "--language", "go", "other"], vec![other]),
    ] {
        assert_eq!(catalogue.rows(arguments), expected, "{arguments:?}");
    }
    assert_eq!(catalogue.report(&["plain"])["tried"], json!({"checks": 2, "packs": 2}));
}

#[test]
fn a_name_that_nothing_has_is_refused() {
    let catalogue = with_more_checks();
    for (arguments, why) in [
        (&["plane"][..], "there is no check 'plane' in a language pack."),
        (&["go/other"], "there is no check 'go/other' in a language pack."),
        (
            &["--language", "go", "other"],
            "there is no check 'other' in the language packs named (go).",
        ),
        (
            &["--language", "perl"],
            "no language pack 'perl' has checks or fixtures. Those that have: go, rust",
        ),
    ] {
        let printed = catalogue.run(arguments);
        assert_eq!((printed.code, &*printed.out), (2, ""));
        assert!(printed.err.contains(why), "{}", printed.err);
    }
}

#[test]
fn the_text_has_what_is_wrong_then_how_to_see_more_then_a_count() {
    let catalogue = with_more_checks();
    catalogue.arm("small/fail", NO_FAULT);
    let printed = catalogue.run(&["--language", "rust"]);
    assert_eq!(printed.code, 1);
    assert_eq!(
        printed.out,
        "\
Read the files on disk in /work/catalogue.

rust/other
  It has no fixtures. Name it in an expected.json in a folder of packs/rust/fixtures, with an arm that it accepts and one that it refutes.

rust/plain
  small/fail
    followed: expected false, and it printed null.

To try one check again, name it, such as: assay calibrate rust/other
To see every row, with what was expected and found, add --json.

Something is wrong in 2 of 3 rows. Tried 2 checks of 1 language pack.
"
    );
}

#[test]
fn a_commit_is_tried_when_it_is_named() {
    let catalogue = Catalogue::new();
    let commit = catalogue.desk.computer.commit(CATALOGUE);
    catalogue.arm("small/fail", NO_FAULT);
    assert_eq!(catalogue.run(&[]).code, 1);
    let committed = catalogue.run(&["--catalogue-revision", "HEAD"]);
    assert_eq!(committed.code, 0, "{}", committed.out);
    assert!(committed.out.starts_with(&format!("Read commit {} of", &commit[..7])));
    assert!(committed.err.contains("changes that are not committed"));
}

#[test]
fn a_catalogue_without_checks_in_packs_has_nothing_to_try() {
    let catalogue = Catalogue::new();
    catalogue.remove("packs");
    let printed = catalogue.run(&[]);
    assert_eq!(printed.code, 0);
    assert!(printed.out.ends_with("so there was nothing to try.\n"));
}

#[test]
fn what_cannot_be_tried_ends_with_2() {
    let catalogue = Catalogue::new();
    catalogue.desk.computer.files.put_folder("/work/empty");
    let printed = catalogue.run(&["--catalogue", "/work/empty"]);
    assert_eq!((printed.code, &*printed.out), (2, ""));
    assert!(printed.err.contains("has no intents folder"));
    catalogue.desk.computer.go_to("/work/empty");
    assert!(catalogue.desk.refused(&["calibrate"]).contains("no catalogue is named"));
}
