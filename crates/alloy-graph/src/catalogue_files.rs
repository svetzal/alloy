//! Edits to the shared catalogue, as changes to its own TOML files.
//!
//! The files are the master copy and git is their history. What an edit comes
//! to is worked out on the texts alone: the statements a record makes now and
//! the edits give the statements it has to make, and the new text has to make
//! exactly those when it is read. So an edit that a file has no place for is
//! refused, and is never written as something else.
use crate::{
    catalogue::{self, Text, Texts},
    claim_files::{ClaimFile, Reworded, kind_of_word},
    domain::{ClaimKind, T},
    edit::Draft,
    error::Error,
    files::FileGateway,
    pack_files::{Known, written_by_hand},
    projection::{self, CatalogueFile, Reason},
    record_text::{self, Content, EDITED_RELATIONS, Entry},
    statement::Statement,
    vocab::{self, Kind},
};
use oxigraph::model::{NamedNode, NamedOrBlankNode, Quad, Term};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

/// What edits do to one file.
#[derive(Debug, Default)]
pub(crate) struct Change {
    pub adds: Vec<Statement>,
    pub removes: Vec<Statement>,
}

/// What edits do to the catalogue.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    pub files: BTreeMap<CatalogueFile, Change>,
    /// What is said about categories, which a record only names.
    pub concepts: Vec<Statement>,
}

/// A file with the text it comes to. `None` is for a file that goes.
#[derive(Debug)]
pub(crate) struct Planned {
    pub file: CatalogueFile,
    pub text: Option<String>,
}

/// What a save does to the catalogue.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    /// The files that change.
    pub files: Vec<Planned>,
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

const SECOND: &str = "a second threat, expectation or cost in one intent";

