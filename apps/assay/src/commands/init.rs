//! `assay init`: describe the codebase, which starts its records.
use super::Answer;
use crate::{cli::InitArgs, json, words::files};
use alloy_graph::domain::commands::Command;
use alloy_workbench::{
    Common, Edit,
    computer::Computer,
    session::{codebase, records_alone, save},
};
use anyhow::Result;
use serde_json::json;
use std::sync::Arc;

/// Describe the codebase.
pub fn run(common: &Common, args: &InitArgs, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let root = common.places.codebase(computer.as_ref())?;
    let (mut store, model) = records_alone(&root, computer.as_ref())?;
    let before = codebase(&model)?;
    let mut edit = Edit::new(&model);
    edit.make(&Command::DescribeCodebase {
        // With no name recorded, this is the name of the folder.
        title: args.name.clone().unwrap_or_else(|| before.title.clone()),
        description: args
            .description
            .clone()
            .or_else(|| before.description.clone())
            .unwrap_or_default(),
    })?;
    let written = save(&mut store, &edit.draft, args.apply.apply)?.codebase;
    let after = codebase(&edit.model)?;
    let json = json::report(
        "init",
        json!({
            "codebase": {"name": after.title, "description": after.description},
            "applied": args.apply.apply,
            "files": written,
        }),
    );
    let mut text = format!("{}\n", after.title);
    if let Some(description) = &after.description {
        text.push_str(&format!("{description}\n"));
    }
    text.push_str(&files(&written, args.apply.apply));
    let mut answer = Answer::new(common.json, text, &json, vec![])
        .planned(!written.is_empty(), args.apply.apply);
    if args.apply.apply && !before.declared {
        answer.notices.push(
            "Commit the .intent folder. To see what the checks find, run: assay check".into(),
        );
    }
    Ok(answer)
}
