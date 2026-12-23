//! The git gateway against real temporary repositories. What it makes of the words of
//! git is tested in `src/git.rs`, without git.
#![expect(clippy::unwrap_used, reason = "a helper of a test stops it by failing")]
use alloy_graph::{
    Environment, GraphStore, Inputs, Revision, Scope,
    domain::resolve::Verdict,
    env::{RevisionGateway, SystemClock},
    files::DiskFiles,
    git::GitRevision,
    repository::FOLDER,
    revision::fingerprint,
};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

const CODE: Scope<'static> = Scope::Without(FOLDER);

fn git(tree: &Path, arguments: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(root: &Path, message: &str) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

/// Commit at a time of its own. The tests are quicker than the clock of git, which
/// counts seconds, and people are not.
fn commit_at(root: &Path, message: &str, minute: u32) -> String {
    let date = format!("--date=2026-12-04T12:{minute:02}:00Z");
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--allow-empty", &date, "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

/// Change the last commit, as a person does who forgot something.
fn amend(root: &Path, message: &str) -> String {
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--amend", "-m", message]);
    git(root, &["rev-parse", "HEAD"])
}

/// A repository with one commit and a clean tree.
fn committed_repo(dir: &Path) -> (PathBuf, String) {
    let root = dir.join("fresh");
    write(&root, "src/code.rs", "fn main() {}\n");
    write(&root, ".gitignore", "target/\n");
    write(&root, ".intent/codebase.ttl", "# Nothing yet.\n");
    git(&root, &["init", "--quiet"]);
    let start = commit(&root, "Start");
    (root, start)
}

/// Everything git keeps for a checkout, to show that reading left it alone.
fn git_folder(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(folder: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(folder).unwrap().map(Result::unwrap).collect();
        entries.sort_by_key(std::fs::DirEntry::path);
        for entry in entries {
            if entry.file_type().unwrap().is_dir() {
                walk(&entry.path(), found);
            } else {
                found.push((entry.path(), std::fs::read(entry.path()).unwrap()));
            }
        }
    }
    let mut found = vec![];
    walk(&root.join(".git"), &mut found);
    found
}

#[test]
#[ignore = "integration: git"]
fn a_tree_is_at_a_commit_until_a_file_in_scope_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (root, start) = committed_repo(dir.path());
    let at = Some(Revision::At(start.clone()));
    let next_after = Some(Revision::NextAfter(start));
    assert_eq!(GitRevision.revision(&root, Scope::Whole), at);

    // The records are not part of the code.
    write(&root, ".intent/observations.ttl", "# New.\n");
    assert_eq!(GitRevision.revision(&root, CODE), at);
    assert_eq!(GitRevision.revision(&root, Scope::Only(&[".intent/codebase.ttl"])), at);
    assert_eq!(GitRevision.revision(&root, Scope::Whole), next_after);

    // An ignored file does not count. A new one does.
    write(&root, "target/built", "ignored");
    assert_eq!(GitRevision.revision(&root, CODE), at);
    write(&root, "src/run.rs", "pub fn run() {}\n");
    assert_eq!(GitRevision.revision(&root, CODE), next_after);
}

#[test]
#[ignore = "integration: git"]
fn editing_what_is_written_about_the_checks_does_not_change_the_check_code() {
    const CHECK_CODE: Scope<'static> = Scope::OnlyCode {
        under: &["checks", "packs"],
        except: &["packs/*/intents"],
    };
    let dir = tempfile::tempdir().unwrap();
    let (root, _) = committed_repo(dir.path());
    write(&root, "checks/rust/a-check.py", "print(1)\n");
    write(&root, "checks/README.md", "# Checks\n");
    let start = commit(&root, "Add a check");
    let code =
        |commit: &str| fingerprint(&GitRevision.committed_tree(&root, commit).unwrap(), CHECK_CODE);

    write(&root, "checks/README.md", "# How to run the checks\n");
    write(&root, "checks/fixtures/rust/pass/lib.rs", "fn main() {}\n");
    write(&root, "packs/rust/README.md", "# Rust\n");
    assert_eq!(GitRevision.revision(&root, CHECK_CODE), Some(Revision::At(start.clone())));
    let documented = commit(&root, "Describe the check");
    assert_eq!(code(&documented), code(&start));

    write(&root, "checks/rust/a-check.py", "print(2)\n");
    assert_eq!(
        GitRevision.revision(&root, CHECK_CODE),
        Some(Revision::NextAfter(documented.clone()))
    );
    let changed = commit(&root, "Change the check");
    assert_ne!(code(&changed), code(&documented));
    write(&root, "packs/rust/pack.toml", "checks = []\n");
    let packed = commit(&root, "Add a pack");
    assert_ne!(code(&packed), code(&changed));

    // The records in a pack are not code. What the code of a check calls
    // intents is.
    write(&root, "packs/rust/intents/team/rust/a.toml", "title = 'A'\n");
    assert_eq!(GitRevision.revision(&root, CHECK_CODE), Some(Revision::At(packed.clone())));
    let recorded = commit(&root, "Add a record");
    assert_eq!(code(&recorded), code(&packed));
    write(&root, "packs/rust/checks/adherence/src/intents/a.rs", "fn main() {}\n");
    assert_eq!(
        GitRevision.revision(&root, CHECK_CODE),
        Some(Revision::NextAfter(recorded.clone()))
    );
    assert_ne!(code(&commit(&root, "Add code")), code(&recorded));
}

