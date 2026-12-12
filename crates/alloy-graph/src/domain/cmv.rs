//! Reading a verifier's report into observations.
//!
//! `cmv check --json` writes a report to disk. This module reads that file's
//! text and nothing else: it does not run cmv and does not depend on it. Each
//! checked intent becomes one observation, which replaces the observation of
//! that intent already recorded. Each signal the verifier reported
//! becomes a measure: a count, a number, or a yes or no. An intent that is
//! not held also gets one finding for each place the verifier points at. The
//! verifier's reason and evidence sentences are kept as the note.
use super::{
    DomainModel, Measure, MeasureValue, Method, Outcome, T,
    commands::{FindingInput, ObservationRecord, Recorder, observation_name},
};
use crate::Revision;
use crate::{
    edit::Draft,
    error::Error,
    statement::Statement,
    vocab::{self, Kind},
};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};

/// Where the atlas stood when the verifier read it. The report names a
/// commit and cannot say whether the atlas had changes not yet committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AtlasStood {
    /// At the commit the report names.
    #[default]
    AsReported,
    /// On the next commit after the one the report names, with nothing kept
    /// to say what it held. Such a pointer cannot be resolved later.
    NextAfter,
    /// As the atlas loaded now stands: the caller says nothing in it has
    /// changed since the verifier ran. When it is on the next commit after
    /// the one it names, its fingerprint is kept.
    AsLoaded,
}

/// What the report does not say, and the caller knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Where the codebase stood when the verifier looked at it. `None` takes
    /// where the repository stands now.
    pub revision: Option<Revision>,
    /// When the verifier ran.
    pub at: DateTime<Utc>,
    /// Where the atlas the verifier read stood.
    pub atlas: AtlasStood,
    /// The name and version of the verifier, such as "cmv 3.4.0", for a
    /// report that does not carry it.
    pub assessor: Option<String>,
}

/// What reading a report gave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    /// Observations recorded.
    pub observations: usize,
    /// Measures recorded with them.
    pub measures: usize,
    /// Findings recorded with the observations that found an intent not
    /// held.
    pub findings: usize,
    /// Intents whose earlier observation was replaced by one recorded here.
    pub replaced: usize,
    /// Older observations removed of intents the report does not cover: all
    /// but the latest of each. Only a file written before a new observation
    /// replaced the earlier one holds any.
    pub dropped: usize,
    /// Record keys the verifier had no check for. Nobody looked, so nothing
    /// is recorded for them.
    pub unguided: Vec<String>,
    /// Record keys the report names that the loaded atlas does not hold.
    pub unknown: Vec<String>,
}

fn malformed(what: impl std::fmt::Display) -> Error {
    Error::Command(format!("This is not a report from cmv check --json: {what}."))
}

/// A signal name in plain words, as it was given: `public_items` is "public
/// items". This is the name of a measure.
pub fn name_words(signal: &str) -> String {
    signal
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A signal name in plain words, as one thing: `owned_traits` is "owned
/// trait", `members_without_lint_inheritance` is "member without lint
/// inheritance". This is the kind of a finding. The name of a measure gives
/// the same words as the signal it came from: "owned traits" is "owned
/// trait" too.
pub fn kind_words(signal: &str) -> String {
    const JOINERS: [&str; 8] = ["with", "without", "in", "of", "for", "at", "per", "by"];
    let mut words: Vec<String> = signal
        .split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let singular = |word: &str| -> Option<String> {
        if let Some(stem) = word.strip_suffix("ies") {
            Some(format!("{stem}y"))
        } else if word.ends_with("ss") || word.ends_with("us") || word.len() < 4 {
            None
        } else {
            word.strip_suffix('s').map(str::to_owned)
        }
    };
    // The thing being counted is named just before the first joining word,
    // or last when there is none.
    let head = words
        .iter()
        .position(|word| JOINERS.contains(&word.as_str()))
        .unwrap_or(words.len())
        .saturating_sub(1);
    if let Some(word) = words.get(head).and_then(|word| singular(word)) {
        words[head] = word;
    }
    words.join(" ")
}

/// The measures of one checked intent: one for each signal. A list or a map
/// gives how many things it holds, a number gives the number and a yes or no
/// gives itself. A signal that is plain text or empty counts nothing and
/// gives no measure.
pub fn measures(signals: &Value) -> Vec<Measure> {
    signals
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(signal, value)| {
            let count = |length: usize| MeasureValue::Count(length as u64);
            let value = match value {
                Value::Array(items) => count(items.len()),
                Value::Object(entries) => count(entries.len()),
                Value::Bool(flag) => MeasureValue::Flag(*flag),
                Value::Number(number) => number
                    .as_u64()
                    .map_or_else(|| MeasureValue::Number(number.to_string()), MeasureValue::Count),
                Value::String(_) | Value::Null => return None,
            };
            Some(Measure {
                name: name_words(signal),
                value,
            })
        })
        .collect()
}

