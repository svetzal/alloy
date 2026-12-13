//! Edits to the shared catalogue, as changes to its own TOML files.
//!
//! The files are the master copy and git is their history. What an edit comes
//! to is worked out on the texts alone: the statements a record makes now and
//! the edits give the statements it has to make, and the new text has to make
//! exactly those when it is read. So an edit that a file has no place for is
//! refused, and is never written as something else.
use crate::{
    catalogue::{self, Text},
    domain::{ClaimKind, T},
    edit::Draft,
    error::Error,
    projection,
    record_text::{self, Content, EDITED_RELATIONS, Entry},
    statement::Statement,
    vocab::{self, Kind},
};
use oxigraph::model::{NamedNode, NamedOrBlankNode, Quad, Term};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

/// The text of each record as it was read, by key, or why it was not.
pub(crate) type Texts = BTreeMap<String, Text>;

/// What edits do to one record.
#[derive(Debug, Default)]
pub(crate) struct Change {
    pub adds: Vec<Statement>,
    pub removes: Vec<Statement>,
}

/// What edits do to the catalogue.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// By the key of the record.
    pub records: BTreeMap<String, Change>,
    /// What is said about categories, which a record only names.
    pub concepts: Vec<Statement>,
}

/// A record with the text it comes to.
#[derive(Debug)]
pub(crate) struct Planned {
    pub key: String,
    pub text: String,
}

/// What a save does to the catalogue.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// The records whose text changes.
    pub records: Vec<Planned>,
    /// The names that evidence has in the edits and will have when the files
    /// are read. A piece of evidence is named by its place in the file.
    pub renamed: HashMap<NamedNode, NamedNode>,
}

fn no_place(what: &str) -> Error {
    Error::Command(format!(
        "The files of the catalogue have no place for {what}, so nothing was saved. Leave that change out."
    ))
}

const UNHELD: &str = "a claim that no intent holds";

/// Why a statement cannot be put in a record, when its property says so.
fn refusal(statement: &Statement, change: &Change, key: &str) -> Option<Error> {
    let predicate = &statement.predicate;
    let is = |known: &[&NamedNode]| known.contains(&predicate);
    let what = if is(&[&T.case_of]) {
        "a threat that is a case of a broader one"
    } else if is(&[&T.supported_by, &T.contested_by]) {
        "what supports or contests a claim"
    } else if is(&[&T.close_match]) {
        "two claims marked as the same idea"
    } else if is(&[&T.replaces, &T.wording_at_merge, &T.reworded_as]) {
        "a merge of two claims"
    } else if is(&[&T.rests_on, &T.accepts]) {
        let Term::NamedNode(claim) = &statement.object else {
            return None;
        };
        if ClaimKind::ALL
            .into_iter()
            .any(|kind| *claim == vocab::instance(Kind::Claim, &[key, projection::slot(kind)]))
        {
            return None;
        }
        if change.adds.iter().any(|s| s.subject == *claim && s.predicate == T.rdf_type) {
            "a second threat, expectation or cost in one intent"
        } else {
            "a claim that two intents share"
        }
    } else if is(&[&T.rdf_type])
        && change
            .removes
            .iter()
            .any(|s| s.subject == statement.subject && s.predicate == T.rdf_type)
    {
        "another kind for a claim"
    } else {
        return None;
    };
    Some(no_place(what))
}

/// Why nothing in the catalogue is the home of a statement.
pub(crate) fn homeless(statement: &Statement) -> Error {
    refusal(statement, &Change::default(), "").unwrap_or_else(|| {
        match vocab::split(&statement.subject) {
            Some((Kind::Claim, _)) => no_place(UNHELD),
            _ => no_place("a part of this change"),
        }
    })
}

/// The statements a record makes about its intent and the parts of it.
fn statements(key: &str, text: &str) -> Result<(Vec<Statement>, Vec<Statement>), String> {
    let graph = vocab::import_graph(key);
    let concepts = vocab::concepts_graph();
    let of = |quads: &[Quad], graph: &NamedNode| {
        quads
            .iter()
            .filter(|quad| crate::repository::in_graph(quad, graph))
            .filter_map(|quad| match &quad.subject {
                NamedOrBlankNode::NamedNode(subject) => Some(Statement {
                    subject: subject.clone(),
                    predicate: quad.predicate.clone(),
                    object: quad.object.clone(),
                }),
                NamedOrBlankNode::BlankNode(_) => None,
            })
            .collect()
    };
    let quads = projection::project_record(key, text)?.quads;
    Ok((of(&quads, &graph), of(&quads, &concepts)))
}

fn as_set(statements: &[Statement]) -> BTreeSet<String> {
    statements
        .iter()
        .map(|s| format!("{} {} {}", s.subject, s.predicate, s.object))
        .collect()
}

