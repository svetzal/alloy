//! Where a tree of files stood in its history. A pointer is one of two
//! things, and never both: the tree was a commit, clean, or the tree was the
//! pending next commit after one, which is that commit plus changes not yet
//! committed.
use serde::Serialize;
use sha2::{Digest, Sha256};

/// A pointer into the history of a codebase or of the atlas.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Revision {
    /// The tree was this commit, with nothing waiting to be committed.
    At(String),
    /// The tree was the pending next commit after this one: this commit plus
    /// changes not yet committed.
    NextAfter(String),
}

impl Revision {
    /// The pointer for a commit: at it when `clean`, the next after it when
    /// the tree had changes not yet committed.
    pub(crate) fn new(commit: impl Into<String>, clean: bool) -> Self {
        if clean {
            Self::At(commit.into())
        } else {
            Self::NextAfter(commit.into())
        }
    }

    /// The commit the pointer names, in full.
    pub(crate) fn commit(&self) -> &str {
        match self {
            Self::At(commit) | Self::NextAfter(commit) => commit,
        }
    }

    /// True when the tree was the commit itself.
    ///
    /// ```
    /// use alloy_graph::Revision;
    ///
    /// assert!(Revision::At("fc16afe".into()).is_clean());
    /// assert!(!Revision::NextAfter("fc16afe".into()).is_clean());
    /// ```
    pub fn is_clean(&self) -> bool {
        matches!(self, Self::At(_))
    }

    /// The commit as people quote it: the first seven characters.
    ///
    /// ```
    /// use alloy_graph::Revision;
    ///
    /// let revision = Revision::At("fc16afe2b7c04d1e9a8f3b5c6d7e8f9a0b1c2d3e".into());
    /// assert_eq!(revision.short(), "fc16afe");
    ///
    /// // A name that is shorter than that is given whole.
    /// assert_eq!(Revision::At("fc16".into()).short(), "fc16");
    /// ```
    pub fn short(&self) -> &str {
        self.commit().get(..7).unwrap_or_else(|| self.commit())
    }

    /// The pointer in words, such as "at revision fc16afe" or "on the next
    /// commit after fc16afe, not yet committed".
    ///
    /// ```
    /// use alloy_graph::Revision;
    ///
    /// let commit = "fc16afe2b7c04d1e9a8f3b5c6d7e8f9a0b1c2d3e";
    /// let told = |revision: Revision| format!("Checked {}.", revision.words());
    ///
    /// assert_eq!(told(Revision::At(commit.into())), "Checked at revision fc16afe.");
    /// assert_eq!(
    ///     told(Revision::NextAfter(commit.into())),
    ///     "Checked on the next commit after fc16afe, not yet committed."
    /// );
    /// ```
    pub fn words(&self) -> String {
        match self {
            Self::At(_) => format!("at revision {}", self.short()),
            Self::NextAfter(_) => {
                format!("on the next commit after {}, not yet committed", self.short())
            }
        }
    }

    /// True when the two pointers name different commits.
    pub(crate) fn differs_from(&self, other: &Self) -> bool {
        self.commit() != other.commit()
    }

    /// True when both trees were the same commit, clean. A commit not yet
    /// made could be anything, so the next after a commit never counts as
    /// the same as it, or as another next after it.
    pub(crate) fn is_exactly(&self, other: &Self) -> bool {
        self.is_clean() && self == other
    }
}

/// Which files of a tree a revision is asked about. Uncommitted changes to
/// files outside the scope do not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope<'a> {
    /// Every file.
    Whole,
    /// Every file apart from those under this path.
    Without(&'a str),
    /// Only the files and folders at these paths.
    Only(&'a [&'a str]),
    /// Only code: not what is written about it (`.md` files), and not the
    /// samples it is tried on (folders named `fixtures`). Neither can change
    /// what the code finds.
    OnlyCode {
        /// The folders with the code.
        under: &'a [&'a str],
        /// The folders among those that hold something else. A part `*` stands
        /// for any one name.
        except: &'a [&'a str],
    },
}

