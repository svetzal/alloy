//! What a new intent of the catalogue needs, and what to propose for it.
//!
//! The name of an intent is the place of its file: the collection, the folder
//! of its ecosystem when it has one, and a name of its own. The names of its
//! parts follow from that, as they do for an intent that was read.
use super::{DomainModel, GENERAL, Status, T, folders_of_key};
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
///
/// ```
/// use alloy_graph::domain::new_intent::proposed_name;
///
/// assert_eq!(proposed_name("Don't panic in a library"), "dont-panic-in-a-library");
///
/// // Only plain letters and digits go in a name, so a person may have to give one.
/// assert_eq!(proposed_name("\u{e9}\u{e9}"), "");
/// ```
pub fn proposed_name(title: &str) -> String {
    let lower = title.replace(['\'', '\u{2019}'], "").to_lowercase();
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Why no intent can have a key that was refused: the part of it that is at fault,
/// and what to do.
fn fault_of(key: &str) -> String {
    if parted(key).0.is_empty() {
        return "A new intent has to be in a collection, so say which collection it is in.".into();
    }
    if let Some(other) = vocab::kept_for(key) {
        let (first, _) = key.split_once('/').unwrap_or((key, ""));
        return format!(
            "An intent cannot be in '{first}', because that first folder is kept for {other}. Choose another collection."
        );
    }
    fault_of_part(key, "intent")
}

/// Why nothing in the catalogue can have a key that was refused: the first part of
/// it that cannot be a name, and what to do. `thing` is what the key is for.
pub(super) fn fault_of_part(key: &str, thing: &str) -> String {
    const USE: &str = "Use letters, digits, '-' and '_'.";
    // The first part with which the key is no name any more. The rules for a name
    // are the same for each kind.
    let ends = key.match_indices('/').map(|(end, _)| end).chain([key.len()]);
    let up_to = ends
        .map(|end| &key[..end])
        .find(|start| vocab::mint(Kind::Intent, &[start]).is_err())
        .unwrap_or(key);
    let (before, part) = parted(up_to);
    let is_file = up_to.len() == key.len();
    if part.is_empty() {
        return if is_file {
            format!("The file of a new {thing} needs a name. {USE}")
        } else {
            format!("A folder in '{key}' has no name. {USE}")
        };
    }
    if before.is_empty() && vocab::mint(Kind::Intent, &["x", part]).is_ok() {
        return format!(
            "'{part}' cannot be the name of the first folder. Start it with a letter, a digit or '_'."
        );
    }
    let what = if is_file { "file" } else { "folder" };
    format!("'{part}' cannot be the name of a {what} in the catalogue. {USE}")
}

/// The folder of a key, which is empty when it names none, and the name in it.
pub(super) fn parted(key: &str) -> (&str, &str) {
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
    ///
    /// ```
    /// use alloy_graph::DomainModel;
    ///
    /// // No pack of this catalogue has records, so a new one goes under the root.
    /// let model = DomainModel::default();
    /// assert_eq!(model.record_path("team/rust/say-why"), "intents/team/rust/say-why.toml");
    /// ```
    ///
    /// With a pack for Rust that holds records, the same key gives
    /// `packs/rust/intents/team/rust/say-why.toml`.
    pub fn record_path(&self, key: &str) -> String {
        self.context.record_homes.file(key).path()
    }

    /// The collections of the catalogue: the folders right under an `intents/`
    /// that hold an intent.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// for key in ["team/say-why", "team/rust/say-why", "safety/fail-loudly"] {
    ///     let intent = vocab::instance(Kind::Intent, &[key]);
    ///     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // Each is there once, in order of name.
    /// assert_eq!(model.collections(), ["safety", "team"]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn collections(&self) -> Vec<String> {
        let found: BTreeSet<String> = self
            .shared_keys()
            .filter_map(|(_, key)| key.split_once('/').map(|(first, _)| first.to_owned()))
            .collect();
        found.into_iter().collect()
    }

    /// The key of an intent of this name, in the folder where the collection
    /// keeps the intents of the ecosystem.
    ///
    /// That is the folder with the name of the ecosystem, also when it is
    /// nested in another one or holds only nested ones. When there are several,
    /// it is the least nested, and of those the first in order of name. When
    /// there is none, it is a new folder right in the collection. A nested
    /// ecosystem can be named with those around it, as [`Self::ecosystems`] does.
    /// That tells it apart from another of the same name.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, domain::GENERAL, vocab::{self, Kind}};
    ///
    /// let there = vocab::instance(Kind::Intent, &["team/elixir/phoenix/use-streams"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(there, vocab::rdf("type"), vocab::i("Intent"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert_eq!(model.key_for("team", "elixir", "say-why"), "team/elixir/say-why");
    /// assert_eq!(model.key_for("team", "phoenix", "say-why"), "team/elixir/phoenix/say-why");
    /// assert_eq!(model.key_for("safety", "elixir/phoenix", "x"), "safety/elixir/phoenix/x");
    ///
    /// // The collection has nothing for Rust yet.
    /// assert_eq!(model.key_for("team", "rust", "say-why"), "team/rust/say-why");
    ///
    /// // A general intent is right in the folder of its collection.
    /// assert_eq!(model.key_for("team", GENERAL, "say-why"), "team/say-why");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn key_for(&self, collection: &str, ecosystem: &str, name: &str) -> String {
        if ecosystem == GENERAL || ecosystem.is_empty() {
            return format!("{collection}/{name}");
        }
        let wanted: Vec<&str> = ecosystem.split('/').collect();
        let folder = self
            .shared_keys()
            .filter(|(_, key)| key.split('/').next() == Some(collection))
            .filter_map(|(_, key)| {
                let folders = folders_of_key(&key);
                let depth = folders.windows(wanted.len()).position(|part| part == wanted)?;
                Some((depth, folders[..depth + wanted.len()].join("/")))
            })
            .min()
            .map_or_else(|| ecosystem.to_owned(), |(_, folder)| folder);
        format!("{collection}/{folder}/{name}")
    }

    /// An id for a new intent, made as most of its neighbours make theirs:
    /// those in its folder, or in its collection, or anywhere.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let neighbour = vocab::instance(Kind::Intent, &["team/rust/say-why"]);
    /// let id = Literal::from("team.intent.say-why");
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(neighbour.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// draft.stage_add(Statement::new(neighbour, vocab::dcterms("identifier"), id)?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// // What the neighbour has before its name goes before the new name.
    /// assert_eq!(model.proposed_id("team/rust/fail-loudly"), "team.intent.fail-loudly");
    ///
    /// // With no neighbours, the id is the name.
    /// assert_eq!(DomainModel::default().proposed_id("team/rust/fail-loudly"), "fail-loudly");
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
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
    /// have the key, and says which part of it is at fault.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    ///
    /// let mut draft = Draft::default();
    /// let there = vocab::instance(Kind::Intent, &["team/say-why"]);
    /// draft.stage_add(Statement::new(there, vocab::rdf("type"), vocab::i("Intent"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let intent = model.check_new_key("team/fail-loudly")?;
    /// assert_eq!(intent, vocab::instance(Kind::Intent, &["team/fail-loudly"]));
    ///
    /// let taken = model.check_new_key("team/say-why").unwrap_err();
    /// assert_eq!(
    ///     taken.to_string(),
    ///     "The catalogue has intents/team/say-why.toml already. Choose another name for the file."
    /// );
    ///
    /// // An intent has to be in a collection, and some first folders are kept for other things.
    /// assert!(model.check_new_key("fail-loudly").is_err());
    /// assert!(model.check_new_key("claims/fail-loudly").is_err());
    /// assert!(model.check_new_key("local/fail-loudly").is_err());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn check_new_key(&self, key: &str) -> Result<NamedNode, Error> {
        let in_a_collection = !parted(key).0.is_empty();
        let Some(intent) = projection::intent_iri(key).ok().filter(|_| in_a_collection) else {
            return Err(Error::Command(fault_of(key)));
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
    use crate::{Draft, Statement, model::Literal};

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

    /// A catalogue with these intents, each a key and a title.
    fn catalogue(intents: &[(&str, &str)]) -> DomainModel {
        let mut draft = Draft::default();
        for (key, title) in intents {
            let intent = vocab::instance(Kind::Intent, &[key]);
            for statement in [
                Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent")),
                Statement::new(intent, vocab::dcterms("title"), Literal::from(*title)),
            ] {
                draft.stage_add(statement.expect("the names are valid IRIs"));
            }
        }
        DomainModel::default().with_draft(&draft)
    }

    #[test]
    fn a_new_intent_goes_in_the_folder_of_the_ecosystem_itself_whatever_the_titles() {
        for (nested, own) in [("A", "B"), ("B", "A")] {
            let model = catalogue(&[("team/elixir/phoenix/a", nested), ("team/elixir/b", own)]);
            for (ecosystem, key) in [
                ("elixir", "team/elixir/x"),
                ("phoenix", "team/elixir/phoenix/x"),
                ("rust", "team/rust/x"),
                (GENERAL, "team/x"),
                ("", "team/x"),
            ] {
                assert_eq!(model.key_for("team", ecosystem, "x"), key, "{ecosystem}");
            }
        }
    }

    #[test]
    fn a_folder_that_holds_only_a_nested_one_is_still_the_folder_of_its_ecosystem() {
        let model = catalogue(&[
            ("team/elixir/phoenix/live/a", "A"),
            ("team/beam/otp/elixir/b", "B"),
        ]);
        assert_eq!(model.key_for("team", "elixir", "x"), "team/elixir/x");
        assert_eq!(model.key_for("team", "phoenix", "x"), "team/elixir/phoenix/x");
    }

    #[test]
    fn of_two_folders_the_least_nested_wins_and_then_the_first_by_name() {
        for (one, other) in [("A", "B"), ("B", "A")] {
            let model = catalogue(&[
                ("team/python/web/a", one),
                ("team/elixir/web/a", other),
                ("team/elixir/phoenix/web/a", "C"),
                ("team/beam/gleam/lustre/a", one),
                ("team/javascript/lustre/a", other),
            ]);
            assert_eq!(model.key_for("team", "web", "x"), "team/elixir/web/x");
            assert_eq!(model.key_for("team", "lustre", "x"), "team/javascript/lustre/x");
        }
    }

    #[test]
    fn a_nested_ecosystem_named_with_those_around_it_is_the_same_in_every_collection() {
        let model = catalogue(&[
            ("team/elixir/phoenix/a", "A"),
            ("team/python/web/a", "B"),
            ("team/elixir/web/a", "C"),
            ("safety/say-why", "D"),
        ]);
        for (collection, ecosystem, key) in [
            ("team", "elixir/phoenix", "team/elixir/phoenix/x"),
            // The last part alone does not say which one.
            ("team", "python/web", "team/python/web/x"),
            ("team", "elixir/web", "team/elixir/web/x"),
            // This collection has nothing for it yet.
            ("safety", "elixir/phoenix", "safety/elixir/phoenix/x"),
        ] {
            assert_eq!(model.key_for(collection, ecosystem, "x"), key);
        }
    }

    #[test]
    fn each_nested_ecosystem_is_listed_right_under_the_one_that_holds_it() {
        let model = catalogue(&[
            ("team/elixir-tools/a", "A"),
            ("team/say-why", "B"),
            ("safety/elixir/phoenix/live/a", "C"),
            ("team/elixir/ash/a", "D"),
            ("team/rust/a", "E"),
        ]);
        assert_eq!(
            model.ecosystems(),
            [
                "general",
                // Nothing is in this one itself.
                "elixir",
                "elixir/ash",
                "elixir/phoenix",
                "elixir/phoenix/live",
                "elixir-tools",
                "rust"
            ]
        );
    }

    #[test]
    fn an_intent_is_in_its_ecosystem_and_in_those_around_it() {
        let model = catalogue(&[
            ("team/elixir/phoenix/a", "A"),
            ("team/elixir/b", "B"),
            ("team/elixir-tools/c", "C"),
            ("team/python/phoenix/d", "D"),
            ("team/e", "E"),
        ]);
        for (ecosystem, titles) in [
            ("elixir", &["A", "B"][..]),
            ("elixir/phoenix", &["A"]),
            ("elixir-tools", &["C"]),
            (GENERAL, &["E"]),
            ("phoenix", &[]),
        ] {
            let rows = model.intent_rows().iter().filter(|row| row.is_in(ecosystem));
            let mut found: Vec<&str> = rows.map(|row| row.title.as_str()).collect();
            found.sort_unstable();
            assert_eq!(found, titles, "{ecosystem}");
        }
    }

    #[test]
    fn the_folders_of_another_collection_do_not_count() {
        let model = catalogue(&[("team/elixir/phoenix/a", "A")]);
        assert_eq!(model.key_for("safety", "phoenix", "x"), "safety/phoenix/x");
    }
}