/// What statements about a record come to in its fields.
fn content(key: &str, statements: &[Statement]) -> Result<Content, Error> {
    let objects = |subject: &NamedNode, predicate: &NamedNode| {
        let (subject, predicate) = (subject.clone(), predicate.clone());
        statements
            .iter()
            .filter(move |s| s.subject == subject && s.predicate == predicate)
            .map(|s| &s.object)
    };
    let text = |subject: &NamedNode, predicate: &NamedNode| {
        objects(subject, predicate).find_map(|object| match object {
            Term::Literal(literal) => Some(literal.value().to_owned()),
            _ => None,
        })
    };
    let named = |predicate: &NamedNode, kind: Kind, intent: &NamedNode| -> Vec<String> {
        objects(intent, predicate)
            .filter_map(|object| match object {
                Term::NamedNode(node) => vocab::key(node, kind),
                _ => None,
            })
            .collect()
    };
    let intent = vocab::instance(Kind::Intent, &[key]);
    let claim = |slot| text(&vocab::instance(Kind::Claim, &[key, slot]), &T.statement);
    let category = named(&T.category, Kind::Concept, &intent)
        .first()
        .and_then(|name| name.strip_prefix("category/").map(str::to_owned));
    let texts = record_text::TEXTS
        .into_iter()
        .filter_map(|field| {
            let text = match field {
                "id" => text(&intent, &T.identifier),
                "title" => text(&intent, &T.title),
                "category" => category.clone(),
                "status" => text(&intent, &T.status),
                "strategy" => text(&intent, &T.strategy),
                "capability" => text(&vocab::instance(Kind::Capability, &[key]), &T.description),
                slot => claim(slot),
            };
            Some((field, text?))
        })
        .collect();
    let mut evidence = vec![];
    for object in objects(&intent, &T.requires_evidence) {
        let Term::NamedNode(node) = object else {
            continue;
        };
        evidence.push(Entry {
            number: projection::evidence_number(key, node)
                .ok_or_else(|| no_place("evidence that two intents share"))?,
            kind: text(node, &T.evidence_type),
            description: text(node, &T.evidence_description),
            required: text(node, &T.evidence_required).and_then(|word| word.parse().ok()),
        });
    }
    evidence.sort_by_key(|entry| entry.number);
    Ok(Content {
        texts,
        confidence: text(&intent, &T.confidence).and_then(|number| number.parse().ok()),
        relations: EDITED_RELATIONS
            .into_iter()
            .zip([&T.specializes, &T.supersedes, &T.related])
            .flat_map(|(kind, predicate)| {
                named(predicate, Kind::Intent, &intent)
                    .into_iter()
                    .map(move |target| (kind.to_owned(), target))
            })
            .collect(),
        evidence,
    })
}

fn rename(node: &mut NamedNode, names: &HashMap<NamedNode, NamedNode>) {
    if let Some(name) = names.get(node) {
        *node = name.clone();
    }
}

/// A statement with the names that things will have.
pub(crate) fn renamed(
    mut statement: Statement,
    names: &HashMap<NamedNode, NamedNode>,
) -> Statement {
    rename(&mut statement.subject, names);
    if let Term::NamedNode(node) = &mut statement.object {
        rename(node, names);
    }
    statement
}

/// What edits make of one record.
struct Edited {
    text: String,
    /// What the record says about its category.
    concepts: Vec<Statement>,
    /// The new names of its evidence.
    names: HashMap<NamedNode, NamedNode>,
}

fn plan_record(key: &str, read: Option<&Text>, change: &Change) -> Result<Edited, Error> {
    let path = projection::record_path(key);
    if let Some(refused) = change.adds.iter().find_map(|s| refusal(s, change, key)) {
        return Err(refused);
    }
    let unreadable = |why: &str| {
        Error::Command(format!(
            "{path} cannot be read, so it will not be overwritten: {}",
            catalogue::plain(why)
        ))
    };
    let text = match read {
        None => "",
        Some(text) => text.as_deref().map_err(|why| unreadable(why))?,
    };
    let held = match read {
        None => vec![],
        Some(_) => statements(key, text).map_err(|why| unreadable(&why))?.0,
    };
    let mut wanted: Vec<Statement> = held
        .iter()
        .filter(|statement| !change.removes.contains(statement))
        .cloned()
        .collect();
    for statement in &change.adds {
        if !wanted.contains(statement) {
            wanted.push(statement.clone());
        }
    }

    let (before, after) = (content(key, &held)?, content(key, &wanted)?);
    let evidence = |number: usize| vocab::instance(Kind::Evidence, &[key, &number.to_string()]);
    let names: HashMap<NamedNode, NamedNode> = after
        .evidence
        .iter()
        .enumerate()
        .filter(|(index, entry)| entry.number != index + 1)
        .map(|(index, entry)| (evidence(entry.number), evidence(index + 1)))
        .collect();
    let wanted: Vec<Statement> =
        wanted.into_iter().map(|statement| renamed(statement, &names)).collect();

    let text = record_text::edited(text, &before, &after).map_err(|why| {
        Error::Command(format!("{path} was not changed: {why}. Edit it by hand."))
    })?;
    let (says, concepts) = statements(key, &text).map_err(|why| {
        Error::Command(format!(
            "{path} could not be read after this change, so nothing was saved: {}",
            catalogue::plain(&why)
        ))
    })?;
    let (says, wanted_set) = (as_set(&says), as_set(&wanted));
    if says != wanted_set {
        let unlinked = wanted.iter().any(|statement| {
            statement.predicate == T.statement
                && !wanted.iter().any(|s| s.object == Term::from(statement.subject.clone()))
        });
        return Err(no_place(if unlinked {
            UNHELD
        } else {
            "a part of this change"
        }));
    }
    Ok(Edited {
        text,
        concepts,
        names,
    })
}

