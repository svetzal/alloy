//! Edits to a file of the catalogue that a person wrote.
//!
//! The input is an edit, a line with three hyphens, and the text of the file. The first
//! letter of the edit says which one it is, as in [`Edit::read`], and the rest is the
//! new text. The file is a claim file for the edits of a claim, and a record for the others.
#![no_main]

include!("../../tests/common/example.rs");

use alloy_graph::{
    DomainModel, Draft,
    domain::{
        ClaimKind, Status,
        commands::{Command, IntentField, stage},
        new_intent::EvidenceInput,
    },
    env::RandomIds,
    files::FileGateway,
    model::NamedNode,
    vocab::{self, Kind},
};
use libfuzzer_sys::{Corpus, fuzz_target};

const RECORD: &str = "/catalogue/intents/team/small.toml";
const OTHER: &str = "/catalogue/intents/team/other.toml";
const CLAIM: &str = "/catalogue/claims/team/lost.toml";
const BROAD: &str = "/catalogue/claims/team/broad.toml";

fuzz_target!(|input: &str| -> Corpus {
    let Some((asked, before)) = input.split_once("\n---\n") else {
        return Corpus::Reject;
    };
    let Some(mut edit) = Edit::read(asked) else {
        return Corpus::Reject;
    };

    let files = MemoryFiles::new([
        (OTHER, "title = \"Another intent\"\n"),
        (BROAD, "kind = \"threat\"\ntext = \"Work is lost.\"\n"),
    ]);
    files.put(edit.file, before);
    let mut store = open(&files);
    let model = store.domain().expect("the store is in memory");
    // The status and the confidence are set together. This one leaves the confidence.
    if let Command::SetStatus {
        intent, confidence, ..
    } = &mut edit.command
    {
        *confidence = model.intent(intent).and_then(|view| Some(view.confidence?.0));
    }
    let mut draft = Draft::default();
    // An edit of something that the file does not have is refused here. So is one that
    // makes no sense, such as an empty title.
    if stage(&edit.command, &model, &RandomIds, &mut draft).is_err() || draft.is_empty() {
        return Corpus::Keep;
    }

    let shown = said(&model.with_draft(&draft));
    let saved = store.commit(&draft);
    let after = files.read(Path::new(edit.file)).expect("no edit here removes a file");
    if let Err(error) = saved {
        assert_eq!(after, before, "a refused edit wrote something");
        let why = error.to_string();
        // The save compares what it would write with what was shown, and refuses when
        // they differ. For these edits that means the text was not edited right.
        assert!(
            !why.contains("could not be read after") && !why.contains("have no place for"),
            "{why}"
        );
        // Only a mark at the start and line ends of both sorts cannot be kept.
        let (all, windows) = line_ends(before);
        assert!(
            !why.contains("its layout")
                || before.starts_with('\u{feff}')
                || ![0, all].contains(&windows),
            "{why}"
        );
        return Corpus::Keep;
    }
    let read_again = open(&files).domain().expect("the store is in memory");
    assert_eq!(said(&read_again), shown, "the file does not say what was shown");
    only_the_field(edit.field, before, &after);
    same_line_ends(before, &after);
    Corpus::Keep
});

/// One edit of one field of a file.
struct Edit {
    file: &'static str,
    field: &'static str,
    command: Command,
}

impl Edit {
    fn read(asked: &str) -> Option<Self> {
        let letter = asked.chars().next()?;
        let text = asked[letter.len_utf8()..].to_owned();
        let intent = vocab::instance(Kind::Intent, &["team/small"]);
        let other = vocab::instance(Kind::Intent, &["team/other"]);
        let own = |slot| vocab::instance(Kind::Claim, &["team/small", slot]);
        let shared = |key| vocab::shared_claim(key).expect("the key is a sound one");
        let set = |field| Command::SetIntentText {
            intent: intent.clone(),
            field,
            text: text.clone(),
        };
        let reword = |claim| Command::SetClaimText {
            claim,
            text: text.clone(),
        };
        let first = vocab::instance(Kind::Evidence, &["team/small", "1"]);
        let (file, field, command) = match letter {
            't' => (RECORD, "title", set(IntentField::Title)),
            's' => (RECORD, "strategy", set(IntentField::Strategy)),
            'c' => (RECORD, "capability", set(IntentField::Capability)),
            'w' => (RECORD, "threat", reword(own("threat"))),
            'x' => (
                RECORD,
                "expectation",
                Command::AddReason {
                    intent,
                    text,
                    kind: ClaimKind::Expectation,
                },
            ),
            'b' => (
                RECORD,
                "threat_case_of",
                Command::MarkCaseOf {
                    threat: own("threat"),
                    broader: shared("team/broad"),
                },
            ),
            'S' => (
                RECORD,
                "status",
                Command::SetStatus {
                    intent,
                    status: Some(Status::Accepted),
                    confidence: None,
                },
            ),
            'e' => (
                RECORD,
                "evidence",
                Command::EditEvidence {
                    evidence: first,
                    input: review(text, Some(true)),
                },
            ),
            'E' => (
                RECORD,
                "evidence",
                Command::AddEvidence {
                    intent,
                    input: review(text, None),
                },
            ),
            'd' => (
                RECORD,
                "evidence",
                Command::RemoveEvidence {
                    intent,
                    evidence: first,
                },
            ),
            'r' => (RECORD, "relations", Command::MarkRelated { intent, other }),
            'p' => (
                RECORD,
                "relations",
                Command::SetSpecializes {
                    intent,
                    parent: text.is_empty().then_some(other),
                },
            ),
            'k' => (CLAIM, "text", reword(shared("team/lost"))),
            'K' => (
                CLAIM,
                "case_of",
                Command::MarkCaseOf {
                    threat: shared("team/lost"),
                    broader: shared("team/broad"),
                },
            ),
            _ => return None,
        };
        Some(Self {
            file,
            field,
            command,
        })
    }
}

