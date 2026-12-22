//! The language packs of a catalogue: how each language checks the general
//! intents.
//!
//! An intent says what to do, and a pack says how one language is checked for
//! it. So a language is added without a change to a shared intent. A pack is
//! `packs/<ecosystem>/pack.toml`, and its folder names the language. Its
//! checks are evidence of the intents they name, and are no part of what those
//! intents ask.
use crate::{
    catalogue::{Fault, MISSING, lint_faults, plain},
    domain::folders_of_key,
    ecosystems,
    error::Error,
    projection::{self, CatalogueFile, Emitter, Evidence, Projected, ProjectedRecord},
    record_homes::RecordHomes,
    vocab,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// The only field of a pack: the list of its checks.
const CHECKS: &str = "checks";

/// An entry as it is written. Any field may be left out here, and no other is
/// known.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    intent: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    description: Option<String>,
    required: Option<bool>,
    /// Read only to say that the folder of the pack is the place for it.
    language: Option<String>,
    run: Option<String>,
    tool: Option<String>,
    rules: Option<Vec<String>>,
}

/// One check of a pack.
pub(crate) struct PackCheck {
    /// Its place in the file, from 1.
    pub(crate) number: usize,
    /// The key of the intent it checks.
    intent: Option<String>,
    /// True when the entry says a language itself.
    says_language: bool,
    /// What the entry says, with the language of the pack.
    pub(crate) evidence: Evidence,
}

impl PackCheck {
    /// The full name of a field of the entry.
    pub(crate) fn field(&self, name: &str) -> String {
        format!("{CHECKS}[{}].{name}", self.number)
    }

    /// True when the entry names a check that can be looked for.
    pub(crate) fn names_check(&self) -> bool {
        let Evidence { run, tool, .. } = &self.evidence;
        let blank_run = run.as_ref().is_some_and(|run| run.trim().is_empty());
        self.evidence.check().is_some() && !(blank_run && tool.is_none())
    }
}

/// What a pack is read beside. An entry is left out when it does not fit it.
#[derive(Default)]
pub(crate) struct Known {
    /// The file of every record of the catalogue.
    pub(crate) homes: RecordHomes,
    /// The ecosystems that the catalogue declares. `None` when it has no
    /// declaration that can be read.
    pub(crate) ecosystems: Option<BTreeSet<String>>,
}

/// The path of the file of a pack, which only a person changes.
fn path(pack: &str) -> String {
    CatalogueFile::Pack(pack.into()).path()
}

/// Why an edit of what a pack says is refused.
pub(crate) fn written_by_hand(pack: &str) -> Error {
    Error::Command(format!(
        "That check is from the {pack} pack, which is written by hand, so nothing was changed. Change {} instead.",
        path(pack)
    ))
}

/// The folder of a pack is no ecosystem.
pub(crate) fn undeclared(pack: &str) -> Fault {
    Fault::of_file(
        format!(
            "The pack is in the folder '{pack}', and {} declares no ecosystem of that name.",
            ecosystems::FILE
        ),
        format!("Add a table [{pack}] there, or rename the folder."),
    )
}

/// The checks of a pack that can be read, with a fault for each part that
/// cannot. Fails when the text is not TOML.
pub(crate) fn read(pack: &str, text: &str) -> Result<(Vec<PackCheck>, Vec<Fault>), Fault> {
    let fields: toml::Table =
        toml::from_str(text).map_err(|error| Fault::not_toml(text, &error))?;
    let (mut checks, mut faults) = (vec![], vec![]);
    for (name, value) in fields {
        if name != CHECKS {
            faults.push(Fault::in_field(
                name,
                "A pack has no such field.",
                "Take it out. A pack has [[checks]] and nothing else.",
            ));
            continue;
        }
        let toml::Value::Array(entries) = value else {
            faults.push(Fault::in_field(
                name,
                "It is not a list of checks.",
                "Write each check under [[checks]].",
            ));
            continue;
        };
        for (index, entry) in entries.into_iter().enumerate() {
            let number = index + 1;
            match entry.try_into::<Written>() {
                Ok(entry) => checks.push(PackCheck {
                    number,
                    intent: entry.intent,
                    says_language: entry.language.is_some(),
                    evidence: Evidence {
                        kind: entry.kind,
                        description: entry.description,
                        required: entry.required,
                        language: Some(pack.to_owned()),
                        run: entry.run,
                        tool: entry.tool,
                        rules: entry.rules,
                    },
                }),
                Err(error) => faults.push(Fault::in_field(
                    format!("{CHECKS}[{number}]"),
                    format!("It cannot be read: {}", plain(error.message())),
                    "A check has intent, type, description, required, and run, or tool with rules in place of run.",
                )),
            }
        }
    }
    Ok((checks, faults))
}

