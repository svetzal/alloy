//! What saving a draft does to the files of the catalogue and of the open
//! repository.
//!
//! Everything is worked out before anything is written, so that an edit that is
//! refused writes nothing. The module `homes` says which file each edit belongs in.
use super::{GraphStore, OpenRepository, Written, file_provenance, text};
use crate::{
    catalogue_files::{self, Changes},
    domain::T,
    edit::Draft,
    error::Error,
    files,
    repository::{self, RecordFile},
    revision::Scope,
    statement::Statement,
    vocab,
};
use oxigraph::model::{GraphName, NamedNode, Quad, Term};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
};

/// A file to write, and how it is named to a person.
pub(super) struct FileToWrite {
    shown: String,
    path: PathBuf,
    /// `None` when the file is to be removed.
    text: Option<String>,
}

/// Everything that a save does, worked out before anything is written.
pub(super) struct SavePlan {
    pub(super) catalogue: Vec<FileToWrite>,
    pub(super) codebase: Option<RecordPlan>,
}

/// What edits do to the open repository's record files.
#[derive(Default)]
pub(super) struct RecordPlan {
    /// Statements taken out of a record graph.
    lost: Vec<Quad>,
    /// Statements put into one.
    gained: Vec<Quad>,
    /// Record files that do not exist yet.
    new_files: Vec<RecordFile>,
    /// Every file an edit touches, with the text it comes to.
    files: Vec<PlannedFile>,
}

/// A record file that an edit touches.
struct PlannedFile {
    stem: String,
    file: FileToWrite,
    /// False when the file on disk holds this text already.
    changes: bool,
}

fn changed_on_disk(file: &str) -> String {
    format!(
        "{file} changed on disk since it was read, so nothing was written. Read it again, then make the change again."
    )
}

impl SavePlan {
    /// The files that change.
    pub(super) fn files(&self) -> Written {
        Written {
            catalogue: self.catalogue.iter().map(|file| file.shown.clone()).collect(),
            codebase: self.codebase.iter().flat_map(RecordPlan::changed).collect(),
        }
    }
}

impl RecordPlan {
    fn changed(&self) -> Vec<String> {
        let changed = self.files.iter().filter(|planned| planned.changes);
        changed.map(|planned| planned.file.shown.clone()).collect()
    }
}

impl GraphStore {
    /// Work out everything that a save does. Nothing is written.
    pub(super) fn plan(&self, draft: &Draft) -> Result<SavePlan, Error> {
        let homes = self.homes(draft)?;
        let Changes { files, concepts } = &homes.catalogue;
        let mut catalogue = vec![];
        let mut renamed = HashMap::new();
        if !(files.is_empty() && concepts.is_empty()) {
            let Some(atlas) = &self.inputs.atlas else {
                return Err(Error::Command(
                    "No catalogue is open, so there is nowhere to write this.".into(),
                ));
            };
            if !self.inputs.editable {
                return Err(Error::Command(
                    "The catalogue was read from a commit, which cannot be changed. Open its working files to edit it.".into(),
                ));
            }
            let plan =
                catalogue_files::plan(&*self.env.files, atlas, &self.texts, &homes.catalogue)?;
            catalogue = self.catalogue_files_to_write(atlas, plan.files)?;
            renamed = plan.renamed;
        }

        let (mut adds, removes) = (homes.codebase_adds, homes.codebase_removes);
        if !renamed.is_empty() {
            adds = self.with_final_names(draft, adds, &renamed)?;
        }
        let codebase = if adds.is_empty() && removes.is_empty() {
            None
        } else {
            Some(self.plan_records(adds, &removes)?)
        };
        Ok(SavePlan {
            catalogue,
            codebase,
        })
    }

    /// Where each planned file of the catalogue goes. A file that holds something
    /// else than what was read is refused.
    fn catalogue_files_to_write(
        &self,
        atlas: &Path,
        planned: Vec<catalogue_files::Planned>,
    ) -> Result<Vec<FileToWrite>, Error> {
        let mut files = vec![];
        for planned in planned {
            let shown = planned.file.path();
            let path = catalogue_files::path_of(&*self.env.files, atlas, &planned.file)?;
            let on_disk = files::text_if_there(&*self.env.files, &path)
                .map_err(|error| Error::io(&path, error))?;
            let read = self.texts.get(&planned.file).and_then(|text| text.as_ref().ok());
            if on_disk.as_ref() != read {
                return Err(Error::Command(if read.is_none() {
                    format!(
                        "{shown} is there already, so nothing was written. Read the catalogue again, or choose another name for the file."
                    )
                } else {
                    changed_on_disk(&shown)
                }));
            }
            files.push(FileToWrite {
                shown,
                path,
                text: planned.text,
            });
        }
        Ok(files)
    }

