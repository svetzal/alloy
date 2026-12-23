//! Git as the source of revisions. Git is only ever read: nothing here writes
//! to a checkout or to its history.
use crate::{
    env::RevisionGateway,
    revision::{Revision, Scope, TreeEntry},
};
use std::{
    borrow::Cow,
    collections::HashSet,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

/// What git sets for the commands a hook runs. It names the repository the
/// hook belongs to, which is not always the one that is read here.
const SET_FOR_HOOKS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
];

/// Git, told to read this checkout.
fn command(tree: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new("git");
    for variable in SET_FOR_HOOKS {
        command.env_remove(variable);
    }
    command.arg("--no-optional-locks").arg("-C").arg(tree).args(arguments);
    command
}

/// Run git in a checkout, give it `input`, and return what it printed when
/// it succeeds. Give it only commands that read: `--no-optional-locks` keeps
/// git from refreshing the index, and nothing may be added to the object
/// store.
///
/// `None` is the answer for every failure: git is not installed, the folder is not
/// a checkout, or the command did not succeed.
///
/// ```no_run
/// use alloy_graph::git;
/// use std::path::Path;
///
/// // What git prints ends with a line end, and need not be text.
/// let top = git::read(Path::new("rates"), &["rev-parse", "--show-toplevel"], b"")
///     .and_then(|printed| String::from_utf8(printed).ok());
/// match top {
///     Some(folder) => println!("The checkout is {}", folder.trim_end()),
///     None => println!("This is not a git checkout."),
/// }
/// ```
pub fn read(tree: &Path, arguments: &[&str], input: &[u8]) -> Option<Vec<u8>> {
    let mut child = command(tree, arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let input = input.to_vec();
    // Written from another thread so a long list cannot block on a full pipe.
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output().ok()?;
    writer.join().ok()?.ok()?;
    output.status.success().then_some(output.stdout)
}

/// The NUL-separated paths git printed, as their bytes. A path need not be text.
fn paths(listing: &[u8]) -> Vec<&[u8]> {
    listing.split(|byte| *byte == 0).filter(|path| !path.is_empty()).collect()
}

/// The entry of a file, before its commit and after it. What is not text in the
/// path becomes U+FFFD in both, so the two have the same fingerprint.
fn entry(path: &[u8], blob: &str) -> TreeEntry {
    TreeEntry::new(String::from_utf8_lossy(path), blob)
}

/// A path that git printed, as the file system has it.
#[cfg(unix)]
fn on_disk(path: &[u8]) -> &Path {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    Path::new(OsStr::from_bytes(path))
}

/// A path that git printed, as the file system has it. Git prints UTF-8 here.
#[cfg(not(unix))]
fn on_disk(path: &[u8]) -> std::path::PathBuf {
    String::from_utf8_lossy(path).into_owned().into()
}

/// The arguments with which git lists the changed and untracked files in scope.
fn status_arguments(scope: Scope<'_>) -> Vec<String> {
    let mut arguments = ["status", "--porcelain", "--"].map(String::from).to_vec();
    match scope {
        Scope::Whole => arguments.push(".".into()),
        Scope::Only(paths) => arguments.extend(paths.iter().map(|path| (*path).to_owned())),
        Scope::OnlyCode { under, except } => {
            arguments.extend(under.iter().map(|folder| (*folder).to_owned()));
            arguments.extend(except.iter().map(|folder| format!(":(exclude,glob){folder}/**")));
            arguments.extend(
                [":(exclude,glob)**/*.md", ":(exclude,glob)**/fixtures/**"].map(Into::into),
            );
        }
        Scope::Without(path) => arguments.extend([".".into(), format!(":(exclude){path}")]),
    }
    arguments
}

/// Where a tree stands, from what `rev-parse HEAD` and `status` printed.
fn revision_from(head: &[u8], status: &[u8]) -> Option<Revision> {
    let commit = std::str::from_utf8(head).ok()?;
    // Changed and untracked files, one to a line. None means clean.
    Some(Revision::new(commit.trim(), status.is_empty()))
}

/// The files that git listed, without those that it listed as deleted.
fn without_deleted<'a>(listed: &'a [u8], deleted: &[u8]) -> Vec<&'a [u8]> {
    let deleted: HashSet<&[u8]> = paths(deleted).into_iter().collect();
    paths(listed).into_iter().filter(|path| !deleted.contains(path)).collect()
}

