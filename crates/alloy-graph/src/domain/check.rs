//! Recording what checks found as observations.
//!
//! A check looks at a codebase for one intent and gives a [`Report`]. Whoever
//! ran the checks hands the reports over here. Each becomes one observation,
//! which replaces the observation of that intent already recorded. Each signal
//! a check reported becomes a measure: a count, a number, or a yes or no. An
//! intent that is not held also gets one finding for each place the check
//! points at. The sentences the check gave as evidence are kept as the note.
//! When a check gave no verdict, the note is the reason and nothing else.
//!
//! A check that finds nothing wrong cannot always show that the intent is held.
//! What it found is then recorded as "could not tell", with its measures and
//! its sentences, as a check that gave a verdict.
//!
//! Nothing here runs a check.
use super::{
    DomainModel, Measure, MeasureValue, Method, Outcome, T,
    commands::{FindingInput, ObservationRecord, Recorder, observation_name, observer},
};
use crate::{edit::Draft, error::Error, model::NamedNode, statement::Statement};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, VecDeque};

/// What a check decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The code holds the intent.
    Held,
    /// The code does not hold the intent.
    NotHeld,
    /// What the intent is about never came up in the code.
    DoesNotApply,
    /// The check found nothing wrong, and cannot show that the code holds the
    /// intent. What it did see is its evidence.
    FoundNoFault,
    /// The check gave no verdict, and why.
    NoVerdict(String),
}

impl Verdict {
    /// The verdict as it is recorded.
    ///
    /// ```
    /// use alloy_graph::domain::{Outcome, check::Verdict};
    ///
    /// // A check that saw no fault has not shown that the intent is held.
    /// assert_eq!(Verdict::FoundNoFault.outcome(), Outcome::Undetermined);
    /// let failed = Verdict::NoVerdict("The check needs a parser.".into());
    /// assert_eq!(failed.outcome(), Outcome::Undetermined);
    /// ```
    pub fn outcome(&self) -> Outcome {
        match self {
            Self::Held => Outcome::BorneOut,
            Self::NotHeld => Outcome::NotBorneOut,
            Self::DoesNotApply => Outcome::DoesNotApply,
            Self::FoundNoFault | Self::NoVerdict(_) => Outcome::Undetermined,
        }
    }
}

/// A place in the codebase a check points at.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Location {
    /// The file, relative to the root of the codebase.
    pub path: String,
    /// The line in the file, counted from one.
    #[serde(default)]
    pub line: Option<u64>,
}

/// What a check found about one intent.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The intent that was checked.
    pub intent: NamedNode,
    /// The evidence requirement the check answers.
    pub answers: Option<NamedNode>,
    /// True when the intent requires that evidence, false when it is optional.
    pub required: Option<bool>,
    /// What the check decided.
    pub verdict: Verdict,
    /// What it says it saw, in sentences.
    pub evidence: Vec<String>,
    /// The facts behind the verdict, by name.
    pub signals: Map<String, Value>,
    /// Where it saw them.
    pub locations: Vec<Location>,
}