/// Why a statement cannot be put in a record, when its property says so.
fn refusal(statement: &Statement, change: &Change, key: &str) -> Option<Error> {
    let predicate = &statement.predicate;
    let is = |known: &[&NamedNode]| known.contains(&predicate);
    let what = if is(&[&T.case_of]) {
        let Term::NamedNode(broader) = &statement.object else {
            return None;
        };
        if vocab::shared_claim_key(broader).is_some() {
            return None;
        }
        "a case of a threat that has no file of its own"
    } else if is(&[&T.supported_by, &T.contested_by]) {
        "what supports or contests a claim"
    } else if is(&[&T.replaces, &T.wording_at_merge, &T.reworded_as]) {
        "a merge of two claims"
    } else if is(&[&T.rests_on, &T.accepts]) {
        let Term::NamedNode(claim) = &statement.object else {
            return None;
        };
        let its_own = ClaimKind::ALL
            .into_iter()
            .any(|kind| *claim == projection::own_claim(key, kind));
        if its_own || vocab::shared_claim_key(claim).is_some() {
            return None;
        }
        if change.adds.iter().any(|s| s.subject == *claim && s.predicate == T.rdf_type) {
            SECOND
        } else {
            "a claim that two intents share and that has no file of its own"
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

/// Refuse an edit of what a language pack says. People write those files by
/// hand.
pub(crate) fn refuse_packs(draft: &Draft) -> Result<(), Error> {
    let of_pack = |statement: &Statement| {
        vocab::pack_of(&statement.subject).or_else(|| match &statement.object {
            Term::NamedNode(evidence) if statement.predicate == T.requires_evidence => {
                vocab::pack_of(evidence)
            }
            _ => None,
        })
    };
    match draft.adds().iter().chain(draft.removes()).find_map(of_pack) {
        Some(pack) => Err(written_by_hand(&pack)),
        None => Ok(()),
    }
}

/// The statements that a file makes, and those about the categories it names.
fn statements(
    file: &CatalogueFile,
    text: &str,
) -> Result<(Vec<Statement>, Vec<Statement>), String> {
    let graph = file.graph();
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
    let quads = file.project(text, &Known::default())?.quads;
    Ok((of(&quads, &graph), of(&quads, &concepts)))
}

fn as_set(statements: &[Statement]) -> BTreeSet<String> {
    statements
        .iter()
        .map(|s| format!("{} {} {}", s.subject, s.predicate, s.object))
        .collect()
}

/// The values of a property of a subject.
fn objects<'a>(
    statements: &'a [Statement],
    subject: &NamedNode,
    predicate: &NamedNode,
) -> impl Iterator<Item = &'a Term> + use<'a> {
    let (subject, predicate) = (subject.clone(), predicate.clone());
    statements
        .iter()
        .filter(move |s| s.subject == subject && s.predicate == predicate)
        .map(|s| &s.object)
}

/// The text of a property of a subject.
fn text_of(statements: &[Statement], subject: &NamedNode, predicate: &NamedNode) -> Option<String> {
    objects(statements, subject, predicate).find_map(|object| match object {
        Term::Literal(literal) => Some(literal.value().to_owned()),
        _ => None,
    })
}

/// The keys of the claim files that a claim is a case of.
fn broader_keys(statements: &[Statement], claim: &NamedNode) -> impl Iterator<Item = String> {
    objects(statements, claim, &T.case_of).filter_map(|object| match object {
        Term::NamedNode(broader) => vocab::shared_claim_key(broader),
        _ => None,
    })
}

/// What statements come to in the fields of a claim file.
fn claim_content(claim: &NamedNode, statements: &[Statement]) -> ClaimFile {
    let kind = objects(statements, claim, &T.rdf_type).find_map(|class| match class {
        Term::NamedNode(class) => ClaimKind::from_class(class),
        _ => None,
    });
    let reworded = objects(statements, claim, &T.replaces).filter_map(|object| match object {
        Term::NamedNode(own) => Some(Reworded {
            intent: Some(projection::owner_of(own)?.0),
            was: text_of(statements, own, &T.wording_at_merge),
            now: text_of(statements, own, &T.reworded_as),
        }),
        _ => None,
    });
    ClaimFile {
        kind: kind.map(|kind| projection::slot(kind).to_owned()),
        text: text_of(statements, claim, &T.statement),
        case_of: broader_keys(statements, claim).collect(),
        reworded: reworded.collect(),
    }
}

/// The kind of each claim that has a file of its own, by its key.
type Kinds = HashMap<String, ClaimKind>;

/// What statements about a record give as its claims: its own words, and the
/// claim files it names. A record has a place for one of each kind.
fn reasons(key: &str, statements: &[Statement], kinds: &Kinds) -> Vec<(ClaimKind, Reason)> {
    let own = ClaimKind::ALL.into_iter().filter_map(|kind| {
        let text = text_of(statements, &projection::own_claim(key, kind), &T.statement)?;
        Some((kind, Reason::Own(text)))
    });
    let intent = vocab::instance(Kind::Intent, &[key]);
    let shared = [&T.rests_on, &T.accepts]
        .into_iter()
        .flat_map(|link| objects(statements, &intent, link))
        .filter_map(|object| match object {
            Term::NamedNode(claim) => {
                let key = vocab::shared_claim_key(claim)?;
                Some((*kinds.get(&key)?, Reason::Shared(key)))
            }
            _ => None,
        });
    own.chain(shared).collect()
}

/// What statements about a record come to in its fields.
fn content(key: &str, statements: &[Statement], kinds: &Kinds) -> Result<Content, Error> {
    let objects =
        |subject: &NamedNode, predicate: &NamedNode| objects(statements, subject, predicate);
    let text = |subject: &NamedNode, predicate: &NamedNode| text_of(statements, subject, predicate);
    let named = |predicate: &NamedNode, kind: Kind, intent: &NamedNode| -> Vec<String> {
        objects(intent, predicate)
            .filter_map(|object| match object {
                Term::NamedNode(node) => vocab::key(node, kind),
                _ => None,
            })
            .collect()
    };
    let intent = vocab::instance(Kind::Intent, &[key]);
    let reasons = reasons(key, statements, kinds);
    let reason = |kind| reasons.iter().find(|(of, _)| *of == kind).map(|(_, reason)| reason);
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
                slot => return Some((field, reason(kind_of_word(slot)?)?.clone())),
            };
            Some((field, Reason::Own(text?)))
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
        threat_case_of: broader_keys(statements, &projection::own_claim(key, ClaimKind::Threat))
            .collect(),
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

/// What edits make of one file.
struct Edited {
    /// `None` when nothing is left of it.
    text: Option<String>,
    /// What the record says about its category.
    concepts: Vec<Statement>,
    /// The new names of its evidence.
    names: HashMap<NamedNode, NamedNode>,
}

fn plan_file(
    file: &CatalogueFile,
    read: Option<&Text>,
    change: &Change,
    kinds: &Kinds,
) -> Result<Edited, Error> {
    let path = file.path();
    if let CatalogueFile::Intent { key, .. } = file
        && let Some(refused) = change.adds.iter().find_map(|s| refusal(s, change, key))
    {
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
        Some(_) => statements(file, text).map_err(|why| unreadable(&why))?.0,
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

    let mut names: HashMap<NamedNode, NamedNode> = HashMap::new();
    let text = match file {
        CatalogueFile::Claim(_) => {
            let claim = file.iri()?;
            if !held.is_empty() && !wanted.iter().any(|s| s.subject == claim) {
                return Ok(Edited {
                    text: None,
                    concepts: vec![],
                    names,
                });
            }
            let (before, after) = (claim_content(&claim, &held), claim_content(&claim, &wanted));
            record_text::edited_claim(text, &before, &after)
        }
        CatalogueFile::Intent { key, .. } => {
            let (before, after) = (content(key, &held, kinds)?, content(key, &wanted, kinds)?);
            let evidence =
                |number: usize| vocab::instance(Kind::Evidence, &[key, &number.to_string()]);
            names = after
                .evidence
                .iter()
                .enumerate()
                .filter(|(index, entry)| entry.number != index + 1)
                .map(|(index, entry)| (evidence(entry.number), evidence(index + 1)))
                .collect();
            record_text::edited(text, &before, &after)
        }
        CatalogueFile::Pack(pack) => return Err(written_by_hand(pack)),
    }
    .map_err(|why| Error::Command(format!("{path} was not changed: {why}. Edit it by hand.")))?;
    let wanted: Vec<Statement> =
        wanted.into_iter().map(|statement| renamed(statement, &names)).collect();
    let (says, concepts) = statements(file, &text).map_err(|why| {
        Error::Command(format!(
            "{path} could not be read after this change, so nothing was saved: {}",
            catalogue::plain(&why)
        ))
    })?;
    let (says, wanted_set) = (as_set(&says), as_set(&wanted));
    if says != wanted_set {
        if let CatalogueFile::Intent { key, .. } = file {
            let given = reasons(key, &wanted, kinds);
            if ClaimKind::ALL
                .iter()
                .any(|kind| given.iter().filter(|(of, _)| of == kind).count() > 1)
            {
                return Err(no_place(SECOND));
            }
        }
        let unlinked = wanted.iter().any(|statement| {
            matches!(file, CatalogueFile::Intent { .. })
                && statement.predicate == T.statement
                && !wanted.iter().any(|s| s.object == Term::from(statement.subject.clone()))
        });
        return Err(no_place(if unlinked {
            UNHELD
        } else {
            "a part of this change"
        }));
    }
    Ok(Edited {
        text: Some(text),
        concepts,
        names,
    })
}

/// The kind that each claim file gives its claim.
fn kinds(files: &Texts) -> Kinds {
    files
        .iter()
        .filter_map(|(file, text)| match (file, text) {
            (CatalogueFile::Claim(key), Ok(text)) => {
                let word = toml::from_str::<ClaimFile>(text).ok()?.kind?;
                Some((key.clone(), kind_of_word(word.trim())?))
            }
            _ => None,
        })
        .collect()
}

/// Work out what edits make of the files. Nothing is read or written here
/// but the declaration of ecosystems and the checks that the records name.
/// `root` is the root of the catalogue.
pub(crate) fn plan(
    files: &dyn FileGateway,
    root: &Path,
    read: &Texts,
    changes: &Changes,
) -> Result<Plan, Error> {
    let mut plan = Plan::default();
    let mut concepts: BTreeSet<String> = BTreeSet::new();
    let mut after = read.clone();
    let mut claim_kinds = kinds(read);
    // The claim files come first, because what a record can name depends on
    // them.
    for (file, change) in &changes.files {
        let before = read.get(file);
        let edited = plan_file(file, before, change, &claim_kinds)?;
        concepts.extend(as_set(&edited.concepts));
        plan.renamed.extend(edited.names);
        let text = edited.text;
        if before.and_then(|text| text.as_ref().ok()) == text.as_ref() {
            continue;
        }
        match &text {
            Some(text) => after.insert(file.clone(), Ok(text.clone())),
            None => after.remove(file),
        };
        if matches!(file, CatalogueFile::Claim(_)) {
            claim_kinds.extend(kinds(&after));
        }
        plan.files.push(Planned {
            file: file.clone(),
            text,
        });
    }
    if !as_set(&changes.concepts).is_subset(&concepts) {
        return Err(no_place("a category that no intent is in"));
    }
    if plan.files.is_empty() {
        return Ok(plan);
    }

    // The rules for a sound catalogue are the ones that `assay validate` has.
    if let Some(problem) = catalogue::new_problems(files, root, read, &after)?.into_iter().next() {
        let file = &problem.file;
        let who = if file.starts_with("claims/") {
            "a claim"
        } else {
            "a record"
        };
        return Err(Error::Command(match problem.field {
            // The fix for a person with the file open is a line of it. This one
            // has the change open.
            Some(field) if problem.problem == catalogue::MISSING => format!(
                "Nothing was saved, because {file} would have no {field}, and {who} needs that. Say it, or leave that change out."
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

/// Where a file of the catalogue is. It fails for anything that is not a file
/// of the folder for its sort, whatever link leads there.
pub(crate) fn path_of(
    files: &dyn FileGateway,
    root: &Path,
    file: &CatalogueFile,
) -> Result<PathBuf, Error> {
    let shown = file.path();
    let outside = || {
        Error::Command(format!(
            "{shown} is not a file in the catalogue's {} folder, so nothing was saved.",
            file.folder()
        ))
    };
    let parts: Vec<&str> = file.key().split('/').collect();
    let named = parts.iter().all(|part| {
        let mut components = Path::new(part).components();
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
    });
    if !named || file.iri().is_err() {
        return Err(outside());
    }
    let root = files.resolve(root).map_err(|e| Error::io(root, e))?;
    let folder = root.join(file.folder());
    // The first claim file makes its folder.
    let within = if files.is_there(&folder) {
        files.resolve(&folder).map_err(|e| Error::io(folder, e))?
    } else {
        folder
    };
    if !within.starts_with(&root) {
        return Err(outside());
    }
    let mut path = within.clone();
    let last = parts.len() - 1;
    for (index, part) in parts.into_iter().enumerate() {
        let next = if index == last {
            path.join(format!("{part}.toml"))
        } else {
            path.join(part)
        };
        // A link with nothing at its end is there too, and leads nowhere.
        path = if files.is_there(&next) {
            files.resolve(&next).map_err(|_| outside())?
        } else {
            next
        };
        if !path.starts_with(&within) {
            return Err(outside());
        }
    }
    let is_record = path.extension().is_some_and(|extension| extension == "toml");
    if is_record && !files.is_folder(&path) {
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

/// The claim that a draft says another one was put in the place of: what is
/// kept about the old words is in the file of the claim.
pub(crate) fn replacements(draft: &Draft) -> HashMap<NamedNode, NamedNode> {
    draft
        .adds()
        .iter()
        .filter(|s| s.predicate == T.replaces)
        .filter_map(|s| match &s.object {
            Term::NamedNode(old) => Some((old.clone(), s.subject.clone())),
            _ => None,
        })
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
