//! A repository's own records: the Turtle files under its `.intent` folder.
//!
//! The repository is the source of truth for what it commits to and what was
//! found in it, and git is the history of those files. This module reads the
//! files, and writes them back in a fixed layout so that a diff shows only
//! what changed. It never writes outside the `.intent` folder.
use crate::{
    error::Error,
    files::{self, FileGateway},
    projection::ParseFailure,
    vocab::{self, Kind},
};
use oxigraph::{
    io::{RdfFormat, RdfParser},
    model::{GraphName, Literal, NamedNode, NamedOrBlankNode, Quad, Term},
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// The folder of a repository that holds its records. Developers commit it and
/// do not edit it. This is the only place that spells the name.
pub const FOLDER: &str = ".intent";
/// The file that describes the codebase.
pub const CODEBASE_FILE: &str = "codebase";
/// The file that holds the codebase's own intents and their reasons.
pub const INTENTS_FILE: &str = "intents";
/// The file that holds what was found in the codebase.
pub const OBSERVATIONS_FILE: &str = "observations";

/// One Turtle file of the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordFile {
    /// The path under the `.intent` folder without `.ttl`, with `/` between
    /// folders.
    pub stem: String,
    /// The named graph its statements are loaded into.
    pub graph: NamedNode,
    /// The comment lines at the top of the file. They are kept on a rewrite.
    pub header: String,
    /// False when the file could not be parsed. Such a file is never
    /// overwritten.
    pub readable: bool,
    /// What is on disk, as far as this program knows: the text it last read
    /// or wrote. `None` for a file that does not exist yet. A file that holds
    /// something else by now was changed by someone else, and is not
    /// overwritten.
    pub text: Option<String>,
}

impl RecordFile {
    /// A file that does not exist yet.
    pub(crate) fn new(stem: &str) -> Self {
        Self {
            stem: stem.to_owned(),
            graph: vocab::repository_graph(stem),
            header: default_header(stem),
            readable: true,
            text: None,
        }
    }

    /// The path of the file relative to the repository root.
    pub(crate) fn relative_path(&self) -> String {
        format!("{FOLDER}/{}.ttl", self.stem)
    }
}

fn default_header(stem: &str) -> String {
    let what = match stem {
        CODEBASE_FILE => "This codebase, and the people and tools that work on it.",
        INTENTS_FILE => "What this codebase commits to, and what it decided against.",
        OBSERVATIONS_FILE => "What was found in this codebase.",
        _ => "Records of this codebase.",
    };
    format!(
        "# {what}\n#\n# Written by Alloy. Commit it, but do not edit it by hand. The comment lines at\n# the top are kept when the file is written again. Everything below them is\n# written in a fixed order.\n"
    )
}

/// What reading a repository gave.
#[derive(Debug, Default)]
pub struct Records {
    /// The files found, readable or not, sorted by stem.
    pub files: Vec<RecordFile>,
    /// Every statement of every readable file, in the graph of its file.
    pub quads: Vec<Quad>,
    /// Files that could not be used, with the reason.
    pub failures: Vec<ParseFailure>,
}

fn collect(files: &dyn FileGateway, dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), Error> {
    for path in files.list(dir).map_err(|e| Error::io(dir, e))? {
        if files.is_folder(&path) {
            collect(files, &path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "ttl") {
            found.push(path);
        }
    }
    Ok(())
}

/// The comment and blank lines before the first line of Turtle.
fn header_of(text: &str) -> String {
    let mut header = String::new();
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            header.push_str(line.trim_end());
            header.push('\n');
        } else if !line.trim().is_empty() {
            break;
        } else if !header.is_empty() {
            // A blank line ends the header block.
            break;
        }
    }
    header
}

/// Parse one standalone Turtle file into the given graph. A blank node is
/// refused: every resource in these records has a name, so an edit can
/// address it.
pub(crate) fn parse(text: &str, graph: &NamedNode) -> Result<Vec<Quad>, String> {
    let parser = RdfParser::from_format(RdfFormat::Turtle)
        .without_named_graphs()
        .with_default_graph(graph.clone());
    let mut quads = vec![];
    for quad in parser.for_slice(text) {
        let quad = quad.map_err(|e| e.to_string())?;
        if quad.subject.is_blank_node() || quad.object.is_blank_node() {
            return Err(
                "blank nodes are not used in these records: give the resource a name".into()
            );
        }
        quads.push(quad);
    }
    Ok(quads)
}

