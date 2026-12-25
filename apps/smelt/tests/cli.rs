//! What `smelt` does: each command runs against a small catalogue, and a codebase in
//! a git repository of its own whose decisions are in its records. All of it is in
//! memory. `program.rs` starts the program itself.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
use alloy_graph::{
    domain::{Decision, Outcome, commands::Command as Change},
    files::{Content, FileGateway},
    model::NamedNode,
    vocab::{self, Kind},
};
use alloy_workbench::{
    Common, Edit, Places, Printed, Session,
    computer::{Computer, MemoryComputer},
};
use clap::Parser;
use jiff::Timestamp;
use serde_json::Value;
use smelt::Cli;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

const FAKES: &str = "team/rust/prefer-fakes";
const TRACING: &str = "team/use-tracing";
const GATEWAYS: &str = "team/put-gateways";

const DETAILS: &str = ".intent/guidance.md";

/// Everything a person has. The copies of the catalogue's commits are not in it.
const WORK: &str = "/work";
const CATALOGUE: &str = "/work/catalogue";
const CODEBASE: &str = "/work/rate-card";

/// A catalogue and a codebase, each a git repository with one commit, on a computer
/// in memory. A person is in the codebase.
struct World {
    computer: MemoryComputer,
}

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn noon() -> Timestamp {
    "2026-12-04T12:00:00Z".parse().unwrap()
}

impl World {
    /// A codebase in Rust with no records.
    fn new() -> Self {
        let world = Self {
            computer: MemoryComputer::default(),
        };
        world.write("Cargo.toml", "[package]\n");
        world.put_in_catalogue(
            "ecosystems.toml",
            "[rust]\nsignatures = [{ file = \"Cargo.toml\" }]\n",
        );
        world.teach(
            FAKES,
            r#"
title = "Prefer fakes"
category = "testing"
strategy = "Write in-memory fakes"
threat = "Mocks make tests brittle."
capability = "Tests stay fast."
tradeoff = "Fakes are code to keep."
evidence = [{ description = "Test doubles implement our own traits." }]
[examples.rust]
good = "struct FakeMailer;"
"#,
        );
        world.teach(TRACING, "title = \"Use structured tracing\"\nstrategy = \"Emit spans.\"\n");
        world.teach(
            GATEWAYS,
            "title = \"Put gateways at boundaries\"\ncategory = \"architecture\"\nstrategy = \"Wrap what others own.\"\n",
        );
        world.computer.commit(CODEBASE);
        world.computer.go_to(CODEBASE);
        world
    }

    /// A codebase whose records describe it and say nothing else.
    fn described() -> Self {
        let world = Self::new();
        world.record(&[Change::DescribeCodebase {
            title: "Rate card".into(),
            description: String::new(),
        }]);
        world
    }

    /// A codebase that adopted one intent.
    fn adopting() -> Self {
        let world = Self::described();
        world.decide(FAKES, Decision::Adopted, None);
        world
    }

    /// The same, with its guidance written.
    fn written() -> Self {
        let world = Self::adopting();
        world.ok(&["write", "--apply"]);
        world
    }

    fn put_in_catalogue(&self, path: &str, text: &str) {
        self.computer.files.put(Path::new(CATALOGUE).join(path), text);
    }

    fn commit_catalogue(&self) {
        self.computer.commit(CATALOGUE);
    }

    /// Put an intent in the catalogue, and commit it.
    fn teach(&self, key: &str, text: &str) {
        self.put_in_catalogue(&record_of(key), text);
        self.commit_catalogue();
    }

    /// The record of an intent in the catalogue.
    fn taught(&self, key: &str) -> String {
        self.computer.files.read(&Path::new(CATALOGUE).join(record_of(key))).unwrap()
    }

    /// Take an intent out of the catalogue, and commit that.
    fn forget(&self, key: &str) {
        self.computer.files.take_out(Path::new(CATALOGUE).join(record_of(key)));
        self.commit_catalogue();
    }

    /// Change the codebase's records, as another tool does.
    fn record(&self, changes: &[Change]) {
        let common = Common {
            places: Places {
                repo: Some(CODEBASE.into()),
                catalogue: Some(CATALOGUE.into()),
            },
            catalogue_revision: None,
            working_files: true,
            json: false,
        };
        let mut session = Session::open(&common, &self.computer()).unwrap();
        let mut edit = Edit::new(&session.model);
        for change in changes {
            edit.make(change).unwrap();
        }
        session.save(&edit.draft, true).unwrap();
    }

