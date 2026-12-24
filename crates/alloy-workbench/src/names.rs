//! Finding an intent by what a person typed.
use alloy_graph::{
    DomainModel,
    model::NamedNode,
    vocab::{self, Kind},
};
use std::collections::BTreeMap;

/// How alike a name must be to be suggested, from 0 to 1.
const ALIKE: f64 = 0.8;
const SUGGESTED: usize = 3;

/// The key of an intent, such as `craftsperson/rust/prefer-fakes`.
///
/// Show this to a person, who can type it back for [`Names::find`]. A name that is
/// not that of an intent is given in full.
///
/// ```
/// use alloy_graph::{model::NamedNode, vocab::{self, Kind}};
/// use alloy_workbench::key;
///
/// let intent = vocab::instance(Kind::Intent, &["craftsperson/rust/prefer-fakes"]);
/// assert_eq!(key(&intent), "craftsperson/rust/prefer-fakes");
///
/// let other = NamedNode::new("https://example.com/other")?;
/// assert_eq!(key(&other), "https://example.com/other");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn key(intent: &NamedNode) -> String {
    vocab::key(intent, Kind::Intent).unwrap_or_else(|| intent.as_str().to_owned())
}

/// Why a name does not lead to one intent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NameError {
    /// No intent has this name.
    #[error("no intent is called '{typed}'.{}", suggestion(.alike))]
    Unknown {
        /// What the person typed.
        typed: String,
        /// The keys that are most like it, the nearest first. Often there are none.
        alike: Vec<String>,
    },
    /// The name is the end of several keys.
    #[error("'{typed}' is the end of more than one intent. Name one in full:{}", list(.keys))]
    Ambiguous {
        /// What the person typed.
        typed: String,
        /// The keys to choose from.
        keys: Vec<String>,
    },
}

/// Every intent of the catalogue and of the codebase's records, by key.
#[derive(Debug)]
pub struct Names(BTreeMap<String, NamedNode>);

impl Names {
    /// The intents a model knows.
    ///
    /// A front end gives the model of its [`Session`](crate::Session). This one is made
    /// in memory, with one intent.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// use alloy_workbench::Names;
    ///
    /// let intent = vocab::instance(Kind::Intent, &["craftsperson/rust/prefer-fakes"]);
    /// let mut draft = Draft::default();
    /// draft.stage_add(Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?);
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// assert_eq!(Names::of(&model).find("prefer-fakes")?, intent);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn of(model: &DomainModel) -> Self {
        let shared = model.intent_rows().iter().map(|row| &row.iri);
        let here = model
            .codebase()
            .into_iter()
            .flat_map(|codebase| codebase.standings.iter().map(|standing| &standing.intent));
        Self(shared.chain(here).map(|intent| (key(intent), intent.clone())).collect())
    }

    /// The intent with this key, or the only one whose key ends with these parts.
    ///
    /// ```
    /// # use alloy_workbench::{Names, key};
    /// # use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// # let mut draft = Draft::default();
    /// # for key in ["team/go/name-tests", "team/rust/name-tests", "team/rust/prefer-fakes"] {
    /// #     let intent = vocab::instance(Kind::Intent, &[key]);
    /// #     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// # }
    /// # let model = DomainModel::default().with_draft(&draft);
    /// // The model has team/go/name-tests, team/rust/name-tests and team/rust/prefer-fakes.
    /// let names = Names::of(&model);
    ///
    /// // The end of a key is enough when no other key ends that way.
    /// assert_eq!(key(&names.find("prefer-fakes")?), "team/rust/prefer-fakes");
    /// assert_eq!(key(&names.find("rust/name-tests")?), "team/rust/name-tests");
    ///
    /// // Otherwise the error lists the keys to choose from.
    /// let error = names.find("name-tests").unwrap_err().to_string();
    /// assert!(error.contains("team/go/name-tests") && error.contains("team/rust/name-tests"));
    ///
    /// // The end is whole parts of the key. For anything else, the error suggests names.
    /// let error = names.find("prefer-fake").unwrap_err().to_string();
    /// assert!(error.contains("Did you mean:\n  team/rust/prefer-fakes"));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn find(&self, typed: &str) -> Result<NamedNode, NameError> {
        let typed = typed.trim().trim_matches('/');
        if let Some(intent) = self.0.get(typed) {
            return Ok(intent.clone());
        }
        let ending = format!("/{typed}");
        let matching: Vec<(&String, &NamedNode)> =
            self.0.iter().filter(|(key, _)| key.ends_with(&ending)).collect();
        match matching.as_slice() {
            [(_, intent)] => Ok((*intent).clone()),
            [] => Err(NameError::Unknown {
                typed: typed.to_owned(),
                alike: self.alike(typed),
            }),
            several => Err(NameError::Ambiguous {
                typed: typed.to_owned(),
                keys: several.iter().map(|(key, _)| (*key).clone()).collect(),
            }),
        }
    }

    /// The intents for several names, each once, in the order given.
    ///
    /// ```
    /// # use alloy_workbench::{Names, key};
    /// # use alloy_graph::{DomainModel, Draft, Statement, vocab::{self, Kind}};
    /// # let mut draft = Draft::default();
    /// # for key in ["team/rust/name-tests", "team/rust/prefer-fakes"] {
    /// #     let intent = vocab::instance(Kind::Intent, &[key]);
    /// #     draft.stage_add(Statement::new(intent, vocab::rdf("type"), vocab::i("Intent"))?);
    /// # }
    /// # let model = DomainModel::default().with_draft(&draft);
    /// // The model has team/rust/name-tests and team/rust/prefer-fakes.
    /// let names = Names::of(&model);
    ///
    /// // The first and the last name are for the same intent.
    /// let typed = ["prefer-fakes", "name-tests", "team/rust/prefer-fakes"].map(String::from);
    /// let keys: Vec<String> = names.find_all(&typed)?.iter().map(key).collect();
    /// assert_eq!(keys, ["team/rust/prefer-fakes", "team/rust/name-tests"]);
    ///
    /// // One name that cannot be found fails them all.
    /// assert!(names.find_all(&["name-tests".into(), "unheard-of".into()]).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn find_all(&self, typed: &[String]) -> Result<Vec<NamedNode>, NameError> {
        let mut found = vec![];
        for name in typed {
            let intent = self.find(name)?;
            if !found.contains(&intent) {
                found.push(intent);
            }
        }
        Ok(found)
    }

    /// The keys that are most like what was typed, the nearest first.
    fn alike(&self, typed: &str) -> Vec<String> {
        let last = |key: &str| key.rsplit('/').next().unwrap_or(key).to_owned();
        let mut near: Vec<(f64, &str)> = self
            .0
            .keys()
            .map(|key| {
                let alike = strsim::jaro_winkler(key, typed)
                    .max(strsim::jaro_winkler(&last(key), &last(typed)));
                (alike, key.as_str())
            })
            .filter(|(alike, _)| *alike >= ALIKE)
            .collect();
        near.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
        near.truncate(SUGGESTED);
        near.into_iter().map(|(_, key)| key.to_owned()).collect()
    }
}

fn suggestion(alike: &[String]) -> String {
    if alike.is_empty() {
        return " To see the intents with a record here, run: assay status".into();
    }
    format!(" Did you mean:{}", list(alike))
}

fn list(keys: &[String]) -> String {
    keys.iter().map(|key| format!("\n  {key}")).collect()
}