const WHERE: &str = "where";

/// The kind of a finding that no signal item names: a place and nothing
/// more.
pub const LOCATION: &str = "location";

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        _ => None,
    }
}

/// What a signal item says about the thing at its place: its name is the
/// value and every other field goes in the detail.
fn of_item(kind: &str, fields: &serde_json::Map<String, Value>) -> FindingInput {
    const NAMES: [&str; 6] = ["type", "name", "symbol", "id", "member", "macro"];
    // With no field that is plainly the name, the first field that holds
    // text stands for the thing.
    let name = NAMES
        .iter()
        .copied()
        .find(|name| fields.get(*name).and_then(scalar).is_some())
        .or_else(|| {
            fields
                .iter()
                .find(|(field, value)| value.is_string() && *field != WHERE)
                .map(|(field, _)| field.as_str())
        });
    let detail: Vec<String> = fields
        .iter()
        .filter(|(field, _)| Some(field.as_str()) != name && *field != WHERE)
        .map(|(field, value)| {
            let text = scalar(value).unwrap_or_else(|| value.to_string());
            format!("{}: {text}", field.replace('_', " "))
        })
        .collect();
    FindingInput {
        kind: kind.to_owned(),
        value: name.and_then(|name| fields.get(name)).and_then(scalar),
        detail: (!detail.is_empty()).then(|| detail.join("; ")),
        ..FindingInput::default()
    }
}

/// The findings of one intent that is not held: one for each place the
/// verifier points at. When a signal item names the same place in its
/// `where`, the finding takes that item's kind, name and detail. Otherwise
/// its kind is [`LOCATION`].
pub fn findings(signals: &Value, locations: &Value) -> Vec<FindingInput> {
    // What the signals say about each place, in the order they say it.
    let mut said: HashMap<&str, VecDeque<FindingInput>> = HashMap::new();
    for (signal, value) in signals.as_object().into_iter().flatten() {
        let kind = kind_words(signal);
        for fields in value.as_array().into_iter().flatten().filter_map(Value::as_object) {
            if let Some(place) = fields.get(WHERE).and_then(Value::as_str) {
                said.entry(place).or_default().push_back(of_item(&kind, fields));
            }
        }
    }
    locations
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|location| {
            let path = location.get("path").and_then(Value::as_str)?;
            let line = location.get("line").and_then(Value::as_u64);
            let place = line.map_or_else(|| path.to_owned(), |line| format!("{path}:{line}"));
            // Two things at one place are told apart while the signals have
            // one for each location. The last one stands for any left over.
            let item = said.get_mut(place.as_str()).and_then(|items| {
                if items.len() > 1 {
                    items.pop_front()
                } else {
                    items.front().cloned()
                }
            });
            Some(FindingInput {
                path: Some(path.to_owned()),
                line,
                ..item.unwrap_or_else(|| FindingInput {
                    kind: LOCATION.into(),
                    ..FindingInput::default()
                })
            })
        })
        .collect()
}

/// Text as a sentence: with a full stop when it ends without one.
fn sentence(text: &str) -> Option<String> {
    let text = text.trim();
    match text.chars().last() {
        None => None,
        Some('.' | '!' | '?') => Some(text.to_owned()),
        Some(_) => Some(format!("{text}.")),
    }
}