    fn decide(&self, key: &str, stance: Decision, reason: Option<&str>) {
        self.record(&[Change::TakeStance {
            intent: intent(key),
            stance,
            reason: reason.map(str::to_owned),
            by: "Robin Example".into(),
            at: noon(),
        }]);
    }

    fn computer(&self) -> Arc<dyn Computer> {
        Arc::new(self.computer.clone())
    }

    fn write(&self, path: &str, text: &str) {
        self.computer.files.put(self.at(path), text);
    }

    /// A path of the codebase, in full.
    fn at(&self, path: &str) -> PathBuf {
        Path::new(CODEBASE).join(path)
    }

    /// What a file of the codebase holds.
    fn file(&self, path: &str) -> String {
        self.computer.files.read(&self.at(path)).unwrap()
    }

    fn has(&self, path: &str) -> bool {
        self.computer.files.is_there(&self.at(path))
    }

    /// Every file a person has.
    fn everything(&self) -> impl PartialEq + use<> {
        self.computer.files.contents(WORK)
    }

    /// The command, run in the codebase. The catalogue is named when the arguments do
    /// not, so what the environment names does not matter. Without `--apply` no file
    /// may change.
    fn run(&self, arguments: &[&str]) -> Printed {
        let mut line = [&["smelt"], arguments].concat();
        if !arguments.contains(&"--catalogue") {
            line.extend(["--catalogue", CATALOGUE]);
        }
        let before = self.everything();
        let printed =
            Printed::of(smelt::run(&Cli::try_parse_from(line).unwrap(), &self.computer()));
        if !arguments.contains(&"--apply") {
            assert!(self.everything() == before, "{arguments:?} changed a file");
        }
        printed
    }

    /// Standard output of a command that must succeed.
    fn ok(&self, arguments: &[&str]) -> String {
        let printed = self.run(arguments);
        assert_eq!(printed.code, 0, "{arguments:?}: {}", printed.err);
        printed.out
    }

    /// Standard error of a command that must fail, print no answer and change no
    /// file.
    fn refused(&self, arguments: &[&str]) -> String {
        let before = self.everything();
        let printed = self.run(arguments);
        assert_eq!(printed.code, 2, "{arguments:?}: {}", printed.out);
        assert_eq!(printed.out, "");
        assert!(self.everything() == before, "{arguments:?} changed a file");
        printed.err
    }

    /// The exit code of `status`, and the state of each file.
    fn status(&self) -> (u8, [String; 2]) {
        let printed = self.run(&["status", "--json"]);
        let report: Value = serde_json::from_str(&printed.out)
            .unwrap_or_else(|error| panic!("{error}: {}", printed.err));
        assert_eq!(report["exit_code"], printed.code);
        let state = |at: usize| report["files"][at]["state"].as_str().unwrap().to_owned();
        (printed.code, [0, 1].map(state))
    }
}

/// The file of an intent, from the root of the catalogue.
fn record_of(key: &str) -> String {
    format!("intents/{key}.toml")
}

fn up_to_date() -> (u8, [String; 2]) {
    (0, ["up_to_date".into(), "up_to_date".into()])
}

#[test]
fn a_plan_shows_what_would_be_written_and_writes_nothing() {
    let world = World::adopting();
    world.write("AGENTS.md", "# Ours\n");

    let output = world.run(&["write"]);

    assert_eq!(output.code, 0);
    let plan = output.out;
    assert!(
        plan.contains("Would change AGENTS.md:\nline 2:\n+\n+ <!-- smelt:start "),
        "{plan}"
    );
    assert!(plan.contains("+ - Prefer fakes. Write in-memory fakes.\n"), "{plan}");
    assert!(plan.contains("Would create .intent/guidance.md:\n"), "{plan}");
    assert_eq!(output.err, "Nothing was written. To write this, run it again with --apply.\n");
    assert_eq!(world.file("AGENTS.md"), "# Ours\n");
    assert!(!world.has(DETAILS));
}