/// What has a path that git listed.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    File,
    /// A link, with the text that says where it leads.
    Link(Vec<u8>),
    /// Nothing, or something that git keeps no content of. A folder here is
    /// another repository's checkout, and its files are not part of this tree.
    NoContent,
}

/// Look at what has a path, without following a link. `None` when a link cannot
/// be read.
fn look(path: &Path) -> Option<Found> {
    let Ok(about) = std::fs::symlink_metadata(path) else {
        return Some(Found::NoContent);
    };
    if about.is_symlink() {
        let target = std::fs::read_link(path).ok()?;
        return Some(Found::Link(target.as_os_str().as_encoded_bytes().to_vec()));
    }
    Some(if about.is_file() {
        Found::File
    } else {
        Found::NoContent
    })
}

/// What git has to give a hash.
#[derive(Debug, Default, PartialEq, Eq)]
struct ToHash<'a> {
    /// Files, by their paths.
    files: Vec<&'a [u8]>,
    /// Links, each by its path and its text. Git keeps the text of a link, not
    /// what it points at.
    links: Vec<(&'a [u8], Vec<u8>)>,
}

fn to_hash(found: Vec<(&[u8], Found)>) -> ToHash<'_> {
    let mut all = ToHash::default();
    for (path, what) in found {
        match what {
            Found::File => all.files.push(path),
            Found::Link(text) => all.links.push((path, text)),
            Found::NoContent => {}
        }
    }
    all
}

/// The entry of a link, from what `hash-object` printed for its text.
fn link_entry(path: &[u8], printed: &[u8]) -> TreeEntry {
    entry(path, String::from_utf8_lossy(printed).trim())
}

/// A path as a line of what `hash-object --stdin-paths` is given. Git reads a line
/// that starts with a quote as a quoted path, and drops a return at the end of one,
/// so a name that would be read as another one is given in quotes. Every other byte
/// is given as it is, whether it is text or not.
fn path_line(path: &[u8]) -> Cow<'_, [u8]> {
    if !path.starts_with(b"\"") && !path.iter().any(|byte| matches!(byte, b'\n' | b'\r')) {
        return Cow::Borrowed(path);
    }
    let mut line = vec![b'"'];
    for byte in path {
        match byte {
            b'\\' => line.extend(b"\\\\"),
            b'"' => line.extend(b"\\\""),
            b'\n' => line.extend(b"\\n"),
            b'\r' => line.extend(b"\\r"),
            other => line.push(*other),
        }
    }
    line.push(b'"');
    Cow::Owned(line)
}

/// The entries of these files, from the hashes that `hash-object` printed, one to
/// a line and in the same order. `None` when there is not one for each file.
fn file_entries(files: &[&[u8]], printed: &[u8]) -> Option<Vec<TreeEntry>> {
    let blobs: Vec<&str> = std::str::from_utf8(printed).ok()?.lines().collect();
    (blobs.len() == files.len())
        .then(|| files.iter().zip(blobs).map(|(path, blob)| entry(path, blob)).collect())
}

/// The files of a commit, from what `ls-tree -r -z` printed.
fn committed_entries(listing: &[u8]) -> Vec<TreeEntry> {
    paths(listing)
        .into_iter()
        .filter_map(|line| {
            // "<mode> <type> <hash>\t<path>"
            let tab = line.iter().position(|byte| *byte == b'\t')?;
            let mut fields = std::str::from_utf8(&line[..tab]).ok()?.split(' ');
            let (_mode, kind, blob) = (fields.next()?, fields.next()?, fields.next()?);
            (kind == "blob").then(|| entry(&line[tab + 1..], blob))
        })
        .collect()
}

