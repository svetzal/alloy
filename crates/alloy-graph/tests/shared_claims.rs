//! The claims of a catalogue that have a file of their own: what the files
//! say, what is wrong with them, and what each edit does to them. Every
//! catalogue here is in memory.
#![expect(
    clippy::panic,
    clippy::unwrap_used,
    reason = "a helper of a test stops it by failing"
)]
mod common;

use alloy_graph::{
    Draft, Error, GraphStore, Inputs, Written,
    catalogue::{self, Problem},
    domain::{
        ClaimKind,
        commands::{Command, stage},
        shared::NewClaim,
    },
    files::{FileGateway, MemoryFiles},
    model::NamedNode,
    vocab::{self, Kind},
};
use common::{CountingIds, ask, environment_on};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const GENERAL: &str = "craftsperson/isolate-functional-core";
const RUST: &str = "craftsperson/rust/isolate-functional-core";
const SPARSE: &str = "craftsperson/rust/sparse";

const PURPOSE: &str = "comprehension/purpose";
const UNDERSTANDING: &str = "comprehension/understanding";

const UNDERSTANDING_TEXT: &str = "kind = \"threat\"
text = \"Code that is hard to understand is hard to change.\"
";

/// A claim file that a person laid out in their own way.
const PURPOSE_TEXT: &str = "# The first thing that a reader needs.
kind = 'threat'
text = \"A reader cannot tell what the code is for.\" # or what it means
case_of = [
  \"comprehension/understanding\", # the broadest
]
";

const CHANGE_TEXT: &str = "kind = \"expectation\"
text = \"People will change code they did not write.\"
";

fn intent(key: &str) -> NamedNode {
    vocab::instance(Kind::Intent, &[key])
}

fn own(key: &str, slot: &str) -> NamedNode {
    vocab::instance(Kind::Claim, &[key, slot])
}

fn shared(key: &str) -> NamedNode {
    vocab::shared_claim(key).unwrap()
}

fn new_claim(key: &str, text: &str, case_of: &[&str]) -> Command {
    Command::CreateClaim(Box::new(NewClaim {
        key: key.into(),
        kind: ClaimKind::Threat,
        text: text.into(),
        case_of: case_of.iter().map(|key| shared(key)).collect(),
        cases: vec![],
    }))
}

fn uses(key: &str, claim: &str) -> Command {
    Command::UseClaim {
        intent: intent(key),
        claim: shared(claim),
    }
}

fn reword(claim: &str, text: &str) -> Command {
    Command::SetClaimText {
        claim: shared(claim),
        text: text.into(),
    }
}

/// A catalogue that is open. A test holds the files too, and changes them as
/// a person with an editor would.
struct Desk {
    files: MemoryFiles,
    inputs: Inputs,
    store: GraphStore,
    ids: CountingIds,
}

impl Desk {
    /// The fixture catalogue with three claim files.
    fn new() -> Self {
        Self::with(&[
            ("claims/comprehension/purpose.toml", PURPOSE_TEXT),
            ("claims/comprehension/understanding.toml", UNDERSTANDING_TEXT),
            ("claims/general/others-change-code.toml", CHANGE_TEXT),
        ])
    }

    /// The fixture catalogue with these files.
    fn with(more: &[(&str, &str)]) -> Self {
        let (files, atlas) = (common::fixtures_in_memory(), common::atlas());
        for (path, text) in more {
            files.put(atlas.join(path), *text);
        }
        let inputs = Inputs {
            atlas: Some(atlas),
            editable: true,
            repository: None,
        };
        let store = GraphStore::build(&inputs, environment_on(&files)).unwrap();
        Self {
            files,
            inputs,
            store,
            ids: common::ids(9),
        }
    }

    /// The root of the catalogue that is open.
    fn atlas(&self) -> &Path {
        self.inputs.atlas.as_deref().unwrap()
    }

    fn path(&self, file: &str) -> PathBuf {
        self.atlas().join(file)
    }

    fn text(&self, file: &str) -> String {
        self.files.read(&self.path(file)).unwrap()
    }

    /// Write a file by hand.
    fn put(&self, file: &str, text: &str) {
        self.files.put(self.path(file), text);
    }

    /// Everything there is, by path: where it leads, and its text when it is
    /// a file.
    fn everything(&self) -> BTreeMap<PathBuf, (Option<PathBuf>, Option<String>)> {
        self.files
            .walk(Path::new("/"), Box::new(|_, _| false))
            .into_iter()
            .map(|entry| {
                let leads_to = self.files.resolve(&entry.path).ok();
                let text = self.files.read(&entry.path).ok();
                (entry.path, (leads_to, text))
            })
            .collect()
    }

    fn reopen(&mut self) {
        self.store = GraphStore::build(&self.inputs, environment_on(&self.files)).unwrap();
    }