#[test]
#[ignore = "integration: git"]
fn a_tree_read_before_its_commit_has_the_fingerprint_of_that_commit() {
    let dir = tempfile::tempdir().unwrap();
    let (root, start) = committed_repo(dir.path());
    // A changed file, a new file, a removed file and an ignored one.
    write(&root, "src/old.rs", "pub fn old() {}\n");
    let start = {
        let second = commit(&root, "Add the old code");
        assert_eq!(GitRevision.children(&root, &start), std::slice::from_ref(&second));
        second
    };
    write(&root, "src/code.rs", "fn main() { run() }\n");
    write(&root, "src/run.rs", "pub fn run() {}\n");
    write(&root, "target/built", "ignored");
    std::fs::remove_file(root.join("src/old.rs")).unwrap();
    let read = fingerprint(&GitRevision.working_tree(&root).unwrap(), CODE);
    assert!(GitRevision.children(&root, &start).is_empty());

    let made = commit(&root, "Run");
    assert_eq!(GitRevision.children(&root, &start), std::slice::from_ref(&made));
    let committed =
        |commit: &str| fingerprint(&GitRevision.committed_tree(&root, commit).unwrap(), CODE);
    assert_eq!(committed(&made), read);
    assert_ne!(committed(&start), read);
}

#[test]
#[ignore = "integration: git"]
fn reading_leaves_everything_git_keeps_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (root, start) = committed_repo(dir.path());
    // Rewritten with the same text, so git's index is out of date and a
    // plain `git status` would write it again.
    write(&root, "src/code.rs", "fn main() {}\n");
    write(&root, "src/run.rs", "pub fn run() {}\n");
    let kept = git_folder(&root);
    GitRevision.revision(&root, Scope::Whole).unwrap();
    GitRevision.working_tree(&root).unwrap();
    GitRevision.committed_tree(&root, &start).unwrap();
    GitRevision.children(&root, &start);
    assert_eq!(git_folder(&root), kept);
}

#[test]
#[ignore = "integration: git"]
fn a_folder_with_no_history_or_an_unknown_commit_gives_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nowhere");
    assert_eq!(GitRevision.revision(&missing, Scope::Whole), None);
    assert_eq!(GitRevision.working_tree(&missing), None);
    let (root, _) = committed_repo(dir.path());
    let unknown = "0123456789012345678901234567890123456789";
    assert_eq!(GitRevision.committed_tree(&root, unknown), None);
    assert!(GitRevision.children(&root, unknown).is_empty());
}

#[test]
#[ignore = "integration: git"]
fn a_file_with_an_odd_name_is_read_like_any_other() {
    let dir = tempfile::tempdir().unwrap();
    let (root, _) = committed_repo(dir.path());
    let odd = [
        "src/two\nlines.rs",
        "\"quoted\".rs",
        "\"open.rs",
        "src/ends in a return\r",
        "back\\slash\\n.rs",
        "\"every\\one\"\r\n",
        " spaces ",
        "caf\u{e9}.rs",
    ];
    for (index, name) in odd.into_iter().enumerate() {
        write(&root, name, &format!("fn f{index}() {{}}\n"));
    }
    let read = GitRevision.working_tree(&root).unwrap();
    for name in odd {
        assert!(read.iter().any(|entry| entry.path == name), "{name:?}");
    }
    let made = commit(&root, "Add odd names");
    let committed = GitRevision.committed_tree(&root, &made).unwrap();
    assert_eq!(fingerprint(&read, Scope::Whole), fingerprint(&committed, Scope::Whole));
}

