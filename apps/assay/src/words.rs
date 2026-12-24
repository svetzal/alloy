//! The text every command shares.
use alloy_graph::domain::{
    FindingView, NoRecordReason, ObservationView, Standing, StandingState, WithoutRecord,
    check::LOCATION, close, humanise,
};
use alloy_workbench::key;

/// How many findings of one intent, or places of one thing to judge, a list
/// shows before it says how many more there are.
pub const FINDINGS_SHOWN: usize = 5;

/// How much of a finding a list shows. A check can quote a whole statement.
const FINDING_WIDTH: usize = 120;

/// A count of things, such as "1 intent" or "3 intents".
pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// A finding with its place first, as compilers print one.
fn finding(finding: &FindingView) -> String {
    let mut what = match (&finding.value, finding.kind == LOCATION) {
        (None, true) => String::new(),
        (None, false) => finding.kind.clone(),
        (Some(value), true) => value.clone(),
        (Some(value), false) => format!("{}: {value}", finding.kind),
    };
    if let Some(detail) = &finding.detail {
        what.push_str(&format!(" ({detail})"));
    }
    match finding.place() {
        Some(place) if what.is_empty() => place,
        Some(place) => format!("{place}  {}", what.trim()),
        None => what,
    }
}

/// The places an observation points at, each on a line of its own.
pub fn findings(view: &ObservationView, all: bool) -> Vec<String> {
    let shown = if all {
        view.findings.len()
    } else {
        FINDINGS_SHOWN
    };
    let mut lines: Vec<String> = view
        .findings
        .iter()
        .take(shown)
        .map(|found| {
            if all {
                finding(found)
            } else {
                shortened(&finding(found))
            }
        })
        .collect();
    let more = view.findings.len().saturating_sub(shown);
    if more > 0 {
        lines.push(format!("and {more} more"));
    }
    lines
}

fn shortened(text: &str) -> String {
    match text.char_indices().nth(FINDING_WIDTH) {
        Some((end, _)) => format!("{}...", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// The title of an intent and its key, as two lines.
pub fn heading(standing: &Standing) -> String {
    format!("  {}\n    {}\n", standing.title, key(&standing.intent))
}

/// A line of what is said about an intent.
pub fn line(text: &str) -> String {
    format!("    {text}\n")
}

/// How an intent stands, in a few words.
pub fn state(standing: &Standing) -> &'static str {
    match standing.kind.into() {
        StandingState::IntentChanged => "changed since it was checked",
        StandingState::Drifted => "drifted",
        StandingState::NotHeld => "not held",
        StandingState::HeldUnrecorded => "held, not decided",
        StandingState::Undetermined => "could not tell",
        StandingState::Held => "held",
        StandingState::NotChecked => "not checked",
        StandingState::Deferred => "put off",
        StandingState::Declined => "declined",
        StandingState::DoesNotApply => "does not apply",
        StandingState::NoRecord => "no record",
    }
}

/// The intents through which a part of another was looked at, in one line, each with how
/// it stands in the words of `state`.
pub fn through(specific: &[Standing], state: impl Fn(&Standing) -> &'static str) -> String {
    let one = |standing: &Standing| {
        let older = if standing.needs_recheck() {
            ", with older check code"
        } else {
            ""
        };
        format!("{} ({}{older})", key(&standing.intent), state(standing))
    };
    specific.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// What the codebase says of its own about an intent.
pub fn own_terms(standing: &Standing) -> String {
    let mut text: String = standing
        .expectations
        .iter()
        .map(|claim| line(&format!("What we expect here: {}", close(&claim.text))))
        .collect();
    if !standing.paths.is_empty() {
        text.push_str(&line(&format!("Applies to {}.", standing.paths.join(", "))));
    }
    text
}

fn because(intents: &[WithoutRecord], why: NoRecordReason) -> Vec<&WithoutRecord> {
    intents.iter().filter(|intent| intent.why == why).collect()
}

/// How many intents for the codebase nothing is recorded about, as the last
/// lines of a report. Empty when there are none.
pub fn count_without_record(intents: &[WithoutRecord]) -> String {
    let mut text = String::new();
    match because(intents, NoRecordReason::NoCheck).len() {
        0 => {}
        1 => text.push_str(
            "1 more intent for this codebase has no check and no decision. List it with `assay status --all`.\n",
        ),
        more => text.push_str(&format!(
            "{more} more intents for this codebase have no check and no decision. List them with `assay status --all`.\n"
        )),
    }
    match because(intents, NoRecordReason::NoResult).len() {
        0 => {}
        more => text.push_str(&format!(
            "{} a check, with no result recorded here and no decision. Record what the checks find with `assay check --apply`.\n",
            count(more, "more intent has", "more intents have")
        )),
    }
    if text.is_empty() {
        text
    } else {
        format!("\n{text}")
    }
}

/// The intents for the codebase that nothing is recorded about, by reason and
/// then by category.
pub fn list_without_record(intents: &[WithoutRecord]) -> String {
    let mut text = String::new();
    for (why, heading) in [
        (NoRecordReason::NoCheck, "No check and no decision"),
        (
            NoRecordReason::NoResult,
            "A check with no result recorded here, and no decision",
        ),
    ] {
        let listed = because(intents, why);
        if listed.is_empty() {
            continue;
        }
        text.push_str(&format!("\n{heading} ({})\n", listed.len()));
        for category in listed.chunk_by(|a, b| a.category == b.category) {
            let name = category[0].category.as_deref().map_or("No category".into(), humanise);
            text.push_str(&format!("  {name}\n"));
            for intent in category {
                text.push_str(&format!("    {}\n      {}\n", intent.title, key(&intent.intent)));
            }
        }
    }
    text
}

/// What a writing command did, or would do, to the record files.
pub fn files(files: &[String], applied: bool) -> String {
    match (files, applied) {
        ([], _) => "Nothing changes in the records.\n".into(),
        (files, true) => format!("Wrote {}.\n", files.join(", ")),
        (files, false) => format!("Would write {}.\n", files.join(", ")),
    }
}