    /// Change one text of a file by hand.
    fn rewrite(&mut self, file: &str, from: &str, to: &str) {
        let before = self.text(file);
        assert!(before.contains(from), "{file} has no {from}");
        self.put(file, &before.replacen(from, to, 1));
        self.reopen();
    }

    /// Give a record of the fixture more lines at its top.
    fn prepend(&mut self, key: &str, lines: &str) {
        let file = record(key);
        let text = self.text(&file);
        self.put(&file, &format!("{lines}{text}"));
        self.reopen();
    }

    fn stage(&self, commands: &[Command]) -> Result<Draft, Error> {
        let mut draft = Draft::default();
        for command in commands {
            let model = self.store.domain().unwrap().with_draft(&draft);
            stage(command, &model, &self.ids, &mut draft)?;
        }
        Ok(draft)
    }

    /// Why a command is refused when it is staged.
    #[track_caller]
    fn refuses(&self, command: Command) -> String {
        self.stage(&[command]).unwrap_err().to_string()
    }

    /// Save, and give the lines that went and came in each file.
    #[track_caller]
    fn save(&mut self, commands: &[Command]) -> Vec<(String, Vec<String>)> {
        let read = |desk: &Self, file: &str| desk.files.read(&desk.path(file)).unwrap_or_default();
        let draft = self.stage(commands).unwrap();
        let planned = self.store.would_write(&draft).unwrap();
        let before: Vec<String> = planned.catalogue.iter().map(|file| read(self, file)).collect();
        let written: Written = self.store.commit(&draft).unwrap();
        assert_eq!(written, planned);
        let live = common::quads(&self.store);
        self.reopen();
        assert_eq!(live, common::quads(&self.store), "a rebuild gives the same");
        assert_eq!(self.problems(), [], "a save leaves the catalogue sound");
        planned
            .catalogue
            .into_iter()
            .zip(before)
            .map(|(file, before)| {
                let lines = changed(&before, &read(self, &file));
                (file, lines)
            })
            .collect()
    }

    /// The problems with the shared claims. The fixture has others.
    fn problems(&self) -> Vec<Problem> {
        let first = examine_fixture();
        let mut problems = catalogue::examine(&self.files, self.atlas()).unwrap().problems;
        problems.retain(|problem| !first.contains(problem));
        problems
    }
}

fn examine_fixture() -> Vec<Problem> {
    catalogue::examine(&common::fixtures_in_memory(), &common::atlas())
        .unwrap()
        .problems
}

fn record(key: &str) -> String {
    format!("intents/{key}.toml")
}

/// The lines that went, each after a `-`, and that came, each after a `+`.
fn changed(before: &str, after: &str) -> Vec<String> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let rest = old.len().min(new.len()) - start;
    let end = old.iter().rev().zip(new.iter().rev()).take(rest).take_while(|(a, b)| a == b);
    let end = end.count();
    let gone = old[start..old.len() - end].iter().map(|line| format!("-{line}"));
    let came = new[start..new.len() - end].iter().map(|line| format!("+{line}"));
    gone.chain(came).collect()
}

fn lines(file: &str, lines: &[&str]) -> (String, Vec<String>) {
    (file.into(), lines.iter().map(|line| (*line).to_owned()).collect())
}

// What the files say.