/// Work out what edits make of the records. Nothing is read or written here
/// but the declaration of ecosystems and the checks that the records name.
/// `root` is the root of the catalogue.
pub(crate) fn plan(root: &Path, read: &Texts, changes: &Changes) -> Result<Plan, Error> {
    let mut plan = Plan::default();
    let mut concepts: BTreeSet<String> = BTreeSet::new();
    for (key, change) in &changes.records {
        let before = read.get(key);
        let edited = plan_record(key, before, change)?;
        concepts.extend(as_set(&edited.concepts));
        plan.renamed.extend(edited.names);
        let text = edited.text;
        if before.and_then(|text| text.as_ref().ok()) != Some(&text) {
            plan.records.push(Planned {
                key: key.clone(),
                text,
            });
        }
    }
    if !as_set(&changes.concepts).is_subset(&concepts) {
        return Err(no_place("a category that no intent is in"));
    }
    if plan.records.is_empty() {
        return Ok(plan);
    }

    // The rules for a sound catalogue are the ones that `assay validate` has.
    let mut after = read.clone();
    for record in &plan.records {
        after.insert(record.key.clone(), Ok(record.text.clone()));
    }
    if let Some(problem) = catalogue::new_problems(root, read, &after)?.into_iter().next() {
        let file = &problem.file;
        return Err(Error::Command(match problem.field {
            // The fix for a person with the file open is a line of it. This one
            // has the change open.
            Some(field) if problem.problem == catalogue::MISSING => format!(
                "Nothing was saved, because {file} would have no {field}, and a record needs that. Say it, or leave that change out."
            ),
            field => {
                let place = field.map(|field| format!("In {field}: ")).unwrap_or_default();
                format!(
                    "Nothing was saved, because {file} would not be sound. {place}{} {}",
                    problem.problem, problem.fix
                )
            }
        }));
    }
    Ok(plan)
}

/// Where the file of a record is. It fails for anything that is not a file of
/// the catalogue's intents folder, whatever link leads there.
pub(crate) fn path_of(root: &Path, key: &str) -> Result<PathBuf, Error> {
    let shown = projection::record_path(key);
    let outside = || {
        Error::Command(format!(
            "{shown} is not a file in the catalogue's intents folder, so nothing was saved."
        ))
    };
    let parts: Vec<&str> = key.split('/').collect();
    let named = parts.iter().all(|part| {
        let mut components = Path::new(part).components();
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
    });
    if !named || projection::intent_iri(key).is_err() {
        return Err(outside());
    }
    let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
    let folder = root.join("intents");
    let intents = folder.canonicalize().map_err(|e| Error::io(folder, e))?;
    if !intents.starts_with(&root) {
        return Err(outside());
    }
    let mut path = intents.clone();
    let last = parts.len() - 1;
    for (index, part) in parts.into_iter().enumerate() {
        let next = if index == last {
            path.join(format!("{part}.toml"))
        } else {
            path.join(part)
        };
        // A link with nothing at its end is there too, and leads nowhere.
        path = if next.symlink_metadata().is_ok() {
            next.canonicalize().map_err(|_| outside())?
        } else {
            next
        };
        if !path.starts_with(&intents) {
            return Err(outside());
        }
    }
    let is_record = path.extension().is_some_and(|extension| extension == "toml");
    if is_record && !path.is_dir() {
        Ok(path)
    } else {
        Err(outside())
    }
}

/// The records that a draft makes: the key of each new intent.
pub(crate) fn new_keys(draft: &Draft) -> HashMap<NamedNode, String> {
    draft
        .adds()
        .iter()
        .filter(|s| s.predicate == T.rdf_type && s.object == Term::from(T.intent.clone()))
        .filter(|s| !vocab::is_local(&s.subject))
        .filter_map(|s| Some((s.subject.clone(), vocab::key(&s.subject, Kind::Intent)?)))
        .collect()
}

/// The parts of intents that a draft links to them, by the intent.
pub(crate) fn new_parts(draft: &Draft) -> HashMap<NamedNode, HashSet<NamedNode>> {
    let links = [&T.pursues, &T.rests_on, &T.accepts, &T.requires_evidence];
    let mut parts: HashMap<NamedNode, HashSet<NamedNode>> = HashMap::new();
    for statement in draft.adds() {
        if links.contains(&&statement.predicate)
            && let Term::NamedNode(part) = &statement.object
        {
            parts.entry(part.clone()).or_default().insert(statement.subject.clone());
        }
    }
    parts
}