fn outcome(state: &str) -> Result<Option<Outcome>, Error> {
    match state {
        "pass" => Ok(Some(Outcome::BorneOut)),
        "fail" => Ok(Some(Outcome::NotBorneOut)),
        "not_applicable" => Ok(Some(Outcome::DoesNotApply)),
        "unchecked" => Ok(Some(Outcome::Undetermined)),
        "unguided" => Ok(None),
        other => Err(malformed(format_args!("it has the state '{other}', which is not known"))),
    }
}

/// The name the verifier goes by: "cmv 3.4.0" when the report carries a
/// version, otherwise "cmv".
fn assessor(report: &Value) -> String {
    let version = [
        report.pointer("/tool/version"),
        report.pointer("/cmv/version"),
        report.get("cmv_version"),
        report.get("version"),
    ]
    .into_iter()
    .flatten()
    .find_map(Value::as_str);
    version.map_or_else(|| "cmv".into(), |version| format!("cmv {version}"))
}

/// The name of a verifier and its version, from the name it goes by.
pub(crate) fn name_and_version(assessor: &str) -> (&str, Option<&str>) {
    match assessor.rsplit_once(' ') {
        Some((name, version)) if version.starts_with(|c: char| c.is_ascii_digit()) => {
            (name, Some(version))
        }
        _ => (assessor, None),
    }
}

/// The atlas revision the checks were read at.
fn atlas_revision(report: &Value) -> Option<String> {
    let atlas = report.get("atlas");
    let read = |name: &str| atlas.and_then(|atlas| atlas.get(name)).and_then(Value::as_str);
    let first = if read("verified_against") == Some("head") {
        read("head_revision").or_else(|| read("pinned_revision"))
    } else {
        read("pinned_revision").or_else(|| read("head_revision"))
    };
    first
        .or_else(|| report.pointer("/manifest/atlas/revision").and_then(Value::as_str))
        .map(str::to_owned)
}