#[test]
fn a_claim_file_is_a_claim_that_intents_and_other_threats_name() {
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    let model = desk.store.domain().unwrap();
    let view = model.claim(&shared(PURPOSE)).unwrap();
    assert_eq!(view.text.value, "A reader cannot tell what the code is for.");
    assert_eq!((view.kind, view.stands_alone), (ClaimKind::Threat, true));
    assert_eq!(view.depended_on_by.len(), 1);
    assert_eq!(model.intent(&intent(GENERAL)).unwrap().reasons[0].claim, shared(PURPOSE));
    // The claim file is where each statement comes from.
    assert!(ask(
        &desk.store,
        "ASK { GRAPH <https://vetzal.com/id/graph/claims.comprehension.purpose> {
            <https://vetzal.com/id/claim/claims.comprehension.purpose> k:caseOf <https://vetzal.com/id/claim/claims.comprehension.understanding> ;
                dcterms:replaces <https://vetzal.com/id/claim/craftsperson.isolate-functional-core.threat> } }"
    ));
    assert!(ask(
        &desk.store,
        "ASK { <https://vetzal.com/id/claim/craftsperson.isolate-functional-core.threat>
            k:wordingAtMerge \"Logic tangled with effects is slow and fragile to test.\" ;
            k:rewordedAs \"A reader cannot tell what the code is for.\" .
            FILTER NOT EXISTS {
                <https://vetzal.com/id/claim/craftsperson.isolate-functional-core.threat> k:statement ?text } }"
    ));
}

#[test]
fn a_change_of_a_claim_file_is_an_edit_of_that_claim_and_of_no_intent_that_uses_it() {
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    let saved = desk.store.domain().unwrap();
    for command in [
        reword(PURPOSE, "Nobody can tell what the code is for."),
        Command::UnmarkCaseOf {
            threat: shared(PURPOSE),
            broader: shared(UNDERSTANDING),
        },
    ] {
        let model = saved.with_draft(&desk.stage(&[command]).unwrap());
        let edited = model.claim_rows().iter().filter(|row| row.edited);
        assert_eq!(edited.map(|row| &row.iri).collect::<Vec<_>>(), [&shared(PURPOSE)]);
        assert!(model.intent_rows().iter().all(|row| !row.edited));
    }
}

#[test]
fn no_intent_can_have_the_name_of_a_claim_file() {
    let mut desk = Desk::new();
    let text = desk.text(&record(SPARSE));
    desk.put("intents/claims/comprehension/purpose.toml", &text);
    desk.reopen();
    assert_eq!(desk.store.domain().unwrap().claim(&shared(PURPOSE)).unwrap().text.value, {
        "A reader cannot tell what the code is for."
    });
    let problems = desk.problems();
    assert!(
        problems.iter().any(|problem| {
            problem.file == "intents/claims/comprehension/purpose.toml" && problem.field.is_none()
        }),
        "{problems:?}"
    );
}

#[test]
fn a_claim_that_nothing_uses_is_no_problem() {
    let desk = Desk::new();
    assert_eq!(desk.problems(), []);
    let examined = catalogue::examine(&desk.files, desk.atlas()).unwrap();
    assert_eq!((examined.claims, examined.records), (3, 6));
}

#[test]
fn a_claim_file_that_cannot_be_used_is_reported_and_the_rest_still_loads() {
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    desk.put("claims/comprehension/purpose.toml", "kind = ");
    desk.reopen();
    let failures = &desk.store.report().parse_failures;
    assert!(
        failures
            .iter()
            .any(|failure| failure.path == "claims/comprehension/purpose.toml"),
        "{failures:?}"
    );
    let warnings = desk.store.report().warnings.join("\n");
    assert!(warnings.contains(GENERAL), "{warnings}");
    let model = desk.store.domain().unwrap();
    let view = model.intent(&intent(GENERAL)).unwrap();
    assert_eq!(view.title.value, "Isolate the functional core");
    assert!(view.reasons.iter().all(|reason| reason.kind != ClaimKind::Threat));
    assert!(model.claim(&shared(UNDERSTANDING)).is_some());
    let files: Vec<String> = desk
        .problems()
        .into_iter()
        .map(|problem| format!("{} {}", problem.file, problem.field.unwrap_or_default()))
        .collect();
    assert_eq!(
        files,
        [
            "claims/comprehension/purpose.toml ",
            "intents/craftsperson/isolate-functional-core.toml threat.claim"
        ]
    );
}

// What is wrong with them.

const PURPOSE_FILE: &str = "claims/comprehension/purpose.toml";
const UNDERSTANDING_FILE: &str = "claims/comprehension/understanding.toml";

const NAME_ONE: &str = "Name a claim by the path of its file under claims, without .toml.";

/// A file, a text in it, what is put in its place, and the problems that this gives.
type Mistake<'a> = (&'a str, &'a str, String, Vec<[&'a str; 4]>);

/// Fails when a mistake is not told with its place and a way to correct it.
#[track_caller]
fn each_is_told(mistakes: Vec<Mistake<'_>>) {
    for (file, from, to, expected) in mistakes {
        let mut desk = Desk::new();
        desk.rewrite(file, from, &to);
        assert_eq!(told(&desk.problems()), expected, "{to}");
    }
}

#[test]
fn a_claim_file_needs_a_kind_and_a_text() {
    each_is_told(vec![
        (
            PURPOSE_FILE,
            "kind = 'threat'",
            "kind = 'reason'".into(),
            vec![[
                PURPOSE_FILE,
                "kind",
                "'reason' is not a kind of claim.",
                "Use one of these: threat, expectation, tradeoff.",
            ]],
        ),
        (
            PURPOSE_FILE,
            "kind = 'threat'\n",
            String::new(),
            vec![[
                PURPOSE_FILE,
                "kind",
                "It is missing or empty.",
                "Use one of these: threat, expectation, tradeoff.",
            ]],
        ),
        (
            PURPOSE_FILE,
            "text = \"A reader cannot tell what the code is for.\"",
            "text = \" \"".into(),
            vec![[
                PURPOSE_FILE,
                "text",
                "It is missing or empty.",
                "Add text = \"TEXT\".",
            ]],
        ),
    ]);
}

