//! `smelt status`: does the guidance still say what was decided?
use crate::{cli::Target, plan::Plan};
use alloy_workbench::{Answer, Common, computer::Computer};
use anyhow::Result;
use serde_json::json;
use std::sync::Arc;

/// The exit code when the guidance is not what it should be.
const OUT_OF_DATE: u8 = 1;

/// Compare the files with what they should hold, and write nothing.
pub fn run(common: &Common, target: &Target, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let mut plan = Plan::make(common, target, computer)?;
    let code = if plan.up_to_date() { 0 } else { OUT_OF_DATE };
    let json = plan.json("status", json!({"exit_code": code}));
    let mut text = plan.heading();
    for file in &plan.files {
        text.push_str(&format!("{}: {}\n", file.shown, file.state.words()));
    }
    if code == OUT_OF_DATE {
        plan.notices.push(format!("To bring it up to date, run: {}", plan.command));
    }
    let mut answer = Answer::new(common.json, text, &json, plan.notices);
    answer.code = code;
    Ok(answer)
}
