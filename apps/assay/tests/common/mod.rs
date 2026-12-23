//! What the tests share: a person at a computer in memory, and the small catalogue with
//! what its scripts do.
#![allow(dead_code, reason = "each test program uses some of it")]
use alloy_graph::files::{Content, FileGateway, MemoryFiles};
use alloy_workbench::{
    Printed,
    computer::{Computer, MemoryComputer},
};
use assay::{
    Cli,
    programs::{Ending, MemoryPrograms, Order},
};
use clap::Parser;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Everything a person has. The copies of the catalogue's commits are not in it.
pub const WORK: &str = "/work";
pub const CATALOGUE: &str = "/work/catalogue";

/// Each file with this path in the small catalogue, and its text.
macro_rules! fixture_files {
    ($($path:literal),* $(,)?) => {
        [$(($path, include_str!(concat!("../fixtures/catalogue/", $path)))),*]
    };
}

/// Every file of the small catalogue. Its scripts can be run.
pub const FIXTURE: [(&str, &str); 24] = fixture_files![
    "checks/crash.sh",
    "checks/edit.sh",
    "checks/fail.sh",
    "checks/garbage.sh",
    "checks/hang.sh",
    "checks/never-applies.sh",
    "checks/pass.sh",
    "checks/settings.sh",
    "ecosystems.toml",
    "intents/team/general.toml",
    "intents/team/go/hangs.toml",
    "intents/team/python/passes.toml",
    "intents/team/ruby/edits-the-code.toml",
    "intents/team/rust/crashes.toml",
    "intents/team/rust/fails.toml",
    "intents/team/rust/leaves-the-catalogue.toml",
    "intents/team/rust/never-applies.toml",
    "intents/team/rust/prints-garbage.toml",
    "intents/team/rust/shows-settings.toml",
    "intents/team/unchecked.toml",
    "packs/python/pack.toml",
    "packs/rust/checks/passes.sh",
    "packs/rust/intents/team/rust/passes.toml",
    "packs/rust/pack.toml",
];

/// The scripts of the small catalogue, by their paths.
pub fn scripts() -> impl Iterator<Item = &'static str> {
    FIXTURE.into_iter().map(|(path, _)| path).filter(|path| path.ends_with(".sh"))
}

/// The text of a file of the small catalogue.
pub fn fixture(path: &str) -> &'static str {
    let found = FIXTURE.into_iter().find(|(named, _)| *named == path);
    found.unwrap_or_else(|| panic!("the small catalogue has no {path}")).1
}

/// A program that printed this and ended well.
pub fn printed(output: impl Into<Vec<u8>>) -> Ending {
    exited(0, output, "")
}

pub fn exited(code: i32, output: impl Into<Vec<u8>>, errors: impl Into<String>) -> Ending {
    Ending::Exited {
        code: Some(code),
        output: Some(output.into()),
        errors: errors.into(),
    }
}

/// What a script of the small catalogue does. It is known by its text, so a script that
/// was put in the place of another does what it says. `program.rs` compares this with
/// the scripts themselves.
pub fn act(order: &Order<'_>, files: &MemoryFiles) -> Ending {
    let text = files.read(order.program).unwrap();
    let is = |path: &str| text == fixture(path);
    // What it prints is in the script, between these.
    let between = |start: &str, end: &str| {
        let (_, rest) = text.split_once(start).unwrap();
        rest.rsplit_once(end).unwrap().0.to_owned()
    };
    if is("checks/pass.sh") || is("checks/never-applies.sh") {
        printed(between("echo '", "'\n") + "\n")
    } else if is("checks/fail.sh") {
        printed(between("<<'VERDICT'\n", "VERDICT\n"))
    } else if is("checks/garbage.sh") {
        printed("all good\n")
    } else if is("checks/hang.sh") {
        Ending::Stopped
    } else if is("checks/settings.sh") {
        printed(format!(
            r#"{{"applicable": true, "followed": true, "signals": {}}}"#,
            order.settings
        ))
    } else if is("checks/crash.sh") {
        let errors = format!(
            "team/rust/crashes: KeyError: no pattern for {}/src/main.rs in {}\na second line\n",
            order.project.display(),
            MemoryPrograms::SETTINGS_FILE
        );
        exited(1, "", errors)
    } else if is("checks/edit.sh") {
        files.put(order.project.join("src/main.rs"), "changed\n");
        printed(between("\necho '", "'\n") + "\n")
    } else {
        panic!("this is no script of the small catalogue: {text}")
    }
}

