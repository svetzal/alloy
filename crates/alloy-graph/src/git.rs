//! Git as the source of revisions. Git is only ever read: nothing here writes
//! to a checkout or to its history.
use crate::{
    env::RevisionGateway,
    revision::{Revision, Scope, TreeEntry},
};
use std::{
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
    let mut command = Command::new("git");
    for variable in SET_FOR_HOOKS {
        command.env_remove(variable);
    }
    let mut child = command
        .arg("--no-optional-locks")
        .arg("-C")
        .arg(tree)
        .args(arguments)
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

/// The NUL-separated paths git printed.
fn paths(listing: &[u8]) -> Vec<String> {
    listing
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

/// Reads where a checkout stands by running git. When git is not installed,
/// or the folder has no history, every answer is that nothing is known.
pub struct GitRevision;

impl RevisionGateway for GitRevision {
    fn revision(&self, tree: &Path, scope: Scope<'_>) -> Option<Revision> {
        let commit = String::from_utf8(read(tree, &["rev-parse", "HEAD"], b"")?).ok()?;
        let (outside, excluded);
        let mut arguments = vec!["status", "--porcelain", "--"];
        match scope {
            Scope::Whole => arguments.push("."),
            Scope::Only(paths) => arguments.extend(paths),
            Scope::OnlyCode { under, except } => {
                arguments.extend(under);
                excluded = except
                    .iter()
                    .map(|folder| format!(":(exclude,glob){folder}/**"))
                    .collect::<Vec<_>>();
                arguments.extend(excluded.iter().map(String::as_str));
                arguments.extend([":(exclude,glob)**/*.md", ":(exclude,glob)**/fixtures/**"]);
            }
            Scope::Without(path) => {
                outside = format!(":(exclude){path}");
                arguments.extend([".", outside.as_str()]);
            }
        }
        // Changed and untracked files, one to a line. None means clean.
        let status = read(tree, &arguments, b"")?;
        Some(Revision::new(commit.trim(), status.is_empty()))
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
        let deleted: HashSet<String> =
            paths(&read(tree, &["ls-files", "-z", "--deleted"], b"")?).into_iter().collect();
        let mut files = vec![];
        let mut entries = vec![];
        for path in paths(&listed) {
            if deleted.contains(&path) {
                continue;
            }
            let Ok(kind) = std::fs::symlink_metadata(tree.join(&path)) else {
                continue;
            };
            if kind.is_symlink() {
                // Git keeps the text of a link, not what it points at.
                let target = std::fs::read_link(tree.join(&path)).ok()?;
                let blob =
                    read(tree, &["hash-object", "--stdin"], target.as_os_str().as_encoded_bytes())?;
                entries.push(TreeEntry::new(path, String::from_utf8_lossy(&blob).trim()));
            } else if kind.is_file() {
                files.push(path);
            }
            // A folder here is another repository's checkout. Its files are
            // not part of this tree.
        }
        // `hash-object` without `-w` names the content and stores nothing.
        let blobs = read(tree, &["hash-object", "--stdin-paths"], files.join("\n").as_bytes())?;
        let blobs = String::from_utf8(blobs).ok()?;
        let blobs: Vec<&str> = blobs.lines().collect();
        if blobs.len() != files.len() {
            return None;
        }
        entries.extend(files.into_iter().zip(blobs).map(|(path, blob)| TreeEntry::new(path, blob)));
        Some(entries)
    }

    fn committed_tree(&self, tree: &Path, commit: &str) -> Option<Vec<TreeEntry>> {
        let listing = read(tree, &["ls-tree", "-r", "-z", commit], b"")?;
        Some(
            paths(&listing)
                .iter()
                .filter_map(|line| {
                    // "<mode> <type> <hash>\t<path>"
                    let (about, path) = line.split_once('\t')?;
                    let mut fields = about.split(' ');
                    let (_mode, kind, blob) = (fields.next()?, fields.next()?, fields.next()?);
                    (kind == "blob").then(|| TreeEntry::new(path, blob))
                })
                .collect(),
        )
    }

    fn children(&self, tree: &Path, commit: &str) -> Vec<String> {
        // Each line is a commit followed by its parents.
        let range = format!("{commit}..HEAD");
        let Some(listing) = read(tree, &["rev-list", "--parents", &range], b"") else {
            return vec![];
        };
        String::from_utf8_lossy(&listing)
            .lines()
            .filter_map(|line| {
                let mut names = line.split(' ');
                let child = names.next()?;
                names.any(|parent| parent == commit).then(|| child.to_owned())
            })
            .collect()
    }
}
