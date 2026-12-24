//! Which file each edit of a draft belongs in.
use super::GraphStore;
use crate::{
    catalogue_files::{self, Changes},
    domain::T,
    edit::Draft,
    error::Error,
    projection::CatalogueFile,
    statement::Statement,
    vocab::{self, Kind},
};
use oxigraph::model::{GraphName, NamedNode, NamedOrBlankNode, Term};
use std::collections::{HashMap, HashSet};

/// The edits of a draft, by what holds what they are about.
#[derive(Default)]
pub(super) struct Homes {
    pub(super) catalogue: Changes,
    pub(super) codebase_adds: Vec<Statement>,
    pub(super) codebase_removes: Vec<Statement>,
}

/// What holds the thing that a new statement is about.
enum Home {
    Codebase,
    /// A record or a claim file of the catalogue.
    File(CatalogueFile),
    /// The categories, which a record only names.
    Concepts,
}

/// What a draft and the files that were read say about where things belong.
struct Places<'a> {
    store: &'a GraphStore,
    draft: &'a Draft,
    /// The file that each graph of the catalogue comes from.
    files: HashMap<NamedNode, CatalogueFile>,
    /// The subjects that can only be the codebase's.
    of_codebase: HashSet<NamedNode>,
    /// The keys of the intents that the draft starts.
    new_keys: HashMap<NamedNode, String>,
    /// The parts that the draft gives to intents, with those intents.
    parts: HashMap<NamedNode, HashSet<NamedNode>>,
    /// The claim that takes the place of each old one.
    replacements: HashMap<NamedNode, NamedNode>,
}

impl Places<'_> {
    /// Where a new statement goes. `None` when nothing has a place for it.
    fn home_of(&self, statement: &Statement) -> Option<Home> {
        let subject = &statement.subject;
        if self.of_codebase.contains(subject) {
            return Some(Home::Codebase);
        }
        let file = self
            .claim_file(statement)
            .or_else(|| self.record(subject))
            .or_else(|| self.record_of_whole(subject));
        if let Some(file) = file {
            Some(Home::File(file))
        } else if self.store.record_graph_of(subject).is_some() {
            Some(Home::Codebase)
        } else if matches!(vocab::split(subject), Some((Kind::Concept, _))) {
            Some(Home::Concepts)
        } else {
            None
        }
    }

    /// The claim file that a statement belongs in: that of the claim it is
    /// about, or the one that keeps the words it is about.
    fn claim_file(&self, statement: &Statement) -> Option<CatalogueFile> {
        let kept = [&T.wording_at_merge, &T.reworded_as].contains(&&statement.predicate);
        let claim = if kept {
            self.replacements
                .get(&statement.subject)
                .cloned()
                .or_else(|| self.still_replaces(&statement.subject))?
        } else {
            statement.subject.clone()
        };
        vocab::shared_claim_key(&claim).map(CatalogueFile::Claim)
    }

    /// The claim that takes the place of an old one in the files, unless the
    /// draft takes that link out. An intent that leaves a claim and takes it
    /// again in one save has new old words, and the draft says nothing of the
    /// link, which is the same as before.
    fn still_replaces(&self, old: &NamedNode) -> Option<NamedNode> {
        self.store
            .store
            .quads_for_pattern(None, Some((&T.replaces).into()), Some(old.into()), None)
            .filter_map(Result::ok)
            .filter_map(|quad| match quad.subject {
                NamedOrBlankNode::NamedNode(claim) => Some(claim),
                NamedOrBlankNode::BlankNode(_) => None,
            })
            .find(|claim| {
                !self.draft.removes().iter().any(|gone| {
                    gone.subject == *claim
                        && gone.predicate == T.replaces
                        && gone.object == Term::from(old.clone())
                })
            })
    }

    /// The record that says something about a subject, or that the draft
    /// starts for it.
    fn record(&self, subject: &NamedNode) -> Option<CatalogueFile> {
        self.store
            .store
            .quads_for_pattern(Some(subject.into()), None, None, None)
            .filter_map(Result::ok)
            .find_map(|quad| match &quad.graph_name {
                // A claim file keeps the old words of the claim of an
                // intent, and is not the home of that claim.
                GraphName::NamedNode(graph) => self
                    .files
                    .get(graph)
                    .filter(|file| matches!(file, CatalogueFile::Intent { .. }))
                    .cloned(),
                _ => None,
            })
            .or_else(|| self.new_keys.get(subject).map(|key| self.store.record_homes.file(key)))
    }

    /// The record of the intent that a new part is given to.
    fn record_of_whole(&self, part: &NamedNode) -> Option<CatalogueFile> {
        self.parts
            .get(part)
            .into_iter()
            .flatten()
            .find_map(|intent| self.record(intent))
    }
}

