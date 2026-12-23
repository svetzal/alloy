//! `assay resolve`: settle checks that were made before their commit existed.
use super::Answer;
use crate::{
    json,
    words::{self, count},
};
use alloy_graph::domain::resolve::Verdict;
use alloy_workbench::{Common, Session, computer::Computer};
use anyhow::Result;
use serde_json::json;
use std::sync::Arc;

/// Settle what can be settled.
pub fn run(common: &Common, apply: bool, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let mut session = Session::open(common, computer)?;
    let resolutions = session.store().resolutions().to_vec();
    let draft = session.store().resolve_draft()?;
    let resolved = resolutions
        .iter()
        .filter(|resolution| matches!(resolution.verdict, Verdict::Resolved(_)))
        .count();
    let files = session.save(&draft, apply)?.codebase;
    let json = json::report(
        "resolve",
        json!({
            "pointers": resolutions,
            "resolved": resolved,
            "applied": apply,
            "files": files,
        }),
    );
    let mut text: String = resolutions
        .iter()
        .map(|resolution| format!("{}\n", resolution.line()))
        .collect();
    if resolutions.is_empty() {
        text.push_str("Every check was made at a commit. There is nothing to settle.\n");
    } else {
        text.push_str(&format!(
            "{} of {} can be settled.\n",
            resolved,
            count(resolutions.len(), "pointer", "pointers")
        ));
        text.push_str(&words::files(&files, apply));
    }
    Ok(Answer::new(common.json, text, &json, session.notices()).planned(!files.is_empty(), apply))
}