/// A piece of evidence that a person gives.
fn review(description: String, required: Option<bool>) -> EvidenceInput {
    EvidenceInput {
        kind: "review".into(),
        description,
        required,
    }
}

fn open(files: &MemoryFiles) -> GraphStore {
    let inputs = Inputs {
        atlas: Some("/catalogue".into()),
        editable: true,
        repository: None,
    };
    let env = Environment {
        clock: Box::new(Stopped),
        revisions: Box::new(NoHistory),
        files: Box::new(files.clone()),
    };
    GraphStore::build(&inputs, env).expect("the files are in memory")
}

/// What the model says in each field that can be edited. A removed piece of evidence
/// gives its number to the next, so the pieces are here without their names.
fn said(model: &DomainModel) -> Vec<String> {
    let mut said = vec![];
    let intent = vocab::instance(Kind::Intent, &["team/small"]);
    if let Some(view) = model.intent(&intent) {
        let texts = [
            Some(&view.title),
            view.strategy.as_ref(),
            view.capability.as_ref(),
        ];
        said.extend(texts.map(|text| format!("{:?}", text.map(|text| &text.value))));
        let status = view.status.as_ref().map(|status| &status.value);
        let confidence = view.confidence.map(|(number, _)| number);
        said.push(format!("{status:?} {confidence:?}"));
        for card in view.reasons.iter().chain(&view.costs) {
            said.push(format!("{:?} {} {:?}", card.kind, card.claim, card.text.value));
        }
        for piece in &view.evidence {
            let description = piece.description.as_ref().map(|text| &text.value);
            let kind = &piece.recorded_kind;
            said.push(format!("{kind:?} {description:?} {:?}", piece.required));
        }
        for others in [
            &view.specializes,
            &view.related,
            &view.supersedes,
            &view.serves,
        ] {
            let names: Vec<&NamedNode> = others.iter().map(|other| &other.iri).collect();
            said.push(format!("{names:?}"));
        }
    }
    for claim in [
        vocab::instance(Kind::Claim, &["team/small", "threat"]),
        vocab::shared_claim("team/lost").expect("the key is a sound one"),
    ] {
        if let Some(view) = model.claim(&claim) {
            said.push(format!("{:?} {:?}", view.kind, view.text.value));
        }
    }
    said
}

/// Fails when anything but one field is different.
fn only_the_field(field: &str, before: &str, after: &str) {
    let others = |text: &str| {
        let mut table: toml::Table = toml::from_str(text).expect("the file was read");
        table.remove(field);
        // A number that is not one is not equal to itself, so compare the words.
        format!("{table:?}")
    };
    assert_eq!(others(before), others(after), "another field says something else");

    // The bytes that went and those that came in their place are in one piece.
    let same = |pairs: &mut dyn Iterator<Item = (u8, u8)>| {
        pairs.take_while(|(one, other)| one == other).count()
    };
    let start = same(&mut before.bytes().zip(after.bytes()));
    let end = same(&mut before.bytes().rev().zip(after.bytes().rev()));
    let (was, is) = (Written::of(field, before), Written::of(field, after));
    match (was.entries, is.entries) {
        // Nothing that was there goes when something new comes, and the other way round.
        (old, new) if old + 1 == new => {
            assert!(start + end >= before.len(), "more than an addition: {after}");
        }
        (old, new) if old == new + 1 => {
            assert!(start + end >= after.len(), "more than a removal: {after}");
        }
        _ => {}
    }
    if let (Some(place), Some(_)) = (was.place, is.place) {
        assert!(start >= place.start, "something before the field changed: {after}");
        assert!(end >= before.len() - place.end, "something after the field changed: {after}");
    }
}

/// How a field is written.
struct Written {
    /// How many tables under headings it is, or else 1 when it is there.
    entries: usize,
    /// Where its value is. `None` for tables under headings, which can be apart from
    /// each other.
    place: Option<std::ops::Range<usize>>,
}

impl Written {
    fn of(field: &str, text: &str) -> Self {
        let document = toml_edit::Document::parse(text).expect("the file was read");
        let item = document.get(field);
        let tables = item.and_then(toml_edit::Item::as_array_of_tables);
        Self {
            entries: tables.map_or(usize::from(item.is_some()), toml_edit::ArrayOfTables::len),
            place: item.and_then(|item| item.as_value()?.span()),
        }
    }
}

/// How many lines have an end, and how many of these end as on Windows.
fn line_ends(text: &str) -> (usize, usize) {
    (text.matches('\n').count(), text.matches("\r\n").count())
}

/// Fails when the lines all ended as on Windows and do not any more.
fn same_line_ends(before: &str, after: &str) {
    let ((all, windows), (all_after, windows_after)) = (line_ends(before), line_ends(after));
    if windows == all && all > 0 {
        assert_eq!(windows_after, all_after, "a line end is not that of the file: {after:?}");
    }
}