/// Read every `*.ttl` under the repository's `.intent` folder, in sorted
/// order. A missing folder is an empty repository. A file that cannot be
/// parsed is reported and its statements are left out.
///
/// ```
/// use alloy_graph::{files::MemoryFiles, repository};
/// use std::path::Path;
///
/// let files = MemoryFiles::default();
/// files.put_folder("/rates");
/// // Ask for files and not for statements: a file that cannot be read has none.
/// assert!(repository::read(&files, Path::new("/rates"))?.files.is_empty());
///
/// files.put("/rates/.intent/codebase.ttl", "not Turtle");
/// let records = repository::read(&files, Path::new("/rates"))?;
/// assert_eq!(records.files.len(), 1);
/// assert_eq!(records.failures[0].path, ".intent/codebase.ttl");
/// # Ok::<(), alloy_graph::Error>(())
/// ```
pub fn read(files: &dyn FileGateway, root: &Path) -> Result<Records, Error> {
    let folder = root.join(FOLDER);
    let mut records = Records::default();
    if !files.is_folder(&folder) {
        return Ok(records);
    }
    let mut paths = vec![];
    collect(files, &folder, &mut paths)?;
    paths.sort();
    for path in paths {
        let Ok(relative) = path.strip_prefix(&folder) else {
            continue;
        };
        let stem = relative
            .with_extension("")
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        let mut file = RecordFile::new(&stem);
        let outcome = files.read(&path).map_err(|e| e.to_string()).and_then(|text| {
            file.header = header_of(&text);
            let quads = parse(&text, &file.graph);
            file.text = Some(text);
            quads
        });
        match outcome {
            Ok(quads) => records.quads.extend(quads),
            Err(message) => {
                file.readable = false;
                records.failures.push(ParseFailure {
                    path: file.relative_path(),
                    message,
                });
            }
        }
        records.files.push(file);
    }
    Ok(records)
}

/// Where a record file lives on disk, with links followed. Fails for any path that
/// would leave the repository's `.intent` folder, by its name or through a link.
pub(crate) fn path_of(files: &dyn FileGateway, root: &Path, stem: &str) -> Result<PathBuf, Error> {
    // The first save makes the root too, when it is not there.
    let root = if files.is_there(root) {
        files.resolve(root).map_err(|e| Error::io(root, e))?
    } else {
        root.to_owned()
    };
    // A folder that is a link to nothing is no place for a record either.
    let place = files::place_in(files, &root, FOLDER, stem, "ttl").ok().flatten();
    place.ok_or_else(|| {
        Error::Command(format!(
            "'{stem}' is not a file in the repository's {FOLDER} folder, so nothing was written."
        ))
    })
}

/// Text split into runs of digits and other characters, so that `x.2` sorts
/// before `x.10`.
fn natural(a: &str, b: &str) -> Ordering {
    let mut left = a.chars().peekable();
    let mut right = b.chars().peekable();
    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let take = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
                    let mut digits = String::new();
                    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                        digits.push(digit);
                    }
                    digits.trim_start_matches('0').to_owned()
                };
                let (x, y) = (take(&mut left), take(&mut right));
                let order = x.len().cmp(&y.len()).then_with(|| x.cmp(&y));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                left.next();
                right.next();
            }
        }
    }
}

/// An IRI as it is written in a file: a prefixed name when it has one that
/// needs no escape, otherwise the IRI in angle brackets. The prefix used is
/// recorded.
fn name(iri: &NamedNode, used: &mut BTreeSet<usize>) -> String {
    for (index, (prefix, namespace)) in vocab::PREFIXES.iter().enumerate() {
        if let Some(local) = iri.as_str().strip_prefix(namespace)
            && vocab::is_valid_local(local)
        {
            used.insert(index);
            return format!("{prefix}:{local}");
        }
    }
    iri.to_string()
}

fn quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn literal(value: &Literal, used: &mut BTreeSet<usize>) -> String {
    let text = value.value();
    if let Some(language) = value.language() {
        return format!("{}@{language}", quoted(text));
    }
    let datatype = value.datatype().into_owned();
    // A boolean or a whole number is written bare when Turtle reads it back
    // as the same literal.
    let bare = (datatype == vocab::xsd("boolean") && (text == "true" || text == "false"))
        || (datatype == vocab::xsd("integer")
            && !text.is_empty()
            && text.chars().all(|c| c.is_ascii_digit()));
    if datatype == vocab::xsd("string") {
        quoted(text)
    } else if bare {
        text.to_owned()
    } else {
        format!("{}^^{}", quoted(text), name(&datatype, used))
    }
}

