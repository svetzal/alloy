//! Reading the times and the dates of a codebase's records, and writing them again.
//!
//! Each line of the input is the text of the time of one check and of the date of one
//! decision. A second reader, below, says which texts are a time or a date and which
//! one each is. It shares no parser with the library.
#![no_main]

include!("../../tests/common/example.rs");

use alloy_graph::{
    DomainModel, Draft,
    domain::{
        Decision, Outcome,
        commands::{Command, stage},
    },
    env::RandomIds,
    model::{Literal, NamedNode},
    vocab,
};
use jiff::{
    Timestamp,
    civil::{Date, DateTime},
    tz::{Offset, TimeZone},
};
use libfuzzer_sys::fuzz_target;

/// The most lines of one input that are looked at. Reading the store costs much more
/// than reading a time, so each run reads some.
const MOST: usize = 8;

fuzz_target!(|input: &str| {
    let texts: Vec<&str> = input.lines().take(MOST).collect();
    let files = codebase_with(&texts);
    let mut store = open(&files);
    let model = store.domain().expect("the store is in memory");

    let mut draft = Draft::default();
    let mut written = vec![];
    for (index, text) in texts.iter().enumerate() {
        let (when, decided_on) = read(&model, index);
        assert_eq!(when, time(text), "the time {text:?}");
        // The library may read what only the lenient reader does, and has to read the rest.
        if decided_on.is_some() || date(text, false).is_some() {
            assert_eq!(decided_on, date(text, true), "the date {text:?}");
        }
        if let Some(at) = when {
            record(at, index, &model, &mut draft);
            written.push((index, at));
        }
    }
    if written.is_empty() {
        return;
    }

    store.commit(&draft).expect("a time that was read can be written");
    let again = open(&files).domain().expect("the store is in memory");
    for (index, at) in written {
        let (when, decided_on) = read(&again, index);
        assert!(when.is_some(), "{at} was written and cannot be read");
        let when = when.expect("asserted above");
        assert_eq!(when.subsec_nanosecond(), 0, "{at} is written to the second");
        let cut_off = at.duration_since(when).as_nanos();
        assert!((0..1_000_000_000).contains(&cut_off), "{at} was written as {when}");
        assert_eq!(decided_on, Some(TimeZone::UTC.to_datetime(at).date()), "the day of {at}");
    }
});

fn intent(index: usize) -> NamedNode {
    vocab::instance(vocab::Kind::Intent, &["local", "rates", &index.to_string()])
}

/// A codebase with an intent of its own for each text, decided about on that date and
/// looked at at that time.
fn codebase_with(texts: &[&str]) -> MemoryFiles {
    let mut intents = String::new();
    let mut observations = String::new();
    for (index, text) in texts.iter().enumerate() {
        // Without a datatype, because the store writes a typed time in its own way.
        let text = Literal::new_simple_literal(*text);
        let codebase = "<https://vetzal.com/id/codebase/rates>";
        let intent = intent(index);
        intents.push_str(&format!(
            "{intent} a <{i}Intent> ; <{i}appliesIn> {codebase} ; <{i}stance> <{i}declined> ; \
             <http://purl.org/dc/terms/date> {text} .\n",
            i = vocab::INTENT_NS,
        ));
        observations.push_str(&format!(
            "<https://vetzal.com/id/observation/rates.{index}> a <{o}Observation> ; \
             <{o}of> {intent} ; <{o}inCodebase> {codebase} ; <{o}found> <{o}borneOut> ; \
             <{o}observedAt> {text} .\n",
            o = vocab::OBSERVATION_NS,
        ));
    }
    let codebase = format!(
        "<https://vetzal.com/id/codebase/rates> a <{}Codebase> ; \
         <http://purl.org/dc/terms/title> \"Rate card\" .\n",
        vocab::INTENT_NS
    );
    MemoryFiles::new([
        ("/rates/.intent/codebase.ttl", codebase),
        ("/rates/.intent/intents.ttl", intents),
        ("/rates/.intent/observations.ttl", observations),
    ])
}

