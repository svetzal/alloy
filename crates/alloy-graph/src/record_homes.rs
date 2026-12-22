//! Which file holds the record of each intent, and where a new one goes.
//!
//! Records are under `intents/` at the root of the catalogue, and under the
//! `intents/` of a language pack. The key of an intent is the path under the
//! folder it is in, so a record that moves from one to the other is still the
//! record of the same intent. This is the one place that decides which of the
//! folders is the right one.
use crate::{catalogue::Fault, domain::folders_of_key, projection::CatalogueFile};
use std::collections::{BTreeMap, BTreeSet};

/// The file of every record, and the packs that hold records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordHomes {
    /// By the key of the intent.
    files: BTreeMap<String, CatalogueFile>,
    /// The packs with a folder of records, which can be empty.
    packs: BTreeSet<String>,
}

impl RecordHomes {
    /// The homes in a catalogue with these packs that hold records.
    pub(crate) fn new(packs: BTreeSet<String>) -> Self {
        Self {
            files: BTreeMap::new(),
            packs,
        }
    }

    /// Take in the file of a record. When another one has its key, that one
    /// stays, and this one must not be used. The fault says so.
    pub(crate) fn take(&mut self, file: &CatalogueFile) -> Result<(), Fault> {
        if let Some(first) = self.files.get(file.key()) {
            return Err(Fault::of_file(
                format!(
                    "{} is the record of the same intent, '{}'. That one is used, and this one is not.",
                    first.path(),
                    file.key()
                ),
                "Take one of the two out.",
            ));
        }
        self.files.insert(file.key().to_owned(), file.clone());
        Ok(())
    }

    /// The packs with a folder of records.
    pub(crate) fn packs(&self) -> impl Iterator<Item = &String> {
        self.packs.iter()
    }

    /// True when there is a record with this key.
    pub(crate) fn has(&self, key: &str) -> bool {
        self.files.contains_key(key)
    }

    /// Where the record with this key belongs: in the pack of the outermost
    /// ecosystem of its key that has a folder of records, or else under
    /// `intents/` at the root.
    fn proper(&self, key: &str) -> CatalogueFile {
        CatalogueFile::Intent {
            pack: folders_of_key(key)
                .into_iter()
                .find(|folder| self.packs.contains(*folder))
                .map(str::to_owned),
            key: key.to_owned(),
        }
    }

    /// The file of a record: the one it is in, or the one that a new record
    /// with this key goes in.
    pub(crate) fn file(&self, key: &str) -> CatalogueFile {
        self.files.get(key).cloned().unwrap_or_else(|| self.proper(key))
    }

    /// What is wrong with the place of a record.
    pub(crate) fn fault(&self, file: &CatalogueFile) -> Option<Fault> {
        let CatalogueFile::Intent { pack, key } = file else {
            return None;
        };
        let proper = self.proper(key);
        let what = match (pack, &proper) {
            (Some(pack), _) if !folders_of_key(key).contains(&pack.as_str()) => format!(
                "It is in the pack '{pack}', and '{key}' is not in a folder of that name, so it is not of that pack."
            ),
            (
                None,
                CatalogueFile::Intent {
                    pack: Some(pack), ..
                },
            ) => {
                format!("It is under intents, and the {pack} pack has a folder for its records.")
            }
            _ => return None,
        };
        Some(Fault::of_file(
            what,
            format!("Move it to {}. Its key stays the same.", proper.path()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn homes(packs: &[&str]) -> RecordHomes {
        RecordHomes::new(packs.iter().map(|pack| (*pack).to_owned()).collect())
    }

    fn record(pack: Option<&str>, key: &str) -> CatalogueFile {
        CatalogueFile::Intent {
            pack: pack.map(str::to_owned),
            key: key.into(),
        }
    }

    #[test]
    fn a_new_record_goes_in_the_pack_of_its_outermost_ecosystem_that_has_one() {
        for (packs, key, path) in [
            (&["rust"][..], "team/rust/a", "packs/rust/intents/team/rust/a.toml"),
            (&["rust"], "team/a", "intents/team/a.toml"),
            (&["rust"], "team/python/a", "intents/team/python/a.toml"),
            // The first folder is a collection, whatever its name.
            (&["rust"], "rust/a", "intents/rust/a.toml"),
            (&[], "team/rust/a", "intents/team/rust/a.toml"),
            (
                &["elixir"],
                "team/elixir/phoenix/a",
                "packs/elixir/intents/team/elixir/phoenix/a.toml",
            ),
            (
                &["elixir", "phoenix"],
                "team/elixir/phoenix/a",
                "packs/elixir/intents/team/elixir/phoenix/a.toml",
            ),
            (
                &["phoenix"],
                "team/elixir/phoenix/a",
                "packs/phoenix/intents/team/elixir/phoenix/a.toml",
            ),
        ] {
            assert_eq!(homes(packs).file(key).path(), path);
        }
    }

    #[test]
    fn a_record_stays_where_it_is_and_the_first_with_a_key_is_used() {
        let mut homes = homes(&["rust"]);
        let at_root = record(None, "team/rust/a");
        assert!(homes.take(&at_root).is_ok());
        assert_eq!(homes.file("team/rust/a"), at_root);
        let fault = homes.take(&record(Some("rust"), "team/rust/a")).unwrap_err();
        assert_eq!(
            fault.what,
            "intents/team/rust/a.toml is the record of the same intent, 'team/rust/a'. That one is used, and this one is not."
        );
        assert_eq!(homes.file("team/rust/a"), at_root);
    }

    #[test]
    fn a_record_in_the_wrong_folder_is_told_where_to_go() {
        let homes = homes(&["elixir", "rust"]);
        let fix = |pack, key| homes.fault(&record(pack, key)).map(|fault| fault.fix);
        for (pack, key, to) in [
            (None, "team/rust/a", "packs/rust/intents/team/rust/a.toml"),
            (None, "team/elixir/phoenix/a", "packs/elixir/intents/team/elixir/phoenix/a.toml"),
            (Some("rust"), "team/a", "intents/team/a.toml"),
            (Some("rust"), "team/go/a", "intents/team/go/a.toml"),
            (Some("rust"), "team/elixir/a", "packs/elixir/intents/team/elixir/a.toml"),
        ] {
            assert_eq!(
                fix(pack, key),
                Some(format!("Move it to {to}. Its key stays the same.")),
                "{key}"
            );
        }
        for (pack, key) in [
            (None, "team/a"),
            (None, "team/go/a"),
            (Some("rust"), "team/rust/a"),
            (Some("elixir"), "team/elixir/phoenix/a"),
            // A pack of its own is a place for it too.
            (Some("phoenix"), "team/elixir/phoenix/a"),
        ] {
            assert_eq!(fix(pack, key), None, "{key}");
        }
    }
}