impl Report {
    /// What two checks of one intent found, as one report. The intent is held
    /// only when every check that applies shows it: one that is not held
    /// decides, then one with no verdict, then one that found no fault, then
    /// one that is held. Counts of one name are added up.
    ///
    /// ```
    /// use alloy_graph::{
    ///     domain::check::{Report, Verdict},
    ///     vocab::{self, Kind},
    /// };
    ///
    /// let report = |verdict, saw: &str| Report {
    ///     intent: vocab::instance(Kind::Intent, &["team/small-modules"]),
    ///     answers: None,
    ///     required: Some(true),
    ///     verdict,
    ///     evidence: vec![saw.into()],
    ///     signals: Default::default(),
    ///     locations: vec![],
    /// };
    ///
    /// let api = report(Verdict::Held, "The api has 12 small modules.");
    /// let worker = report(Verdict::NotHeld, "The worker has a module of 4000 lines.");
    /// let both = api.and(worker);
    /// assert_eq!(both.verdict, Verdict::NotHeld);
    /// // What the other check saw is no reason for this verdict, so it is left out.
    /// assert_eq!(both.evidence, ["The worker has a module of 4000 lines."]);
    /// ```
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        let weight = |report: &Self| match report.verdict {
            Verdict::NotHeld => 4,
            Verdict::NoVerdict(_) => 3,
            Verdict::FoundNoFault => 2,
            Verdict::Held => 1,
            Verdict::DoesNotApply => 0,
        };
        let (mut deciding, also) = if weight(&other) > weight(&self) {
            (other, self)
        } else {
            (self, other)
        };
        // What the other check saw belongs with the verdict only when it
        // reached the same one.
        if weight(&deciding) == weight(&also) {
            if let (Verdict::NoVerdict(reason), Verdict::NoVerdict(more)) =
                (&mut deciding.verdict, &also.verdict)
            {
                *reason = [reason.as_str(), more]
                    .iter()
                    .filter_map(|text| sentence(text))
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            deciding.evidence.extend(also.evidence);
            for (name, value) in also.signals {
                let value = match deciding.signals.remove(&name) {
                    Some(earlier) => together(earlier, value),
                    None => Some(value),
                };
                deciding.signals.extend(value.map(|value| (name, value)));
            }
            deciding.locations.extend(also.locations);
        }
        deciding
    }

    /// What is worth reading about the verdict, as sentences.
    fn note(&self) -> Option<String> {
        let sentences: Vec<String> = match &self.verdict {
            Verdict::NoVerdict(reason) => sentence(reason).into_iter().collect(),
            _ => self.evidence.iter().filter_map(|text| sentence(text)).collect(),
        };
        (!sentences.is_empty()).then(|| sentences.join(" "))
    }
}

/// What two checks that gave a signal of one name counted between them. `None`
/// when there is no such thing: of a yes and a no, or of two rates.
fn together(one: Value, other: Value) -> Option<Value> {
    match (one, other) {
        (Value::Array(mut items), Value::Array(more)) => {
            items.extend(more);
            Some(items.into())
        }
        // Only how many a map holds is used, and two can hold the same name.
        (Value::Object(entries), Value::Object(more)) => Some((entries.len() + more.len()).into()),
        (Value::Number(one), Value::Number(other)) if one.is_u64() && other.is_u64() => {
            Some((one.as_u64()? + other.as_u64()?).into())
        }
        (one, other) => (one == other).then_some(one),
    }
}

/// One run of checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// The name and version of the tool that ran them, such as "assay 1.2.0".
    pub by: String,
    /// When.
    pub at: DateTime<Utc>,
}

/// What recording a run comes to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
    /// Older observations removed of intents that were not checked: all but
    /// the latest of each. Only a file written before a new observation
    /// replaced the earlier one holds any.
    pub dropped: usize,
}

