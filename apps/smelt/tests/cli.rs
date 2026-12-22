//! What `smelt` does, run as a person runs it: against a small catalogue, and a
//! codebase in a git repository of its own whose decisions are in its records.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
use alloy_graph::{
    domain::{Decision, Outcome, commands::Command as Change},
    model::NamedNode,
    vocab::{self, Kind},
};
use alloy_workbench::{Common, Edit, Places, Session};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
};
use tempfile::TempDir;

const FAKES: &str = "team/rust/prefer-fakes";
const TRACING: &str = "team/use-tracing";
const GATEWAYS: &str = "team/put-gateways";

const DETAILS: &str = ".intent/guidance.md";

/// A catalogue and a codebase, each a git repository with one commit.
struct World {
    folder: TempDir,
}

/// A command that does not read the settings of whoever runs the tests.
fn isolated(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("ALLOY_CATALOGUE_DIR");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(variable);
    }
    command
}

fn git(folder: &Path, arguments: &[&str]) {
    let output = isolated("git").arg("-C").arg(folder).args(arguments).output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {}", said(&output.stderr));
}

fn commit(folder: &Path) {
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "Change"]);
}

fn said(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn noon() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap()
}

impl World {
    /// A codebase in Rust with no records.
    fn new() -> Self {
        let world = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        for folder in [world.catalogue().join("intents"), world.codebase()] {
            fs::create_dir_all(folder).unwrap();
        }
        world.write("Cargo.toml", "[package]\n");
        fs::write(
            world.catalogue().join("ecosystems.toml"),
            "[rust]\nsignatures = [{ file = \"Cargo.toml\" }]\n",
        )
        .unwrap();
        for folder in [world.catalogue(), world.codebase()] {
            git(&folder, &["init", "--quiet", "--initial-branch=main"]);
            git(&folder, &["config", "user.name", "Robin Example"]);
            git(&folder, &["config", "user.email", "robin@example.com"]);
        }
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
        commit(&world.codebase());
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

    fn catalogue(&self) -> PathBuf {
        self.folder.path().join("catalogue")
    }

    fn codebase(&self) -> PathBuf {
        self.folder.path().join("rate-card")
    }

    /// Put an intent in the catalogue, and commit it.
    fn teach(&self, key: &str, text: &str) {
        let file = self.catalogue().join("intents").join(format!("{key}.toml"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        commit(&self.catalogue());
    }

    /// Change the codebase's records, as another tool does.
    fn record(&self, changes: &[Change]) {
        let mut session = Session::open(&Common {
            places: Places {
                repo: Some(self.codebase()),
                catalogue: Some(self.catalogue()),
            },
            catalogue_revision: None,
            working_files: true,
            json: false,
        })
        .unwrap();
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

    fn write(&self, path: &str, text: &str) {
        fs::write(self.codebase().join(path), text).unwrap();
    }

    /// What a file of the codebase holds.
    fn file(&self, path: &str) -> String {
        fs::read_to_string(self.codebase().join(path)).unwrap()
    }

    fn has(&self, path: &str) -> bool {
        self.codebase().join(path).exists()
    }

    /// The command, run in the codebase.
    fn run(&self, arguments: &[&str]) -> Output {
        isolated(env!("CARGO_BIN_EXE_smelt"))
            .current_dir(self.codebase())
            .env("XDG_CACHE_HOME", self.folder.path().join("cache"))
            .env("ALLOY_CATALOGUE_DIR", self.catalogue())
            .args(arguments)
            .output()
            .unwrap()
    }

    /// Standard output of a command that must succeed.
    fn ok(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {}", said(&output.stderr));
        said(&output.stdout)
    }

    /// Standard error of a command that must fail, and print no answer.
    fn refused(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}: {}", said(&output.stdout));
        assert_eq!(said(&output.stdout), "");
        said(&output.stderr)
    }

    /// The exit code of `status`, and the state of each file.
    fn status(&self) -> (i32, [String; 2]) {
        let output = self.run(&["status", "--json"]);
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", said(&output.stderr)));
        let code = output.status.code().unwrap();
        assert_eq!(report["exit_code"], code);
        (code, [0, 1].map(|at| report["files"][at]["state"].as_str().unwrap().to_owned()))
    }
}

fn up_to_date() -> (i32, [String; 2]) {
    (0, ["up_to_date".into(), "up_to_date".into()])
}

#[test]
fn a_plan_shows_what_would_be_written_and_writes_nothing() {
    let world = World::adopting();
    world.write("AGENTS.md", "# Ours\n");

    let output = world.run(&["write"]);

    assert_eq!(output.status.code(), Some(0));
    let plan = said(&output.stdout);
    assert!(
        plan.contains("Would change AGENTS.md:\nline 2:\n+\n+ <!-- smelt:start "),
        "{plan}"
    );
    assert!(plan.contains("+ - Prefer fakes. Write in-memory fakes.\n"), "{plan}");
    assert!(plan.contains("Would create .intent/guidance.md:\n"), "{plan}");
    assert_eq!(
        said(&output.stderr),
        "Nothing was written. To write this, run it again with --apply.\n"
    );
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
    let record = fs::read_to_string(world.catalogue().join(format!("intents/{FAKES}.toml")))
        .unwrap()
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
        let folder = world.catalogue().join("packs").join(language);
        fs::create_dir_all(&folder).unwrap();
        let text = format!(
            "[[checks]]\nintent = \"{GATEWAYS}\"\ntool = \"{linter}\"\nrules = [\"one\"]\ndescription = \"Judged by {linter}.\"\n"
        );
        fs::write(folder.join("pack.toml"), text).unwrap();
        commit(&world.catalogue());
    };
    fs::write(
        world.catalogue().join("ecosystems.toml"),
        "[rust]\nsignatures = [{ file = \"Cargo.toml\" }]\n[elixir]\nsignatures = [{ file = \"mix.exs\" }]\n",
    )
    .unwrap();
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
        let file = world.catalogue().join(format!("claims/testing/{key}.toml"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, format!("kind = \"{kind}\"\ntext = \"{text}\"\n")).unwrap();
    }
    let record = fs::read_to_string(world.catalogue().join(format!("intents/{FAKES}.toml")))
        .unwrap()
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
        said(&output.stdout),
        "Rate card: 1 adopted intent, 0 decided against\nAGENTS.md is up to date.\n.intent/guidance.md is up to date.\n"
    );
    assert_eq!(said(&output.stderr), "");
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
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        said(&output.stdout),
        "Rate card: 2 adopted intents, 0 decided against\nAGENTS.md: out of date\n.intent/guidance.md: out of date\n"
    );
    assert_eq!(said(&output.stderr), "To bring it up to date, run: smelt write --apply\n");
}