/// Why the intent that an entry names cannot be one that a pack checks.
fn intent_fault(field: String, intent: Option<&String>, known: &Known) -> Option<Fault> {
    let Some(key) = intent.filter(|key| !key.trim().is_empty()) else {
        return Some(Fault::in_field(
            field,
            MISSING,
            "Add intent = \"KEY\". It is the path of the intent's file under intents, without .toml.",
        ));
    };
    if projection::intent_iri(key).is_err() {
        return Some(Fault::in_field(
            field,
            format!("'{key}' is not the key of a record."),
            projection::TARGET,
        ));
    }
    if !known.homes.has(key) {
        return Some(Fault::in_field(
            field,
            format!("The catalogue has no intent '{key}'."),
            projection::TARGET,
        ));
    }
    let folder = folders_of_key(key).pop()?;
    Some(Fault::in_field(
        field,
        format!(
            "'{key}' is not general: it is in the folder '{folder}'. A pack checks general intents."
        ),
        format!(
            "Put the check in the evidence of {}, with its language.",
            known.homes.file(key).path()
        ),
    ))
}

/// Why an entry is left out. Empty when it is used.
fn faults_of(check: &PackCheck, known: &Known) -> Vec<Fault> {
    let mut faults: Vec<Fault> = intent_fault(check.field("intent"), check.intent.as_ref(), known)
        .into_iter()
        .collect();
    if check.says_language {
        faults.push(Fault::in_field(
            check.field("language"),
            "The folder of the pack says the language.",
            "Take it out. A check for another language goes in the pack of that language.",
        ));
    }
    if !check.names_check() {
        if check.evidence.tool.is_some() || check.evidence.rules.is_some() {
            faults.extend(lint_faults(&check.evidence, |name| check.field(name)));
        } else {
            faults.push(Fault::in_field(
                check.field("run"),
                "The entry names no check.",
                "Add run = \"packs/LANGUAGE/checks/NAME\", or add tool = \"LINTER\" and rules = [\"RULE\"].",
            ));
        }
    }
    faults
}

/// Project the checks of a pack. A check is named by the pack, the intent and
/// its place among the checks that the pack has of that intent, so an entry for
/// another intent gives it no new name. One that is left out keeps its place.
pub(crate) fn project(pack: &str, checks: &[PackCheck], known: &Known) -> Projected {
    let mut refused = vec![];
    if known.ecosystems.as_ref().is_some_and(|declared| !declared.contains(pack)) {
        refused.push(undeclared(pack));
    } else if let Err(error) = vocab::mint(vocab::Kind::Graph, &[pack]) {
        refused.push(Fault::of_file(format!("{error}."), "Rename the folder."));
    }
    let graph = vocab::pack_graph(pack);
    let mut out = Emitter::new(graph.clone());
    let mut skipped = vec![];
    let mut places: BTreeMap<&str, usize> = BTreeMap::new();
    for check in checks {
        let place = check.intent.as_deref().map(|intent| {
            let place = places.entry(intent).or_default();
            *place += 1;
            (intent, *place)
        });
        let faults = faults_of(check, known);
        if let (Some((key, place)), true) = (place, faults.is_empty())
            && let Ok(intent) = projection::intent_iri(key)
        {
            let node = vocab::pack_evidence(pack, key, place);
            projection::evidence_requirement(&mut out, &node, &check.evidence);
            out.add(&node, vocab::i("evidenceOf"), intent);
        }
        skipped.extend(faults);
    }
    out.provenance(&graph, path(pack));
    Projected {
        quads: out.quads,
        refused,
        skipped,
    }
}

