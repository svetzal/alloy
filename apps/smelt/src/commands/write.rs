//! `smelt write`: keep the guidance in step with what was decided.
use crate::{
    cli::Target,
    diff,
    plan::{File, Plan, State},
};
use alloy_workbench::{Answer, Common, computer::Computer};
use anyhow::Result;
use serde_json::json;
use std::sync::Arc;

/// Show what the files should hold, and write it when asked.
pub fn run(
    common: &Common,
    target: &Target,
    apply: bool,
    computer: &Arc<dyn Computer>,
) -> Result<Answer> {
    let plan = Plan::make(common, target, computer)?;
    if apply {
        plan.write(&*computer.files())?;
    }
    let also_removed: Vec<String> = plan.files.iter().filter_map(File::also_removed).collect();
    let json = plan.json("write", json!({"applied": apply, "also_removed": also_removed}));
    let mut text = plan.heading();
    for file in &plan.files {
        text.push_str(&one(file, apply));
    }
    let changes = !plan.up_to_date();
    Ok(Answer::new(common.json, text, &json, plan.notices).planned(changes, apply))
}

/// What happened to a file, or what would, with the lines that change.
fn one(file: &File, applied: bool) -> String {
    if file.state == State::UpToDate {
        return format!("{} is up to date.\n", file.shown);
    }
    let shown = match file.also_removed() {
        Some(other) => format!("{}, a link, and {other}, the file that it leads to", file.shown),
        None => file.shown.clone(),
    };
    let (did, would) = match (&file.before, &file.after) {
        (None, _) => ("Created", "Would create"),
        (_, None) => ("Removed", "Would remove"),
        _ => ("Changed", "Would change"),
    };
    if applied {
        return format!("{did} {shown}.\n");
    }
    let text = |side: &Option<String>| side.clone().unwrap_or_default();
    let lines = diff::lines(&text(&file.before), &text(&file.after));
    if lines.is_empty() {
        return format!("\n{would} {shown}: only its line endings.\n");
    }
    format!("\n{would} {shown}:\n{}\n", lines.join("\n"))
}
