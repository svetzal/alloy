//! The claims of a catalogue that have a file of their own.
//!
//! An intent states a threat, an expectation and a tradeoff in its own record.
//! A claim that more than one intent gives, or a broad threat that others are
//! cases of, has a file under `claims/`, and the records name it. The file is
//! the one place that says what such a claim is a case of.
//!
//! `reworded` keeps the words an intent had for the claim before it used this
//! one. It says what a merge of two claims says, so a check of the intent on
//! those words is still a check of what it asks.
use crate::{
    catalogue::{Fault, MISSING},
    domain::ClaimKind,
    projection::{self, CatalogueFile, Emitter, Projected, ProjectedRecord},
    vocab,
};
use oxigraph::model::Literal;
use serde::Deserialize;

/// A claim file as it is written. Any field may be left out here.
/// [`crate::catalogue`] says what a sound one needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct ClaimFile {
    /// The name of the field that gives a claim of this kind in a record.
    pub(crate) kind: Option<String>,
    pub(crate) text: Option<String>,
    /// The keys of the broader threats.
    #[serde(default)]
    pub(crate) case_of: Vec<String>,
    #[serde(default)]
    pub(crate) reworded: Vec<Reworded>,
}

/// An intent that uses the claim in place of words of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub(crate) struct Reworded {
    /// The key of the intent.
    pub(crate) intent: Option<String>,
    /// The words it had.
    pub(crate) was: Option<String>,
    /// The words of the claim at that moment.
    #[serde(rename = "as")]
    pub(crate) now: Option<String>,
}

/// The field of a claim file with its broader threats.
pub(crate) const CASE_OF: &str = "case_of";

/// The kind of claim that a claim file gives with this word.
pub(crate) fn kind_of_word(word: &str) -> Option<ClaimKind> {
    ClaimKind::ALL.into_iter().find(|kind| projection::slot(*kind) == word)
}

/// The words for the kinds, as the end of a sentence.
fn kinds() -> String {
    ClaimKind::ALL.map(projection::slot).join(", ")
}

/// Project the text of one claim file. Fails with the reason when it is not a
/// readable one.
pub(crate) fn project_claim(key: &str, text: &str) -> Result<ProjectedRecord, String> {
    let file: ClaimFile = toml::from_str(text).map_err(|e| e.to_string())?;
    project(key, &file).or_refused(&CatalogueFile::Claim(key.into()).path())
}

/// Project a claim file that was read. It goes on after a fault, to find them
/// all. Without a kind it states no claim, so it cannot be used.
pub(crate) fn project(key: &str, file: &ClaimFile) -> Projected {
    let (mut refused, mut skipped) = (vec![], vec![]);
    let claim = vocab::shared_claim(key).unwrap_or_else(|_| {
        refused.push(Fault::of_file(
            format!("'{key}' cannot be the key of a claim."),
            "Put it in a folder under claims, and use letters, digits, '_' and '-' only in the names.",
        ));
        vocab::instance(vocab::Kind::Claim, &["refused"])
    });
    let word = file.kind.as_deref().map(str::trim).unwrap_or_default();
    let kind = kind_of_word(word);
    if kind.is_none() {
        let what = if word.is_empty() {
            MISSING.into()
        } else {
            format!("'{word}' is not a kind of claim.")
        };
        refused.push(Fault::in_field("kind", what, format!("Use one of these: {}.", kinds())));
    }

    let graph = vocab::claim_graph(key);
    let mut out = Emitter::new(graph.clone());
    if let Some(kind) = kind {
        out.add(&claim, vocab::rdf("type"), kind.class());
    }
    out.text(&claim, vocab::k("statement"), file.text.as_ref());
    let (broader, faults) = projection::shared_claims(CASE_OF, &file.case_of);
    skipped.extend(faults);
    if kind == Some(ClaimKind::Threat) {
        for threat in broader {
            out.add(&claim, vocab::k("caseOf"), threat);
        }
    } else if kind.is_some() && !file.case_of.is_empty() {
        skipped.push(Fault::in_field(
            CASE_OF,
            "Only a threat can be a case of a broader threat.",
            "Take it out.",
        ));
    }

    for (index, entry) in file.reworded.iter().enumerate() {
        let field = |name: &str| format!("reworded[{}].{name}", index + 1);
        for (name, text) in [
            ("intent", &entry.intent),
            ("was", &entry.was),
            ("as", &entry.now),
        ] {
            if text.as_ref().is_none_or(|text| text.trim().is_empty()) {
                skipped.push(Fault::in_field(
                    field(name),
                    MISSING,
                    format!("Add {name} = \"TEXT\" to the entry, or take the entry out."),
                ));
            }
        }
        let (Some(intent), Some(was), Some(now), Some(kind)) =
            (&entry.intent, &entry.was, &entry.now, kind)
        else {
            continue;
        };
        if projection::intent_iri(intent).is_err() {
            skipped.push(Fault::in_field(
                field("intent"),
                format!("'{intent}' is not the key of a record."),
                projection::TARGET,
            ));
            continue;
        }
        let own = projection::own_claim(intent, kind);
        out.add(&claim, vocab::dcterms("replaces"), own.clone());
        out.add(&own, vocab::k("wordingAtMerge"), Literal::new_simple_literal(was));
        out.add(&own, vocab::k("rewordedAs"), Literal::new_simple_literal(now));
    }

    out.provenance(&graph, CatalogueFile::Claim(key.into()).path());
    Projected {
        quads: out.quads,
        refused,
        skipped,
    }
}
