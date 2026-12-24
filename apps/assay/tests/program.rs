//! The program itself, started as a person starts it, with checks that are real
//! scripts. What a command decides and prints is tested in `cli.rs` and `validate.rs`,
//! in memory. What is here is what only a real process, git and a disk can show.
#![cfg(unix)]
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::files::FileGateway;
use alloy_workbench::computer::MemoryComputer;
use assay::programs::{Ending, MemoryPrograms, Order, Processes, Programs};
use common::{FIXTURE, act, entry, note, scripts};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
    thread,
    time::{Duration, Instant},
};
use tempfile::TempDir;

/// The answer of a check that found the intent held.
const HELD: &str = r#"{"applicable": true, "followed": true}"#;

/// The small catalogue and a codebase in Rust with no records, each a git repository
/// with one commit.
struct World {
    folder: TempDir,
}

/// A command that does not read the settings of whoever runs the tests.
fn isolated(program: &str) -> Command {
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

fn git(folder: &Path, arguments: &[&str]) -> String {
    let output = isolated("git").arg("-C").arg(folder).args(arguments).output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {}", said(&output.stderr));
    said(&output.stdout).trim().to_owned()
}

/// Commit everything, and say what the commit is called.
fn commit(folder: &Path) -> String {
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "Change"]);
    git(folder, &["rev-parse", "HEAD"])
}