/// A person who runs `assay` on a computer in memory.
pub struct Desk {
    pub computer: MemoryComputer,
    /// What the checks do. One that is not here fails the test that runs it.
    pub programs: MemoryPrograms,
    /// The catalogue that is named when a command does not name one. Without it, no
    /// catalogue is named, whatever the environment says.
    pub catalogue: Option<&'static str>,
}

impl Desk {
    pub fn new(catalogue: Option<&'static str>) -> Self {
        let computer = MemoryComputer::default();
        Self {
            programs: MemoryPrograms::on(&computer),
            computer,
            catalogue,
        }
    }

    /// Put a file here. In a folder of checks, it can be run.
    pub fn put(&self, path: impl AsRef<Path>, text: impl Into<Vec<u8>>) {
        self.computer.files.put(&path, text);
        if path.as_ref().extension().is_some_and(|kind| kind == "sh") {
            self.computer.files.set_executable(path, true);
        }
    }

    /// Put the small catalogue in a folder.
    pub fn put_fixture(&self, folder: impl AsRef<Path>) {
        for (path, text) in FIXTURE {
            self.put(folder.as_ref().join(path), text);
        }
        for path in scripts() {
            let files = self.computer.files.clone();
            self.programs.put(path, move |order| act(order, &files));
        }
    }

    /// What a file holds.
    pub fn text(&self, path: impl AsRef<Path>) -> String {
        self.computer.files.read(path.as_ref()).unwrap()
    }

    /// Every file a person has.
    pub fn everything(&self) -> BTreeMap<PathBuf, Content> {
        self.computer.files.contents(WORK)
    }

    /// The command, whatever it does to the files.
    pub fn run_freely(&self, arguments: &[&str]) -> Printed {
        let cli = Cli::try_parse_from([&["assay"], arguments].concat());
        let mut cli = match cli {
            Ok(cli) => cli,
            // What the program prints then, and how it ends.
            Err(error) => {
                let said = error.render().to_string();
                let (out, err) = if error.use_stderr() {
                    (String::new(), said)
                } else {
                    (said, String::new())
                };
                let code = error.exit_code().try_into().unwrap();
                return Printed { out, err, code };
            }
        };
        if !arguments.contains(&"--catalogue") {
            cli.common.places.catalogue = self.catalogue.map(PathBuf::from);
        }
        let computer: Arc<dyn Computer> = Arc::new(self.computer.clone());
        Printed::of(assay::run(&cli, &computer, &self.programs))
    }

    /// The command. Without `--apply`, and when it is refused, no file may change.
    pub fn run(&self, arguments: &[&str]) -> Printed {
        let before = self.everything();
        let printed = self.run_freely(arguments);
        let refused = printed.code == 2 && printed.out.is_empty();
        if refused || !arguments.contains(&"--apply") {
            assert!(self.everything() == before, "{arguments:?} changed a file");
        }
        printed
    }

    /// Standard output of a command that must succeed.
    pub fn ok(&self, arguments: &[&str]) -> String {
        let printed = self.run(arguments);
        assert_eq!(printed.code, 0, "{arguments:?}: {}", printed.err);
        printed.out
    }

    /// Standard error of a command that must fail, and write nothing on standard
    /// output.
    pub fn refused(&self, arguments: &[&str]) -> String {
        let printed = self.run(arguments);
        assert_eq!(printed.code, 2, "{arguments:?}: {}", printed.out);
        assert_eq!(printed.out, "");
        printed.err
    }

    /// The exit code and the JSON of a command.
    pub fn json(&self, arguments: &[&str]) -> (u8, Value) {
        let printed = self.run(&[arguments, &["--json"]].concat());
        let value = serde_json::from_str(&printed.out)
            .unwrap_or_else(|error| panic!("{error}: {}", printed.err));
        (printed.code, value)
    }
}

/// What a report says of one intent.
pub fn entry<'a>(report: &'a Value, key: &str) -> &'a Value {
    report["intents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["key"] == key)
        .unwrap_or_else(|| panic!("no {key} in {report:#}"))
}

/// The note of what was found about one intent.
pub fn note<'a>(report: &'a Value, key: &str) -> &'a str {
    entry(report, key)["observation"]["note"].as_str().unwrap()
}