#[test]
fn a_claim_file_names_only_broader_threats() {
    each_is_told(vec![
        (
            PURPOSE_FILE,
            "\"comprehension/understanding\"",
            "\"comprehension/none\"".into(),
            vec![[
                PURPOSE_FILE,
                "case_of[1]",
                "The catalogue has no claim 'comprehension/none'.",
                NAME_ONE,
            ]],
        ),
        (
            PURPOSE_FILE,
            "\"comprehension/understanding\"",
            "\"purpose\"".into(),
            vec![[
                PURPOSE_FILE,
                "case_of[1]",
                "'purpose' is not the key of a claim.",
                NAME_ONE,
            ]],
        ),
        (
            PURPOSE_FILE,
            "\"comprehension/understanding\"",
            "\"general/others-change-code\"".into(),
            vec![[
                PURPOSE_FILE,
                "case_of[1]",
                "'general/others-change-code' is an expectation, and this has to be a threat.",
                "Name a claim file with kind = \"threat\".",
            ]],
        ),
        (
            PURPOSE_FILE,
            "\"comprehension/understanding\"",
            "\"comprehension/purpose\"".into(),
            vec![[
                PURPOSE_FILE,
                "case_of[1]",
                "The threat is a case of itself.",
                "Name the broader threat, or take this out.",
            ]],
        ),
        (
            PURPOSE_FILE,
            "kind = 'threat'",
            "kind = 'tradeoff'".into(),
            vec![[
                PURPOSE_FILE,
                "case_of",
                "Only a threat can be a case of a broader threat.",
                "Take it out.",
            ]],
        ),
        (
            UNDERSTANDING_FILE,
            "kind = \"threat\"\n",
            "kind = \"threat\"\ncase_of = [\"comprehension/purpose\"]\n".into(),
            vec![
                [
                    PURPOSE_FILE,
                    "case_of[1]",
                    "The threat is a case of itself: comprehension/purpose, then comprehension/understanding, then comprehension/purpose.",
                    "Take out the link that goes from the broader threat to the narrower one.",
                ],
                [
                    UNDERSTANDING_FILE,
                    "case_of[1]",
                    "The threat is a case of itself: comprehension/understanding, then comprehension/purpose, then comprehension/understanding.",
                    "Take out the link that goes from the broader threat to the narrower one.",
                ],
            ],
        ),
    ]);
}

#[test]
fn a_record_names_only_claims_that_fit_its_field() {
    let general = record(GENERAL);
    let own_threat = "threat = \"Logic tangled with effects is slow and fragile to test.\"";
    each_is_told(vec![
        (
            &general,
            own_threat,
            "threat = { claim = \"comprehension/none\" }".into(),
            vec![[
                &general,
                "threat.claim",
                "The catalogue has no claim 'comprehension/none'.",
                NAME_ONE,
            ]],
        ),
        (
            &general,
            own_threat,
            "threat = { claim = \"general/others-change-code\" }".into(),
            vec![[
                &general,
                "threat.claim",
                "'general/others-change-code' is an expectation, and this has to be a threat.",
                "Name a claim file with kind = \"threat\".",
            ]],
        ),
        (
            &general,
            own_threat,
            format!("{own_threat}\nthreat_case_of = [\"comprehension/purpose\", \"no key\"]"),
            vec![[
                &general,
                "threat_case_of[2]",
                "'no key' is not the key of a claim.",
                NAME_ONE,
            ]],
        ),
    ]);
}

/// The file, the field, the problem and the way to correct it.
fn told(problems: &[Problem]) -> Vec<[&str; 4]> {
    problems
        .iter()
        .map(|one| {
            [
                one.file.as_str(),
                one.field.as_deref().unwrap_or_default(),
                one.problem.as_str(),
                one.fix.as_str(),
            ]
        })
        .collect()
}

#[test]
fn a_record_links_its_own_threat_and_nothing_else() {
    // A claim file says itself what it is a case of.
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    desk.prepend(GENERAL, "threat_case_of = [\"comprehension/understanding\"]\n");
    let problems = desk.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].field.as_deref(), Some("threat_case_of"));
    assert!(problems[0].fix.contains("claims/comprehension/purpose.toml"), "{problems:?}");
    assert!(desk.store.domain().unwrap().claim(&own(GENERAL, "threat")).is_none());

    // The record with one field has no threat at all.
    let mut desk = Desk::new();
    desk.prepend(SPARSE, "threat_case_of = [\"comprehension/purpose\"]\n");
    let problems = desk.problems();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].field.as_deref(), Some("threat_case_of"));
}

#[test]
fn a_table_for_a_claim_holds_the_name_of_a_claim_file() {
    for table in [
        "{ claim = \"comprehension/purpose\", text = \"More.\" }",
        "{ text = \"More.\" }",
        "{ claim = 3 }",
        "{}",
    ] {
        let mut desk = Desk::new();
        let threat = "\"Logic tangled with effects is slow and fragile to test.\"";
        desk.rewrite(&record(GENERAL), threat, table);
        let problems = desk.problems();
        assert_eq!(problems.len(), 1, "{table}: {problems:?}");
        assert_eq!(problems[0].field.as_deref(), Some("threat"));
        assert!(problems[0].problem.starts_with("It cannot be read: "), "{problems:?}");
    }
}