fn said(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// Write a file. A script can be run.
fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    if path.extension().is_some_and(|kind| kind == "sh") {
        set_mode(path, 0o755);
    }
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn write_fixture(folder: &Path) {
    for (path, text) in FIXTURE {
        write(&folder.join(path), text);
    }
}

impl World {
    fn new() -> Self {
        let world = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        write_fixture(&world.catalogue());
        write(&world.codebase().join("Cargo.toml"), "[package]\n");
        write(&world.codebase().join("src/main.rs"), "fn main() {\n}\n");
        for folder in [world.catalogue(), world.codebase()] {
            git(&folder, &["init", "--quiet", "--initial-branch=main"]);
            git(&folder, &["config", "user.name", "Robin Example"]);
            git(&folder, &["config", "user.email", "robin@example.com"]);
            commit(&folder);
        }
        world
    }

    fn catalogue(&self) -> PathBuf {
        self.folder.path().join("catalogue")
    }

    fn codebase(&self) -> PathBuf {
        self.folder.path().join("rate-card")
    }

    /// Add an intent for Rust whose check is a file with this text, and commit it.
    fn teach_program(&self, name: &str, text: &str) {
        write(&self.catalogue().join(format!("checks/{name}.sh")), text);
        write(
            &self.catalogue().join(format!("intents/team/rust/{name}.toml")),
            &format!(
                "title = \"The {name} intent\"\nevidence = [{{ type = \"static-check\", language = \"rust\", run = \"checks/{name}.sh\" }}]\n"
            ),
        );
        commit(&self.catalogue());
    }

    /// Add an intent for Rust whose check is this shell script.
    fn teach_script(&self, name: &str, body: &str) {
        self.teach_program(name, &format!("#!/bin/sh\n{body}\n"));
    }

    /// The program, to be started in the codebase.
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = isolated(env!("CARGO_BIN_EXE_assay"));
        command
            .current_dir(self.codebase())
            .env("XDG_CACHE_HOME", self.folder.path().join("cache"))
            .env("ALLOY_CATALOGUE_DIR", self.catalogue())
            .args(arguments);
        command
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    /// Standard output of a command that must succeed.
    fn ok(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {}", said(&output.stderr));
        said(&output.stdout)
    }

    /// The exit code and the JSON of a command.
    fn json(&self, arguments: &[&str]) -> (Option<i32>, Value) {
        let output = self.run(&[arguments, &["--json"]].concat());
        let value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", said(&output.stderr)));
        (output.status.code(), value)
    }

    /// What the check of one intent for Rust said when it gave no verdict.
    fn why_no_verdict(&self, name: &str) -> String {
        let (code, report) = self.json(&["check", name]);
        assert_eq!(code, Some(0));
        let key = format!("team/rust/{name}");
        assert_eq!(entry(&report, &key)["gave_verdict"], false);
        note(&report, &key).to_owned()
    }
}

#[test]
#[ignore = "integration: the program, git and the file system"]
fn an_intent_is_adopted_checked_and_recorded_in_real_repositories() {
    let world = World::new();
    let records = world.codebase().join(".intent");
    world.ok(&["init", "--name", "Rate card"]);
    assert!(!records.exists());
    world.ok(&["init", "--name", "Rate card", "--apply"]);
    world.ok(&["adopt", "rust/passes", "fails", "--apply"]);
    // The name is the one that git has.
    let decided = world.ok(&["show", "rust/passes"]);
    assert!(decided.contains("Robin Example"), "{decided}");

    let output = world.run(&["check", "--apply", "rust/passes", "fails"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output.stderr));
    let written = fs::read_dir(&records).unwrap().map(|file| {
        let path = file.unwrap().path();
        fs::read_to_string(path).unwrap()
    });
    let place = world.folder.path().canonicalize().unwrap();
    assert!(!written.collect::<String>().contains(place.to_str().unwrap()));
    let (_, status) = world.json(&["status"]);
    assert_eq!(status["codebase"]["name"], "Rate card");
    let found = |report: &Value, key: &str| entry(report, key)["observation"]["found"].clone();
    assert_eq!(found(&status, "team/rust/passes"), "held");
    assert_eq!(found(&status, "team/rust/fails"), "not_held");

    // Git names an earlier commit of the catalogue.
    let first = git(&world.catalogue(), &["rev-parse", "HEAD"]);
    let check = world.catalogue().join("packs/rust/checks/passes.sh");
    fs::copy(world.catalogue().join("checks/fail.sh"), check).unwrap();
    commit(&world.catalogue());
    let (code, now) = world.json(&["check", "rust/passes"]);
    // It was held before, so the program fails.
    assert_eq!(code, Some(1));
    assert_eq!(found(&now, "team/rust/passes"), "not_held");
    let (_, before) = world.json(&["check", "rust/passes", "--catalogue-revision", "HEAD~1"]);
    assert_eq!(found(&before, "team/rust/passes"), "held");
    assert_eq!(
        entry(&before, "team/rust/passes")["observation"]["catalogue_revision"],
        json!({"at": first})
    );
}

#[test]
#[ignore = "integration: the program"]
fn a_refused_command_says_why_on_standard_error_and_ends_with_2() {
    let world = World::new();
    let output = world.command(&["status"]).env_remove("ALLOY_CATALOGUE_DIR").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(said(&output.stdout), "");
    let error = said(&output.stderr);
    assert!(error.starts_with("error: ") && error.contains("--catalogue DIR"), "{error}");
}

#[test]
#[ignore = "integration: a script in a process of its own"]
fn a_check_is_started_with_its_arguments_its_settings_its_folder_and_its_environment() {
    let folder = tempfile::tempdir().unwrap();
    let catalogue = folder.path().canonicalize().unwrap();
    let program = catalogue.join("checks/tells.sh");
    write(
        &program,
        "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$@\" \"$(cat \"$4\")\" \"$(pwd -P)\" \"$PYTHONDONTWRITEBYTECODE\"\n",
    );
    let ran = Processes
        .run(&Order {
            program: &program,
            project: Path::new("/a project"),
            settings: r#"{"strict": true}"#,
            catalogue: &catalogue,
            time_limit: Duration::from_secs(60),
        })
        .unwrap();
    let told = format!(
        "4\n--workspace\n/a project\n--config\n{}\n{{\"strict\": true}}\n{}\n1\n",
        ran.settings_file.display(),
        catalogue.display()
    );
    assert_eq!(ran.ending, common::printed(told));
    // Nothing is left of its settings.
    assert!(!ran.settings_file.parent().unwrap().exists());
}

/// The default tests say in `common::act` what each script does. This holds them to it.
#[test]
#[ignore = "integration: the scripts of the small catalogue in processes of their own"]
fn the_scripts_do_what_the_tests_in_memory_say_that_they_do() {
    let folder = tempfile::tempdir().unwrap();
    let catalogue = folder.path().canonicalize().unwrap().join("catalogue");
    let project = catalogue.with_file_name("rate-card");
    let main = project.join("src/main.rs");
    let computer = MemoryComputer::default();
    let in_memory = MemoryPrograms::on(&computer);
    write_fixture(&catalogue);
    for (path, text) in FIXTURE {
        computer.files.put(catalogue.join(path), text);
    }
    for path in scripts() {
        write(&main, "fn main() {}\n");
        computer.files.put(&main, "fn main() {}\n");
        computer.files.set_executable(catalogue.join(path), true);
        let files = computer.files.clone();
        in_memory.put(path, move |order| act(order, &files));
        // Only one never ends, and only that one is not given long.
        let seconds = if path == "checks/hang.sh" { 1 } else { 60 };
        let order = Order {
            program: &catalogue.join(path),
            project: &project,
            settings: r#"{"names": [1, 2, 3]}"#,
            catalogue: &catalogue,
            time_limit: Duration::from_secs(seconds),
        };
        let ending = |programs: &dyn Programs| {
            let ran = programs.run(&order).unwrap();
            let settings_file = ran.settings_file.to_str().unwrap().to_owned();
            match ran.ending {
                Ending::Exited {
                    code,
                    output,
                    errors,
                } => Ending::Exited {
                    code,
                    output,
                    errors: errors.replace(&settings_file, "the settings"),
                },
                other => other,
            }
        };
        assert_eq!(ending(&Processes), ending(&in_memory), "{path}");
        let left = computer.files.contents(&project);
        assert_eq!(left.len(), 1, "{path}");
        assert_eq!(
            fs::read_to_string(&main).unwrap(),
            computer.files.read(&main).unwrap(),
            "{path}"
        );
    }
}

#[test]
#[ignore = "integration: the program, git and a script that never ends"]
fn a_check_that_never_ends_is_stopped() {
    let world = World::new();
    write(&world.codebase().join("go.mod"), "module rate\n");
    let (code, report) = world.json(&["check", "hangs", "--timeout", "1"]);
    assert_eq!(code, Some(0));
    assert_eq!(
        note(&report, "team/go/hangs"),
        "The check took longer than 1 second and was stopped."
    );
}

#[test]
#[ignore = "integration: the program, git and a script that prints 20 MB"]
fn a_check_that_prints_too_much_still_ends_and_gives_no_verdict() {
    let world = World::new();
    // A verdict with 20 MB of spaces after it, which would be read if it was kept.
    world.teach_script(
        "floods",
        &format!("echo '{HELD}'; head -c 20000000 /dev/zero | tr '\\0' ' '"),
    );
    assert_eq!(world.why_no_verdict("floods"), "The check printed more than 16 MB.");
}

#[test]
#[ignore = "integration: the program, git and a file that cannot be started"]
fn a_check_that_cannot_be_started_says_so() {
    let world = World::new();
    world.teach_program("unstartable", "#!/no/such/program\n");
    assert_eq!(
        world.why_no_verdict("unstartable"),
        "The check checks/unstartable.sh could not be started: No such file or directory (os error 2)."
    );
}

/// The process a script named in a file, once it has.
fn named_in(file: &Path) -> Option<rustix::process::Pid> {
    let text = fs::read_to_string(file).ok()?;
    rustix::process::Pid::from_raw(text.strip_suffix('\n')?.parse().ok()?)
}

/// Wait until a process is gone, and fail when it stays. One that was stopped
/// goes at once, so the limit is only ever reached by one that was not.
fn wait_for_the_end_of(process: rustix::process::Pid) {
    // An orphan that ended can stay as a zombie until it is reaped.
    let zombie = || {
        let stat = format!("/proc/{}/stat", process.as_raw_nonzero());
        fs::read_to_string(stat).is_ok_and(|stat| stat.contains(") Z"))
    };
    let started = Instant::now();
    while rustix::process::test_kill_process(process).is_ok() && !zombie() {
        assert!(started.elapsed() < Duration::from_secs(20), "{process:?} still runs");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Run a check that starts another program and then does this, and expect that
/// both are stopped.
fn assert_stopped_with_what_it_started(then: &str) {
    let world = World::new();
    let file = world.folder.path().join("process");
    world.teach_script(
        "starts-another",
        &format!("sleep 1000 & echo $! > '{}'; {then}", file.display()),
    );
    // On a busy computer it can be stopped before it started the other one.
    // Then it is given longer.
    let started = ["1", "10", "60"].into_iter().find_map(|seconds| {
        let (_, report) = world.json(&["check", "starts-another", "--timeout", seconds]);
        let note = note(&report, "team/rust/starts-another");
        assert!(
            note.starts_with("The check took longer than") && note.ends_with("and was stopped."),
            "{note}"
        );
        named_in(&file)
    });
    wait_for_the_end_of(started.expect("the check started nothing"));
}

#[test]
#[ignore = "integration: the program, git and a script that starts another process"]
fn stopping_a_check_stops_what_it_started() {
    assert_stopped_with_what_it_started("wait");
}

#[test]
#[ignore = "integration: the program, git and a script that starts another process"]
fn a_check_that_ends_is_stopped_when_what_it_started_holds_its_output() {
    assert_stopped_with_what_it_started("exit 0");
}

#[test]
#[ignore = "integration: the program, git and the file system"]
fn a_damaged_copy_in_the_cache_is_written_again() {
    let world = World::new();
    world.ok(&["check"]);
    let copies = world.folder.path().join("cache/assay/catalogues");
    let copy = fs::read_dir(copies).unwrap().next().unwrap().unwrap().path();
    fs::write(copy.join("packs/rust/checks/passes.sh"), "#!/bin/sh\nexit 1\n").unwrap();
    fs::write(copy.join("intents/planted.toml"), "title = \"Planted\"\n").unwrap();
    let (_, report) = world.json(&["check", "rust/passes"]);
    assert_eq!(entry(&report, "team/rust/passes")["group"], "undecided_held");
    assert!(!copy.join("intents/planted.toml").exists());
}

#[test]
#[ignore = "integration: the program, git and what a git hook sets"]
fn a_git_hook_can_run_it_on_another_repository() {
    let world = World::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let output = world
        .command(&["check", "--json", "--repo"])
        .arg(world.codebase())
        .current_dir(elsewhere.path())
        .env("GIT_DIR", world.catalogue().join(".git"))
        .env("GIT_INDEX_FILE", world.catalogue().join(".git/index"))
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let head = git(&world.codebase(), &["rev-parse", "HEAD"]);
    assert_eq!(report["codebase"]["revision"]["at"], head);
}

#[test]
#[ignore = "integration: the program, git and the file system"]
fn outside_a_repository_the_codebase_must_be_named() {
    let world = World::new();
    let elsewhere = tempfile::tempdir().unwrap();
    let output = world
        .command(&["status"])
        .current_dir(elsewhere.path())
        .env("GIT_CEILING_DIRECTORIES", elsewhere.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(said(&output.stderr).contains("--repo DIR"));
}

#[test]
#[ignore = "integration: the program, git and the permissions of files"]
fn a_catalogue_is_validated_on_disk_and_at_a_commit() {
    let folder = tempfile::tempdir().unwrap();
    let catalogue = folder.path().join("catalogue");
    write(
        &catalogue.join("ecosystems.toml"),
        "[rust]\nsignatures = [{ file = 'Cargo.toml' }]\n",
    );
    // It would leave a mark if it ever ran.
    let check = catalogue.join("checks/fine.sh");
    write(&check, "#!/bin/sh\ntouch \"$(dirname \"$0\")/ran\"\n");
    set_mode(&check, 0o644);
    let record = "intents/team/rust/checked.toml";
    write(
        &catalogue.join(record),
        "id = 'team/rust/checked'
title = 'Do it well'
category = 'testing'
status = 'proposed'
capability = 'A reader can tell.'
threat = 'A fault stays unseen.'
expectation = 'People will look.'
strategy = 'Look at the code.'
tradeoff = 'It takes longer.'
evidence = [
  { type = 'review', description = 'Read it.' },
  { type = 'static-check', description = 'Run it.', language = 'rust', run = 'checks/fine.sh' },
]
[examples.rust]
good = 'a'
bad = 'b'
",
    );
    git(&catalogue, &["init", "--quiet", "--initial-branch=main"]);
    git(&catalogue, &["config", "user.name", "Robin Example"]);
    git(&catalogue, &["config", "user.email", "robin@example.com"]);
    commit(&catalogue);
    let validate = |arguments: &[&str]| {
        let output = isolated(env!("CARGO_BIN_EXE_assay"))
            .current_dir(catalogue.join("intents"))
            .env("XDG_CACHE_HOME", folder.path().join("cache"))
            .args(["validate", "--json"])
            .args(arguments)
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", said(&output.stderr)));
        let problems = report["problems"].as_array().unwrap().iter();
        let files: Vec<String> =
            problems.map(|problem| problem["file"].as_str().unwrap().to_owned()).collect();
        (output.status.code(), files)
    };
    assert_eq!(validate(&[]), (Some(1), vec![record.to_owned()]));
    set_mode(&check, 0o755);
    assert_eq!(validate(&[]), (Some(0), vec![]));
    assert_eq!(validate(&["--catalogue-revision", "HEAD"]), (Some(1), vec![record.to_owned()]));
    assert!(!catalogue.join("checks/ran").exists());
}

#[test]
#[ignore = "integration: the program, processes and the file system"]
fn the_checks_of_a_pack_are_tried_on_its_fixtures_as_processes() {
    let folder = tempfile::tempdir().unwrap();
    let catalogue = folder.path().join("catalogue");
    write(&catalogue.join("intents/team/general.toml"), "");
    // It reads the arm and its settings, and names the file of the settings, which is
    // another one for each run.
    let check = catalogue.join("packs/rust/checks/plain.sh");
    let script = r#"#!/bin/sh
grep -q '"wanted":true' "$4" || { echo "Set wanted." >&2; exit 1; }
if [ -e "$2/fault" ]; then followed=false; else followed=null; fi
printf '{"applicable": true, "followed": %s, "evidence": ["Read %s"], "locations": []}' "$followed" "$4"
"#;
    write(&check, script);
    let sets = catalogue.join("packs/rust/fixtures");
    write(&sets.join("small/pass/main.rs"), "");
    write(&sets.join("small/fail/fault"), "");
    write(
        &sets.join("small/expected.json"),
        r#"{"check_config": {"wanted": true}, "validators": {"plain": {
            "pass": {"applicable": true, "followed": null},
            "fail": {"applicable": true, "followed": false}}}}"#,
    );
    write(&sets.join("unset/none/main.rs"), "");
    write(
        &sets.join("unset/expected.json"),
        r#"{"validators": {"plain": {"none": {"unchecked": "Set wanted."}}}}"#,
    );
    let calibrate = || {
        let output = isolated(env!("CARGO_BIN_EXE_assay"))
            .current_dir(&catalogue)
            .args(["calibrate", "--json"])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|error| panic!("{error}: {}", said(&output.stderr)));
        let rows = report["rows"].as_array().unwrap().iter();
        let ok: Vec<bool> = rows.map(|row| row["ok"].as_bool().unwrap()).collect();
        (output.status.code(), ok)
    };
    assert_eq!(calibrate(), (Some(0), vec![true, true, true]));
    // The number of its process is another one for each run.
    let changing = script.replace("\"$followed\" \"$4\"", "\"$followed\" \"$$\"");
    write(&check, &changing);
    assert_eq!(calibrate(), (Some(1), vec![false, false, true]));
}