    /// Edits to the codebase's records with the names that evidence has once
    /// the catalogue's files are written. What an observation keeps about what
    /// its intent asks covers those names too.
    fn with_final_names(
        &self,
        draft: &Draft,
        adds: Vec<Statement>,
        names: &HashMap<NamedNode, NamedNode>,
    ) -> Result<Vec<Statement>, Error> {
        let shown = self.domain()?.with_draft(draft);
        let after = shown.renamed(names);
        let asked = |statement: &Statement| {
            if statement.predicate != T.intent_fingerprint {
                return None;
            }
            let intent = adds.iter().find_map(|s| match &s.object {
                Term::NamedNode(of) if s.subject == statement.subject && s.predicate == T.of => {
                    Some(of)
                }
                _ => None,
            })?;
            let now = shown.intent_fingerprint(intent)?;
            if statement.object != Term::from(text(&now)) {
                return None;
            }
            after.intent_fingerprint(intent)
        };
        Ok(adds
            .iter()
            .map(|statement| {
                let mut renamed = catalogue_files::renamed(statement.clone(), names);
                if let Some(asked) = asked(statement) {
                    renamed.object = text(&asked).into();
                }
                renamed
            })
            .collect())
    }

    /// Work out what edits do to the repository's record files. A statement
    /// about a resource goes to the file that already describes the resource,
    /// or to the file for its kind. Every file is rendered and checked here,
    /// so nothing is replaced when one of them cannot be, or when one of them
    /// holds something else than what was read.
    fn plan_records(
        &self,
        adds: Vec<Statement>,
        removes: &[Statement],
    ) -> Result<RecordPlan, Error> {
        let adds = self.with_codebase_itself(adds)?;
        let Some(open) = &self.repository else {
            return Err(Error::Command(
                "No repository is open, so there is nowhere to write this.".into(),
            ));
        };
        let mut plan = RecordPlan {
            lost: self.lost(removes)?,
            ..RecordPlan::default()
        };
        self.place(open, adds, &mut plan);

        let touched: BTreeSet<&NamedNode> = plan
            .lost
            .iter()
            .chain(&plan.gained)
            .filter_map(|quad| match &quad.graph_name {
                GraphName::NamedNode(graph) => Some(graph),
                _ => None,
            })
            .collect();
        let mut files = vec![];
        for graph in touched {
            let file = open.files.iter().chain(&plan.new_files).find(|file| file.graph == *graph);
            if let Some(file) = file {
                files.push(self.plan_file(open, file, &plan)?);
            }
        }
        plan.files = files;
        Ok(plan)
    }

    /// The statements to add, with what the records say of the codebase
    /// itself. The first write records that too.
    fn with_codebase_itself(&self, mut adds: Vec<Statement>) -> Result<Vec<Statement>, Error> {
        if let Some((codebase, false)) = self.codebase()
            && let Some(open) = &self.repository
        {
            let title = vocab::dcterms("title");
            let named = adds.iter().any(|s| s.subject == codebase && s.predicate == title);
            let class = Statement::new(codebase.clone(), vocab::rdf("type"), vocab::i("Codebase"))?;
            if !adds.contains(&class) {
                adds.push(class);
            }
            if !named {
                adds.push(Statement::new(codebase, title, text(&open.name))?);
            }
        }
        Ok(adds)
    }

    /// The statements that go, in every record graph that makes them.
    fn lost(&self, removes: &[Statement]) -> Result<Vec<Quad>, Error> {
        let graphs = self.repository_graphs();
        let mut lost = vec![];
        for statement in removes {
            for graph in &graphs {
                let quad = Quad::new(
                    statement.subject.clone(),
                    statement.predicate.clone(),
                    statement.object.clone(),
                    (*graph).clone(),
                );
                if self.store.contains(&quad).map_err(Error::store)? {
                    lost.push(quad);
                }
            }
        }
        Ok(lost)
    }

    /// Put each new statement in the graph of a record file, and start the
    /// files that are not there yet.
    fn place(&self, open: &OpenRepository, adds: Vec<Statement>, plan: &mut RecordPlan) {
        let mut homes: HashMap<NamedNode, NamedNode> = HashMap::new();
        for statement in adds {
            let graph = homes
                .entry(statement.subject.clone())
                .or_insert_with_key(|subject| {
                    self.record_graph_of(subject)
                        .unwrap_or_else(|| graph_for_kind(subject, open, &mut plan.new_files))
                })
                .clone();
            plan.gained.push(Quad::new(
                statement.subject,
                statement.predicate,
                statement.object,
                graph,
            ));
        }
    }