#[test]
fn old_words_are_those_of_an_intent_that_uses_the_claim() {
    let entry = |intent: &str, rest: &str| format!("\n[[reworded]]\nintent = \"{intent}\"\n{rest}");
    let words = "was = \"Old.\"\nas = \"A reader cannot tell what the code is for.\"\n";
    let none = "The catalogue has no intent 'craftsperson/none'.";
    let unused = "'craftsperson/rust/isolate-functional-core' does not use this claim.";
    let twice = "There is an entry for 'craftsperson/isolate-functional-core' already.";
    for (entry, field, problem) in [
        (entry("craftsperson/none", words), "reworded[2].intent", none),
        (entry(RUST, words), "reworded[2].intent", unused),
        (entry(GENERAL, words), "reworded[2].intent", twice),
        (entry(GENERAL, "was = \"Old.\"\n"), "reworded[2].as", "It is missing or empty."),
        (
            entry("No key!", words),
            "reworded[2].intent",
            "'No key!' is not the key of a record.",
        ),
    ] {
        let mut desk = Desk::new();
        desk.save(&[uses(GENERAL, PURPOSE)]);
        let file = "claims/comprehension/purpose.toml";
        let text = desk.text(file);
        desk.put(file, &(text + &entry));
        let problems = desk.problems();
        let found = problems.iter().find(|one| one.field.as_deref() == Some(field));
        assert_eq!(found.map(|one| one.problem.as_str()), Some(problem), "{problems:?}");
        assert!(problems.iter().all(|one| one.file == file), "{problems:?}");
    }
}

// What an edit does to the files.