/// The place of a property in a block. Properties not listed come after, by
/// name.
fn rank(predicate: &NamedNode) -> usize {
    const ORDER: [(&str, &str); 44] = [
        (vocab::DCTERMS_NS, "title"),
        (vocab::RDFS_NS, "label"),
        (vocab::DCTERMS_NS, "description"),
        (vocab::KNOWLEDGE_NS, "statement"),
        (vocab::INTENT_NS, "realizes"),
        (vocab::INTENT_NS, "appliesIn"),
        (vocab::INTENT_NS, "specializes"),
        (vocab::INTENT_NS, "stance"),
        (vocab::INTENT_NS, "strategy"),
        (vocab::INTENT_NS, "pursues"),
        (vocab::INTENT_NS, "restsOn"),
        (vocab::INTENT_NS, "accepts"),
        (vocab::INTENT_NS, "requiresEvidence"),
        (vocab::INTENT_NS, "scopePath"),
        (vocab::KNOWLEDGE_NS, "supportedBy"),
        (vocab::KNOWLEDGE_NS, "contestedBy"),
        (vocab::KNOWLEDGE_NS, "caseOf"),
        (vocab::KNOWLEDGE_NS, "wordingAtMerge"),
        (vocab::KNOWLEDGE_NS, "rewordedAs"),
        (vocab::OBSERVATION_NS, "of"),
        (vocab::OBSERVATION_NS, "inCodebase"),
        (vocab::OBSERVATION_NS, "atRevision"),
        (vocab::OBSERVATION_NS, "nextAfterRevision"),
        (vocab::OBSERVATION_NS, "treeFingerprint"),
        (vocab::OBSERVATION_NS, "atAtlasRevision"),
        (vocab::OBSERVATION_NS, "nextAfterAtlasRevision"),
        (vocab::OBSERVATION_NS, "atlasTreeFingerprint"),
        (vocab::OBSERVATION_NS, "intentFingerprint"),
        (vocab::OBSERVATION_NS, "answers"),
        (vocab::OBSERVATION_NS, "required"),
        (vocab::OBSERVATION_NS, "found"),
        (vocab::OBSERVATION_NS, "heldBefore"),
        (vocab::OBSERVATION_NS, "observedBy"),
        (vocab::OBSERVATION_NS, "method"),
        (vocab::OBSERVATION_NS, "observedAt"),
        (vocab::OBSERVATION_NS, "note"),
        (vocab::OBSERVATION_NS, "name"),
        (vocab::OBSERVATION_NS, "kind"),
        (vocab::OBSERVATION_NS, "value"),
        (vocab::OBSERVATION_NS, "path"),
        (vocab::OBSERVATION_NS, "line"),
        (vocab::OBSERVATION_NS, "detail"),
        (vocab::OBSERVATION_NS, "hasMeasure"),
        (vocab::OBSERVATION_NS, "hasFinding"),
    ];
    ORDER
        .iter()
        .position(|(namespace, local)| {
            predicate.as_str().strip_prefix(namespace).is_some_and(|rest| rest == *local)
        })
        .unwrap_or(ORDER.len())
}