#[test]
fn the_section_is_short_and_the_details_have_the_reasons() {
    let world = World::adopting();
    world.decide(
        TRACING,
        Decision::Declined,
        Some("This tool is run by hand, and its output is for a person."),
    );
    world.decide(GATEWAYS, Decision::Deferred, Some("After the release."));
    world.ok(&["write", "--apply"]);
    assert_eq!(
        world.file("AGENTS.md"),
        "\
<!-- smelt:start Generated by smelt. Do not edit this section. To write it again, run: smelt write --apply -->
## Engineering intents

This codebase has adopted these intents. Keep to them in every change.

- Prefer fakes. Write in-memory fakes.

Decided against, so do not bring in: Use structured tracing.

Before you design or review a change that one of these touches, read `.intent/guidance.md`. It has the reasons, the costs and how each intent is judged.

Before you look for something to improve, run `assay status`. It lists the adopted intents that the code does not hold, and where. Those come first, before anything that you find yourself. When you have corrected one, run `assay check` with its key and `--apply`, and commit the records that it writes together with your change.
<!-- smelt:end -->
"
    );
    assert_eq!(
        world.file(DETAILS),
        "\
# Engineering guidance

What this codebase decided about its engineering intents, and why. Smelt wrote this file from the records in this folder and the catalogue of intents. Do not edit it. To write it again, run `smelt write --apply`.

It does not say whether the code holds each intent now. To see that, run `assay status`.

## Testing

### Prefer fakes

Write in-memory fakes.

- What goes wrong otherwise: Mocks make tests brittle.
- What it gives: Tests stay fast.
- What it costs: Fakes are code to keep.
- How it is judged: Test doubles implement our own traits.
- In the catalogue: `team/rust/prefer-fakes`

Like this:

```rust
struct FakeMailer;
```

## Decided against

Do not bring these in. If one now seems right, ask for the decision to be changed first.

### Use structured tracing

- Why not: This tool is run by hand, and its output is for a person.
- What it would have us do: Emit spans.
- In the catalogue: `team/use-tracing`
"
    );
}

/// Teach this many more intents, and adopt them.
fn adopt_more(world: &World, numbers: std::ops::RangeInclusive<usize>) {
    let changes: Vec<Change> = numbers
        .map(|at| {
            let key = format!("team/rule-{at:02}");
            world.teach(
                &key,
                &format!(
                    "title = \"Keep rule {at:02}\"\ncategory = \"code_quality\"\nstrategy = \"Do number {at:02}.\"\n"
                ),
            );
            Change::TakeStance {
                intent: intent(&key),
                stance: Decision::Adopted,
                reason: None,
                by: "Robin Example".into(),
                at: noon(),
            }
        })
        .collect();
    world.record(&changes);
}

#[test]
fn with_more_than_twenty_intents_the_section_has_only_their_names() {
    let world = World::adopting();
    adopt_more(&world, 2..=20);
    world.ok(&["write", "--apply"]);
    let long = world.file("AGENTS.md");
    assert!(long.contains("\n- Prefer fakes. Write in-memory fakes.\n"), "{long}");
    assert!(long.contains("\n- Keep rule 20. Do number 20.\n"), "{long}");

    adopt_more(&world, 21..=21);
    assert_eq!(world.status(), (1, ["out_of_date".into(), "out_of_date".into()]));
    world.ok(&["write", "--apply"]);
    assert_eq!(world.status(), up_to_date());

    let short = world.file("AGENTS.md");
    assert!(
        short.contains("\n\n### Code quality\n\n- Keep rule 02\n- Keep rule 03\n"),
        "{short}"
    );
    assert!(short.contains("- Keep rule 21\n\n### Testing\n\n- Prefer fakes\n\n"), "{short}");
    assert!(!short.contains("Do number"), "{short}");
    let details = world.file(DETAILS);
    assert!(details.contains("\n### Keep rule 21\n\nDo number 21.\n"), "{details}");
}