#[test]
fn a_new_claim_is_a_new_file_and_nothing_else_changes() {
    let mut desk = Desk::new();
    let saved = desk.save(&[new_claim(
        "comprehension/inner/cause",
        "The \"why\" is lost.",
        &[PURPOSE, UNDERSTANDING],
    )]);
    assert_eq!(saved.len(), 1);
    assert_eq!(
        desk.text("claims/comprehension/inner/cause.toml"),
        "kind = \"threat\"
text = \"The \\\"why\\\" is lost.\"
case_of = [\"comprehension/purpose\", \"comprehension/understanding\"]
"
    );
}

#[test]
fn a_catalogue_without_claims_gets_its_first_one() {
    let mut desk = Desk::with(&[]);
    assert!(!desk.files.is_there(&desk.path("claims")));
    let saved = desk.save(&[
        new_claim(UNDERSTANDING, "Code is hard to follow.", &[]),
        Command::MarkCaseOf {
            threat: own(GENERAL, "threat"),
            broader: shared(UNDERSTANDING),
        },
    ]);
    assert_eq!(
        saved[1],
        lines(&record(GENERAL), &["+threat_case_of = [\"comprehension/understanding\"]"])
    );
}

#[test]
fn what_a_person_wrote_in_a_claim_file_stays() {
    let mut desk = Desk::new();
    let file = "claims/comprehension/purpose.toml";
    let saved = desk.save(&[reword(PURPOSE, "A reader is lost.")]);
    assert_eq!(
        saved,
        [lines(
            file,
            &[
                "-text = \"A reader cannot tell what the code is for.\" # or what it means",
                "+text = \"A reader is lost.\" # or what it means",
            ]
        )]
    );
    let broader = new_claim("general/cost", "Change costs more than it should.", &[]);
    let mark = Command::MarkCaseOf {
        threat: shared(PURPOSE),
        broader: shared("general/cost"),
    };
    let saved = desk.save(&[broader, mark]);
    assert_eq!(saved[0], lines(file, &["+  \"general/cost\","]));
    let unmark = |broader| Command::UnmarkCaseOf {
        threat: shared(PURPOSE),
        broader: shared(broader),
    };
    let saved = desk.save(&[unmark("general/cost")]);
    assert_eq!(saved, [lines(file, &["-  \"general/cost\","])]);
    // The last one takes the field with it.
    desk.save(&[unmark(UNDERSTANDING)]);
    assert!(!desk.text(file).contains("case_of"), "{}", desk.text(file));
}

#[test]
fn an_intent_that_leaves_a_claim_and_takes_it_again_has_one_entry_with_its_last_words() {
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    let back = Command::UseOwnWords {
        intent: intent(GENERAL),
        kind: ClaimKind::Threat,
        text: "Tangled.".into(),
    };
    assert_eq!(
        desk.save(&[back, uses(GENERAL, PURPOSE)]),
        [lines(
            "claims/comprehension/purpose.toml",
            &[
                "-was = \"Logic tangled with effects is slow and fragile to test.\"",
                "+was = \"Tangled.\"",
            ]
        )]
    );
}

#[test]
fn an_intent_that_uses_a_claim_leaves_its_old_words_there_and_gets_them_back() {
    let mut desk = Desk::new();
    let claim_file = "claims/comprehension/purpose.toml";
    let before = [desk.text(&record(GENERAL)), desk.text(claim_file)];
    let own_threat = "Logic tangled with effects is slow and fragile to test.";
    let saved = desk.save(&[uses(GENERAL, PURPOSE)]);
    assert_eq!(
        saved,
        [
            lines(
                claim_file,
                &[
                    "+",
                    "+[[reworded]]",
                    "+intent = \"craftsperson/isolate-functional-core\"",
                    &format!("+was = \"{own_threat}\""),
                    "+as = \"A reader cannot tell what the code is for.\"",
                ]
            ),
            lines(
                &record(GENERAL),
                &[
                    &format!("-threat = \"{own_threat}\""),
                    "+threat = { claim = \"comprehension/purpose\" }",
                ]
            ),
        ]
    );
    let model = desk.store.domain().unwrap();
    assert_eq!(
        model.earlier_words(&intent(GENERAL), &shared(PURPOSE)).as_deref(),
        Some(own_threat)
    );
    desk.save(&[
        Command::UseOwnWords {
            intent: intent(GENERAL),
            kind: ClaimKind::Threat,
            text: own_threat.into(),
        },
        // It stays a case of what the claim is a case of, unless that is
        // taken out.
        Command::UnmarkCaseOf {
            threat: own(GENERAL, "threat"),
            broader: shared(UNDERSTANDING),
        },
    ]);
    assert_eq!([desk.text(&record(GENERAL)), desk.text(claim_file)], before);
}

#[test]
fn the_words_of_one_intent_become_a_claim_that_several_use_in_one_save() {
    let mut desk = Desk::new();
    desk.save(&[Command::MarkCaseOf {
        threat: own(RUST, "threat"),
        broader: shared(PURPOSE),
    }]);
    let saved = desk.save(&[Command::ShareClaim {
        claim: own(GENERAL, "threat"),
        key: "testing/tangled-logic".into(),
        with: vec![own(RUST, "threat")],
    }]);
    let files: Vec<&str> = saved.iter().map(|(file, _)| file.as_str()).collect();
    assert_eq!(
        files,
        [
            "claims/testing/tangled-logic.toml",
            &record(GENERAL),
            &record(RUST)
        ]
    );
    // The claim says what the words of the Rust intent were a case of.
    assert_eq!(
        desk.text(files[0]),
        "kind = \"threat\"
text = \"Logic tangled with effects is slow and fragile to test.\"
case_of = [\"comprehension/purpose\"]

[[reworded]]
intent = \"craftsperson/isolate-functional-core\"
was = \"Logic tangled with effects is slow and fragile to test.\"
as = \"Logic tangled with effects is slow and fragile to test.\"

[[reworded]]
intent = \"craftsperson/rust/isolate-functional-core\"
was = \"Async and I/O types leak into domain functions.\"
as = \"Logic tangled with effects is slow and fragile to test.\"
"
    );
    assert!(!desk.text(&record(RUST)).contains("threat_case_of"));
}

#[test]
fn a_claim_is_removed_with_its_file_once_nothing_uses_it() {
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    let remove = |claim| Command::RemoveClaim {
        claim: shared(claim),
    };
    for claim in [PURPOSE, UNDERSTANDING] {
        let refusal = desk.refuses(remove(claim));
        assert!(refusal.contains("is in use"), "{refusal}");
    }
    let saved = desk.save(&[
        Command::UseOwnWords {
            intent: intent(GENERAL),
            kind: ClaimKind::Threat,
            text: "Tangled.".into(),
        },
        remove(PURPOSE),
    ]);
    assert_eq!(saved.len(), 2);
    assert!(!desk.files.is_there(&desk.path("claims/comprehension/purpose.toml")));
    assert!(desk.store.domain().unwrap().claim(&shared(PURPOSE)).is_none());
}

#[test]
fn a_claim_that_an_intent_cannot_use_or_give_up_is_refused_and_says_why() {
    let mut desk = Desk::new();
    desk.save(&[uses(GENERAL, PURPOSE)]);
    // A person can leave the text out of a file.
    desk.put("claims/general/no-text.toml", "kind = \"threat\"\n");
    desk.reopen();
    let share = |claim, with| Command::ShareClaim {
        claim,
        key: "testing/tangled-logic".into(),
        with,
    };
    let use_own = |key: &str, claim| Command::UseClaim {
        intent: intent(key),
        claim,
    };
    let rust_threat = "'Async and I/O types leak into domain functions.'";
    let purpose = "'A reader cannot tell what the code is for.'";
    let cases = [
        (
            use_own(GENERAL, shared(PURPOSE)),
            "'Isolate the functional core' uses that already.".to_owned(),
        ),
        (
            use_own(SPARSE, own(RUST, "threat")),
            format!("{rust_threat} is in the words of one intent. Share those words first."),
        ),
        (uses(RUST, "general/no-text"), "A claim with no text cannot be used.".to_owned()),
        (
            share(shared("general/no-text"), vec![]),
            "A claim with no text has no words to share.".to_owned(),
        ),
        (
            share(own(RUST, "threat"), vec![shared(PURPOSE)]),
            format!("{purpose} is not in the words of one intent."),
        ),
        (
            share(own(RUST, "threat"), vec![own(GENERAL, "tradeoff")]),
            "'Data must be passed in and out of the core explicitly.' is a cost, not a threat."
                .to_owned(),
        ),
        (
            Command::UseOwnWords {
                intent: intent(RUST),
                kind: ClaimKind::Threat,
                text: "Tangled.".into(),
            },
            "'Isolate the functional core in Rust' does not use a shared claim for a threat."
                .to_owned(),
        ),
        (
            Command::RemoveClaim {
                claim: own(RUST, "threat"),
            },
            format!("{rust_threat} is a part of an intent. Change it there."),
        ),
    ];
    let mut draft = desk.stage(&[reword(PURPOSE, "A reader is lost.")]).unwrap();
    let kept = draft.clone();
    let saved = desk.store.domain().unwrap();
    for (command, why) in cases {
        let refused = stage(&command, &saved, &desk.ids, &mut draft).unwrap_err();
        assert_eq!(refused.to_string(), why);
        // Some of these are refused half way. No part of one stays among the
        // edits that the next save writes.
        assert_eq!(draft, kept, "{why}");
    }
}

#[test]
fn a_claim_file_with_a_name_that_no_claim_can_have_is_reported_and_left_as_it_is() {
    for (file, key) in [
        ("claims/purpose.toml", "purpose"),
        ("claims/comprehension/not this.toml", "comprehension/not this"),
    ] {
        let mut desk = Desk::new();
        desk.put(file, PURPOSE_TEXT);
        desk.reopen();
        assert_eq!(
            told(&desk.problems()),
            [[
                file,
                "",
                format!("'{key}' cannot be the key of a claim.").as_str(),
                "Put it in a folder under claims, and use letters, digits, '_' and '-' only in the names.",
            ]]
        );
        desk.store
            .commit(&desk.stage(&[reword(PURPOSE, "A reader is lost.")]).unwrap())
            .unwrap();
        assert_eq!(desk.text(file), PURPOSE_TEXT);
    }
}

#[test]
fn a_claim_needs_a_name_in_a_folder_that_is_free() {
    let desk = Desk::new();
    let no_folder = "A new claim has to be in a folder, so say which folder it is in.";
    for (key, message) in [
        ("purpose", no_folder),
        ("/purpose", no_folder),
        ("", no_folder),
        (
            "comprehension/",
            "The file of a new claim needs a name. Use letters, digits, '-' and '_'.",
        ),
        (
            "comprehension/not this",
            "'not this' cannot be the name of a file in the catalogue. Use letters, digits, '-' and '_'.",
        ),
        (
            "../intents/x",
            "'..' cannot be the name of a folder in the catalogue. Use letters, digits, '-' and '_'.",
        ),
        (
            "not this/purpose",
            "'not this' cannot be the name of a folder in the catalogue. Use letters, digits, '-' and '_'.",
        ),
        ("/x/y", "A folder in '/x/y' has no name. Use letters, digits, '-' and '_'."),
        (
            "-x/y",
            "'-x' cannot be the name of the first folder. Start it with a letter, a digit or '_'.",
        ),
    ] {
        assert_eq!(desk.refuses(new_claim(key, "Something.", &[])), message, "{key}");
    }
    // The folders that no intent can be in are kept from intents alone.
    for key in ["claims/x", "packs/x", "local/x"] {
        desk.stage(&[new_claim(key, "Something.", &[])]).unwrap();
    }
    assert_eq!(
        desk.refuses(new_claim(PURPOSE, "Something.", &[])),
        "The catalogue has claims/comprehension/purpose.toml already. Choose another name."
    );
}

#[test]
fn a_new_threat_has_its_cases_from_the_start() {
    let mut desk = Desk::new();
    let new = |kind, case_of: &[&str], cases: &[NamedNode]| {
        Command::CreateClaim(Box::new(NewClaim {
            key: "general/cost".into(),
            kind,
            text: "Change costs too much.".into(),
            case_of: case_of.iter().map(|key| shared(key)).collect(),
            cases: cases.to_vec(),
        }))
    };
    let cases = [shared(UNDERSTANDING), own(GENERAL, "threat")];
    for (kind, case_of, cases, why) in [
        (ClaimKind::Cost, &[][..], &cases[..], "Only a threat can be a case"),
        (
            ClaimKind::Threat,
            &[],
            &[own(GENERAL, "tradeoff")],
            "Only a threat can be a case",
        ),
        (ClaimKind::Threat, &[PURPOSE], &cases, "and have it as a case"),
    ] {
        let refusal = desk.refuses(new(kind, case_of, cases));
        assert!(refusal.contains(why), "{refusal}");
    }
    let mut saved = desk.save(&[new(ClaimKind::Threat, &[], &cases)]);
    assert_eq!(saved.remove(1).0, "claims/general/cost.toml");
    assert_eq!(
        saved,
        [
            lines("claims/comprehension/understanding.toml", &["+case_of = [\"general/cost\"]"]),
            lines(&record(GENERAL), &["+threat_case_of = [\"general/cost\"]"]),
        ]
    );
}

// What protects the files.

#[test]
fn a_claim_file_that_changed_since_it_was_read_is_not_overwritten() {
    let mut desk = Desk::new();
    let file = "claims/comprehension/purpose.toml";
    let changes = [
        reword(PURPOSE, "A reader is lost."),
        Command::RemoveClaim {
            claim: shared(PURPOSE),
        },
        new_claim("general/new", "Something.", &[]),
    ];
    for change in changes {
        let draft = desk.stage(std::slice::from_ref(&change)).unwrap();
        let by_hand = format!("# Another hand.\n{PURPOSE_TEXT}");
        let place = if matches!(change, Command::CreateClaim(_)) {
            "claims/general/new.toml"
        } else {
            file
        };
        desk.put(place, &by_hand);
        let before = desk.everything();
        let error = desk.store.commit(&draft).unwrap_err().to_string();
        assert!(error.contains(place), "{error}");
        assert_eq!(desk.text(place), by_hand);
        assert_eq!(desk.everything(), before, "a refused save wrote something");
        desk.put(file, PURPOSE_TEXT);
        desk.reopen();
    }
}

#[test]
fn nothing_is_written_through_a_link_that_leads_out_of_the_catalogue() {
    let mut desk = Desk::new();
    let outside = Path::new("/world/outside");
    let file = outside.join("purpose.toml");
    desk.files.put(&file, PURPOSE_TEXT);
    desk.files.put_link(desk.path("claims/comprehension/purpose.toml"), &file);
    desk.files.put_link(desk.path("claims/away"), outside);
    desk.reopen();
    let before = desk.everything();
    for change in [
        reword(PURPOSE, "A reader is lost."),
        Command::RemoveClaim {
            claim: shared(PURPOSE),
        },
        new_claim("away/new", "Something.", &[]),
    ] {
        // A file behind a link may not be read at all, and then there is no
        // claim to change.
        if let Ok(draft) = desk.stage(&[change]) {
            desk.store.commit(&draft).unwrap_err();
        }
        assert_eq!(desk.files.read(&file).unwrap(), PURPOSE_TEXT);
        assert_eq!(desk.files.list(outside).unwrap(), [file.as_path()]);
        assert_eq!(desk.everything(), before, "a refused save wrote something");
    }
}

#[test]
fn other_ways_to_write_the_same_in_toml_can_be_edited_too() {
    let own_threat = "threat = \"Logic tangled with effects is slow and fragile to test.\"\n";
    let general = record(GENERAL);
    for (at_its_place, at_the_end) in [
        ("threat.claim = \"comprehension/purpose\"\n", ""),
        ("", "\n[threat]\nclaim = \"comprehension/purpose\"\n"),
        ("threat = { \"claim\" = 'comprehension/purpose' } # shared\n", ""),
    ] {
        let mut desk = Desk::new();
        desk.rewrite(&general, own_threat, at_its_place);
        let text = desk.text(&general);
        desk.put(&general, &(text + at_the_end));
        let entry = "reworded = [{ intent = 'craftsperson/isolate-functional-core', was = 'Old.', as = 'New.' }]\n";
        desk.rewrite("claims/comprehension/purpose.toml", "kind", &format!("{entry}kind"));
        assert_eq!(desk.problems(), [], "{at_its_place}{at_the_end}");

        desk.save(&[uses(RUST, PURPOSE)]);
        let claim = desk.text("claims/comprehension/purpose.toml");
        assert!(claim.contains("'Old.'") && claim.contains(RUST), "{claim}");
        desk.save(&[uses(GENERAL, UNDERSTANDING)]);
        desk.save(&[Command::UseOwnWords {
            intent: intent(GENERAL),
            kind: ClaimKind::Threat,
            text: "Tangled.".into(),
        }]);
        assert!(desk.text(&general).contains("\"Tangled.\""));
        assert!(!desk.text("claims/comprehension/purpose.toml").contains(GENERAL));
    }
}