/// The statements of one file as Turtle, in a fixed layout:
///
/// - the header comments, then the prefixes the file uses, in a fixed order;
/// - one block per resource, sorted by kind and then by name, with each
///   measure and then each finding after the observation it belongs to;
/// - in a block, the classes first, then the properties in a fixed order, one
///   value per line.
///
/// The same statements always give the same text.
pub(crate) fn render(header: &str, quads: &[Quad]) -> String {
    let mut used = BTreeSet::new();
    let rdf_type = vocab::rdf("type");
    let has_part = [vocab::o("hasMeasure"), vocab::o("hasFinding")];

    let mut subjects: BTreeMap<NamedNode, Vec<(&NamedNode, &Term)>> = BTreeMap::new();
    let mut parent: BTreeMap<&NamedNode, &NamedNode> = BTreeMap::new();
    for quad in quads {
        let NamedOrBlankNode::NamedNode(subject) = &quad.subject else {
            continue;
        };
        subjects
            .entry(subject.clone())
            .or_default()
            .push((&quad.predicate, &quad.object));
        if has_part.contains(&quad.predicate)
            && let Term::NamedNode(part) = &quad.object
        {
            parent.entry(part).or_insert(subject);
        }
    }

    // A resource sorts by its kind, then its name. A measure or a finding
    // sorts as its observation, measures first, then by its own name.
    let place = |iri: &NamedNode| vocab::split(iri).map_or(usize::MAX, |(kind, _)| kind as usize);
    let mut order: Vec<&NamedNode> = subjects.keys().collect();
    order.sort_by(|a, b| {
        let owner = |iri: &'_ NamedNode| -> NamedNode {
            parent
                .get(iri)
                .filter(|owner| subjects.contains_key(**owner))
                .map_or_else(|| iri.clone(), |owner| (*owner).clone())
        };
        let (owner_a, owner_b) = (owner(a), owner(b));
        place(&owner_a)
            .cmp(&place(&owner_b))
            .then_with(|| natural(owner_a.as_str(), owner_b.as_str()))
            .then_with(|| (*a != &owner_a).cmp(&(*b != &owner_b)))
            .then_with(|| place(a).cmp(&place(b)))
            .then_with(|| natural(a.as_str(), b.as_str()))
    });

    let mut body = String::new();
    for subject in order {
        let mut by_predicate: BTreeMap<(usize, String), Vec<String>> = BTreeMap::new();
        let mut classes = vec![];
        for (predicate, object) in &subjects[subject] {
            let value = match object {
                Term::NamedNode(node) => name(node, &mut used),
                Term::Literal(value) => literal(value, &mut used),
                other => other.to_string(),
            };
            if **predicate == rdf_type {
                classes.push(value);
            } else {
                by_predicate
                    .entry((rank(predicate), name(predicate, &mut used)))
                    .or_default()
                    .push(value);
            }
        }
        let mut lines = vec![];
        classes.sort_by(|a, b| natural(a, b));
        classes.dedup();
        if !classes.is_empty() {
            lines.push(format!("a {}", classes.join(", ")));
        }
        for ((_, predicate), mut values) in by_predicate {
            values.sort_by(|a, b| natural(a, b));
            values.dedup();
            lines.push(format!("{predicate} {}", values.join(" ,\n        ")));
        }
        body.push('\n');
        body.push_str(&name(subject, &mut used));
        body.push(' ');
        body.push_str(&lines.join(" ;\n    "));
        body.push_str(" .\n");
    }

    let mut text = String::from(header);
    if !text.is_empty() {
        text.push('\n');
    }
    for index in used {
        let (prefix, namespace) = vocab::PREFIXES[index];
        text.push_str(&format!("@prefix {prefix}: <{namespace}> .\n"));
    }
    text.push_str(&body);
    text
}

/// Render the statements and check that the text reads back as the same
/// statements, so a file is never written that would load differently.
pub(crate) fn render_checked(file: &RecordFile, quads: &[Quad]) -> Result<String, Error> {
    let text = render(&file.header, quads);
    let wanted: BTreeSet<String> = quads
        .iter()
        .map(|quad| format!("{} {} {}", quad.subject, quad.predicate, quad.object))
        .collect();
    let read: BTreeSet<String> = parse(&text, &file.graph)
        .map_err(|message| Error::Store(format!("{}: {message}", file.relative_path())))?
        .iter()
        .map(|quad| format!("{} {} {}", quad.subject, quad.predicate, quad.object))
        .collect();
    if read == wanted {
        Ok(text)
    } else {
        Err(Error::Store(format!(
            "{} would not read back as it was written, so it was not written",
            file.relative_path()
        )))
    }
}

/// The file a new resource is written to, from what kind of thing it is.
pub(crate) fn home_file(subject: &NamedNode) -> &'static str {
    match vocab::split(subject).map(|(kind, _)| kind) {
        // The people and tools that work on the codebase are described with it.
        Some(Kind::Codebase | Kind::Agent) => CODEBASE_FILE,
        Some(Kind::Observation | Kind::Measure | Kind::Finding) => OBSERVATIONS_FILE,
        _ => INTENTS_FILE,
    }
}

