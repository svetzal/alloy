//! `assay specialize`: what this codebase says of its own about an intent.
use super::Answer;
use crate::{
    cli::{Common, SpecializeArgs},
    json,
    names::{Names, key},
    session::{Edit, Session},
    words,
};
use alloy_graph::domain::{ClaimKind, commands::Command};
use anyhow::{Context, Result, anyhow, bail};
use serde_json::json;

/// Record the codebase's own terms for one intent.
pub fn run(common: &Common, args: &SpecializeArgs) -> Result<Answer> {
    if args.expectation.is_none() && args.paths.is_empty() && !args.no_paths {
        bail!("there is nothing to record. Give --expectation, --path or --no-paths");
    }
    let mut session = Session::open(common)?;
    session.needs_records()?;
    let intent = Names::of(&session.model).find(&args.intent)?;
    let name = key(&intent);
    let standing = |edit: &Edit| {
        edit.model.standing(&intent).ok_or_else(|| anyhow!("{name} is not an intent"))
    };
    let mut edit = Edit::new(&session.model);
    if standing(&edit)?.stance.is_none() {
        bail!(
            "this codebase has not decided about {name}. Its own terms go with a decision, so decide first, such as: assay adopt {name} --apply"
        );
    }
    if let Some(expectation) = args.expectation.as_deref().map(str::trim) {
        // Saying the same thing again adds nothing.
        if !standing(&edit)?.expectations.iter().any(|claim| claim.text == expectation) {
            edit.make(&Command::AddLocalReason {
                intent: intent.clone(),
                text: expectation.to_owned(),
                kind: ClaimKind::Expectation,
            })
            .with_context(|| name.clone())?;
        }
    }
    if args.no_paths || !args.paths.is_empty() {
        edit.make(&Command::SetLocalScope {
            intent: intent.clone(),
            paths: args.paths.clone(),
        })
        .with_context(|| name.clone())?;
    }
    let after = standing(&edit)?;
    let files = session.save(&edit.draft, args.apply.apply)?;
    let json = json::report(
        "specialize",
        json!({
            "intent": json::standing(&after),
            "applied": args.apply.apply,
            "files": files,
        }),
    );
    let mut text = words::heading(&after) + &words::own_terms(&after);
    if after.paths.is_empty() {
        text.push_str(&words::line("Applies to all of this codebase."));
    }
    text.push_str(&words::files(&files, args.apply.apply));
    Ok(Answer::new(common.json, text, &json, session.notices())
        .planned(!files.is_empty(), args.apply.apply))
}
