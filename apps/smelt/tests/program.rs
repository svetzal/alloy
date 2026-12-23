//! The program itself, started as a person starts it. What a command decides and
//! prints is tested in `cli.rs`, in memory. What is here is what only a real program,
//! git and a disk can show.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a helper of a test stops it by failing")]
use alloy_graph::{
    domain::{Decision, commands::Command as Change},
    vocab::{self, Kind},
};
use alloy_workbench::{
    Common, Edit, Places, Session,
    computer::{Computer, ThisComputer},
};
use chrono::{TimeZone, Utc};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Arc,
};
use tempfile::TempDir;

const FAKES: &str = "team/prefer-fakes";
const RECORD: &str = "intents/team/prefer-fakes.toml";

/// A catalogue with one intent and a codebase that adopted it, each a git
/// repository with one commit.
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

fn git(folder: &Path, arguments: &[&str]) {
    let output = isolated("git")
        .args(["-c", "user.name=Robin Example"])
        .args(["-c", "user.email=robin@example.com"])
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {arguments:?}: {}", said(&output.stderr));
}

fn commit(folder: &Path) {
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "Change"]);
}

fn said(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// The exit code, standard output and standard error.
fn all_of(output: &Output) -> (Option<i32>, String, String) {
    (output.status.code(), said(&output.stdout), said(&output.stderr))
}

impl World {
    fn new() -> Self {
        let world = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        let (catalogue, codebase) = (world.catalogue(), world.codebase());
        fs::create_dir_all(catalogue.join("intents/team")).unwrap();
        fs::create_dir_all(codebase.join("src")).unwrap();
        fs::write(catalogue.join("ecosystems.toml"), "").unwrap();
        fs::write(
            catalogue.join(RECORD),
            "title = \"Prefer fakes\"\nstrategy = \"Write in-memory fakes\"\n",
        )
        .unwrap();
        for folder in [&catalogue, &codebase] {
            git(folder, &["init", "--quiet", "--initial-branch=main"]);
        }
        commit(&catalogue);
        world.adopt();
        fs::write(codebase.join("assay.toml"), "ecosystems = []\n").unwrap();
        commit(&codebase);
        world
    }

    /// Record that the codebase adopts the intent, as another tool does.
    fn adopt(&self) {
        let common = Common {
            places: Places {
                repo: Some(self.codebase()),
                catalogue: Some(self.catalogue()),
            },
            catalogue_revision: None,
            working_files: true,
            json: false,
        };
        let computer: Arc<dyn Computer> = Arc::new(ThisComputer::with_cache(self.cache()));
        let mut session = Session::open(&common, &computer).unwrap();
        let mut edit = Edit::new(&session.model);
        edit.make(&Change::DescribeCodebase {
            title: "Rate card".into(),
            description: String::new(),
        })
        .unwrap();
        edit.make(&Change::TakeStance {
            intent: vocab::instance(Kind::Intent, &[FAKES]),
            stance: Decision::Adopted,
            reason: None,
            by: "Robin Example".into(),
            at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
        })
        .unwrap();
        session.save(&edit.draft, true).unwrap();
    }

    fn catalogue(&self) -> PathBuf {
        self.folder.path().join("catalogue")
    }

    fn codebase(&self) -> PathBuf {
        self.folder.path().join("rate-card")
    }

    fn cache(&self) -> PathBuf {
        self.folder.path().join("cache")
    }

    fn file(&self, path: &str) -> String {
        fs::read_to_string(self.codebase().join(path)).unwrap()
    }

    /// The program, started in a folder of the codebase.
    fn run(&self, arguments: &[&str]) -> Output {
        isolated(env!("CARGO_BIN_EXE_smelt"))
            .current_dir(self.codebase().join("src"))
            .env("XDG_CACHE_HOME", self.cache())
            .env("ALLOY_CATALOGUE_DIR", self.catalogue())
            .args(arguments)
            .output()
            .unwrap()
    }
}

#[test]
#[ignore = "integration: the program, git and the file system"]
fn the_guidance_is_written_from_the_commit_and_not_from_later_edits() {
    let world = World::new();
    let record = world.catalogue().join(RECORD);
    let edited = fs::read_to_string(&record).unwrap().replace("in-memory", "simple");
    fs::write(&record, edited).unwrap();

    let written = world.run(&["write", "--apply"]);

    assert_eq!(written.status.code(), Some(0), "{}", said(&written.stderr));
    assert!(said(&written.stderr).starts_with("The catalogue has changes that are not committed."));
    let section = world.file("AGENTS.md");
    assert!(section.contains("- Prefer fakes. Write in-memory fakes.\n"), "{section}");
    assert!(world.file(".intent/guidance.md").contains("### Prefer fakes"));
    assert!(world.cache().join("assay/catalogues").is_dir());
    assert_eq!(world.run(&["status"]).status.code(), Some(0));

    commit(&world.catalogue());
    assert_eq!(world.run(&["status"]).status.code(), Some(1));
    world.run(&["write", "--apply"]);
    assert!(world.file("AGENTS.md").contains("- Prefer fakes. Write simple fakes.\n"));
}

#[test]
#[ignore = "integration: the program, git and the file system"]
fn the_answer_is_on_standard_output_and_the_exit_code_says_how_it_went() {
    let world = World::new();
    assert_eq!(
        all_of(&world.run(&["status"])),
        (
            Some(1),
            "Rate card: 1 adopted intent, 0 decided against\nAGENTS.md: the guidance is missing\n.intent/guidance.md: the guidance is missing\n".into(),
            "To bring it up to date, run: smelt write --apply\n".into(),
        )
    );
    let (code, _, notices) = all_of(&world.run(&["write"]));
    assert_eq!(code, Some(0));
    assert_eq!(notices, "Nothing was written. To write this, run it again with --apply.\n");
    assert!(!world.codebase().join("AGENTS.md").exists());

    let (code, answer, error) = all_of(&world.run(&["status", "--catalogue", "/nowhere"]));
    assert_eq!((code, answer.as_str()), (Some(2), ""));
    assert!(
        error.starts_with("error: the catalogue folder /nowhere cannot be read: "),
        "{error}"
    );
}

#[test]
#[ignore = "integration: the program, git and the file system"]
fn a_link_on_disk_stays_a_link_and_a_file_keeps_its_permissions() {
    let world = World::new();
    let (link, real) = (world.codebase().join("AGENTS.md"), world.codebase().join("CLAUDE.md"));
    fs::write(&real, "# Ours\n").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    symlink("CLAUDE.md", &link).unwrap();
    let written = world.run(&["write", "--apply"]);
    assert_eq!(written.status.code(), Some(0), "{}", said(&written.stderr));
    assert!(link.is_symlink());
    assert!(world.file("CLAUDE.md").contains("- Prefer fakes."));
    assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
}