/// A signal name in plain words, as it was given: `public_items` is "public
/// items". This is the name of a measure.
pub(crate) fn name_words(signal: &str) -> String {
    signal
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Endings that do not say what the singular is, or that break the rule in
/// [`singular`]. "Aliases" is one alias and "releases" is one release.
const UNCLEAR: [&str; 13] = [
    "series", "species", "caches", "niches", "cookies", "movies", "axes", "oes", "iases", "tuses",
    "ruses", "nuses", "yses",
];

/// One of what a regular plural names, or `None` when the word is not a plural
/// or its ending does not tell. "y" became "ies", and "es" was added after a
/// hissing sound: "reaches" is one reach and "classes" is one class. Any other
/// plural only added "s".
fn singular(word: &str) -> Option<String> {
    if word.len() < 4
        || ["ss", "us", "is"].iter().any(|ending| word.ends_with(ending))
        || UNCLEAR.iter().any(|ending| word.ends_with(ending))
    {
        return None;
    }
    if let Some(stem) = word.strip_suffix("ies") {
        return Some(format!("{stem}y"));
    }
    let added_es = ["ches", "shes", "sses", "xes", "zzes"]
        .iter()
        .any(|ending| word.ends_with(ending));
    word.strip_suffix(if added_es { "es" } else { "s" }).map(str::to_owned)
}

/// A signal name in plain words, as one thing: `owned_traits` is "owned
/// trait", `members_without_lint_inheritance` is "member without lint
/// inheritance". This is the kind of a finding. The name of a measure gives
/// the same words as the signal it came from: "owned traits" is "owned
/// trait" too.
///
/// A name that this cannot say as one thing is left as it is. One with "that"
/// is such a name, because the verb after it would have to change too.
pub(crate) fn kind_words(signal: &str) -> String {
    const JOINERS: [&str; 9] = [
        "with", "without", "in", "of", "for", "at", "per", "by", "not",
    ];
    let mut words: Vec<String> = signal
        .split(['_', '-', ' '])
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    if words.iter().any(|word| word == "that") {
        return words.join(" ");
    }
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
pub(crate) fn measures(signals: &Map<String, Value>) -> Vec<Measure> {
    signals
        .iter()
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

/// The field of a signal item that names its place, as `path` or `path:line`.
pub const WHERE: &str = "where";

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
/// check points at. When a signal item names the same place in its
/// `where`, the finding takes that item's kind, name and detail. Otherwise
/// its kind is [`LOCATION`].
pub(crate) fn findings(signals: &Map<String, Value>, locations: &[Location]) -> Vec<FindingInput> {
    // What the signals say about each place, in the order they say it.
    let mut said: HashMap<&str, VecDeque<FindingInput>> = HashMap::new();
    for (signal, value) in signals {
        let kind = kind_words(signal);
        for fields in value.as_array().into_iter().flatten().filter_map(Value::as_object) {
            if let Some(place) = fields.get(WHERE).and_then(Value::as_str) {
                said.entry(place).or_default().push_back(of_item(&kind, fields));
            }
        }
    }
    locations
        .iter()
        .map(|Location { path, line }| {
            let place = line.map_or_else(|| path.clone(), |line| format!("{path}:{line}"));
            // Two things at one place are told apart while the signals have
            // one for each location. The last one stands for any left over.
            let item = said.get_mut(place.as_str()).and_then(|items| {
                if items.len() > 1 {
                    items.pop_front()
                } else {
                    items.front().cloned()
                }
            });
            FindingInput {
                path: Some(path.clone()),
                line: *line,
                ..item.unwrap_or_else(|| FindingInput {
                    kind: LOCATION.into(),
                    ..FindingInput::default()
                })
            }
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

/// The edits that record a run: one observation for each report. Each replaces
/// the observation of that intent already recorded, whoever made it and
/// wherever the codebase stood then, so an intent keeps one observation and
/// recording the same run twice changes nothing. An intent with no report gets
/// no observation and keeps the one it has.
///
/// The model must be of the codebase and the catalogue as they were when the
/// checks ran. Where both stood, and what each intent asked, is taken from it.
///
/// ```
/// use alloy_graph::{
///     DomainModel, Error,
///     domain::check::{self, Report, Run},
/// };
/// use chrono::DateTime;
///
/// fn plan(reports: &[Report], model: &DomainModel, run: &Run) -> Result<String, Error> {
///     // Nothing is written yet. `GraphStore::commit` saves the edits.
///     let (edits, summary) = check::draft(reports, model, run)?;
///     Ok(format!(
///         "{} observations, {} of them new, in {} statements",
///         summary.observations,
///         summary.observations - summary.replaced,
///         edits.adds().len()
///     ))
/// }
///
/// let run = Run {
///     by: "assay 1.2.0".into(),
///     at: DateTime::UNIX_EPOCH,
/// };
/// // A model with no repository has no codebase to record anything about.
/// assert!(matches!(plan(&[], &DomainModel::default(), &run), Err(Error::Command(_))));
/// ```
pub fn draft(
    reports: &[Report],
    model: &DomainModel,
    run: &Run,
) -> Result<(Draft, Summary), Error> {
    let context = model.context();
    let codebase = context.codebase.as_ref().ok_or_else(|| {
        Error::Command(
            "No repository is open, so there is nowhere to record what was found.".into(),
        )
    })?;
    let mut summary = Summary::default();
    let mut edits = Draft::default();
    if reports.is_empty() {
        return Ok((edits, summary));
    }
    let mut recorder = Recorder::new(model);
    // The tool keeps one name: the one this run gave it.
    let tool = observer(&run.by, true);
    for fact in model.facts(&tool).iter().filter(|fact| fact.predicate == T.label) {
        edits.stage_remove(Statement {
            subject: tool.clone(),
            predicate: fact.predicate.clone(),
            object: fact.object.clone(),
        });
    }
    for report in reports {
        let outcome = report.verdict.outcome();
        let record = ObservationRecord {
            iri: observation_name(model, &codebase.iri, &report.intent),
            of: report.intent.clone(),
            codebase: codebase.iri.clone(),
            revision: codebase.revision.clone(),
            fingerprint: codebase.fingerprint.clone(),
            atlas_revision: context.atlas_revision.clone(),
            atlas_fingerprint: context.atlas_fingerprint.clone(),
            intent_fingerprint: model.intent_fingerprint(&report.intent),
            answers: report.answers.clone(),
            required: report.required,
            outcome,
            held_before: false,
            by: run.by.clone(),
            by_tool: true,
            method: Method::ToolRun,
            at: run.at,
            note: report.note(),
            measures: measures(&report.signals),
            // Places are kept only for an intent that is not held. They are
            // what needs work.
            findings: if outcome == Outcome::NotBorneOut {
                findings(&report.signals, &report.locations)
            } else {
                vec![]
            },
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

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    fn at(path: &str, line: Option<u64>) -> Location {
        Location {
            path: path.into(),
            line,
        }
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
            ("fast_layer_reaches", "fast layer reach"),
            ("failures_not_named", "failure not named"),
            ("test_classes", "test class"),
            ("flushes", "flush"),
            ("regexes", "regex"),
            ("broad_except_clauses", "broad except clause"),
            ("releases", "release"),
            ("sizes", "size"),
        ] {
            assert_eq!(kind_words(signal), words);
        }
    }

    #[test]
    fn a_name_that_cannot_be_said_as_one_thing_is_left_as_it_is() {
        for (signal, words) in [
            // The verb would have to change too.
            ("tests_that_assert_nothing", "tests that assert nothing"),
            ("tests_that_reach_files", "tests that reach files"),
            // The ending does not tell.
            ("caches", "caches"),
            ("expected_statuses", "expected statuses"),
            ("aliases", "aliases"),
            // Not plurals.
            ("status", "status"),
            ("analysis", "analysis"),
            ("series", "series"),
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
        let counted = measures(&object(json!({
            "cargo_lints": {"clippy": ["all"], "rust": []},
            "members_without_lint_inheritance": [],
            "public_items": ["a", "b", "c"],
            "tracing_declared": false,
            "line_count": 12,
            "adherence_rate": 0.5,
            "profile": "rust-service",
            "skipped": null
        })));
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
            &object(json!({
                "print_macros": [
                    {"arguments": "\"{}\", x", "macro": "eprintln", "where": "src/main.rs:63"},
                    {"arguments": "\"never pointed at\"", "macro": "print", "where": "src/main.rs:70"}
                ],
                "test_fakes": [{
                    "in_test_scope": true, "trait": "Clock", "type": "FixedClock",
                    "where": "tests/common/mod.rs:23"
                }],
                "public_items": ["src/lib.rs::scan"]
            })),
            &[
                at("src/main.rs", Some(63)),
                at("tests/common/mod.rs", Some(23)),
                at("src/lib.rs", Some(8)),
                at("Cargo.toml", None),
            ],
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
            &object(json!({"unwrap_or_expect_in_production": [
                {"call": "a.unwrap", "where": "src/a.rs:5"},
                {"call": "b.expect", "where": "src/a.rs:5"}
            ]})),
            &[at("src/a.rs", Some(5)), at("src/a.rs", Some(5))],
        );
        let calls: Vec<_> = found.iter().map(|finding| finding.value.as_deref()).collect();
        assert_eq!(calls, [Some("a.unwrap"), Some("b.expect")]);
        assert!(found.iter().all(|finding| finding.kind == "unwrap or expect in production"));
    }

    fn report(verdict: Verdict) -> Report {
        Report {
            intent: NamedNode::new_unchecked("http://example.com/intent"),
            answers: None,
            required: None,
            verdict,
            evidence: vec![],
            signals: Map::new(),
            locations: vec![],
        }
    }

    #[test]
    fn an_intent_with_two_checks_is_held_only_when_no_check_says_otherwise() {
        let unknown = || Verdict::NoVerdict("No parser".into());
        for (one, other, together) in [
            (Verdict::Held, Verdict::NotHeld, Verdict::NotHeld),
            (unknown(), Verdict::NotHeld, Verdict::NotHeld),
            (Verdict::Held, unknown(), unknown()),
            (Verdict::FoundNoFault, unknown(), unknown()),
            (Verdict::FoundNoFault, Verdict::NotHeld, Verdict::NotHeld),
            (Verdict::FoundNoFault, Verdict::Held, Verdict::FoundNoFault),
            (Verdict::FoundNoFault, Verdict::DoesNotApply, Verdict::FoundNoFault),
            (Verdict::DoesNotApply, Verdict::Held, Verdict::Held),
            (Verdict::DoesNotApply, Verdict::DoesNotApply, Verdict::DoesNotApply),
        ] {
            assert_eq!(report(one.clone()).and(report(other.clone())).verdict, together);
            assert_eq!(report(other).and(report(one)).verdict, together);
        }
    }

    #[test]
    fn two_checks_that_agree_keep_what_both_saw_and_otherwise_the_deciding_one_is_kept() {
        let saw = |verdict, evidence: &str| Report {
            evidence: vec![evidence.into()],
            ..report(verdict)
        };
        let both = saw(Verdict::NotHeld, "one").and(saw(Verdict::NotHeld, "two"));
        assert_eq!(both.note().as_deref(), Some("one. two."));
        let apart = saw(Verdict::Held, "fine").and(saw(Verdict::NotHeld, "broken"));
        assert_eq!(apart.note().as_deref(), Some("broken."));
    }

    #[test]
    fn what_two_checks_counted_is_added_up_and_what_cannot_be_is_left_out() {
        let counted = |signals: Value| Report {
            signals: object(signals),
            ..report(Verdict::Held)
        };
        let both = counted(json!({
            "fakes": ["a"], "lints": {"all": 1}, "files": 12,
            "traced": true, "typed": true, "rate": 0.5, "only_one": 3
        }))
        .and(counted(json!({
            "fakes": ["a", "b"], "lints": {"all": 1, "style": 2}, "files": 30,
            "traced": false, "typed": true, "rate": 0.25
        })));
        let told: Vec<String> = measures(&both.signals).iter().map(Measure::words).collect();
        assert_eq!(
            told,
            [
                "fakes: 3",
                "files: 42",
                "lints: 3",
                "only one: 3",
                "typed: yes"
            ]
        );
    }

    #[test]
    fn a_check_that_found_no_fault_could_not_tell_and_its_note_is_what_it_saw() {
        let told = Report {
            evidence: vec!["No print macro is used".into(), "12 files read.".into()],
            ..report(Verdict::FoundNoFault)
        };
        assert_eq!(told.verdict.outcome(), Outcome::Undetermined);
        assert_eq!(told.note().as_deref(), Some("No print macro is used. 12 files read."));
    }

    #[test]
    fn the_note_of_a_check_with_no_verdict_is_its_reason_alone() {
        let told = Report {
            evidence: vec!["12 files read".into()],
            ..report(Verdict::NoVerdict("KeyError: 'business_rule_pattern'".into()))
        };
        assert_eq!(told.note().as_deref(), Some("KeyError: 'business_rule_pattern'."));
    }
}