/// Turn a report into the edits that record it: one observation for each
/// intent the verifier checked. Each replaces the observation of that intent
/// already recorded, whoever made it and wherever the codebase stood then, so
/// an intent keeps one observation and reading the same report twice changes
/// nothing. An intent the verifier had no check for gets no observation and
/// keeps the one it has.
pub fn draft(
    report: &str,
    model: &DomainModel,
    options: &Options,
) -> Result<(Draft, Summary), Error> {
    let context = model.context().codebase.as_ref().ok_or_else(|| {
        Error::Command(
            "No repository is open. Name the repository the report is about with --repo.".into(),
        )
    })?;
    let report: Value = serde_json::from_str(report).map_err(malformed)?;
    let intents = report
        .get("intents")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed("it has no list of intents"))?;
    let revision = options.revision.clone().or_else(|| context.revision.clone());
    let by = options.assessor.clone().unwrap_or_else(|| assessor(&report));
    // A pointer given by the caller is about a run made before now, so the
    // tree as it is now is no evidence of what that run saw.
    let fingerprint = if options.revision.is_none() {
        context.fingerprint.clone()
    } else {
        None
    };
    let reported = atlas_revision(&report);
    let loaded = model.context().atlas_revision.as_ref().map(Revision::commit);
    // What the intent asks is read from what is loaded now. That stands for
    // what the verifier read only when the report names the commit the
    // loaded atlas is on, and the caller has not said the atlas was in
    // another state for an earlier run.
    let intent_as_loaded = options.atlas != AtlasStood::NextAfter && reported.as_deref() == loaded;
    let (atlas, atlas_fingerprint) = match options.atlas {
        AtlasStood::AsReported => (reported.map(Revision::At), None),
        AtlasStood::NextAfter => (reported.map(Revision::NextAfter), None),
        AtlasStood::AsLoaded => {
            let loaded = model.context().atlas_revision.clone();
            let same = loaded.as_ref().map(Revision::commit) == reported.as_deref();
            if !same {
                return Err(Error::Command(
                    "The atlas loaded now is not on the commit the report names, so it cannot stand for what the verifier read.".into(),
                ));
            }
            (loaded, model.context().atlas_fingerprint.clone())
        }
    };

    let mut summary = Summary::default();
    let mut edits = Draft::default();
    let mut recorder = Recorder::new(model);
    // The tool keeps one name: the one this run gave it.
    let tool = super::commands::observer(&by, true);
    for fact in model.facts(&tool).iter().filter(|fact| fact.predicate == T.label) {
        edits.stage_remove(Statement {
            subject: tool.clone(),
            predicate: fact.predicate.clone(),
            object: fact.object.clone(),
        });
    }

    for entry in intents {
        let key = entry
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed("an intent has no key"))?;
        let state = entry
            .get("state")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed(format_args!("the intent '{key}' has no state")))?;
        let Some(found) = outcome(state)? else {
            summary.unguided.push(key.to_owned());
            continue;
        };
        let intent = vocab::mint(Kind::Intent, &[key]).map_err(malformed)?;
        if !model.is_intent(&intent) {
            summary.unknown.push(key.to_owned());
        }
        let description = entry.get("description").and_then(Value::as_str);
        let answers = description.and_then(|description| {
            model
                .nodes(&intent, &T.requires_evidence)
                .find(|evidence| {
                    model.literal(evidence, &T.evidence_description).map(|(text, _)| text)
                        == Some(description)
                })
                .cloned()
        });
        // The note is what the verifier said, as sentences: its reason, its
        // evidence, what it checked when no evidence requirement says so, and
        // whether it marked the check as stale.
        let said = entry
            .get("reason")
            .into_iter()
            .chain(entry.get("evidence").and_then(Value::as_array).into_iter().flatten())
            .filter_map(Value::as_str);
        let unanswered = description.filter(|_| answers.is_none());
        let stale = (entry.get("stale").and_then(Value::as_bool) == Some(true))
            .then_some("The verifier marked this check as stale.");
        let note: Vec<String> = said.chain(unanswered).chain(stale).filter_map(sentence).collect();
        let signals = entry.get("signals").unwrap_or(&Value::Null);
        // Places are kept only for an intent that is not held. They are what
        // needs work.
        let findings = if found == Outcome::NotBorneOut {
            findings(signals, entry.get("locations").unwrap_or(&Value::Null))
        } else {
            vec![]
        };
        let intent_fingerprint =
            intent_as_loaded.then(|| model.intent_fingerprint(&intent)).flatten();
        let record = ObservationRecord {
            iri: observation_name(model, &context.iri, &intent),
            of: intent,
            codebase: context.iri.clone(),
            revision: revision.clone(),
            fingerprint: fingerprint.clone(),
            atlas_revision: atlas.clone(),
            atlas_fingerprint: atlas_fingerprint.clone(),
            intent_fingerprint,
            answers,
            required: entry.get("required").and_then(Value::as_bool),
            outcome: found,
            held_before: false,
            by: by.clone(),
            by_tool: true,
            method: Method::ToolRun,
            at: options.at,
            note: (!note.is_empty()).then(|| note.join(" ")),
            measures: measures(signals),
            findings,
        };
        summary.observations += 1;
        summary.measures += record.measures.len();
        summary.findings += record.findings.len();
        if recorder.record(record, &mut edits) {
            summary.replaced += 1;
        }
    }
    summary.dropped = recorder.finish(&mut edits);
    Ok((edits, summary))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_version_is_split_from_a_verifiers_name_only_when_there_is_one() {
        assert_eq!(name_and_version("cmv 3.4.0"), ("cmv", Some("3.4.0")));
        assert_eq!(name_and_version("cmv"), ("cmv", None));
        assert_eq!(name_and_version("the review bot"), ("the review bot", None));
    }

    #[test]
    fn a_signal_name_becomes_the_words_for_one_thing() {
        for (signal, words) in [
            ("owned_traits", "owned trait"),
            ("test_fakes", "test fake"),
            ("members_without_lint_inheritance", "member without lint inheritance"),
            ("cargo_lints", "cargo lint"),
            ("effect_free_consumers", "effect free consumer"),
            ("dependencies", "dependency"),
            ("coverage", "coverage"),
            ("has_ci", "has ci"),
            ("access", "access"),
            ("print macros", "print macro"),
        ] {
            assert_eq!(kind_words(signal), words);
        }
    }

    #[test]
    fn a_measure_keeps_the_signal_name_as_it_was_given() {
        assert_eq!(name_words("undocumented_public_items"), "undocumented public items");
        assert_eq!(name_words("tracing_declared"), "tracing declared");
    }

    #[test]
    fn each_signal_gives_one_measure_and_text_gives_none() {
        let counted = measures(&json!({
            "cargo_lints": {"clippy": ["all"], "rust": []},
            "members_without_lint_inheritance": [],
            "public_items": ["a", "b", "c"],
            "tracing_declared": false,
            "line_count": 12,
            "adherence_rate": 0.5,
            "profile": "rust-service",
            "skipped": null
        }));
        let told: Vec<String> = counted.iter().map(Measure::words).collect();
        assert_eq!(
            told,
            [
                "adherence rate: 0.5",
                "cargo lints: 2",
                "line count: 12",
                "members without lint inheritance: 0",
                "public items: 3",
                "tracing declared: no",
            ]
        );
    }

    #[test]
    fn a_finding_is_a_place_the_verifier_points_at_with_what_a_signal_says_of_it() {
        let found = findings(
            &json!({
                "print_macros": [
                    {"arguments": "\"{}\", x", "macro": "eprintln", "where": "src/main.rs:63"},
                    {"arguments": "\"never pointed at\"", "macro": "print", "where": "src/main.rs:70"}
                ],
                "test_fakes": [{
                    "in_test_scope": true, "trait": "Clock", "type": "FixedClock",
                    "where": "tests/common/mod.rs:23"
                }],
                "public_items": ["src/lib.rs::scan"]
            }),
            &json!([
                {"path": "src/main.rs", "line": 63},
                {"path": "tests/common/mod.rs", "line": 23},
                {"path": "src/lib.rs", "line": 8},
                {"path": "Cargo.toml"},
                {"line": 4}
            ]),
        );
        let place = |kind: &str, path: &str, line| FindingInput {
            kind: kind.into(),
            path: Some(path.into()),
            line,
            ..FindingInput::default()
        };
        assert_eq!(
            found,
            [
                FindingInput {
                    value: Some("eprintln".into()),
                    detail: Some("arguments: \"{}\", x".into()),
                    ..place("print macro", "src/main.rs", Some(63))
                },
                FindingInput {
                    value: Some("FixedClock".into()),
                    detail: Some("in test scope: true; trait: Clock".into()),
                    ..place("test fake", "tests/common/mod.rs", Some(23))
                },
                // No signal item names these places.
                place("location", "src/lib.rs", Some(8)),
                place("location", "Cargo.toml", None),
            ]
        );
    }

    #[test]
    fn two_things_at_one_place_each_get_their_own_finding() {
        let found = findings(
            &json!({"unwrap_or_expect_in_production": [
                {"call": "a.unwrap", "where": "src/a.rs:5"},
                {"call": "b.expect", "where": "src/a.rs:5"}
            ]}),
            &json!([{"path": "src/a.rs", "line": 5}, {"path": "src/a.rs", "line": 5}]),
        );
        let calls: Vec<_> = found.iter().map(|finding| finding.value.as_deref()).collect();
        assert_eq!(calls, [Some("a.unwrap"), Some("b.expect")]);
        assert!(found.iter().all(|finding| finding.kind == "unwrap or expect in production"));
    }

    #[test]
    fn the_assessor_carries_a_version_only_when_the_report_does() {
        assert_eq!(assessor(&json!({})), "cmv");
        assert_eq!(assessor(&json!({"tool": {"version": "3.4.0"}})), "cmv 3.4.0");
    }

    #[test]
    fn the_atlas_revision_is_the_one_the_checks_were_verified_against() {
        let report = json!({"atlas": {
            "pinned_revision": "aaa", "head_revision": "bbb", "verified_against": "head"
        }});
        assert_eq!(atlas_revision(&report).unwrap(), "bbb");
        let pinned = json!({"atlas": {
            "pinned_revision": "aaa", "head_revision": "bbb", "verified_against": "pin"
        }});
        assert_eq!(atlas_revision(&pinned).unwrap(), "aaa");
        let manifest = json!({"manifest": {"atlas": {"revision": "ccc"}}});
        assert_eq!(atlas_revision(&manifest).unwrap(), "ccc");
        assert_eq!(atlas_revision(&json!({})), None);
    }
}
