//! Settling "next after" pointers. An observation made on the pending next
//! commit after a named one keeps a fingerprint of the tree it looked at.
//! Once that commit exists, the commit whose tree has the same fingerprint
//! is the one that was looked at, and the pointer becomes "at" that commit.
//! When the named commit was amended or rebased, what follows it is looked for
//! from the commit that took its place, which can hold the change itself: see
//! [`RevisionGateway::children`](crate::env::RevisionGateway::children).
//! Nothing here guesses: without a fingerprint, or without exactly one
//! matching commit, the pointer stays as it is.
use super::{DomainModel, T};
use crate::{Revision, edit::Draft, statement::Statement, vocab};
use oxigraph::model::{Literal, NamedNode};
use serde::Serialize;

/// Which tree a pointer is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tree {
    /// The codebase that was looked at.
    Codebase,
    /// The atlas the intent and its check were read from.
    Atlas,
}

impl Tree {
    fn words(self) -> &'static str {
        match self {
            Self::Codebase => "the codebase",
            Self::Atlas => "the catalogue",
        }
    }
}

/// A commit that follows the one a pointer names, or that this one became with
/// the change in it, with the fingerprint of its tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The commit, in full.
    pub commit: String,
    /// The fingerprint of its tree.
    pub fingerprint: String,
}

/// What became of one "next after" pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Exactly one later commit has the tree that was looked at.
    Resolved(String),
    /// No commit follows the named one yet.
    Pending,
    /// Commits follow the named one, and none has the tree that was looked
    /// at.
    Differs,
    /// No fingerprint was kept, so nothing can be matched.
    NoFingerprint,
    /// More than one later commit has the tree that was looked at.
    Ambiguous,
}

impl Verdict {
    /// The verdict in a few words, for a report.
    ///
    /// ```
    /// use alloy_graph::domain::resolve::Verdict;
    ///
    /// let commit = "1234567890abcdef1234567890abcdef12345678";
    /// assert_eq!(Verdict::Resolved(commit.into()).words(), "resolved: at revision 1234567");
    /// // This one can still be resolved, by the next commit.
    /// assert_eq!(Verdict::Pending.words(), "still pending");
    /// ```
    pub fn words(&self) -> String {
        match self {
            Self::Resolved(commit) => {
                format!("resolved: {}", Revision::At(commit.clone()).words())
            }
            Self::Pending => "still pending".into(),
            Self::Differs => {
                "cannot be resolved: what was committed differs from what was checked".into()
            }
            Self::NoFingerprint => "cannot be resolved: no fingerprint recorded".into(),
            Self::Ambiguous => {
                "cannot be resolved: more than one commit matches what was checked".into()
            }
        }
    }

    /// What the verdict means for the observation, as a sentence a reader of
    /// the observation can use. `None` while the commit is still to come.
    pub(crate) fn note(&self, tree: Tree, next_after: &str) -> Option<String> {
        let named = Revision::At(next_after.to_owned());
        let (place, short) = (tree.words(), named.short());
        match self {
            Self::Pending => None,
            Self::Resolved(commit) => Some(format!(
                "What was checked in {place} has since been committed as revision {}.",
                Revision::At(commit.clone()).short()
            )),
            Self::Differs => Some(format!(
                "Weaker evidence: what was committed to {place} after {short} differs from what was checked."
            )),
            Self::NoFingerprint => Some(format!(
                "Weaker evidence: {place} had uncommitted changes after {short}, and this check cannot be matched to a commit."
            )),
            Self::Ambiguous => Some(format!(
                "Weaker evidence: more than one commit to {place} after {short} matches what was checked."
            )),
        }
    }
}

/// A "next after" pointer an observation carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    /// The observation.
    pub observation: NamedNode,
    /// Which tree it is about.
    pub tree: Tree,
    /// The commit it names, in full.
    pub next_after: String,
    /// The fingerprint kept with it, when one was.
    pub fingerprint: Option<String>,
}

/// One pointer and what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resolution {
    /// The observation. Never shown.
    #[serde(skip)]
    pub observation: NamedNode,
    /// The title of what was observed.
    pub of: String,
    /// Which tree the pointer is about.
    pub tree: Tree,
    /// The commit it names, in full.
    pub next_after: String,
    /// What became of it.
    pub verdict: Verdict,
}

impl Resolution {
    /// One line for a report, such as "Prefer fakes, the catalogue, next after
    /// f7f3ad0: still pending".
    ///
    /// ```
    /// use alloy_graph::{
    ///     domain::resolve::{Resolution, Tree, Verdict},
    ///     vocab::{self, Kind},
    /// };
    ///
    /// let resolution = Resolution {
    ///     observation: vocab::instance(Kind::Observation, &["shop/team/prefer-fakes"]),
    ///     of: "Prefer fakes".into(),
    ///     tree: Tree::Codebase,
    ///     next_after: "f7f3ad01234567890abcdef1234567890abcdef1".into(),
    ///     verdict: Verdict::NoFingerprint,
    /// };
    /// assert_eq!(
    ///     resolution.line(),
    ///     "Prefer fakes, the codebase, next after f7f3ad0: \
    ///      cannot be resolved: no fingerprint recorded"
    /// );
    /// ```
    pub fn line(&self) -> String {
        format!(
            "{}, {}, next after {}: {}",
            self.of,
            self.tree.words(),
            Revision::At(self.next_after.clone()).short(),
            self.verdict.words()
        )
    }
}