/// The quads of one graph, given as a graph name for comparison.
pub(crate) fn in_graph(quad: &Quad, graph: &NamedNode) -> bool {
    matches!(&quad.graph_name, GraphName::NamedNode(name) if name == graph)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::MemoryFiles;

    fn quads(turtle: &str) -> Vec<Quad> {
        parse(turtle, &vocab::repository_graph("t")).unwrap()
    }

    const SAMPLE: &str = r#"
@prefix o: <https://vetzal.com/ns/observation#> .
@prefix observation: <https://vetzal.com/id/observation/> .
@prefix measure: <https://vetzal.com/id/measure/> .
@prefix finding: <https://vetzal.com/id/finding/> .
@prefix agent: <https://vetzal.com/id/agent/> .
@prefix intent: <https://vetzal.com/id/intent/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
finding:b.10 a o:Finding ; o:kind "owned trait" ; o:value "Clock" .
finding:b.2 a o:Finding ; o:kind "test fake" ; o:path "a/b.rs" ; o:line 23 .
measure:b.1 a o:Measure ; o:name "owned traits" ; o:value 3 .
observation:b a o:Observation ; o:hasFinding finding:b.10, finding:b.2 ;
    o:hasMeasure measure:b.1 ;
    o:of intent:x.y ; o:found o:borneOut ; o:required true ;
    o:observedAt "2026-12-04T12:17:13Z"^^xsd:dateTime ;
    o:note "A \"quoted\" note\nover two lines." .
observation:a a o:Observation ; o:of <http://example.com/odd> .
agent:cmv rdfs:label "cmv"@en .
"#;

    #[test]
    fn a_file_is_written_in_a_fixed_order_with_measures_and_findings_under_their_observation() {
        let text =
            render("# Header.\n", &quads(&SAMPLE.replace("<http://example.com/odd>", "intent:z")));
        let blocks: Vec<&str> = text
            .lines()
            .filter(|line| !line.starts_with([' ', '#', '@']) && !line.is_empty())
            .map(|line| line.split(' ').next().unwrap())
            .collect();
        assert_eq!(
            blocks,
            [
                "observation:a",
                "observation:b",
                "measure:b.1",
                "finding:b.2",
                "finding:b.10",
                "agent:cmv"
            ]
        );
        assert!(text.starts_with("# Header.\n\n@prefix o: "));
        assert!(text.contains("    o:line 23 .\n"));
        assert!(text.contains("    o:required true ;\n"));
        assert!(text.contains("o:hasFinding finding:b.2 ,\n        finding:b.10 .\n"));
        assert!(text.contains("    o:name \"owned traits\" ;\n    o:value 3 .\n"));
        assert!(text.contains("    o:hasMeasure measure:b.1 ;\n    o:hasFinding "));
        assert!(text.contains(r#"o:note "A \"quoted\" note\nover two lines." ;"#));
        assert!(text.contains("rdfs:label \"cmv\"@en .\n"));
        // Only the prefixes the file uses are declared.
        assert!(!text.contains("@prefix k:"));
    }

    #[test]
    fn the_same_statements_in_any_order_give_the_same_text_and_read_back_unchanged() {
        let mut statements = quads(SAMPLE);
        let file = RecordFile::new("t");
        let first = render_checked(&file, &statements).unwrap();
        statements.reverse();
        assert_eq!(render_checked(&file, &statements).unwrap(), first);
        let again = parse(&first, &file.graph).unwrap();
        assert_eq!(render_checked(&file, &again).unwrap(), first);
    }

    #[test]
    fn a_name_that_needs_an_escape_is_written_in_angle_brackets() {
        let odd = Quad::new(
            NamedNode::new_unchecked(format!("{}a/b", Kind::Intent.namespace())),
            vocab::rdfs("label"),
            Literal::new_simple_literal("odd"),
            vocab::repository_graph("t"),
        );
        let text = render_checked(&RecordFile::new("t"), &[odd]).unwrap();
        assert!(text.contains("<https://vetzal.com/id/intent/a/b> rdfs:label \"odd\" .\n"));
    }

    #[test]
    fn the_header_is_the_comment_block_at_the_top() {
        assert_eq!(
            header_of("# One.\n#\n# Two.\n\n# Not header.\n@prefix a: <b> .\n"),
            "# One.\n#\n# Two.\n"
        );
        assert_eq!(header_of("@prefix a: <b> .\n# later\n"), "");
    }

    #[test]
    fn a_blank_node_is_refused_with_a_reason() {
        let error =
            parse("[] <http://example.com/p> 1 .", &vocab::repository_graph("t")).unwrap_err();
        assert!(error.contains("blank nodes"));
    }

    #[test]
    fn a_path_outside_the_intent_folder_is_refused() {
        let files = MemoryFiles::default();
        let path_of = |stem: &str| path_of(&files, Path::new("/repo"), stem);
        // The first save makes the folders.
        assert_eq!(path_of("codebase").unwrap(), Path::new("/repo/.intent/codebase.ttl"));
        assert_eq!(path_of("notes/a").unwrap(), Path::new("/repo/.intent/notes/a.ttl"));
        let refused = |stem: &str| {
            assert_eq!(
                path_of(stem).unwrap_err().to_string(),
                format!(
                    "'{stem}' is not a file in the repository's .intent folder, so nothing was written."
                )
            );
        };
        for bad in ["../escape", "/etc/passwd", "a/../../b", "", "./a"] {
            refused(bad);
        }
        for target in ["/outside", "/nowhere"] {
            files.put_folder("/outside");
            files.put_link("/repo/.intent", target);
            refused("codebase");
        }
    }

    #[test]
    fn numbers_inside_names_sort_by_value() {
        let mut names = vec!["x.10", "x.2", "x.1", "a"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["a", "x.1", "x.2", "x.10"]);
    }
}