/// Project the text of one pack. Fails with the reason when none of it can be
/// used. Every part that is left out is a warning.
pub(crate) fn project_pack(
    pack: &str,
    text: &str,
    known: &Known,
) -> Result<ProjectedRecord, String> {
    let (checks, unread) = read(pack, text).map_err(|fault| fault.what)?;
    let mut projected = project(pack, &checks, known);
    projected.skipped.splice(0..0, unread);
    for fault in &mut projected.skipped {
        let field = fault.field.as_deref().unwrap_or_default();
        fault.what = format!("{field} is left out. {}", fault.what);
    }
    projected.or_refused(&path(pack))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxigraph::model::{NamedOrBlankNode, Quad, Term};

    fn known() -> Known {
        let mut homes = RecordHomes::default();
        for key in ["team/a", "team/b", "team/rust/c"] {
            let file = CatalogueFile::Intent {
                pack: None,
                key: key.into(),
            };
            assert!(homes.take(&file).is_ok());
        }
        Known {
            homes,
            ecosystems: Some(["rust".to_owned()].into()),
        }
    }

    fn projected(text: &str) -> ProjectedRecord {
        project_pack("rust", text, &known()).unwrap()
    }

    /// Each check as "name -> intent".
    fn links(quads: &[Quad]) -> Vec<String> {
        let name = |iri: &str| iri.rsplit_once('/').unwrap().1.to_owned();
        quads
            .iter()
            .filter(|quad| quad.predicate == vocab::i("evidenceOf"))
            .map(|quad| match (&quad.subject, &quad.object) {
                (NamedOrBlankNode::NamedNode(check), Term::NamedNode(intent)) => {
                    format!("{} -> {}", name(check.as_str()), name(intent.as_str()))
                }
                other => unreachable!("only named things are linked: {other:?}"),
            })
            .collect()
    }

    fn check(intent: &str, more: &str) -> String {
        format!("[[checks]]\nintent = '{intent}'\n{more}\n")
    }

    #[test]
    fn a_check_is_named_by_its_place_among_those_of_its_intent() {
        let (a, b) = (check("team/a", "run = 'checks/a'"), check("team/b", "run = 'checks/b'"));
        let of_a = [
            "packs.rust.team.a.1 -> team.a",
            "packs.rust.team.a.2 -> team.a",
        ];
        assert_eq!(links(&projected(&format!("{a}{a}")).quads), of_a);
        let with_another = links(&projected(&format!("{b}{a}{b}{a}")).quads);
        assert!(of_a.iter().all(|link| with_another.contains(&(*link).to_owned())));
        assert_eq!(with_another.len(), 4);
        // One that is left out keeps its place too.
        let broken = check("team/a", "");
        let read = projected(&format!("{broken}{a}"));
        assert_eq!(links(&read.quads), ["packs.rust.team.a.2 -> team.a"]);
    }

    #[test]
    fn an_entry_at_fault_is_left_out_alone_and_says_why() {
        let good = check("team/b", "run = 'checks/b'");
        for (entry, why) in [
            ("[[checks]]\nrun = 'x'\n".into(), "checks[1].intent is left out. It is missing"),
            (check(" ", "run = 'x'"), "checks[1].intent is left out. It is missing"),
            (check("a b", "run = 'x'"), "'a b' is not the key of a record."),
            (check("packs/a", "run = 'x'"), "'packs/a' is not the key of a record."),
            (check("team/gone", "run = 'x'"), "The catalogue has no intent 'team/gone'."),
            (check("team/rust/c", "run = 'x'"), "it is in the folder 'rust'"),
            (
                check("team/a", "run = 'x'\nlanguage = 'rust'"),
                "checks[1].language is left out.",
            ),
            (check("team/a", ""), "checks[1].run is left out. The entry names no check."),
            (check("team/a", "run = ' '"), "The entry names no check."),
            (check("team/a", "tool = 'clippy'"), "names a linter and none of its rules"),
            (check("team/a", "rules = ['panic']"), "does not name the linter"),
            (check("team/a", "run = 5"), "checks[1] is left out. It cannot be read: "),
            (check("team/a", "run = 'x'\nweight = 5"), "unknown field `weight`"),
        ] {
            let read = projected(&format!("{entry}{good}"));
            assert_eq!(links(&read.quads), ["packs.rust.team.b.1 -> team.b"], "{entry}");
            assert_eq!(read.warnings.len(), 1, "{entry}: {:?}", read.warnings);
            assert!(read.warnings[0].starts_with("packs/rust/pack.toml: "));
            assert!(read.warnings[0].contains(why), "{entry}: {:?}", read.warnings);
        }
    }

    #[test]
    fn a_field_that_a_pack_does_not_have_hides_no_check() {
        let good = check("team/a", "tool = 'clippy'\nrules = ['panic']");
        let read = projected(&format!("version = 1\n{good}"));
        assert_eq!(links(&read.quads).len(), 1);
        assert_eq!(
            read.warnings,
            ["packs/rust/pack.toml: version is left out. A pack has no such field."]
        );
        let read = projected("checks = 'none'");
        assert_eq!(
            read.warnings,
            ["packs/rust/pack.toml: checks is left out. It is not a list of checks."]
        );
        assert!(projected("").warnings.is_empty());
    }

    #[test]
    fn a_pack_that_is_no_ecosystem_or_not_toml_cannot_be_used() {
        let text = check("team/a", "run = 'x'");
        assert_eq!(
            project_pack("fortran", &text, &known()).unwrap_err(),
            "The pack is in the folder 'fortran', and ecosystems.toml declares no ecosystem of that name."
        );
        let undeclared = Known {
            ecosystems: None,
            ..known()
        };
        assert!(project_pack("fortran", &text, &undeclared).is_ok());
        assert_eq!(
            project_pack("c++", &text, &undeclared).unwrap_err(),
            "'c++' cannot be an identifier: use letters, digits, '_' and '-' only."
        );
        let error = project_pack("rust", "a = 1\nchecks = what", &known()).unwrap_err();
        assert!(error.starts_with("Line 2 is not valid TOML: "), "{error}");
    }
}