/// How `rev-list` is told to print a commit for [`commits`]: its name, its parents,
/// its tree, and who wrote it and when.
const COMMIT_FORMAT: &str = "--format=%H%x00%P%x00%T%x00%an%x00%ae%x00%at";

/// A commit, as git printed it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
    name: String,
    parents: Vec<String>,
    tree: String,
    /// The name and the email of the author, and the time. They stay when a commit is
    /// amended or rebased.
    written: [String; 3],
}

/// The commits that `rev-list` printed with [`COMMIT_FORMAT`]. It prints a line of its
/// own before each, which has none of the fields and is passed over.
fn commits(listing: &[u8]) -> Vec<Listed> {
    String::from_utf8_lossy(listing)
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\0').map(str::to_owned);
            Some(Listed {
                name: fields.next()?,
                parents: fields.next()?.split_whitespace().map(str::to_owned).collect(),
                tree: fields.next()?,
                written: [fields.next()?, fields.next()?, fields.next()?],
            })
        })
        .collect()
}

/// The commits with this parent.
fn children_of(commit: &str, listed: &[Listed]) -> Vec<String> {
    listed
        .iter()
        .filter(|child| child.parents.iter().any(|parent| parent == commit))
        .map(|child| child.name.clone())
        .collect()
}

/// What follows a commit that is not in the history any more, from the commits that are
/// there and not in its own. One by the same author at the same time is that commit,
/// rewritten. With the same files, it stands in for the commit, and its children
/// follow. With others, it took in what was to come next, so it follows itself.
fn after_rewriting(gone: &Listed, listed: &[Listed]) -> Vec<String> {
    let mut found: Vec<String> = vec![];
    for rewritten in listed.iter().filter(|commit| commit.written == gone.written) {
        let next = if rewritten.tree == gone.tree {
            children_of(&rewritten.name, listed)
        } else {
            vec![rewritten.name.clone()]
        };
        for commit in next {
            if !found.contains(&commit) {
                found.push(commit);
            }
        }
    }
    found
}

/// Reads where a checkout stands by running git. When git is not installed,
/// or the folder has no history, every answer is that nothing is known.
pub struct GitRevision;

impl RevisionGateway for GitRevision {
    fn revision(&self, tree: &Path, scope: Scope<'_>) -> Option<Revision> {
        let head = read(tree, &["rev-parse", "HEAD"], b"")?;
        let arguments = status_arguments(scope);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        revision_from(&head, &read(tree, &arguments, b"")?)
    }

    fn working_tree(&self, tree: &Path) -> Option<Vec<TreeEntry>> {
        let listed = read(
            tree,
            &[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
            ],
            b"",
        )?;
        let deleted = read(tree, &["ls-files", "-z", "--deleted"], b"")?;
        let found = without_deleted(&listed, &deleted)
            .into_iter()
            .map(|path| look(&tree.join(on_disk(path))).map(|what| (path, what)))
            .collect::<Option<Vec<_>>>()?;
        let ToHash { files, links } = to_hash(found);
        // `hash-object` without `-w` names the content and stores nothing.
        let mut entries = vec![];
        for (path, text) in links {
            entries.push(link_entry(path, &read(tree, &["hash-object", "--stdin"], &text)?));
        }
        let lines: Vec<Cow<'_, [u8]>> = files.iter().map(|path| path_line(path)).collect();
        let blobs = read(tree, &["hash-object", "--stdin-paths"], &lines.join(&b'\n'))?;
        entries.extend(file_entries(&files, &blobs)?);
        Some(entries)
    }

    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>> {
        read(tree, &["ls-tree", "-r", "-z", commit], b"").map(|listing| committed_entries(&listing))
    }