    /// The text that a record file comes to. A file that could not be read, or
    /// that holds something else than what was read, is refused.
    fn plan_file(
        &self,
        open: &OpenRepository,
        file: &RecordFile,
        plan: &RecordPlan,
    ) -> Result<PlannedFile, Error> {
        if !file.readable {
            return Err(Error::Command(format!(
                "{} could not be read, so it will not be overwritten. Restore it from git first.",
                file.relative_path()
            )));
        }
        let mut quads: Vec<Quad> = self
            .store
            .quads_for_pattern(None, None, None, Some((&file.graph).into()))
            .collect::<Result<_, _>>()
            .map_err(Error::store)?;
        quads.retain(|quad| !plan.lost.contains(quad));
        for quad in plan.gained.iter().filter(|quad| repository::in_graph(quad, &file.graph)) {
            if !quads.contains(quad) {
                quads.push(quad.clone());
            }
        }
        let text = repository::render_checked(file, &quads)?;
        // A file that would come out the same is left alone.
        let path = repository::path_of(&*self.env.files, &open.root, &file.stem)?;
        let on_disk = files::text_if_there(&*self.env.files, &path)
            .map_err(|error| Error::io(&path, error))?;
        let changes = on_disk.as_deref() != Some(text.as_str());
        if changes && on_disk != file.text {
            return Err(Error::Command(changed_on_disk(&file.relative_path())));
        }
        Ok(PlannedFile {
            stem: file.stem.clone(),
            file: FileToWrite {
                shown: file.relative_path(),
                path,
                text: Some(text),
            },
            changes,
        })
    }

    /// Write the files of a plan, the catalogue first: a decision about a new
    /// intent is not worth much without the intent.
    pub(super) fn write(&self, plan: &SavePlan) -> Result<(), Error> {
        let mut files: Vec<(String, &FileToWrite)> = plan
            .catalogue
            .iter()
            .map(|file| (format!("{} in the catalogue", file.shown), file))
            .collect();
        for file in plan.codebase.iter().flat_map(|records| &records.files) {
            if file.changes {
                files.push((format!("{} in the codebase", file.file.shown), &file.file));
            }
        }
        let names = |files: &[(String, &FileToWrite)]| {
            files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")
        };
        for (index, (name, file)) in files.iter().enumerate() {
            let done = match &file.text {
                Some(text) => self.env.files.replace(&file.path, text),
                None => self.env.files.remove(&file.path),
            };
            if let Err(why) = done {
                return Err(Error::Command(if index == 0 {
                    format!("{name} could not be written, so nothing was saved: {why}.")
                } else {
                    format!(
                        "{name} could not be written: {why}. Written: {}. Not written: {}. Read both again before you change anything else.",
                        names(&files[..index]),
                        names(&files[index..])
                    )
                }));
            }
        }
        Ok(())
    }

    /// Bring the store in line with record files that were written.
    pub(super) fn take_in(&mut self, plan: RecordPlan) -> Result<(), Error> {
        let RecordPlan {
            lost,
            gained,
            new_files,
            files,
        } = plan;
        let Some(open) = &mut self.repository else {
            return Ok(());
        };
        open.files.extend(new_files.iter().cloned());
        open.files.sort_by(|a, b| a.stem.cmp(&b.stem));
        for planned in files {
            if let Some(file) = open.files.iter_mut().find(|file| file.stem == planned.stem) {
                file.text = planned.file.text;
            }
        }

        let mut transaction = self.store.start_transaction().map_err(Error::store)?;
        for quad in &lost {
            transaction.remove(quad);
        }
        for quad in &gained {
            transaction.insert(quad);
        }
        for file in &new_files {
            let stands =
                self.env.revisions.revision(&open.root, Scope::Only(&[&file.relative_path()]));
            transaction.extend(&file_provenance(file, stands.as_ref()));
        }
        transaction.commit().map_err(Error::store)
    }
}

/// The graph of the record file for the kind of thing that a subject is, which
/// is started when there is none.
fn graph_for_kind(
    subject: &NamedNode,
    open: &OpenRepository,
    new_files: &mut Vec<RecordFile>,
) -> NamedNode {
    let stem = repository::home_file(subject);
    if let Some(file) = open.files.iter().chain(new_files.iter()).find(|file| file.stem == stem) {
        return file.graph.clone();
    }
    let file = RecordFile::new(stem);
    let graph = file.graph.clone();
    new_files.push(file);
    graph
}
