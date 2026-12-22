//! What a new intent of the catalogue needs, and what to propose for it.
//!
//! The name of an intent is the place of its file: the collection, the folder
//! of its ecosystem when it has one, and a name of its own. The names of its
//! parts follow from that, as they do for an intent that was read.
use super::{DomainModel, GENERAL, Status, T, ecosystem_of_key};
use crate::{
    error::Error,
    projection,
    vocab::{self, Kind},
};
use oxigraph::model::NamedNode;
use std::collections::{BTreeMap, BTreeSet};

/// A piece of evidence, as the person gave it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EvidenceInput {
    /// What sort of evidence, in the catalogue's own word, such as `review`.
    pub kind: String,
    /// What must be shown.
    pub description: String,
    /// Required or optional. `None` leaves it unsaid.
    pub required: Option<bool>,
}

/// Everything a sound record has.
#[derive(Debug, Clone, PartialEq)]
pub struct NewIntent {
    /// The path of its file under the `intents/` it is in, without `.toml`.
    pub key: String,
    /// Its id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// Its category.
    pub category: String,
    /// Where it is in its life.
    pub status: Status,
    /// Confidence from 0 to 1.
    pub confidence: Option<f64>,
    /// What it gives us.
    pub capability: String,
    /// What goes wrong otherwise.
    pub threat: String,
    /// What we expect to be true.
    pub expectation: String,
    /// What we do.
    pub strategy: String,
    /// What it costs.
    pub tradeoff: String,
    /// The first piece of evidence it asks for.
    pub evidence: EvidenceInput,
}

/// A name for a file from a title: its words in lower case, joined by `-`.
/// Empty when the title has no letter or digit that a name can have.
pub fn proposed_name(title: &str) -> String {
    let lower = title.replace(['\'', '\u{2019}'], "").to_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn parted(key: &str) -> (&str, &str) {
    key.rsplit_once('/').unwrap_or(("", key))
}

impl DomainModel {
    /// The keys of the shared intents.
    fn shared_keys(&self) -> impl Iterator<Item = (&NamedNode, String)> {
        self.intent_rows()
            .iter()
            .filter_map(|row| Some((&row.iri, vocab::key(&row.iri, Kind::Intent)?)))
    }

    /// The path in the catalogue of the record with this key: where it is, or
    /// where a new one goes. That is in a language pack when the ecosystem of
    /// the key has one with a folder of records.
    pub fn record_path(&self, key: &str) -> String {
        self.context.record_homes.file(key).path()
    }

    /// The collections of the catalogue: the folders right under an `intents/`
    /// that hold an intent.
    pub fn collections(&self) -> Vec<String> {
        let found: BTreeSet<String> = self
            .shared_keys()
            .filter_map(|(_, key)| key.split_once('/').map(|(first, _)| first.to_owned()))
            .collect();
        found.into_iter().collect()
    }

    /// The key of an intent of this name, in the folder where the collection
    /// keeps the intents of the ecosystem.
    pub fn key_for(&self, collection: &str, ecosystem: &str, name: &str) -> String {
        let folder = self
            .shared_keys()
            .map(|(_, key)| parted(&key).0.to_owned())
            .filter(|folder| folder.split('/').next() == Some(collection))
            .find(|folder| ecosystem_of_key(&format!("{folder}/{name}")) == ecosystem)
            .unwrap_or_else(|| {
                if ecosystem == GENERAL || ecosystem.is_empty() {
                    collection.to_owned()
                } else {
                    format!("{collection}/{ecosystem}")
                }
            });
        format!("{folder}/{name}")
    }

    /// An id for a new intent, made as most of its neighbours make theirs:
    /// those in its folder, or in its collection, or anywhere.
    pub fn proposed_id(&self, key: &str) -> String {
        let (folder, name) = parted(key);
        let starts: Vec<(String, String)> = self
            .shared_keys()
            .filter_map(|(intent, key)| {
                let (folder, name) = parted(&key);
                let (id, _) = self.literal(intent, &T.identifier)?;
                Some((folder.to_owned(), id.strip_suffix(name)?.to_owned()))
            })
            .collect();
        let collection = folder.split('/').next();
        let near: [&dyn Fn(&str) -> bool; 3] = [
            &|other| other == folder,
            &|other| other.split('/').next() == collection,
            &|_| true,
        ];
        let usual = near.iter().find_map(|is_near| {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for (_, start) in starts.iter().filter(|(folder, _)| is_near(folder)) {
                *counts.entry(start).or_default() += 1;
            }
            counts.into_iter().max_by_key(|(_, count)| *count).map(|(start, _)| start)
        });
        format!("{}{name}", usual.unwrap_or_default())
    }

    /// The name of a new intent with this key. It fails when no new intent can
    /// have the key.
    pub fn check_new_key(&self, key: &str) -> Result<NamedNode, Error> {
        let (folder, name) = parted(key);
        let intent = projection::intent_iri(key).ok().filter(|_| !folder.is_empty());
        let Some(intent) = intent else {
            return Err(Error::Command(format!(
                "'{name}' cannot be the name of a file in the catalogue. Use letters, digits, '-' and '_', and say which collection it is in."
            )));
        };
        if self.is_intent(&intent) {
            return Err(Error::Command(format!(
                "The catalogue has {} already. Choose another name for the file.",
                self.record_path(key)
            )));
        }
        Ok(intent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_words_of_the_title() {
        for (title, name) in [
            ("Keep the core pure", "keep-the-core-pure"),
            ("  Don't  panic: ever! ", "dont-panic-ever"),
            ("Use TLS 1.3", "use-tls-1-3"),
            ("\u{e9}\u{e9}", ""),
        ] {
            assert_eq!(proposed_name(title), name);
        }
    }
}