/// Decide one pointer. `candidates` are the commits that follow the named
/// one, or `None` when that could not be looked up.
pub(crate) fn verdict(fingerprint: Option<&str>, candidates: Option<&[Candidate]>) -> Verdict {
    let Some(fingerprint) = fingerprint else {
        return Verdict::NoFingerprint;
    };
    let candidates = candidates.unwrap_or_default();
    let mut matching = candidates.iter().filter(|candidate| candidate.fingerprint == fingerprint);
    match (matching.next(), matching.next()) {
        (Some(only), None) => Verdict::Resolved(only.commit.clone()),
        (Some(_), Some(_)) => Verdict::Ambiguous,
        (None, _) if candidates.is_empty() => Verdict::Pending,
        (None, _) => Verdict::Differs,
    }
}

impl DomainModel {
    /// Every "next after" pointer an observation carries, in a fixed order.
    pub(crate) fn pending_pointers(&self) -> Vec<Pointer> {
        let mut observations: Vec<&NamedNode> =
            self.facts.keys().filter(|iri| self.is_observation(iri)).collect();
        observations.sort();
        let mut pointers = vec![];
        for iri in observations {
            let view = self.observation(iri);
            for (tree, revision, fingerprint) in [
                (Tree::Codebase, &view.revision, &view.fingerprint),
                (Tree::Atlas, &view.atlas_revision, &view.atlas_fingerprint),
            ] {
                if let Some(Revision::NextAfter(commit)) = revision {
                    pointers.push(Pointer {
                        observation: iri.clone(),
                        tree,
                        next_after: commit.clone(),
                        fingerprint: fingerprint.clone(),
                    });
                }
            }
        }
        pointers
    }

    /// The title of what an observation is of.
    pub(crate) fn observed_title(&self, observation: &NamedNode) -> String {
        self.nodes(observation, &T.of)
            .next()
            .map_or_else(|| "something".into(), |subject| self.title(subject))
    }
}

/// The edits that record every resolved pointer: the "next after" statement
/// and its fingerprint are removed, and an "at" statement for the commit is
/// added. Pointers with any other verdict are left alone.
pub(crate) fn draft(model: &DomainModel, resolutions: &[Resolution]) -> Draft {
    let mut draft = Draft::default();
    for resolution in resolutions {
        let Verdict::Resolved(commit) = &resolution.verdict else {
            continue;
        };
        let atlas = resolution.tree == Tree::Atlas;
        let (next_after, fingerprint) = if atlas {
            (&T.next_after_atlas_revision, &T.atlas_tree_fingerprint)
        } else {
            (&T.next_after_revision, &T.tree_fingerprint)
        };
        let subject = &resolution.observation;
        for fact in model.facts(subject) {
            if fact.predicate == *next_after || fact.predicate == *fingerprint {
                draft.stage_remove(Statement {
                    subject: subject.clone(),
                    predicate: fact.predicate.clone(),
                    object: fact.object.clone(),
                });
            }
        }
        draft.stage_add(Statement {
            subject: subject.clone(),
            predicate: vocab::revision_property(&Revision::At(commit.clone()), atlas),
            object: Literal::new_simple_literal(commit).into(),
        });
    }
    draft
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(commit: &str, fingerprint: &str) -> Candidate {
        Candidate {
            commit: commit.into(),
            fingerprint: fingerprint.into(),
        }
    }

    #[test]
    fn a_pointer_resolves_only_to_the_one_commit_with_the_same_tree() {
        let after = [candidate("bbb", "sha256:2"), candidate("ccc", "sha256:3")];
        assert_eq!(verdict(Some("sha256:3"), Some(&after)), Verdict::Resolved("ccc".into()));
        assert_eq!(verdict(Some("sha256:9"), Some(&after)), Verdict::Differs);
        assert_eq!(verdict(Some("sha256:9"), Some(&[])), Verdict::Pending);
        assert_eq!(verdict(Some("sha256:9"), None), Verdict::Pending);
        assert_eq!(verdict(None, Some(&after)), Verdict::NoFingerprint);
        let twins = [candidate("bbb", "sha256:2"), candidate("ccc", "sha256:2")];
        assert_eq!(verdict(Some("sha256:2"), Some(&twins)), Verdict::Ambiguous);
    }

    #[test]
    fn a_verdict_reads_as_words_and_as_a_note_on_the_observation() {
        let commit = "fc16afe7a56ec0da3bed2e2bae20588415c45165";
        assert_eq!(Verdict::Pending.words(), "still pending");
        assert_eq!(Verdict::Pending.note(Tree::Atlas, commit), None);
        assert_eq!(
            Verdict::Differs.words(),
            "cannot be resolved: what was committed differs from what was checked"
        );
        assert_eq!(
            Verdict::Differs.note(Tree::Codebase, commit).unwrap(),
            "Weaker evidence: what was committed to the codebase after fc16afe differs from what was checked."
        );
        assert_eq!(Verdict::NoFingerprint.words(), "cannot be resolved: no fingerprint recorded");
        assert_eq!(
            Verdict::NoFingerprint.note(Tree::Atlas, commit).unwrap(),
            "Weaker evidence: the catalogue had uncommitted changes after fc16afe, and this check cannot be matched to a commit."
        );
        let resolved = Verdict::Resolved("1234567890abcdef".into());
        assert_eq!(resolved.words(), "resolved: at revision 1234567");
        assert_eq!(
            resolved.note(Tree::Atlas, commit).unwrap(),
            "What was checked in the catalogue has since been committed as revision 1234567."
        );
    }
}
