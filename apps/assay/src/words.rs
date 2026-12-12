//! The text every command shares.
use crate::names::key;
use alloy_graph::domain::{FindingView, ObservationView, Standing, check::LOCATION, close};

/// How many findings of one intent a list shows before it says how many more
/// there are.
const FINDINGS_SHOWN: usize = 5;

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

/// What a writing command did, or would do, to the record files.
pub fn files(files: &[String], applied: bool) -> String {
    match (files, applied) {
        ([], _) => "Nothing changes in the records.\n".into(),
        (files, true) => format!("Wrote {}.\n", files.join(", ")),
        (files, false) => format!("Would write {}.\n", files.join(", ")),
    }
}

/// What to tell a person who asked for a plan.
pub const PLAN_ONLY: &str = "Nothing was written. To write this, run it again with --apply.";