/// True when the path is this folder or in it. A part `*` of the folder stands
/// for any one name.
fn is_in(path: &str, folder: &str) -> bool {
    let mut parts = path.split('/');
    folder
        .split('/')
        .all(|wanted| parts.next().is_some_and(|part| wanted == "*" || wanted == part))
}

impl Scope<'_> {
    /// True when the path, relative to the root of the tree, is in scope.
    pub(crate) fn holds(self, path: &str) -> bool {
        let under = |folder: &str| {
            path.strip_prefix(folder)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        match self {
            Self::Whole => true,
            Self::Without(folder) => !under(folder),
            Self::Only(folders) => folders.iter().any(|folder| under(folder)),
            Self::OnlyCode {
                under: folders,
                except,
            } => {
                folders.iter().any(|folder| under(folder))
                    && !except.iter().any(|folder| is_in(path, folder))
                    && !path.ends_with(".md")
                    && !path.split('/').any(|part| part == "fixtures")
            }
        }
    }
}

/// One file of a tree: its path from the root of the tree, and the name git
/// gives its content (the blob hash).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TreeEntry {
    /// The path, with `/` between its parts. What is not text in a name is U+FFFD
    /// here, for a working tree and for a commit.
    pub path: String,
    /// The blob hash of the content.
    pub blob: String,
}

impl TreeEntry {
    /// An entry.
    ///
    /// ```
    /// use alloy_graph::TreeEntry;
    ///
    /// // The path comes first, and then the hash, the other way round from git ls-tree.
    /// let entry = TreeEntry::new("src/main.rs", "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    /// assert_eq!(entry.path, "src/main.rs");
    /// assert_eq!(entry.blob, "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    /// ```
    pub fn new(path: impl Into<String>, blob: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            blob: blob.into(),
        }
    }
}