#[test]
fn a_section_with_every_word_of_many_intents_is_out_of_date_and_gets_shorter() {
    let world = World::adopting();
    adopt_more(&world, 2..=81);
    world.ok(&["write", "--apply"]);
    let short = world.file("AGENTS.md");
    // As a smelt that knew no short form wrote it.
    let lines: String = (2..=81)
        .map(|at| format!("- Keep rule {at:02}. Do number {at:02}.\n"))
        .collect();
    let long = format!(
        "# Ours\n\n<!-- smelt:start Generated by smelt. Do not edit this section. To write it again, run: smelt write --apply -->\n## Engineering intents\n\nThis codebase has adopted these intents. Keep to them in every change.\n\n{lines}- Prefer fakes. Write in-memory fakes.\n\nBefore you design or review a change that one of these touches, read `.intent/guidance.md`. It has the reasons, the costs and how each intent is judged.\n<!-- smelt:end -->\n\nAfter\n"
    );
    world.write("AGENTS.md", &long);
    assert_eq!(world.status(), (1, ["out_of_date".into(), "up_to_date".into()]));
    world.ok(&["write", "--apply"]);
    assert_eq!(world.file("AGENTS.md"), format!("# Ours\n\n{short}\nAfter\n"));
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn what_the_codebase_does_its_own_way_keeps_its_words_in_the_short_form() {
    let world = World::adopting();
    adopt_more(&world, 2..=21);
    world.record(&[Change::SetLocalStrategy {
        intent: intent(FAKES),
        text: "Write the fakes by hand, in one file".into(),
    }]);
    world.ok(&["write", "--apply"]);
    let short = world.file("AGENTS.md");
    assert!(
        short.contains("\n- Prefer fakes. Write the fakes by hand, in one file.\n"),
        "{short}"
    );
    assert!(short.contains("\n- Keep rule 21\n"), "{short}");
}

#[test]
fn the_rules_of_a_linter_are_in_the_details_and_change_nothing_else() {
    let world = World::written();
    let before = (world.file("AGENTS.md"), world.file(DETAILS));
    let judged = "Test doubles implement our own traits.";
    let record = world
        .taught(FAKES)
        .replace(
            &format!("\"{judged}\" }}"),
            &format!("\"{judged}\", language = \"rust\", tool = \"clippy\", rules = [\"unwrap_used\", \"panic\"] }}"),
        );
    world.teach(FAKES, &record);
    world.ok(&["write", "--apply"]);
    assert_eq!(world.file("AGENTS.md"), before.0);
    let line = format!("- How it is judged: {judged}\n");
    let rules = "- Rules of clippy that carry it: `panic`, `unwrap_used`.\n";
    assert_eq!(world.file(DETAILS), before.1.replace(&line, &format!("{line}{rules}")));
}

#[test]
fn the_checks_of_a_language_pack_are_in_the_details_for_that_language() {
    let world = World::written();
    world.decide(GATEWAYS, Decision::Adopted, None);
    world.ok(&["write", "--apply"]);
    let (section, details) = (world.file("AGENTS.md"), world.file(DETAILS));
    let pack = |language: &str, linter: &str| {
        let text = format!(
            "[[checks]]\nintent = \"{GATEWAYS}\"\ntool = \"{linter}\"\nrules = [\"one\"]\ndescription = \"Judged by {linter}.\"\n"
        );
        world.put_in_catalogue(&format!("packs/{language}/pack.toml"), &text);
        world.commit_catalogue();
    };
    world.put_in_catalogue(
        "ecosystems.toml",
        "[rust]\nsignatures = [{ file = \"Cargo.toml\" }]\n[elixir]\nsignatures = [{ file = \"mix.exs\" }]\n",
    );
    // Nothing here is in Elixir.
    pack("elixir", "credo");
    world.ok(&["write", "--apply"]);
    assert_eq!(world.file(DETAILS), details);
    pack("rust", "clippy");
    world.ok(&["write", "--apply"]);
    let now = world.file(DETAILS);
    assert_ne!(now, details);
    assert!(now.contains("- How it is judged: Judged by clippy.\n"), "{now}");
    assert!(now.contains("- Rules of clippy that carry it: `one`.\n"), "{now}");
    assert_eq!(world.file("AGENTS.md"), section);
}

#[test]
fn a_reason_that_intents_share_is_written_like_one_in_their_own_words() {
    let world = World::written();
    let before = (world.file("AGENTS.md"), world.file(DETAILS));
    for (key, kind, text) in [
        ("brittle-tests", "threat", "Mocks make tests brittle."),
        ("fakes-are-code", "tradeoff", "Fakes are code to keep."),
    ] {
        world.put_in_catalogue(
            &format!("claims/testing/{key}.toml"),
            &format!("kind = \"{kind}\"\ntext = \"{text}\"\n"),
        );
    }
    let record = world
        .taught(FAKES)
        .replace("\"Mocks make tests brittle.\"", "{ claim = \"testing/brittle-tests\" }")
        .replace("\"Fakes are code to keep.\"", "{ claim = \"testing/fakes-are-code\" }");
    assert_eq!(record.matches("claim = ").count(), 2);
    world.teach(FAKES, &record);
    assert_eq!(world.status(), up_to_date());
    world.ok(&["write", "--apply"]);
    assert_eq!((world.file("AGENTS.md"), world.file(DETAILS)), before);
}

#[test]
fn writing_again_changes_nothing() {
    let world = World::written();
    let before = (world.file("AGENTS.md"), world.file(DETAILS));
    let output = world.run(&["write", "--apply"]);
    assert_eq!(
        output.out,
        "Rate card: 1 adopted intent, 0 decided against\nAGENTS.md is up to date.\n.intent/guidance.md is up to date.\n"
    );
    assert_eq!(output.err, "");
    assert_eq!((world.file("AGENTS.md"), world.file(DETAILS)), before);
}

#[test]
fn what_people_wrote_around_the_section_stays_as_it_was() {
    let world = World::adopting();
    let (above, below) = ("# Ours  \n\n\ttabbed\n\n", "\n\n## More\n\n\nno line ending");
    world.write(
        "AGENTS.md",
        &format!("{above}<!-- smelt:start -->\nOld\n<!-- smelt:end -->{below}"),
    );
    world.ok(&["write", "--apply"]);
    let text = world.file("AGENTS.md");
    let section = text.strip_prefix(above).and_then(|text| text.strip_suffix(below)).unwrap();
    assert!(section.starts_with("<!-- smelt:start ") && section.ends_with("<!-- smelt:end -->"));
    assert!(section.contains("- Prefer fakes."));
    assert!(!section.contains("Old"));
}

#[test]
fn files_with_windows_line_endings_keep_them() {
    let world = World::adopting();
    world.write("AGENTS.md", "# Ours\r\n");
    world.write(DETAILS, "Checked out\r\n");
    world.ok(&["write", "--apply"]);
    for path in ["AGENTS.md", DETAILS] {
        let text = world.file(path);
        assert!(text.contains("Prefer fakes"), "{path}: {text}");
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count(), "{path}: {text}");
    }
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn broken_markers_are_refused_by_line_and_nothing_is_written() {
    let world = World::adopting();
    let broken = "# Ours\n<!-- smelt:start -->\nText\n";
    world.write("AGENTS.md", broken);
    for command in [&["write", "--apply"][..], &["write"], &["status"]] {
        let error = world.refused(command);
        assert!(
            error.contains("AGENTS.md cannot be used")
                && error.contains("line 2: a section starts that never ends"),
            "{error}"
        );
    }
    assert_eq!(world.file("AGENTS.md"), broken);
    assert!(!world.has(DETAILS));
}

#[test]
fn markers_shown_in_code_are_not_the_section() {
    let world = World::adopting();
    let shown = "```\n<!-- smelt:start -->\n```\n";
    world.write("AGENTS.md", shown);
    world.ok(&["write", "--apply"]);
    assert!(world.file("AGENTS.md").starts_with(&format!("{shown}\n<!-- smelt:start Gen")));
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn the_codebases_own_terms_are_in_the_guidance() {
    let world = World::described();
    world.decide(FAKES, Decision::Adopted, Some("The tests run offline."));
    world.record(&[Change::SetLocalScope {
        intent: intent(FAKES),
        paths: vec!["src/api".into()],
    }]);
    world.ok(&["write", "--apply"]);
    let section = world.file("AGENTS.md");
    assert!(
        section.contains("- Prefer fakes. Write in-memory fakes. Only in `src/api`.\n"),
        "{section}"
    );
    let details = world.file(DETAILS);
    assert!(details.contains("- Only in: `src/api`.\n"), "{details}");
    assert!(details.contains("- What we expect here: The tests run offline.\n"), "{details}");
}

#[test]
fn status_follows_the_decisions() {
    let world = World::adopting();
    assert_eq!(world.status(), (1, ["missing".into(), "missing".into()]));
    world.ok(&["write", "--apply"]);
    assert_eq!(world.status(), up_to_date());
    world.decide(GATEWAYS, Decision::Adopted, None);
    let output = world.run(&["status"]);
    assert_eq!(output.code, 1);
    assert_eq!(
        output.out,
        "Rate card: 2 adopted intents, 0 decided against\nAGENTS.md: out of date\n.intent/guidance.md: out of date\n"
    );
    assert_eq!(output.err, "To bring it up to date, run: smelt write --apply\n");
}

#[test]
fn status_follows_the_committed_catalogue() {
    let world = World::written();
    // Only the details say what it costs.
    let edited = world.taught(FAKES).replace("Fakes are code to keep.", "Fakes take time.");
    world.put_in_catalogue(&record_of(FAKES), &edited);
    assert_eq!(world.status(), up_to_date());
    world.commit_catalogue();
    assert_eq!(world.status(), (1, ["up_to_date".into(), "out_of_date".into()]));
}

#[test]
fn what_a_check_finds_does_not_change_the_guidance() {
    let world = World::written();
    world.record(&[Change::RecordObservation {
        intent: intent(FAKES),
        outcome: Outcome::NotBorneOut,
        note: None,
        measures: vec![],
        findings: vec![],
        by: "Robin Example".into(),
        at: noon(),
    }]);
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn an_edit_of_the_section_by_hand_is_out_of_date() {
    let world = World::written();
    let edited = world.file("AGENTS.md").replace("Prefer fakes", "Prefer mocks");
    world.write("AGENTS.md", &edited);
    assert_eq!(world.status(), (1, ["out_of_date".into(), "up_to_date".into()]));
}

#[test]
fn status_that_cannot_tell_ends_with_two() {
    let world = World::written();
    let error = world.refused(&["status", "--catalogue", "/nowhere"]);
    assert!(error.contains("the catalogue folder /nowhere cannot be read"), "{error}");
}

#[test]
fn with_no_records_it_says_what_to_do_first_and_writes_nothing() {
    let world = World::new();
    for command in [&["write", "--apply"][..], &["status"]] {
        let output = world.run(command);
        assert_eq!(output.code, 0);
        assert!(output.err.contains("assay init"), "{}", output.err);
    }
    assert!(!world.has("AGENTS.md") && !world.has(".intent"));
}

#[test]
fn with_nothing_adopted_any_more_the_guidance_is_taken_out() {
    let world = World::adopting();
    world.write("AGENTS.md", "# Ours\n");
    world.ok(&["write", "--apply"]);
    world.decide(FAKES, Decision::Deferred, Some("After the release."));
    assert_eq!(world.status(), (1, ["not_needed".into(), "not_needed".into()]));

    let output = world.run(&["write", "--apply"]);

    assert!(output.err.contains("assay adopt INTENT --apply"));
    assert_eq!(world.file("AGENTS.md"), "# Ours\n");
    assert!(!world.has(DETAILS));
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn an_adopted_intent_the_catalogue_lost_is_left_out_and_named() {
    let world = World::adopting();
    world.decide(GATEWAYS, Decision::Adopted, None);
    world.forget(GATEWAYS);
    let output = world.run(&["write", "--apply"]);
    assert_eq!(output.code, 0);
    assert!(output.err.starts_with(&format!("Left out {GATEWAYS}.")), "{}", output.err);
    assert!(!world.file(DETAILS).contains("Put gateways"));
}

#[test]
fn a_catalogue_with_none_of_the_intents_does_not_empty_the_guidance() {
    let world = World::written();
    let before = world.file("AGENTS.md");
    world.forget(FAKES);
    let error = world.refused(&["write", "--apply"]);
    assert!(error.contains("the catalogue has none of the intents"), "{error}");
    assert_eq!(world.file("AGENTS.md"), before);
}

#[test]
fn another_file_can_hold_the_section() {
    let world = World::adopting();
    world.ok(&["write", "--file", "CLAUDE.md", "--apply"]);
    assert!(
        world
            .file("CLAUDE.md")
            .contains("run: smelt write --file CLAUDE.md --apply -->")
    );
    assert!(!world.has("AGENTS.md"));
    world.ok(&["status", "--file", "CLAUDE.md"]);
}

#[test]
fn a_file_outside_the_codebase_is_refused() {
    let world = World::adopting();
    let outside = "/work/outside.md";
    world.computer.files.put(outside, "Theirs\n");
    world.computer.files.put_link(world.at("link.md"), outside);
    for (path, why) in [
        ("../outside.md", "is not a file inside the codebase"),
        (outside, "is not a file inside the codebase"),
        ("link.md", "leads to a file outside the codebase"),
        (".intent/notes.md", "is in .intent"),
        ("nowhere/AGENTS.md", "Make it first"),
    ] {
        let error = world.refused(&["write", "--file", path, "--apply"]);
        assert!(error.contains(why), "{path}: {error}");
    }
    assert_eq!(world.computer.files.read(Path::new(outside)).unwrap(), "Theirs\n");
    assert!(!world.has(DETAILS));
}

#[test]
fn a_file_that_cannot_hold_the_section_is_refused() {
    let world = World::adopting();
    let files = &world.computer.files;
    files.put(world.at("odd.md"), [b'a', 0xff]);
    files.put_folder(world.at("notes"));
    files.put_link(world.at("lost.md"), "nowhere.md");
    files.put(world.at("secret.md"), "Theirs\n");
    files.set_readable(world.at("secret.md"), false);
    for (path, why) in [
        (
            "odd.md",
            "odd.md is not text in UTF-8, so nothing can be added to it: invalid utf-8 sequence",
        ),
        ("notes", "notes is a folder. Name a file"),
        ("lost.md", "lost.md is a link that leads nowhere"),
        ("secret.md", "secret.md cannot be read"),
    ] {
        let error = world.refused(&["write", "--file", path, "--apply"]);
        assert!(error.starts_with(&format!("error: {why}")), "{path}: {error}");
    }
}

#[test]
fn a_file_that_cannot_be_written_is_named_and_stays_as_it_was() {
    let world = World::adopting();
    world.write("AGENTS.md", "# Ours\n");
    world.computer.files.set_writable(world.at("AGENTS.md"), false);
    let printed = world.run(&["write", "--apply"]);
    assert_eq!((printed.code, printed.out.as_str()), (2, ""));
    assert!(
        printed.err.starts_with("error: AGENTS.md cannot be written: "),
        "{}",
        printed.err
    );
    assert_eq!(world.file("AGENTS.md"), "# Ours\n");
    // The details are there before anything points at them.
    assert!(world.has(DETAILS));
}

#[test]
fn a_link_stays_a_link_and_a_file_keeps_its_permissions() {
    let world = World::adopting();
    let files = &world.computer.files;
    world.write("CLAUDE.md", "# Ours\n");
    files.set_executable(world.at("CLAUDE.md"), true);
    files.put_link(world.at("AGENTS.md"), "CLAUDE.md");
    world.ok(&["write", "--apply"]);
    assert_eq!(
        files.contents(CODEBASE)[Path::new("AGENTS.md")],
        Content::Link("CLAUDE.md".into())
    );
    assert!(world.file("CLAUDE.md").contains("- Prefer fakes."));
    assert!(files.is_executable(&world.at("CLAUDE.md")));
}

/// A codebase whose details file is a link to this, with something to write there or
/// with something to remove.
fn with_details_linked_to(target: &str, nothing_decided: bool) -> World {
    let world = World::adopting();
    if nothing_decided {
        world.decide(FAKES, Decision::Deferred, Some("After the release."));
    }
    world.write("README.md", "# Ours\n");
    world.computer.files.put("/work/outside.md", "Theirs\n");
    world.write(".intent/notes.md", "Notes\n");
    world.write(".intent/more.ttl", "# Records.\n");
    world.computer.files.put_folder(world.at(".intent/folder"));
    world.computer.files.put_link(world.at(DETAILS), target);
    world
}

#[test]
fn a_details_file_that_leads_out_of_its_folder_or_to_a_record_is_refused() {
    for (target, why) in [
        ("../README.md", "is a link to a file outside .intent"),
        ("/work/outside.md", "is a link to a file outside .intent"),
        ("../nowhere.md", "is a link that leads nowhere"),
        ("nowhere.md", "is a link that leads nowhere"),
        ("more.ttl", "is a link to a file of records"),
        ("folder", "is a link to a folder"),
    ] {
        for nothing_decided in [false, true] {
            let world = with_details_linked_to(target, nothing_decided);
            for command in [&["write", "--apply"][..], &["write"], &["status"]] {
                let error = world.refused(command);
                let said = format!("error: {DETAILS} {why}, ");
                assert!(error.starts_with(&said), "{target}, {command:?}: {error}");
                assert!(
                    error.contains("Remove the link, or put a file in its place"),
                    "{target}, {command:?}: {error}"
                );
                assert!(!error.contains("--file"), "{target}, {command:?}: {error}");
            }
            assert!(!world.has("AGENTS.md"));
        }
    }
}

#[test]
fn a_details_file_can_be_a_link_that_stays_in_its_folder() {
    let world = with_details_linked_to("notes.md", false);
    world.ok(&["write", "--apply"]);
    assert_eq!(
        world.computer.files.contents(CODEBASE)[Path::new(DETAILS)],
        Content::Link("notes.md".into())
    );
    assert!(world.file(".intent/notes.md").starts_with("# Engineering guidance\n"));
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn a_details_file_that_is_a_link_is_taken_out_with_the_file_it_leads_to() {
    let world = with_details_linked_to("notes.md", false);
    world.ok(&["write", "--apply"]);
    world.decide(FAKES, Decision::Deferred, Some("After the release."));

    let plan = world.ok(&["write"]);
    let both =
        "remove .intent/guidance.md, a link, and .intent/notes.md, the file that it leads to";
    assert!(plan.contains(&format!("\nWould {both}:\n")), "{plan}");
    let report: Value = serde_json::from_str(&world.ok(&["write", "--json"])).unwrap();
    assert_eq!(report["also_removed"], serde_json::json!([".intent/notes.md"]));

    let done = world.ok(&["write", "--apply"]);
    assert!(done.contains(&format!("\n{}.\n", both.replace("remove", "Removed"))), "{done}");
    assert!(!world.has(DETAILS) && !world.has(".intent/notes.md"));
    // The next run has nothing to refuse, and nothing to do.
    assert_eq!(world.status(), up_to_date());
    let report: Value = serde_json::from_str(&world.ok(&["write", "--json"])).unwrap();
    assert_eq!(report["also_removed"], serde_json::json!([]));
}

#[test]
fn a_file_behind_a_link_that_cannot_be_removed_is_named_and_the_next_run_is_not_refused() {
    let world = with_details_linked_to("notes.md", true);
    world.computer.files.set_writable(world.at(".intent/notes.md"), false);
    let printed = world.run(&["write", "--apply"]);
    assert_eq!((printed.code, printed.out.as_str()), (2, ""));
    assert!(
        printed.err.starts_with("error: .intent/notes.md cannot be removed: "),
        "{}",
        printed.err
    );
    assert_eq!(world.file(".intent/notes.md"), "Notes\n");
    assert_eq!(world.status(), up_to_date());
}

/// A codebase that adopted one intent, whose folder of records is a link to this.
fn with_records_linked_to(target: &str) -> World {
    let world = World::adopting();
    let files = &world.computer.files;
    for (path, content) in files.contents(world.at(".intent")) {
        if let Content::File { bytes, .. } = content {
            files.put(Path::new(CODEBASE).join(target).join(path), bytes);
        }
    }
    files.take_out(world.at(".intent"));
    files.put_link(world.at(".intent"), target);
    world
}

#[test]
fn the_section_does_not_go_in_the_folder_that_the_records_are_really_in() {
    let world = with_records_linked_to("kept/records");
    world.write("kept/records/notes.md", "Notes\n");
    for path in [
        "kept/records/notes.md",
        "kept/records/new.md",
        ".intent/notes.md",
        ".intent/new.md",
    ] {
        for command in ["write", "status"] {
            let error = world.refused(&[command, "--file", path]);
            let said = format!("error: {path} is in .intent, which people and agents do not read");
            assert!(error.starts_with(&said), "{error}");
        }
    }
    // The folder around it is an ordinary one.
    world.ok(&["write", "--file", "kept/AGENTS.md", "--apply"]);
    assert!(world.has("kept/AGENTS.md"));
}

#[test]
fn the_folder_of_the_records_can_be_a_link_that_stays_in_the_codebase() {
    let world = with_records_linked_to("kept/records");
    world.ok(&["write", "--apply"]);
    assert!(world.file("kept/records/guidance.md").starts_with("# Engineering guidance\n"));
    assert_eq!(world.status(), up_to_date());
    // Out of the folder is out of it, wherever that is.
    world.write("kept/README.md", "# Ours\n");
    world.computer.files.take_out(world.at("kept/records/guidance.md"));
    world
        .computer
        .files
        .put_link(world.at("kept/records/guidance.md"), "../README.md");
    let error = world.refused(&["write", "--apply"]);
    assert!(error.contains("is a link to a file outside .intent"), "{error}");

    let error = with_records_linked_to("../elsewhere").refused(&["write", "--apply"]);
    assert!(
        error.starts_with("error: .intent is a link to a folder outside the codebase"),
        "{error}"
    );
}

#[test]
fn the_json_says_what_the_guidance_holds() {
    let world = World::adopting();
    world.decide(TRACING, Decision::Declined, Some("This tool is run by hand."));
    let report: Value = serde_json::from_str(&world.ok(&["write", "--json"])).unwrap();
    assert_eq!(report["report"], "write");
    assert_eq!(report["applied"], false);
    assert_eq!(report["adopted"][0]["key"], FAKES);
    assert_eq!(report["declined"][0]["key"], TRACING);
    assert_eq!(report["files"][1]["path"], DETAILS);
    assert_eq!(report["files"][1]["state"], "missing");
}
