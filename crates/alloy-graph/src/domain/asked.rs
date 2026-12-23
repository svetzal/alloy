//! What an intent asks of the open codebase, and whether something checked
//! against an earlier wording of it was checked against the same thing.
//!
//! An observation keeps a fingerprint of what the intent asked when it was
//! made. The intent has changed when that is not the fingerprint now, with
//! one exception: merging a claim into another of the same kind is a person's
//! statement that the two texts say the same thing. A check of the intent on
//! the earlier text is then still a check of what it asks. The merge records
//! both texts as they stood, and the exception holds for those texts only.
//!
//! The earlier text is not in the fingerprint, which is only a hash. So the
//! intent is put back on its earlier wordings, one way at a time, and each of
//! those fingerprints is compared with the recorded one. Nothing about this
//! is stored.
use super::{DomainModel, Fact, T, codebase::words};
use crate::{
    projection,
    vocab::{self, Kind},
};
use oxigraph::model::{NamedNode, Term};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

/// How many earlier forms of one intent are compared with a recorded
/// fingerprint. A claim that six others were merged into gives an intent 127
/// of them. Past the limit the intent reads as changed, which asks for a
/// check that may not be needed and never hides one that is.
const FORMS_TRIED: usize = 1000;

/// One claim that a link of the intent leads to, or led to before a merge,
/// as the statements the fingerprint covers.
type Way = Vec<String>;

/// What an intent asks, in the statements its fingerprint covers.
struct Asked {
    /// The statements that no merge has touched.
    settled: BTreeSet<String>,
    /// For each link to a claim that others were merged into: the claim as it
    /// is now, then each claim the link may have led to before.
    merged: Vec<Vec<Way>>,
}

impl Asked {
    /// The fingerprint with each of the given claims in place.
    fn fingerprint<'a>(&'a self, ways: impl IntoIterator<Item = &'a Way>) -> String {
        let lines: BTreeSet<&String> =
            self.settled.iter().chain(ways.into_iter().flatten()).collect();
        let mut hash = Sha256::new();
        for line in lines {
            hash.update(line.as_bytes());
        }
        let hex: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        format!("sha256:{hex}")
    }

    /// The fingerprint of the intent as it is now, which is the first form
    /// that [`Asked::includes`] tries.
    fn now(&self) -> String {
        self.fingerprint(self.merged.iter().filter_map(|ways| ways.first()))
    }

    /// True when the fingerprint is of the intent as it is now, or as it was
    /// on earlier wordings of its claims.
    ///
    /// Before the merges a link stood for one or more of the claims that are
    /// now one, so every choice of at least one claim for each link is a form
    /// the intent may have had. The forms with the fewest claims are tried
    /// first, since an intent seldom rests on two wordings of one claim.
    fn includes(&self, fingerprint: &str) -> bool {
        let most: usize = self.merged.iter().map(|ways| ways.len() - 1).sum();
        let mut left = FORMS_TRIED;
        (0..=most).any(|extra| {
            any_form(&self.merged, extra, &mut vec![], &mut left, &|form| {
                self.fingerprint(form.iter().copied()) == fingerprint
            })
        })
    }
}