fn open(files: &MemoryFiles) -> GraphStore {
    let inputs = Inputs {
        atlas: None,
        editable: false,
        repository: Some("/rates".into()),
    };
    let env = Environment {
        clock: Box::new(Stopped),
        revisions: Box::new(NoHistory),
        files: Box::new(files.clone()),
    };
    let store = GraphStore::build(&inputs, env).expect("the files are in memory");
    assert_eq!(store.report().repository_failures, [], "the records are sound");
    store
}

/// The time of the check of an intent and the date of the decision about it.
fn read(model: &DomainModel, index: usize) -> (Option<Timestamp>, Option<Date>) {
    let standing = model.standing(&intent(index)).expect("each intent is there");
    let observation = standing.observation.expect("each intent was looked at");
    (observation.when, standing.decided_on)
}

/// Decide about an intent and look at it, both at this time.
fn record(at: Timestamp, index: usize, model: &DomainModel, draft: &mut Draft) {
    let by = String::from("A person");
    for command in [
        Command::TakeStance {
            intent: intent(index),
            stance: Decision::Adopted,
            reason: None,
            by: by.clone(),
            at,
        },
        Command::RecordObservation {
            intent: intent(index),
            outcome: Outcome::NotBorneOut,
            note: None,
            measures: vec![],
            findings: vec![],
            by: by.clone(),
            at,
        },
    ] {
        stage(&command, model, &RandomIds, draft).expect("both can be recorded");
    }
}

/// The number that these bytes write, when all of them are digits.
fn number(digits: &[u8]) -> Option<i32> {
    (!digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
        .then(|| digits.iter().fold(0, |sum, digit| sum * 10 + i32::from(digit - b'0')))
}

/// The time that RFC 3339 says a text is, to the nanosecond.
fn time(text: &str) -> Option<Timestamp> {
    let text = text.replacen('\u{2212}', "-", 1);
    let text = text.as_bytes();
    let part = |from: usize, to: usize| number(text.get(from..to)?);
    let small = |from: usize| part(from, from + 2).and_then(|number| i8::try_from(number).ok());
    let marks = [(4, "-"), (7, "-"), (10, "Tt "), (13, ":"), (16, ":")];
    if !marks
        .iter()
        .all(|(at, any)| text.get(*at).is_some_and(|mark| any.as_bytes().contains(mark)))
    {
        return None;
    }
    let mut zone = 19;
    let mut nanos = 0;
    if text.get(zone) == Some(&b'.') {
        let digits = text[20..].iter().take_while(|byte| byte.is_ascii_digit()).count();
        zone += 1 + digits;
        let mut kept = text[20..zone].to_vec();
        kept.resize(9, b'0');
        nanos = number(&kept).filter(|_| digits > 0)?;
    }
    let ahead = match text.get(zone..)? {
        b"Z" | b"z" => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let (hours, minutes) = (part(zone + 1, zone + 3)?, part(zone + 4, zone + 6)?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            (hours * 60 + minutes) * if *sign == b'-' { -60 } else { 60 }
        }
        _ => return None,
    };
    let second = small(17).filter(|second| *second <= 60)?.min(59);
    let year = i16::try_from(part(0, 4)?).ok()?;
    let there =
        DateTime::new(year, small(5)?, small(8)?, small(11)?, small(14)?, second, nanos).ok()?;
    let time = Offset::from_seconds(ahead).ok()?.to_timestamp(there).ok()?;
    // The records are written in UTC, where such a year has no four digits.
    (TimeZone::UTC.to_datetime(time).year() >= 0).then_some(time)
}

/// The date that a text is: a year, a month and a day, with or without zeros in front.
/// The library also takes space and a sign in front of each, and `lenient` does too.
fn date(text: &str, lenient: bool) -> Option<Date> {
    let bare = text.replace(|c: char| lenient && (c.is_ascii_whitespace() || c == '+'), "");
    let (sign, bare) = match bare.strip_prefix('-') {
        Some(rest) if lenient => (-1, rest),
        _ => (1, bare.as_str()),
    };
    let parts: Vec<&[u8]> = bare.as_bytes().split(|byte| *byte == b'-').collect();
    let [year, month, day] = parts[..] else {
        return None;
    };
    if year.len() > 4 || month.len() > 2 || day.len() > 2 {
        return None;
    }
    let year = i16::try_from(number(year)?).ok()?;
    let small = |digits| i8::try_from(number(digits)?).ok();
    Date::new(sign * year, small(month)?, small(day)?).ok()
}