    fn children(&self, tree: &Path, commit: &str) -> Vec<String> {
        let list = |arguments: &[&str]| {
            let arguments = [&["rev-list", COMMIT_FORMAT], arguments].concat();
            read(tree, &arguments, b"").map(|printed| commits(&printed)).unwrap_or_default()
        };
        let since = list(&[&format!("{commit}..HEAD")]);
        let children = children_of(commit, &since);
        // An ancestor of the head has a child here, unless it is the head.
        if !children.is_empty() || since.is_empty() {
            return children;
        }
        match list(&["--no-walk", commit]).first() {
            Some(gone) => after_rewriting(gone, &since),
            None => vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::revision::fingerprint;
    use std::ffi::OsStr;

    const START: &str = "fc16afe7a56ec0da3bed2e2bae20588415c45165";
    const NEXT: &str = "0b5e1c9d1f0f4f0c8f5a3b7c2d6e9a8b7c6d5e4f";

    #[test]
    fn git_is_told_to_leave_the_checkout_as_it_is_and_to_forget_the_hook() {
        let command = command(Path::new("/rates"), &["status", "--porcelain"]);
        let arguments: Vec<&OsStr> = command.get_args().collect();
        assert_eq!(
            arguments,
            [
                "--no-optional-locks",
                "-C",
                "/rates",
                "status",
                "--porcelain"
            ]
        );
        let forgotten: Vec<&OsStr> = command
            .get_envs()
            .filter_map(|(name, value)| value.is_none().then_some(name))
            .collect();
        for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
            assert!(forgotten.contains(&OsStr::new(variable)), "{variable}");
        }
    }

    #[test]
    fn git_is_asked_only_about_the_files_in_scope() {
        let check_code = Scope::OnlyCode {
            under: &["checks", "packs"],
            except: &["packs/*/intents"],
        };
        let cases: [(Scope<'_>, &[&str]); 4] = [
            (Scope::Whole, &["."]),
            (Scope::Without(".intent"), &[".", ":(exclude).intent"]),
            (Scope::Only(&["a.ttl", "b.ttl"]), &["a.ttl", "b.ttl"]),
            (
                check_code,
                &[
                    "checks",
                    "packs",
                    ":(exclude,glob)packs/*/intents/**",
                    ":(exclude,glob)**/*.md",
                    ":(exclude,glob)**/fixtures/**",
                ],
            ),
        ];
        for (scope, paths) in cases {
            let expected = [&["status", "--porcelain", "--"], paths].concat();
            assert_eq!(status_arguments(scope), expected, "{scope:?}");
        }
    }

    #[test]
    fn a_tree_is_at_its_commit_when_git_lists_no_change() {
        let head = format!("{START}\n");
        let revision = |status: &str| revision_from(head.as_bytes(), status.as_bytes());
        assert_eq!(revision(""), Some(Revision::At(START.into())));
        for changed in [" M src/code.rs\n", "?? src/run.rs\n", " D src/old.rs\n"] {
            assert_eq!(revision(changed), Some(Revision::NextAfter(START.into())), "{changed}");
        }
        assert_eq!(revision_from(&[0xff], b""), None);
    }

    #[test]
    fn a_listing_is_split_only_where_a_path_ends() {
        assert_eq!(paths(b""), [b""; 0]);
        assert_eq!(paths(b"src/a b.rs\0odd\nname\0"), [&b"src/a b.rs"[..], b"odd\nname"]);
        assert_eq!(paths(b"caf\xff\0"), [b"caf\xff"]);
    }

    #[test]
    fn a_deleted_file_is_not_in_the_tree() {
        let listed = b"src/code.rs\0src/old.rs\0src/run.rs\0";
        assert_eq!(without_deleted(listed, b"src/old.rs\0"), [&b"src/code.rs"[..], b"src/run.rs"]);
        assert_eq!(without_deleted(b"a\0", b""), [b"a"]);
    }

    #[test]
    fn files_and_links_have_content_and_nothing_else_does() {
        let found = vec![
            (&b"src/code.rs"[..], Found::File),
            (b"docs", Found::Link(b"../docs".to_vec())),
            (b"another-checkout", Found::NoContent),
            (b"src/run.rs", Found::File),
        ];
        let expected = ToHash {
            files: vec![b"src/code.rs", b"src/run.rs"],
            links: vec![(b"docs", b"../docs".to_vec())],
        };
        assert_eq!(to_hash(found), expected);
    }

    #[test]
    fn each_file_has_the_hash_on_its_own_line() {
        let files = [&b"src/code.rs"[..], b"src/run.rs"];
        let expected = vec![
            TreeEntry::new("src/code.rs", "1111"),
            TreeEntry::new("src/run.rs", "2222"),
        ];
        assert_eq!(file_entries(&files, b"1111\n2222\n"), Some(expected));
        assert_eq!(file_entries(&[], b""), Some(vec![]));
        // With a hash too few or too many, nobody can tell which is whose.
        for printed in ["", "1111\n", "1111\n2222\n3333\n"] {
            assert_eq!(file_entries(&files, printed.as_bytes()), None, "{printed}");
        }
        assert_eq!(file_entries(&files, b"1111\n\xff\n"), None);
    }

    #[test]
    fn a_commit_holds_files_and_links_and_not_other_repositories() {
        let listing = b"100644 blob 1111\tsrc/a b.rs\x00120000 blob 2222\tdocs\x00160000 commit 3333\ttools\0not a line\0";
        let expected = [
            TreeEntry::new("src/a b.rs", "1111"),
            TreeEntry::new("docs", "2222"),
        ];
        assert_eq!(committed_entries(listing), expected);
        assert!(committed_entries(b"").is_empty());
    }

    #[test]
    fn a_tree_read_before_its_commit_has_the_fingerprint_of_that_commit() {
        let mut read = vec![link_entry(b"docs", b"3333\n")];
        let files = [&b"src/code.rs"[..], b"src/run.rs"];
        read.extend(file_entries(&files, b"1111\n2222\n").unwrap());
        let committed = committed_entries(
            b"120000 blob 3333\tdocs\x00100644 blob 1111\tsrc/code.rs\x00100755 blob 2222\tsrc/run.rs\0",
        );
        assert_eq!(fingerprint(&read, Scope::Whole), fingerprint(&committed, Scope::Whole));
    }

    #[test]
    fn a_file_whose_name_is_not_text_is_the_same_entry_before_and_after_its_commit() {
        let listed = b"caf\xe9.rs\0plain.rs\0";
        // Another name that is not text, and that is deleted, is not taken for it.
        let left = without_deleted(b"caf\xe8.rs\0caf\xe9.rs\0plain.rs\0", b"caf\xe8.rs\0");
        assert_eq!(left, paths(listed));
        // It is looked for, and given to git, by the bytes of its name.
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            assert_eq!(on_disk(b"caf\xe9.rs").as_os_str().as_bytes(), b"caf\xe9.rs");
        }
        assert_eq!(&*path_line(b"caf\xe9.rs"), b"caf\xe9.rs");
        assert_eq!(&*path_line(b"caf\xe9\n"), b"\"caf\xe9\\n\"");

        let read = file_entries(&paths(listed), b"1111\n2222\n").unwrap();
        let committed =
            committed_entries(b"100644 blob 1111\tcaf\xe9.rs\x00100644 blob 2222\tplain.rs\0");
        assert_eq!(read, committed);
        assert_eq!(read[0].path, "caf\u{fffd}.rs");
        let link = committed_entries(b"120000 blob 3333\tcaf\xe9\0");
        assert_eq!([link_entry(b"caf\xe9", b"3333\n")], *link);
    }

    #[test]
    fn only_a_path_that_git_would_misread_is_quoted() {
        for plain in [
            "src/code.rs",
            " a b ",
            "say \"why\".rs",
            "back\\slash\\n",
            "caf\u{e9}",
            "",
        ] {
            assert_eq!(&*path_line(plain.as_bytes()), plain.as_bytes());
        }
        for (path, line) in [
            ("two\nlines", r#""two\nlines""#),
            ("return\r", r#""return\r""#),
            ("\"quoted\"", r#""\"quoted\"""#),
            ("\"open", r#""\"open""#),
            ("back\\slash\n", r#""back\\slash\n""#),
            ("caf\u{e9}\t\n", "\"caf\u{e9}\t\\n\""),
        ] {
            assert_eq!(&*path_line(path.as_bytes()), line.as_bytes(), "{path:?}");
        }
    }

    /// A commit by one person, at this time.
    fn listed(name: &str, parents: &[&str], tree: &str, time: &str) -> Listed {
        Listed {
            name: name.into(),
            parents: parents.iter().map(|parent| (*parent).to_owned()).collect(),
            tree: tree.into(),
            written: ["Robin".into(), "robin@example.com".into(), time.into()],
        }
    }

    #[test]
    fn a_commit_is_read_from_the_line_with_its_fields() {
        let printed = format!(
            "commit {NEXT}\n{NEXT}\0{START} other\0t2\0Robin\0robin@example.com\x0020\ncommit {START}\n{START}\0\0t1\0Robin\0robin@example.com\x0010\n"
        );
        let expected = [
            listed(NEXT, &[START, "other"], "t2", "20"),
            listed(START, &[], "t1", "10"),
        ];
        assert_eq!(commits(printed.as_bytes()), expected);
        assert_eq!(commits(b""), []);
        assert_eq!(commits(b"a\0b\0c\n"), []);
    }

    #[test]
    fn a_child_of_a_commit_has_it_as_any_of_its_parents() {
        let all = [
            listed("merge", &[NEXT, START], "t", "3"),
            listed(NEXT, &[START], "t", "2"),
            listed("later", &[NEXT], "t", "4"),
        ];
        assert_eq!(children_of(START, &all), ["merge", NEXT]);
        assert_eq!(children_of("later", &all), [""; 0]);
        assert_eq!(children_of(START, &[]), [""; 0]);
    }

    #[test]
    fn what_follows_a_rewritten_commit_depends_on_whether_its_files_changed() {
        let gone = listed("gone", &[START], "files", "10");
        let next = listed("next", &["again"], "more", "20");
        let same = [next.clone(), listed("again", &["other"], "files", "10")];
        assert_eq!(after_rewriting(&gone, &same), ["next"]);
        assert_eq!(after_rewriting(&gone, &same[1..]), [""; 0]);
        let changed = [next, listed("again", &["other"], "more", "10")];
        assert_eq!(after_rewriting(&gone, &changed), ["again"]);
    }

    #[test]
    fn a_commit_that_two_rewritten_ones_lead_to_is_named_once() {
        let gone = listed("gone", &[START], "files", "10");
        let both = [
            listed("second", &["first"], "more", "10"),
            listed("first", &[START], "files", "10"),
        ];
        assert_eq!(after_rewriting(&gone, &both), ["second"]);
    }

    #[test]
    fn a_commit_by_another_person_or_at_another_time_is_not_the_one_that_is_gone() {
        let gone = listed("gone", &[START], "files", "10");
        let mut others = vec![listed("sibling", &[START], "files", "11")];
        for field in [0, 1] {
            let mut other = listed("sibling", &[START], "more", "10");
            other.written[field] = "somebody else".into();
            others.push(other);
        }
        others.push(listed("child", &["sibling"], "more", "12"));
        assert_eq!(after_rewriting(&gone, &others), [""; 0]);
    }
}
