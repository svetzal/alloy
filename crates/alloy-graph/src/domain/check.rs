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
use std::collections::{BTreeMap, HashMap, VecDeque};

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

    /// Which verdict decides when the checks of one intent differ: the one
    /// with the highest number.
    fn weight(&self) -> u8 {
        match self {
            Self::NotHeld => 4,
            Self::NoVerdict(_) => 3,
            Self::FoundNoFault => 2,
            Self::Held => 1,
            Self::DoesNotApply => 0,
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
    /// What all checks of one intent found, as one report. `None` when there
    /// are no reports. One report alone is left as it is.
    ///
    /// The intent is held only when every check that applies shows it: one that
    /// is not held decides, then one with no verdict, then one that found no
    /// fault, then one that is held. Only the reports with the deciding verdict
    /// are kept. What they saw and where follows the order of the reports.
    ///
    /// Signals of one name are joined over all the reports that are kept and
    /// give one. Lists become one list, and maps become how many things they
    /// hold between them. Counts are added up. Anything else, such as a yes or
    /// a rate, stays only when all of them say the same.
    ///
    /// Give it all the reports of the intent at once. A report that was joined
    /// no longer tells what was left out of it, so joining it with another can
    /// give a different answer.
    ///
    /// ```
    /// use alloy_graph::{
    ///     domain::check::{Report, Verdict},
    ///     vocab::{self, Kind},
    /// };
    /// use serde_json::json;
    ///
    /// let report = |verdict, saw: &str, modules: u64, documented: bool| Report {
    ///     intent: vocab::instance(Kind::Intent, &["team/small-modules"]),
    ///     answers: None,
    ///     required: Some(true),
    ///     verdict,
    ///     evidence: vec![saw.into()],
    ///     signals: [
    ///         ("modules".to_owned(), json!(modules)),
    ///         ("documented".to_owned(), json!(documented)),
    ///     ]
    ///     .into_iter()
    ///     .collect(),
    ///     locations: vec![],
    /// };
    /// let api = report(Verdict::Held, "The api is small.", 12, true);
    /// let page = report(Verdict::Held, "The page is small.", 3, false);
    /// let tool = report(Verdict::Held, "The tool is small.", 5, true);
    /// let worker = report(Verdict::NotHeld, "The worker has 4000 lines.", 1, true);
    ///
    /// let held = Report::joined([api.clone(), page, tool]).expect("three reports are given");
    /// assert_eq!(held.signals["modules"], 20);
    /// // They do not agree on this one.
    /// assert!(!held.signals.contains_key("documented"));
    ///
    /// let all = Report::joined([api, worker]).expect("two reports are given");
    /// assert_eq!(all.verdict, Verdict::NotHeld);
    /// // What the other check saw is no reason for this verdict, so it is left out.
    /// assert_eq!(all.evidence, ["The worker has 4000 lines."]);
    ///
    /// assert_eq!(Report::joined([]), None);
    /// ```
    #[must_use]
    pub fn joined(reports: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut reports: Vec<Self> = reports.into_iter().collect();
        let deciding = reports.iter().map(|report| report.verdict.weight()).max()?;
        reports.retain(|report| report.verdict.weight() == deciding);
        if reports.len() == 1 {
            return reports.pop();
        }
        let reasons: Vec<String> = reports
            .iter()
            .filter_map(|report| match &report.verdict {
                Verdict::NoVerdict(reason) => sentence(reason),
                _ => None,
            })
            .collect();
        let mut reports = reports.into_iter();
        let mut joined = reports.next()?;
        if let Verdict::NoVerdict(reason) = &mut joined.verdict {
            *reason = reasons.join(" ");
        }
        let mut given: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (name, value) in std::mem::take(&mut joined.signals) {
            given.entry(name).or_default().push(value);
        }
        for report in reports {
            joined.evidence.extend(report.evidence);
            joined.locations.extend(report.locations);
            for (name, value) in report.signals {
                given.entry(name).or_default().push(value);
            }
        }
        joined.signals = given
            .into_iter()
            .filter_map(|(name, values)| Some((name, together(values)?)))
            .collect();
        Some(joined)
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

/// What all checks that gave a signal of one name counted between them. `None`
/// when there is no such thing: of a yes and a no, of two rates, or of a number
/// and a map. It looks at all the values at once, because what two of them come
/// to does not say what they were.
fn together(mut values: Vec<Value>) -> Option<Value> {
    if values.len() == 1 {
        return values.pop();
    }
    if values.iter().all(Value::is_array) {
        let lists = values.into_iter().filter_map(|value| match value {
            Value::Array(items) => Some(items),
            _ => None,
        });
        return Some(lists.flatten().collect());
    }
    // Only how many a map holds is used, and two can hold the same name.
    if let Some(maps) = values.iter().map(Value::as_object).collect::<Option<Vec<_>>>() {
        return Some(maps.iter().map(|entries| entries.len()).sum::<usize>().into());
    }
    if let Some(counts) = values.iter().map(Value::as_u64).collect::<Option<Vec<_>>>() {
        let sum = counts.into_iter().try_fold(0, u64::checked_add)?;
        return Some(sum.into());
    }
    let last = values.pop()?;
    values.iter().all(|value| *value == last).then_some(last)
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

    /// The reports of one intent as one, for reports that are there.
    fn joined(reports: Vec<Report>) -> Report {
        Report::joined(reports).unwrap()
    }

    /// Three things in every order.
    fn orders<T: Clone>([a, b, c]: [T; 3]) -> [[T; 3]; 6] {
        [
            [&a, &b, &c],
            [&a, &c, &b],
            [&b, &a, &c],
            [&b, &c, &a],
            [&c, &a, &b],
            [&c, &b, &a],
        ]
        .map(|order| order.map(T::clone))
    }

    fn counted(signals: Value) -> Report {
        Report {
            signals: object(signals),
            ..report(Verdict::Held)
        }
    }

    fn told(report: &Report) -> Vec<String> {
        measures(&report.signals).iter().map(Measure::words).collect()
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
            let both = joined(vec![report(one.clone()), report(other.clone())]);
            assert_eq!(both.verdict, together);
            assert_eq!(joined(vec![report(other), report(one)]).verdict, together);
        }
    }

    #[test]
    fn checks_that_agree_keep_what_each_saw_and_otherwise_only_the_deciding_ones_do() {
        let saw = |verdict, evidence: &str| Report {
            evidence: vec![evidence.into()],
            signals: object(json!({"files": 1, "seen": [evidence]})),
            locations: vec![at(evidence, None)],
            ..report(verdict)
        };
        let both = joined(vec![saw(Verdict::NotHeld, "one"), saw(Verdict::NotHeld, "two")]);
        assert_eq!(both.note().as_deref(), Some("one. two."));
        // Those that decide come after others, and with others between them.
        let apart = joined(vec![
            saw(Verdict::Held, "fine"),
            saw(Verdict::FoundNoFault, "no fault"),
            saw(Verdict::NotHeld, "broken"),
            saw(Verdict::Held, "good"),
            saw(Verdict::NotHeld, "bad"),
        ]);
        let expected = Report {
            evidence: vec!["broken".into(), "bad".into()],
            signals: object(json!({"files": 2, "seen": ["broken", "bad"]})),
            locations: vec![at("broken", None), at("bad", None)],
            ..report(Verdict::NotHeld)
        };
        assert_eq!(apart, expected);
    }

    #[test]
    fn the_reasons_of_checks_with_no_verdict_are_all_kept_and_blank_ones_left_out() {
        let failed = |reason: &str| report(Verdict::NoVerdict(reason.into()));
        let all = joined(vec![
            failed("No parser"),
            failed(" "),
            report(Verdict::Held),
            failed("It stopped."),
        ]);
        assert_eq!(all.verdict, Verdict::NoVerdict("No parser. It stopped.".into()));
    }

    #[test]
    fn what_two_checks_counted_is_added_up_and_what_cannot_be_is_left_out() {
        let both = joined(vec![
            counted(json!({
                "fakes": ["a"], "lints": {"all": 1}, "files": 12,
                "traced": true, "typed": true, "rate": 0.5, "only_one": 3
            })),
            counted(json!({
                "fakes": ["a", "b"], "lints": {"all": 1, "style": 2}, "files": 30,
                "traced": false, "typed": true, "rate": 0.25
            })),
        ]);
        assert_eq!(
            told(&both),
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
    fn what_three_checks_counted_is_the_same_in_every_order() {
        for (values, expected) in [
            // One that differs is enough, wherever it is.
            ([json!(true), json!(false), json!(true)], None),
            ([json!(0.5), json!(0.25), json!(0.5)], None),
            ([json!(true), json!(true), json!(true)], Some("it: yes")),
            ([json!(0.5), json!(0.5), json!(0.5)], Some("it: 0.5")),
            ([json!(1), json!(2), json!(3)], Some("it: 6")),
            ([json!(["a"]), json!([]), json!(["a", "b"])], Some("it: 3")),
            ([json!({"a": 1}), json!({"a": 1, "b": 2}), json!({"c": 3})], Some("it: 4")),
            // Different kinds do not add up, whatever two of them come to.
            ([json!({"a": 1}), json!({"b": 2}), json!(2)], None),
            ([json!({"a": 1}), json!(1), json!(1)], None),
            ([json!(["a"]), json!(["b"]), json!(2)], None),
            // More than a count can hold.
            ([json!(u64::MAX), json!(1), json!(0)], None),
        ] {
            for order in orders(values) {
                let reports = order.clone().map(|value| counted(json!({"it": value})));
                assert_eq!(told(&joined(reports.into())), Vec::from_iter(expected), "{order:?}");
            }
        }
    }

    #[test]
    fn a_signal_that_only_some_checks_give_is_joined_from_those() {
        let none = json!({});
        for (signals, expected) in [
            ([json!({"it": true}), none.clone(), json!({"it": false})], none.clone()),
            (
                [
                    json!({"it": {"a": 1}}),
                    none.clone(),
                    json!({"it": {"a": 1}}),
                ],
                json!({"it": 2}),
            ),
            // The only one that gives it is left as it was.
            ([json!({"it": {"a": 1}}), none.clone(), none], json!({"it": {"a": 1}})),
        ] {
            for order in orders(signals) {
                let all = joined(order.clone().map(counted).into());
                assert_eq!(all.signals, object(expected.clone()), "{order:?}");
            }
        }
    }

    #[test]
    fn lists_and_places_follow_the_order_of_the_reports() {
        let saw = |name: &str| Report {
            evidence: vec![name.into()],
            locations: vec![at(name, Some(1))],
            ..counted(json!({"seen": [name]}))
        };
        let all = joined(vec![saw("b"), saw("c"), saw("a")]);
        assert_eq!(all.evidence, ["b", "c", "a"]);
        assert_eq!(all.signals, object(json!({"seen": ["b", "c", "a"]})));
        assert_eq!(all.locations, ["b", "c", "a"].map(|name| at(name, Some(1))));
    }

    #[test]
    fn a_report_alone_is_left_as_it_is() {
        for verdict in [Verdict::Held, Verdict::NoVerdict("No parser".into())] {
            let alone = Report {
                evidence: vec!["one".into(), " ".into()],
                signals: object(json!({"lints": {"all": 1}, "rate": 0.5, "profile": "x"})),
                locations: vec![at("src/a.rs", Some(1))],
                ..report(verdict)
            };
            assert_eq!(joined(vec![alone.clone()]), alone);
        }
        assert_eq!(Report::joined([]), None);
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
