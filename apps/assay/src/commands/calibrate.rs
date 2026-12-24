//! `assay calibrate`: whether the checks of a catalogue find what their fixtures say, for
//! whoever writes them.
//!
//! What is tried and what is wrong with it is decided in [`crate::calibration`]. This
//! finds the catalogue and prints what was found.
use super::{Answer, editing};
use crate::{
    calibration::{Calibration, Finding, Row, Wanted, calibrate},
    cli::CalibrateArgs,
    json,
    programs::Programs,
    words::count,
};
use alloy_workbench::{Common, computer::Computer};
use anyhow::Result;
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

/// The exit code when a check does not do what its fixtures say.
const HAS_PROBLEMS: u8 = 1;

/// Try the checks that a person asked for.
pub fn run(
    common: &Common,
    args: &CalibrateArgs,
    computer: &Arc<dyn Computer>,
    programs: &dyn Programs,
) -> Result<Answer> {
    let catalogue = editing::open(common, computer)?;
    let (what_was_read, read) = editing::what_was_read(&catalogue);
    let wanted = Wanted {
        languages: &args.languages,
        checks: &args.checks,
    };
    let limit = Duration::from_secs(args.limit.timeout);
    let tried = calibrate(&catalogue.folder, &wanted, limit, computer.as_ref(), programs)?;
    let wrong: Vec<&Row> = tried.rows.iter().filter(|row| !row.problems.is_empty()).collect();
    let code = if wrong.is_empty() { 0 } else { HAS_PROBLEMS };
    let json = json::report(
        "calibrate",
        json!({
            "catalogue": read,
            "tried": {"checks": tried.checks, "packs": tried.packs},
            "calibrated": wrong.is_empty(),
            "rows": tried.rows.iter().map(row_json).collect::<Vec<_>>(),
            "exit_code": code,
        }),
    );
    let text = format!("{what_was_read}\n\n{}{}\n", list(&wrong), summary(&tried, wrong.len()));
    let notices = catalogue.left_out_notice().into_iter().collect();
    let mut answer = Answer::new(common.json, text, &json, notices);
    answer.code = code;
    Ok(answer)
}

fn row_json(row: &Row) -> Value {
    json!({
        "language": row.language,
        "check": row.check,
        "run": row.run,
        "fixture": row.fixture,
        "arm": row.arm,
        "expected": row.expected.map(Finding::name),
        "found": row.found.map(Finding::name),
        "identical": row.identical,
        "ok": row.problems.is_empty(),
        "problems": row.problems,
    })
}

/// A check as a person can name it to the command.
fn name(row: &Row) -> Option<String> {
    row.check.as_ref().map(|check| format!("{}/{check}", row.language))
}

/// What is wrong, under the check that it is about, and how to see more.
fn list(wrong: &[&Row]) -> String {
    let mut wrong = wrong.to_vec();
    // The rows of one check are in several fixture sets. The sort keeps their order.
    wrong.sort_by_key(|row| (row.language.clone(), row.check.clone()));
    let mut text = String::new();
    for rows in wrong.chunk_by(|a, b| (&a.language, &a.check) == (&b.language, &b.check)) {
        let heading = name(rows[0]).unwrap_or_else(|| format!("{} fixtures", rows[0].language));
        text.push_str(&format!("{heading}\n"));
        for row in rows {
            let place: Vec<&str> =
                [&row.fixture, &row.arm].into_iter().flatten().map(String::as_str).collect();
            let mut indent = "  ";
            if !place.is_empty() {
                text.push_str(&format!("  {}\n", place.join("/")));
                indent = "    ";
            }
            for problem in &row.problems {
                text.push_str(&format!("{indent}{problem}\n"));
            }
        }
        text.push('\n');
    }
    if let Some(check) = wrong.iter().find_map(|row| name(row)) {
        text.push_str(&format!(
            "To try one check again, name it, such as: assay calibrate {check}\n"
        ));
    }
    if !wrong.is_empty() {
        text.push_str("To see every row, with what was expected and found, add --json.\n\n");
    }
    text
}

fn summary(tried: &Calibration, wrong: usize) -> String {
    let all = tried.rows.len();
    if all == 0 {
        return "No language pack here has checks or fixtures, so there was nothing to try.".into();
    }
    let looked_at = format!(
        "Tried {} of {}.",
        count(tried.checks, "check", "checks"),
        count(tried.packs, "language pack", "language packs")
    );
    let rows = count(all, "row", "rows");
    if wrong == 0 {
        format!("Nothing is wrong in {rows}. {looked_at}")
    } else {
        format!("Something is wrong in {wrong} of {rows}. {looked_at}")
    }
}
