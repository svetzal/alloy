//! `assay validate`: whether a catalogue can be used, for whoever edits it.
//!
//! What makes a catalogue sound is decided in `alloy_graph::catalogue`. This
//! prints what was found.
use super::{Answer, editing};
use crate::{json, words::count};
use alloy_graph::catalogue::{Examined, Problem, examine};
use alloy_workbench::{Common, computer::Computer};
use anyhow::Result;
use serde_json::{Value, json};
use std::{collections::BTreeMap, sync::Arc};

/// The exit code when the catalogue has problems.
const HAS_PROBLEMS: u8 = 1;

/// Look at the whole catalogue, and say what is wrong with it.
pub fn run(common: &Common, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let catalogue = editing::open(common, computer)?;
    let examined = examine(&*computer.files(), &catalogue.folder)?;
    let (what_was_read, read) = editing::what_was_read(&catalogue);
    let code = if examined.problems.is_empty() {
        0
    } else {
        HAS_PROBLEMS
    };
    let json = json::report(
        "validate",
        json!({
            "catalogue": read,
            "examined": counts(&examined),
            "valid": examined.problems.is_empty(),
            "problems": examined.problems,
            "exit_code": code,
        }),
    );
    let text = format!("{what_was_read}\n\n{}{}\n", list(&examined.problems), summary(&examined));
    let notices = catalogue.left_out_notice().into_iter().collect();
    let mut answer = Answer::new(common.json, text, &json, notices);
    answer.code = code;
    Ok(answer)
}

/// Every problem under its file. Files with the same problems share one list.
fn list(problems: &[Problem]) -> String {
    let mut by_file: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for problem in problems {
        let field = problem.field.as_ref().map(|field| format!("{field}: ")).unwrap_or_default();
        by_file
            .entry(&problem.file)
            .or_default()
            .push(format!("  {field}{}\n    {}\n", problem.problem, problem.fix));
    }
    let mut groups: Vec<(Vec<&str>, Vec<String>)> = vec![];
    for (file, lines) in by_file {
        match groups.iter_mut().find(|(_, others)| *others == lines) {
            Some((files, _)) => files.push(file),
            None => groups.push((vec![file], lines)),
        }
    }
    groups
        .iter()
        .map(|(files, lines)| format!("{}\n{}\n", files.join("\n"), lines.concat()))
        .collect()
}

/// What was looked at. Claim files and packs are named only when the catalogue
/// has some.
fn counts(examined: &Examined) -> Value {
    let mut counts = json!({
        "records": examined.records,
        "checks": examined.checks,
        "ecosystems": examined.ecosystems,
    });
    if examined.claims > 0 {
        counts["claims"] = examined.claims.into();
    }
    if examined.packs > 0 {
        counts["packs"] = examined.packs.into();
    }
    counts
}

fn summary(examined: &Examined) -> String {
    let when_some = |number, one, many| match number {
        0 => String::new(),
        number => format!(", {}", count(number, one, many)),
    };
    let looked_at = format!(
        "{}{}{}, {} and {}",
        count(examined.records, "record", "records"),
        when_some(examined.claims, "claim file", "claim files"),
        when_some(examined.packs, "language pack", "language packs"),
        count(examined.checks, "check", "checks"),
        count(examined.ecosystems, "ecosystem", "ecosystems")
    );
    let problems = &examined.problems;
    if problems.is_empty() {
        return format!("The catalogue can be used. It has {looked_at}.");
    }
    let mut files: Vec<&str> = problems.iter().map(|problem| problem.file.as_str()).collect();
    files.dedup();
    format!(
        "Found {} in {}. Looked at {looked_at}.",
        count(problems.len(), "problem", "problems"),
        count(files.len(), "file", "files")
    )
}