impl GraphStore {
    /// Sort the edits of a draft by what holds the thing each is about.
    pub(super) fn homes(&self, draft: &Draft) -> Result<Homes, Error> {
        catalogue_files::refuse_packs(draft)?;
        let places = Places {
            store: self,
            draft,
            files: self.files_by_graph(),
            of_codebase: subjects_of_codebase(draft),
            new_keys: catalogue_files::new_keys(draft),
            parts: catalogue_files::new_parts(draft),
            replacements: catalogue_files::replacements(draft),
        };
        let mut homes = Homes::default();
        self.sort_removes(draft, &places.files, &mut homes)?;
        for statement in draft.adds() {
            let to = match places.home_of(statement) {
                Some(Home::Codebase) => &mut homes.codebase_adds,
                Some(Home::File(file)) => &mut homes.catalogue.files.entry(file).or_default().adds,
                Some(Home::Concepts) => &mut homes.catalogue.concepts,
                None => return Err(catalogue_files::homeless(statement)),
            };
            to.push(statement.clone());
        }
        self.move_old_words(draft, &places.replacements, &mut homes.catalogue)?;
        Ok(homes)
    }

    /// Take each statement that goes out of every place that makes it.
    fn sort_removes(
        &self,
        draft: &Draft,
        files: &HashMap<NamedNode, CatalogueFile>,
        homes: &mut Homes,
    ) -> Result<(), Error> {
        let ours: HashSet<&NamedNode> = self.repository_graphs().into_iter().collect();
        for statement in draft.removes() {
            let held = self.store.quads_for_pattern(
                Some((&statement.subject).into()),
                Some((&statement.predicate).into()),
                Some((&statement.object).into()),
                None,
            );
            let mut in_codebase = false;
            for quad in held {
                let GraphName::NamedNode(graph) = quad.map_err(Error::store)?.graph_name else {
                    continue;
                };
                if let Some(file) = files.get(&graph) {
                    let change = homes.catalogue.files.entry(file.clone()).or_default();
                    change.removes.push(statement.clone());
                } else if ours.contains(&graph) {
                    in_codebase = true;
                } else {
                    return Err(catalogue_files::homeless(statement));
                }
            }
            if in_codebase {
                homes.codebase_removes.push(statement.clone());
            }
        }
        Ok(())
    }

    /// An intent that goes from one claim file to another takes its old words
    /// along. Where they are the same in both, the draft does not say so.
    fn move_old_words(
        &self,
        draft: &Draft,
        replacements: &HashMap<NamedNode, NamedNode>,
        catalogue: &mut Changes,
    ) -> Result<(), Error> {
        let left = draft.removes().iter().filter(|s| s.predicate == T.replaces);
        for statement in left {
            let Term::NamedNode(own) = &statement.object else {
                continue;
            };
            let [Some(old), Some(new)] = [Some(&statement.subject), replacements.get(own)]
                .map(|claim| vocab::shared_claim_key(claim?).map(CatalogueFile::Claim))
            else {
                continue;
            };
            for property in [&T.wording_at_merge, &T.reworded_as] {
                for quad in self.store.quads_for_pattern(
                    Some(own.into()),
                    Some(property.into()),
                    None,
                    Some(old.graph().as_ref().into()),
                ) {
                    let object = quad.map_err(Error::store)?.object;
                    let kept = Statement::new(own.clone(), property.clone(), object)?;
                    if !draft.removes().contains(&kept) {
                        let files = &mut catalogue.files;
                        files.entry(old.clone()).or_default().removes.push(kept.clone());
                        files.entry(new.clone()).or_default().adds.push(kept);
                    }
                }
            }
        }
        Ok(())
    }

    /// The file that each graph of the catalogue comes from.
    fn files_by_graph(&self) -> HashMap<NamedNode, CatalogueFile> {
        self.texts.keys().map(|file| (file.graph(), file.clone())).collect()
    }

    /// The record file graph that already holds statements about a subject.
    pub(super) fn record_graph_of(&self, subject: &NamedNode) -> Option<NamedNode> {
        self.repository_graphs()
            .into_iter()
            .find(|graph| {
                self.store
                    .quads_for_pattern(Some(subject.into()), None, None, Some((*graph).into()))
                    .next()
                    .is_some()
            })
            .cloned()
    }
}

/// The subjects in a draft that can only be the open codebase's: every
/// codebase, observation, measure and finding, everything minted as local
/// to a codebase, and an agent that one of those names.
fn subjects_of_codebase(draft: &Draft) -> HashSet<NamedNode> {
    let mut ours: HashSet<NamedNode> = draft
        .adds()
        .iter()
        .map(|statement| &statement.subject)
        .filter(|subject| {
            vocab::is_local(subject)
                || vocab::split(subject).is_some_and(|(kind, _)| {
                    matches!(
                        kind,
                        Kind::Codebase | Kind::Observation | Kind::Measure | Kind::Finding
                    )
                })
        })
        .cloned()
        .collect();
    let agents: Vec<NamedNode> = draft
        .adds()
        .iter()
        .filter(|statement| ours.contains(&statement.subject))
        .filter_map(|statement| match &statement.object {
            Term::NamedNode(node) => Some(node.clone()),
            _ => None,
        })
        .filter(|node| matches!(vocab::split(node), Some((Kind::Agent, _))))
        .collect();
    ours.extend(agents);
    ours
}