/// The fingerprint of a tree: a hash over the sorted list of path and blob
/// hash for every file in scope. Two trees with the same files and the same
/// contents have the same fingerprint, wherever the list came from: a
/// working tree, or a commit.
///
/// ```
/// use alloy_graph::{Scope, TreeEntry, revision::fingerprint};
///
/// let code = TreeEntry::new("src/main.rs", "1111");
/// let record = TreeEntry::new(".intent/codebase.ttl", "2222");
/// let before = fingerprint(&[code.clone(), record], Scope::Without(".intent"));
/// assert!(before.starts_with("sha256:"));
///
/// // A file out of scope can change, and so can the order.
/// let changed = TreeEntry::new(".intent/codebase.ttl", "3333");
/// assert_eq!(fingerprint(&[changed, code], Scope::Without(".intent")), before);
///
/// // A change to the code gives another fingerprint.
/// let edited = TreeEntry::new("src/main.rs", "4444");
/// assert_ne!(fingerprint(&[edited], Scope::Without(".intent")), before);
/// ```
pub fn fingerprint(entries: &[TreeEntry], scope: Scope<'_>) -> String {
    let mut files: Vec<&TreeEntry> =
        entries.iter().filter(|entry| scope.holds(&entry.path)).collect();
    files.sort();
    files.dedup();
    let mut hash = Sha256::new();
    for file in files {
        hash.update(file.path.as_bytes());
        hash.update([0]);
        hash.update(file.blob.as_bytes());
        hash.update(b"\n");
    }
    let digest = hash.finalize();
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_depends_on_paths_and_contents_and_not_on_order() {
        let a = TreeEntry::new("src/a.rs", "1111");
        let b = TreeEntry::new("src/b.rs", "2222");
        let both = fingerprint(&[a.clone(), b.clone()], Scope::Whole);
        assert!(both.starts_with("sha256:") && both.len() == 71, "{both}");
        assert_eq!(fingerprint(&[b.clone(), a.clone()], Scope::Whole), both);
        let changed = TreeEntry::new("src/b.rs", "3333");
        assert_ne!(fingerprint(&[a.clone(), changed], Scope::Whole), both);
        let moved = TreeEntry::new("src/c.rs", "2222");
        assert_ne!(fingerprint(&[a.clone(), moved], Scope::Whole), both);
        assert_ne!(fingerprint(&[a], Scope::Whole), both);
    }

    #[test]
    fn files_out_of_scope_do_not_change_a_fingerprint() {
        let code = TreeEntry::new("src/a.rs", "1111");
        let record = TreeEntry::new(".intent/observations.ttl", "2222");
        let near = TreeEntry::new("intentions.md", "3333");
        let scope = Scope::Without(".intent");
        let alone = fingerprint(&[code.clone(), near.clone()], scope);
        assert_eq!(fingerprint(&[code.clone(), record.clone(), near.clone()], scope), alone);
        assert_ne!(
            fingerprint(std::slice::from_ref(&code), scope),
            alone,
            "intentions.md is not in intent"
        );
        let both = [code.clone(), record.clone(), near.clone()];
        assert_eq!(
            fingerprint(&both, Scope::Only(&[".intent"])),
            fingerprint(std::slice::from_ref(&record), Scope::Whole)
        );
        assert_eq!(
            fingerprint(&both, Scope::Only(&[".intent", "src"])),
            fingerprint(&[code, record], Scope::Whole)
        );
    }

    #[test]
    fn documentation_and_samples_are_not_check_code() {
        let scope = Scope::OnlyCode {
            under: &["checks", "packs"],
            except: &["packs/*/intents"],
        };
        for code in [
            "checks/rust/a-check.py",
            "checks/lib/facts.py",
            "checks/rustfacts/Cargo.lock",
            "packs/rust/pack.toml",
            "packs/rust/checks/a-check.sh",
            // Code that is about intents is code.
            "packs/rust/checks/adherence/src/intents/mod.rs",
            "packs/rust/checks/intents/a.toml",
            "packs/intents/pack.toml",
        ] {
            assert!(scope.holds(code), "{code}");
        }
        for other in [
            "checks/README.md",
            "checks/fixtures/rust/pass/src/lib.rs",
            "checks/rustfacts/tests/fixtures/a.rs",
            "intents/a.toml",
            "checks-old/a.py",
            "packs/rust/intents/team/rust/a.toml",
            "packs/rust/fixtures/a/src/lib.rs",
            "packs/rust/checks/README.md",
        ] {
            assert!(!scope.holds(other), "{other}");
        }
    }

    const COMMIT: &str = "fc16afe7a56ec0da3bed2e2bae20588415c45165";

    #[test]
    fn a_pointer_is_at_a_clean_commit_or_the_next_after_one() {
        let at = Revision::new(COMMIT, true);
        let next = Revision::new(COMMIT, false);
        assert_eq!(at, Revision::At(COMMIT.into()));
        assert_eq!(next, Revision::NextAfter(COMMIT.into()));
        assert_eq!(at.words(), "at revision fc16afe");
        assert_eq!(next.words(), "on the next commit after fc16afe, not yet committed");
        assert_eq!(next.commit(), COMMIT);
        assert_eq!(Revision::At("abc".into()).short(), "abc");
    }

    #[test]
    fn only_two_clean_pointers_to_one_commit_are_exactly_the_same() {
        let at = Revision::new(COMMIT, true);
        let next = Revision::new(COMMIT, false);
        assert!(at.is_exactly(&at.clone()));
        assert!(!at.is_exactly(&next));
        assert!(!next.is_exactly(&at));
        assert!(!next.is_exactly(&next.clone()));
        assert!(!at.differs_from(&next));
        assert!(at.differs_from(&Revision::At("other".into())));
    }

    #[test]
    fn a_pointer_is_written_as_json_with_its_form_as_the_key() {
        let json = serde_json::to_value(Revision::NextAfter("abc".into())).unwrap();
        assert_eq!(json, serde_json::json!({"next_after": "abc"}));
    }
}