/// True when a form with exactly `extra` claims more than there are links
/// passes the test. Each form tried takes one from `left`, and none is tried
/// when nothing is left.
fn any_form<'a>(
    links: &'a [Vec<Way>],
    extra: usize,
    form: &mut Vec<&'a Way>,
    left: &mut usize,
    test: &impl Fn(&[&'a Way]) -> bool,
) -> bool {
    let Some((ways, rest)) = links.split_first() else {
        if extra > 0 || *left == 0 {
            return false;
        }
        *left -= 1;
        return test(form);
    };
    any_choice(ways, rest, false, extra, form, left, test)
}

/// The part of [`any_form`] that chooses among the ways of one link. `chosen`
/// is true when the link has a claim already.
fn any_choice<'a>(
    ways: &'a [Way],
    rest: &'a [Vec<Way>],
    chosen: bool,
    extra: usize,
    form: &mut Vec<&'a Way>,
    left: &mut usize,
    test: &impl Fn(&[&'a Way]) -> bool,
) -> bool {
    if *left == 0 {
        return false;
    }
    let Some((way, others)) = ways.split_first() else {
        return chosen && any_form(rest, extra, form, left, test);
    };
    if !chosen || extra > 0 {
        form.push(way);
        let found = any_choice(others, rest, true, extra - usize::from(chosen), form, left, test);
        form.pop();
        if found {
            return true;
        }
    }
    any_choice(others, rest, chosen, extra, form, left, test)
}

fn line(subject: &NamedNode, predicate: &NamedNode, object: &Term) -> String {
    format!("{subject} {predicate} {object}\n")
}

/// Whether a property of an intent says what the intent asks, and if it does,
/// which properties of the part it leads to say so too. `None` when the
/// property is not covered by the fingerprint.
///
/// This lists what counts and not what is left out, so a property added to
/// the model later does not count until it is named here.
fn covered(predicate: &NamedNode) -> Option<Vec<&'static NamedNode>> {
    if [&T.strategy, &T.scope_project, &T.scope_path].contains(&predicate) {
        Some(vec![])
    } else if *predicate == T.pursues {
        Some(vec![&T.description])
    } else if [&T.rests_on, &T.accepts].contains(&predicate) {
        // The kind and the text. What supports or contests a claim, and what
        // it is a case of, is knowledge about it.
        Some(vec![&T.rdf_type, &T.statement])
    } else if *predicate == T.requires_evidence {
        Some(vec![
            &T.evidence_type,
            &T.evidence_description,
            &T.evidence_required,
            &T.evidence_language,
            &T.evidence_run,
            // The rules of a linter are what the intent asks for, by name.
            &T.evidence_tool,
            &T.evidence_rule,
        ])
    } else {
        None
    }
}

impl DomainModel {
    /// The fingerprint of what an intent asks of the open codebase: a hash
    /// over the statements of the intent's own record and of what the
    /// codebase states for it. It is taken from the read model, so it does
    /// not depend on how a file is laid out, and it is the same after every
    /// reload of the same data. `None` when the resource is not an intent.
    ///
    /// It covers the six fields of an intent that say what to do, and where
    /// they apply: its capability, its threats and expectations, its
    /// strategy, its evidence requirements, its tradeoffs, and the project
    /// and paths of its scope. They count on the shared intent and on the
    /// codebase's own intent. Nothing else does, so a new title, status or
    /// parent, and the codebase's decision, do not change what it asks.
    /// `covered` names each property.
    ///
    /// ```
    /// use alloy_graph::{
    ///     DomainModel, Draft, Error, Statement,
    ///     model::{Literal, Term},
    ///     vocab::{self, Kind},
    /// };
    ///
    /// let intent = vocab::instance(Kind::Intent, &["team/small-modules"]);
    /// let fingerprint = |title: &str, strategy: &str| -> Result<Option<String>, Error> {
    ///     let mut draft = Draft::default();
    ///     for (property, value) in [
    ///         (vocab::rdf("type"), Term::from(vocab::i("Intent"))),
    ///         (vocab::dcterms("title"), Literal::from(title).into()),
    ///         (vocab::i("strategy"), Literal::from(strategy).into()),
    ///     ] {
    ///         draft.stage_add(Statement::new(intent.clone(), property, value)?);
    ///     }
    ///     Ok(DomainModel::default().with_draft(&draft).intent_fingerprint(&intent))
    /// };
    ///
    /// let checked = fingerprint("Keep modules small", "Split a module with two reasons to change.")?;
    /// // With another title it asks the same, so a check of it still counts.
    /// let renamed = fingerprint("Small modules", "Split a module with two reasons to change.")?;
    /// assert_eq!(renamed, checked);
    /// // With another strategy it asks something else.
    /// let reworded = fingerprint("Keep modules small", "Split a module of 500 lines.")?;
    /// assert_ne!(reworded, checked);
    /// # Ok::<(), Error>(())
    /// ```
    pub fn intent_fingerprint(&self, intent: &NamedNode) -> Option<String> {
        self.asked(intent).map(|asked| asked.now())
    }

    /// True when what an observation was made of is what its intent asks now:
    /// the same statements, or the same but for claims since merged into
    /// others of their kind. An observation with no fingerprint makes no
    /// claim, so nothing says it was made of anything else.
    pub(super) fn made_of_what_is_asked(&self, observation: &NamedNode) -> bool {
        words(self, observation, &T.intent_fingerprint)
            .is_none_or(|then| self.still_asks(observation, &then) != Some(false))
    }

    /// True when an observation was made of what the fingerprint `asked` is
    /// of. Two fingerprints are of the same thing when they are equal, and
    /// when both are of the intent as it is now but for merged claims.
    pub(super) fn made_of(&self, observation: &NamedNode, asked: Option<&str>) -> bool {
        let then = words(self, observation, &T.intent_fingerprint);
        let Some((then, asked)) = then.as_deref().zip(asked) else {
            return true;
        };
        then == asked
            || [then, asked]
                .iter()
                .all(|fingerprint| self.still_asks(observation, fingerprint) == Some(true))
    }

    /// Whether the intent of an observation asks now what the fingerprint is
    /// of. `None` when the observation is not of an intent.
    fn still_asks(&self, observation: &NamedNode, fingerprint: &str) -> Option<bool> {
        let intent = self.nodes(observation, &T.of).next()?;
        Some(self.asked(intent)?.includes(fingerprint))
    }

    fn asked(&self, intent: &NamedNode) -> Option<Asked> {
        let subject = self.standing_subject(intent);
        if !self.is_intent(&subject) {
            return None;
        }
        let local = self.local_intent(&subject).filter(|local| *local != subject);
        let mut asked = Asked {
            settled: BTreeSet::new(),
            merged: vec![],
        };
        for iri in [Some(&subject), local.as_ref()].into_iter().flatten() {
            for Fact {
                predicate, object, ..
            } in self.facts(iri)
            {
                let Some(says) = covered(predicate) else {
                    continue;
                };
                let link = line(iri, predicate, object);
                let Term::NamedNode(part) = object else {
                    asked.settled.insert(link);
                    continue;
                };
                let mut now: Vec<String> = self
                    .facts(part)
                    .iter()
                    .filter(|fact| says.contains(&&fact.predicate))
                    .map(|fact| line(part, &fact.predicate, &fact.object))
                    .collect();
                now.push(link);
                // The old words of another intent were never this one's. A
                // claim that many intents use has the old words of them all.
                let mut earlier = self.earlier_wordings(part);
                earlier.retain(|(claim, _)| {
                    projection::owner_of(claim)
                        .is_none_or(|(key, _)| vocab::instance(Kind::Intent, &[&key]) == subject)
                });
                if earlier.is_empty() {
                    asked.settled.extend(now);
                    continue;
                }
                let kinds: Vec<&Term> =
                    self.objects(part, &T.rdf_type).map(|kind| &kind.object).collect();
                let mut ways = vec![now];
                for (claim, text) in earlier {
                    let mut way = vec![
                        line(iri, predicate, &claim.clone().into()),
                        line(claim, &T.statement, text),
                    ];
                    way.extend(kinds.iter().map(|kind| line(claim, &T.rdf_type, kind)));
                    ways.push(way);
                }
                asked.merged.push(ways);
            }
        }
        Some(asked)
    }

    /// The value of a property that has exactly one.
    fn only<'a>(&'a self, subject: &NamedNode, predicate: &'a NamedNode) -> Option<&'a Term> {
        let mut found = self.objects(subject, predicate);
        found.next().filter(|_| found.next().is_none()).map(|fact| &fact.object)
    }

    /// The claims merged into a claim that say the same thing as it does now,
    /// each with the text it had.
    ///
    /// A merge into a claim of the same kind records the text each had. The
    /// merged claim counts while the text it was said to match is still the
    /// text of this claim, or is the text of another merged claim that
    /// counts: that is how one merge leads on to the next. It does not count
    /// when it has a text of its own, which is so when its atlas record was
    /// changed after the merge.
    fn earlier_wordings(&self, claim: &NamedNode) -> Vec<(&NamedNode, &Term)> {
        let Some(text) = self.only(claim, &T.statement) else {
            return vec![];
        };
        let mut open: Vec<(&NamedNode, &Term, &Term)> = self
            .nodes(claim, &T.replaces)
            .filter(|merged| self.objects(merged, &T.statement).next().is_none())
            .filter_map(|merged| {
                Some((
                    merged,
                    self.only(merged, &T.wording_at_merge)?,
                    self.only(merged, &T.reworded_as)?,
                ))
            })
            .collect();
        let mut same = vec![];
        let mut texts = vec![text];
        while let Some(text) = texts.pop() {
            open.retain(|(merged, wording, reworded_as)| {
                let says_it = *reworded_as == text;
                if says_it {
                    same.push((*merged, *wording));
                    texts.push(*wording);
                }
                !says_it
            });
        }
        same
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(links: &[usize]) -> Asked {
        Asked {
            settled: BTreeSet::from(["settled\n".into()]),
            merged: links
                .iter()
                .enumerate()
                .map(|(link, ways)| (0..*ways).map(|way| vec![format!("{link}.{way}\n")]).collect())
                .collect(),
        }
    }

    fn form(asked: &Asked, chosen: &[(usize, usize)]) -> String {
        asked.fingerprint(chosen.iter().map(|(link, way)| &asked.merged[*link][*way]))
    }

    #[test]
    fn every_choice_of_at_least_one_claim_for_each_link_is_an_earlier_form() {
        let asked = asked(&[2, 3]);
        for first in [vec![0], vec![1], vec![0, 1]] {
            for second in [
                vec![0],
                vec![1],
                vec![2],
                vec![0, 2],
                vec![1, 2],
                vec![0, 1, 2],
            ] {
                let chosen: Vec<(usize, usize)> = (first.iter().map(|way| (0, *way)))
                    .chain(second.iter().map(|way| (1, *way)))
                    .collect();
                assert!(asked.includes(&form(&asked, &chosen)), "{chosen:?}");
            }
        }
        assert!(!asked.includes(&form(&asked, &[(0, 0)])), "the second link is missing");
    }

    #[test]
    fn the_search_ends_at_the_limit_and_tries_the_forms_with_the_fewest_claims_first() {
        let one_link = asked(&[FORMS_TRIED + 1]);
        assert!(one_link.includes(&form(&one_link, &[(0, FORMS_TRIED - 1)])));
        assert!(!one_link.includes(&form(&one_link, &[(0, FORMS_TRIED)])));
        // More forms than could ever be tried. One wording for each link is
        // still found.
        let many = asked(&[9, 10, 11]);
        assert!(many.includes(&form(&many, &[(0, 8), (1, 9), (2, 10)])));
        assert!(!many.includes("sha256:of something else"));
    }
}
