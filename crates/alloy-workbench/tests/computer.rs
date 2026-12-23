//! What every computer does. Each case runs on one in memory, and on purpose on this
//! one too, so that what a test finds in memory is what happens with git and a disk.
#![cfg(unix)]
#![expect(clippy::unwrap_used, reason = "a helper of a test stops it by failing")]
use alloy_graph::{Revision, Scope, revision::fingerprint};
use alloy_workbench::computer::{Computer, MemoryComputer, ThisComputer};
use jiff::SignedDuration;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// A computer to try, and the ways to change it as a person would.
struct Bench {
    root: PathBuf,
    /// `None` for this computer.
    memory: Option<MemoryComputer>,
    computer: Box<dyn Computer>,
    /// Keeps the folder on disk until the end of the test.
    _folder: Option<tempfile::TempDir>,
}

fn git(folder: &Path, arguments: &[&str]) -> String {
    let mut command = Command::new("git");
    command
        .args(["-c", "user.name=Robin Example"])
        .args(["-c", "user.email=robin@example.com"])
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(variable);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "git {arguments:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

impl Bench {
    fn in_memory() -> Self {
        let memory = MemoryComputer::default();
        memory.files.put_folder("/bench/rates");
        Self {
            root: "/bench".into(),
            computer: Box::new(memory.clone()),
            memory: Some(memory),
            _folder: None,
        }
    }

    fn on_this_one() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("rates")).unwrap();
        Self {
            memory: None,
            computer: Box::new(ThisComputer::with_cache(root.join("cache"))),
            root,
            _folder: Some(folder),
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        // Joined to nothing, a path gets a separator at its end.
        self.root.join(path).components().collect()
    }

    fn put(&self, path: &str, content: impl Into<Vec<u8>>) {
        let path = self.at(path);
        if let Some(memory) = &self.memory {
            memory.files.put(path, content);
        } else {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content.into()).unwrap();
        }
    }

    fn put_program(&self, path: &str) {
        self.put(path, "#!/bin/sh\n");
        if let Some(memory) = &self.memory {
            memory.files.set_executable(self.at(path), true);
        } else {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(self.at(path), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn put_link(&self, path: &str, target: &str) {
        match &self.memory {
            Some(memory) => memory.files.put_link(self.at(path), target),
            None => std::os::unix::fs::symlink(target, self.at(path)).unwrap(),
        }
    }

    fn remove(&self, path: &str) {
        self.computer.files().remove(&self.at(path)).unwrap();
    }

    fn start(&self, folder: &str) {
        let folder = self.at(folder);
        match &self.memory {
            Some(memory) => memory.start_checkout(folder),
            None => {
                fs::create_dir_all(&folder).unwrap();
                git(&folder, &["init", "--quiet", "--initial-branch=main"]);
            }
        }
    }

    /// Commit everything in a checkout, and say what the commit is called.
    fn commit(&self, folder: &str) -> String {
        let folder = self.at(folder);
        if let Some(memory) = &self.memory {
            return memory.commit(folder);
        }
        git(&folder, &["add", "--all"]);
        git(&folder, &["commit", "--quiet", "--allow-empty", "--message", "Change"]);
        git(&folder, &["rev-parse", "HEAD"])
    }

    fn set_name_in_git(&self, folder: &str, name: &str) {
        let folder = self.at(folder);
        if let Some(memory) = &self.memory {
            memory.set_name_in_git(folder, name);
        } else {
            git(&folder, &["config", "user.name", name]);
        }
    }

    fn revision(&self, folder: &str, scope: Scope<'_>) -> Option<Revision> {
        self.computer.revisions().revision(&self.at(folder), scope)
    }

    fn copy(&self, folder: &str, commit: &str) -> Option<PathBuf> {
        self.computer.copy_of_commit(&self.at(folder), commit).unwrap()
    }

    /// The paths of every file and link in a folder, in order.
    fn paths_in(&self, folder: &Path) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = self
            .computer
            .files()
            .walk(folder, Box::new(|_, _| false))
            .into_iter()
            .filter(|entry| !entry.is_folder)
            .map(|entry| entry.path.strip_prefix(folder).unwrap().to_owned())
            .collect();
        paths.sort();
        paths
    }
}

/// Run each case on both computers.
macro_rules! cases {
    ($($name:ident),* $(,)?) => {
        mod in_memory {
            $(#[test]
            fn $name() {
                super::$name(&super::Bench::in_memory());
            })*
        }

        mod on_this_computer {
            $(#[test]
            #[ignore = "integration: git and the file system"]
            fn $name() {
                super::$name(&super::Bench::on_this_one());
            })*
        }
    };
}

cases![
    a_checkout_is_found_from_any_folder_in_it,
    a_commit_is_known_by_its_names,
    a_copy_has_what_was_committed_and_nothing_later,
    a_copy_can_be_of_one_folder_of_a_checkout,
    a_copy_that_was_changed_is_made_right_again,
    a_checkout_stands_at_its_commit_until_a_file_in_scope_changes,
    a_checkout_has_the_files_of_its_commit_until_they_change,
    another_checkout_inside_is_not_part_of_the_one_around_it,
    a_commit_has_the_one_after_it_as_its_child,
    git_has_a_name_for_a_person_in_each_checkout,
];

fn a_checkout_is_found_from_any_folder_in_it(bench: &Bench) {
    let around = |folder: &str| bench.computer.checkout_around(&bench.at(folder));
    bench.put("rates/src/api/main.rs", "");
    bench.put("other/main.rs", "");
    assert_eq!(around("rates/src"), None);
    assert!(!bench.computer.is_in_git(&bench.at("rates/src")));

    bench.start("rates");
    for folder in ["rates", "rates/src/api"] {
        assert_eq!(around(folder), Some(bench.at("rates")), "{folder}");
        assert!(bench.computer.is_in_git(&bench.at(folder)), "{folder}");
    }
    for folder in ["other", "", "nowhere"] {
        assert_eq!(around(folder), None, "{folder}");
        assert!(!bench.computer.is_in_git(&bench.at(folder)), "{folder}");
    }
}

fn a_commit_is_known_by_its_names(bench: &Bench) {
    let named = |name: &str| bench.computer.commit_named(&bench.at("rates"), name);
    bench.put("rates/a", "1");
    assert_eq!(named("HEAD"), None);
    bench.start("rates");
    assert_eq!(named("HEAD"), None);

    let first = bench.commit("rates");
    assert_eq!(first.len(), 40);
    assert_eq!(named("HEAD"), Some(first.clone()));
    bench.put("rates/a", "2");
    let second = bench.commit("rates");
    assert_ne!(second[..7], first[..7]);
    assert_eq!(named("HEAD"), Some(second.clone()));
    assert_eq!(named(&second), Some(second));
    assert_eq!(named(&first[..7]), Some(first));
    for unknown in ["v9", "", "--all"] {
        assert_eq!(named(unknown), None, "{unknown}");
    }
}

fn a_copy_has_what_was_committed_and_nothing_later(bench: &Bench) {
    bench.put("rates/intents/a.toml", "Then");
    bench.put("rates/odd", [b'a', 0xff]);
    bench.put_program("rates/checks/run.sh");
    bench.put_link("rates/docs", "intents/a.toml");
    bench.start("rates");
    let commit = bench.commit("rates");
    bench.put("rates/intents/a.toml", "Now");
    bench.put("rates/intents/b.toml", "New");
    bench.remove("rates/checks/run.sh");

    let copy = bench.copy("rates", &commit).unwrap();

    assert!(!copy.starts_with(bench.at("rates")), "{}", copy.display());
    let files = bench.computer.files();
    assert_eq!(files.resolve(&copy).unwrap(), copy);
    let expected = ["checks/run.sh", "docs", "intents/a.toml", "odd"].map(PathBuf::from);
    assert_eq!(bench.paths_in(&copy), expected);
    assert_eq!(files.read(&copy.join("intents/a.toml")).unwrap(), "Then");
    assert_eq!(files.read_bytes(&copy.join("odd")).unwrap(), [b'a', 0xff]);
    assert!(files.is_executable(&copy.join("checks/run.sh")));
    assert!(!files.is_executable(&copy.join("odd")));
    assert_eq!(files.resolve(&copy.join("docs")).unwrap(), copy.join("intents/a.toml"));
    assert_eq!(files.read(&bench.at("rates/intents/a.toml")).unwrap(), "Now");

    let unknown = "f".repeat(40);
    assert_eq!(bench.copy("rates", &unknown), None);
    assert_eq!(bench.copy("", &commit), None);
}

fn a_copy_can_be_of_one_folder_of_a_checkout(bench: &Bench) {
    bench.put("rates/catalogue/intents/a.toml", "A");
    bench.put("rates/src/main.rs", "");
    bench.start("rates");
    let commit = bench.commit("rates");
    bench.put("rates/later/a.toml", "A");
    let copy = bench.copy("rates/catalogue", &commit).unwrap();
    assert_eq!(bench.paths_in(&copy), [PathBuf::from("intents/a.toml")]);
    // The commit does not have this folder.
    assert_eq!(bench.copy("rates/later", &commit), None);
}

fn a_copy_that_was_changed_is_made_right_again(bench: &Bench) {
    bench.put("rates/a", "A");
    bench.start("rates");
    let commit = bench.commit("rates");
    let copy = bench.copy("rates", &commit).unwrap();
    let files = bench.computer.files();
    files.replace(&copy.join("a"), "B").unwrap();
    files.replace(&copy.join("b"), "B").unwrap();
    assert_eq!(bench.copy("rates", &commit).unwrap(), copy);
    assert_eq!(files.read(&copy.join("a")).unwrap(), "A");
    assert_eq!(bench.paths_in(&copy), [PathBuf::from("a")]);
}

fn a_checkout_stands_at_its_commit_until_a_file_in_scope_changes(bench: &Bench) {
    bench.put("rates/src/main.rs", "1");
    bench.put("rates/.intent/a.ttl", "1");
    assert_eq!(bench.revision("rates", Scope::Whole), None);
    bench.start("rates");
    assert_eq!(bench.revision("rates", Scope::Whole), None);
    let commit = bench.commit("rates");
    let at = Some(Revision::At(commit.clone()));
    let next = Some(Revision::NextAfter(commit));
    let code = Scope::Without(".intent");
    assert_eq!(bench.revision("rates", Scope::Whole), at);

    // A new file, a change and a file that is gone.
    bench.put("rates/.intent/b.ttl", "");
    assert_eq!(bench.revision("rates", Scope::Whole), next);
    assert_eq!(bench.revision("rates", code), at);
    assert_eq!(bench.revision("rates", Scope::Only(&[".intent/a.ttl"])), at);
    assert_eq!(bench.revision("rates", Scope::Only(&[".intent/b.ttl"])), next);
    bench.put("rates/src/main.rs", "2");
    assert_eq!(bench.revision("rates", code), next);
    // Only what is in the folder counts.
    assert_eq!(bench.revision("rates/.intent", Scope::Only(&["a.ttl"])), at);
    bench.put("rates/src/main.rs", "1");
    assert_eq!(bench.revision("rates", code), at);
    bench.remove("rates/src/main.rs");
    assert_eq!(bench.revision("rates", code), next);
}

fn a_checkout_has_the_files_of_its_commit_until_they_change(bench: &Bench) {
    let revisions = bench.computer.revisions();
    let root = bench.at("rates");
    bench.put("rates/src/main.rs", "1");
    bench.put_link("rates/docs", "nowhere");
    assert_eq!(revisions.working_tree(&root), None);
    bench.start("rates");
    let commit = bench.commit("rates");
    let now = || revisions.working_tree(&root).unwrap();
    let committed = revisions.committed_tree(&root, &commit).unwrap();
    let mut paths: Vec<&str> = committed.iter().map(|entry| entry.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["docs", "src/main.rs"]);
    let print = |entries: &[_]| fingerprint(entries, Scope::Whole);
    assert_eq!(print(&now()), print(&committed));

    bench.put("rates/src/main.rs", "2");
    assert_ne!(print(&now()), print(&committed));
    assert_eq!(revisions.committed_tree(&root, &commit).unwrap(), committed);
    assert_eq!(revisions.committed_tree(&root, &"f".repeat(40)), None);
}

fn another_checkout_inside_is_not_part_of_the_one_around_it(bench: &Bench) {
    bench.put("rates/a", "");
    bench.start("rates");
    bench.put("rates/inside/b", "");
    bench.start("rates/inside");
    let paths = |folder: &str| -> Vec<String> {
        let entries = bench.computer.revisions().working_tree(&bench.at(folder)).unwrap();
        entries.into_iter().map(|entry| entry.path).collect()
    };
    assert_eq!(paths("rates"), ["a"]);
    assert_eq!(paths("rates/inside"), ["b"]);
    assert_eq!(
        bench.computer.checkout_around(&bench.at("rates/inside")),
        Some(bench.at("rates/inside"))
    );
}

fn a_commit_has_the_one_after_it_as_its_child(bench: &Bench) {
    bench.put("rates/a", "1");
    bench.start("rates");
    let first = bench.commit("rates");
    let children = |commit: &str| bench.computer.revisions().children(&bench.at("rates"), commit);
    assert_eq!(children(&first), [""; 0]);
    bench.put("rates/a", "2");
    let second = bench.commit("rates");
    let third = bench.commit("rates");
    assert_eq!(children(&first), std::slice::from_ref(&second));
    assert_eq!(children(&second), [third]);
}

fn git_has_a_name_for_a_person_in_each_checkout(bench: &Bench) {
    let name = |folder: &str| bench.computer.name_in_git(&bench.at(folder));
    bench.put("rates/src/main.rs", "");
    for (folder, person) in [("rates", "Robin Example"), ("other", " Sam ")] {
        bench.start(folder);
        bench.set_name_in_git(folder, person);
        assert_eq!(name(folder).as_deref(), Some(person));
    }
    assert_eq!(name("rates/src").as_deref(), Some("Robin Example"));
    assert_eq!(name("nowhere"), None);
    bench.set_name_in_git("rates", "Robin");
    assert_eq!(name("rates").as_deref(), Some("Robin"));
}

#[test]
fn a_computer_in_memory_knows_nobody_until_it_is_told() {
    let computer = MemoryComputer::default();
    computer.start_checkout("/work/rates");
    assert_eq!(computer.name_in_git(Path::new("/work/rates")), None);
    assert_eq!((computer.user_name(), computer.home_folder()), (None, None));
    computer.clone().set_user("robin", "/home/robin");
    assert_eq!(computer.user_name().as_deref(), Some("robin"));
    let home = computer.home_folder().unwrap();
    assert!(computer.files().is_folder(&home), "{}", home.display());
}

#[test]
fn the_time_in_memory_stands_still_until_it_is_set() {
    let computer = MemoryComputer::default();
    let clock = computer.clock();
    let start = clock.now();
    assert_eq!(computer.clock().now(), start);
    computer.set_time(start + SignedDuration::from_secs(1));
    assert_eq!(clock.now(), start + SignedDuration::from_secs(1));
}

#[test]
fn a_computer_in_memory_is_where_a_person_went() {
    let computer = MemoryComputer::default();
    assert_eq!(computer.current_folder().unwrap(), Path::new("/"));
    computer.clone().go_to("/work");
    assert_eq!(computer.current_folder().unwrap(), Path::new("/work"));
}

#[test]
#[ignore = "integration: the current folder"]
fn this_computer_is_where_the_program_was_started() {
    let here = ThisComputer::default().current_folder().unwrap();
    assert_eq!(here, std::env::current_dir().unwrap());
}

#[test]
#[ignore = "integration: the environment and the file system"]
fn this_computer_knows_who_uses_it() {
    let computer = ThisComputer::default();
    let home = computer.home_folder().unwrap();
    assert!(home.is_absolute() && computer.files().is_folder(&home), "{}", home.display());
    assert_eq!(computer.user_name(), std::env::var("USER").ok());
}