#[test]
fn status_follows_the_committed_catalogue() {
    let world = World::written();
    let record = world.catalogue().join("intents").join(format!("{FAKES}.toml"));
    let text = fs::read_to_string(&record).unwrap();
    // Only the details say what it costs.
    fs::write(&record, text.replace("Fakes are code to keep.", "Fakes take time.")).unwrap();
    assert_eq!(world.status(), up_to_date());
    commit(&world.catalogue());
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
        assert_eq!(output.status.code(), Some(0));
        assert!(said(&output.stderr).contains("assay init"), "{}", said(&output.stderr));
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

    assert!(said(&output.stderr).contains("assay adopt INTENT --apply"));
    assert_eq!(world.file("AGENTS.md"), "# Ours\n");
    assert!(!world.has(DETAILS));
    assert_eq!(world.status(), up_to_date());
}

#[test]
fn an_adopted_intent_the_catalogue_lost_is_left_out_and_named() {
    let world = World::adopting();
    world.decide(GATEWAYS, Decision::Adopted, None);
    fs::remove_file(world.catalogue().join("intents").join(format!("{GATEWAYS}.toml"))).unwrap();
    commit(&world.catalogue());
    let output = world.run(&["write", "--apply"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        said(&output.stderr).starts_with(&format!("Left out {GATEWAYS}.")),
        "{}",
        said(&output.stderr)
    );
    assert!(!world.file(DETAILS).contains("Put gateways"));
}

#[test]
fn a_catalogue_with_none_of_the_intents_does_not_empty_the_guidance() {
    let world = World::written();
    let before = world.file("AGENTS.md");
    fs::remove_file(world.catalogue().join("intents").join(format!("{FAKES}.toml"))).unwrap();
    commit(&world.catalogue());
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
    let outside = world.folder.path().join("outside.md");
    fs::write(&outside, "Theirs\n").unwrap();
    symlink(&outside, world.codebase().join("link.md")).unwrap();
    for (path, why) in [
        ("../outside.md", "is not a file inside the codebase"),
        (outside.to_str().unwrap(), "is not a file inside the codebase"),
        ("link.md", "leads to a file outside the codebase"),
        (".intent/notes.md", "is in .intent"),
        ("nowhere/AGENTS.md", "Make it first"),
    ] {
        let error = world.refused(&["write", "--file", path, "--apply"]);
        assert!(error.contains(why), "{path}: {error}");
    }
    assert_eq!(fs::read_to_string(&outside).unwrap(), "Theirs\n");
    assert!(!world.has(DETAILS));
}

#[test]
fn a_link_stays_a_link_and_a_file_keeps_its_permissions() {
    let world = World::adopting();
    world.write("CLAUDE.md", "# Ours\n");
    let real = world.codebase().join("CLAUDE.md");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    symlink("CLAUDE.md", world.codebase().join("AGENTS.md")).unwrap();
    world.ok(&["write", "--apply"]);
    assert!(world.codebase().join("AGENTS.md").is_symlink());
    assert!(world.file("CLAUDE.md").contains("- Prefer fakes."));
    assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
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