#[test]
#[ignore = "integration: git"]
fn a_commit_that_was_amended_is_followed_by_what_took_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let (root, _) = committed_repo(dir.path());
    write(&root, "src/run.rs", "pub fn run() {}\n");
    let named = commit_at(&root, "Run", 1);

    // With the message alone changed, the next commit is still to come.
    let reworded = amend(&root, "Run it");
    assert_ne!(reworded, named);
    assert!(GitRevision.children(&root, &named).is_empty());
    write(&root, "src/run.rs", "pub fn run() { go() }\n");
    let next = commit_at(&root, "Go", 2);
    commit_at(&root, "Rest", 3);
    assert_eq!(GitRevision.children(&root, &named), [next]);

    // What was pending can go into the commit itself.
    git(&root, &["reset", "--quiet", "--hard", &named]);
    write(&root, "src/run.rs", "pub fn run() { go() }\n");
    let changed = amend(&root, "Run");
    commit_at(&root, "Rest", 3);
    assert_eq!(GitRevision.children(&root, &named), [changed]);
}

#[test]
#[ignore = "integration: git"]
fn a_commit_that_was_rebased_is_followed_by_what_took_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let (root, start) = committed_repo(dir.path());
    let branch = git(&root, &["branch", "--show-current"]);
    write(&root, "src/run.rs", "pub fn run() {}\n");
    let named = commit_at(&root, "Run", 1);
    write(&root, "src/run.rs", "pub fn run() { go() }\n");
    let next = commit_at(&root, "Go", 2);
    let rebase_onto = |base: &str| {
        git(&root, &["checkout", "--quiet", &branch]);
        git(&root, &["reset", "--quiet", "--hard", &next]);
        git(&root, &["rebase", "--quiet", "--onto", base, &start]);
        [
            git(&root, &["rev-parse", "HEAD~1"]),
            git(&root, &["rev-parse", "HEAD"]),
        ]
    };

    // The commit before them got another message, so their files are the same.
    git(&root, &["checkout", "--quiet", "--detach", &start]);
    let reworded = amend(&root, "Begin");
    let [_, moved_next] = rebase_onto(&reworded);
    assert_ne!(moved_next, next);
    assert_eq!(GitRevision.children(&root, &named), [moved_next]);

    // Onto other work, their files differ.
    git(&root, &["checkout", "--quiet", "--detach", &start]);
    write(&root, "src/other.rs", "pub fn other() {}\n");
    let other = commit_at(&root, "Other", 3);
    let [moved, _] = rebase_onto(&other);
    assert_eq!(GitRevision.children(&root, &named), [moved]);
}

#[test]
#[ignore = "integration: git"]
fn a_commit_on_another_branch_does_not_take_the_place_of_the_one_named() {
    let dir = tempfile::tempdir().unwrap();
    let (root, start) = committed_repo(dir.path());
    write(&root, "src/run.rs", "pub fn run() {}\n");
    let named = commit_at(&root, "Run", 1);
    // The same parent, the same person and the same files.
    git(&root, &["checkout", "--quiet", "--detach", &start]);
    write(&root, "src/run.rs", "pub fn run() {}\n");
    commit_at(&root, "Run", 2);
    commit_at(&root, "Rest", 3);
    assert!(GitRevision.children(&root, &named).is_empty());
}

#[test]
#[ignore = "integration: git"]
fn a_check_made_before_its_commit_is_settled_when_that_went_into_the_commit_before() {
    let dir = tempfile::tempdir().unwrap();
    let (root, _) = committed_repo(dir.path());
    let named = commit_at(&root, "Run", 1);
    write(&root, "src/run.rs", "pub fn run() {}\n");
    let looked_at = fingerprint(&GitRevision.working_tree(&root).unwrap(), CODE);
    write(
        &root,
        ".intent/observations.ttl",
        &format!(
            "@prefix o: <https://vetzal.com/ns/observation#> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix intent: <https://vetzal.com/id/intent/> .
observation:a a o:Observation ; o:of intent:team.say-why ;
    o:nextAfterRevision \"{named}\" ; o:treeFingerprint \"{looked_at}\" .
"
        ),
    );
    let verdict = || {
        let inputs = Inputs {
            atlas: None,
            editable: false,
            repository: Some(root.clone()),
        };
        let environment = Environment {
            clock: Box::new(SystemClock),
            revisions: Box::new(GitRevision),
            files: Box::new(DiskFiles),
        };
        let store = GraphStore::build(&inputs, environment).unwrap();
        store.resolutions()[0].verdict.clone()
    };
    assert_eq!(verdict(), Verdict::Pending);
    let amended = amend(&root, "Run");
    assert_eq!(verdict(), Verdict::Resolved(amended));
}
