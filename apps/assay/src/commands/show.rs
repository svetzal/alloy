//! `assay show`: one intent, why it matters, how it stands and what checks it.
use super::Answer;
use crate::{
    json,
    words::{self, line},
};
use alloy_graph::{
    domain::{ClaimKind, IntentView, NamedCheck, Standing, close},
    ecosystems::of_all,
};
use alloy_workbench::{Common, Names, Session, Settings, computer::Computer, key, settings::FILE};
use anyhow::{Result, anyhow};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, sync::Arc};

/// Show one intent.
pub fn run(common: &Common, intent: &str, computer: &Arc<dyn Computer>) -> Result<Answer> {
    let session = Session::open(common, computer)?;
    let intent = Names::of(&session.model).find(intent)?;
    let settings = Settings::read(&*computer.files(), session.root()?, &session.model)?;
    let mut notices = session.notices();
    // Why an intent matters can be read whatever the codebase is written in.
    let projects = session.projects().map_err(|error| {
        let error = anyhow::Error::from(error);
        notices.push(format!("Which checks would run is not known: {error:#}"));
    });
    let projects = projects.ok();
    let ecosystems = of_all(projects.as_deref().unwrap_or_default());
    let through = projects.map(|projects| session.model.looked_at_through(&intent, &projects));
    let standing = session.model.standing(&intent).ok_or_else(|| {
        anyhow!("{} is named in the records, and nothing says what it is", key(&intent))
    })?;
    let view = session.model.intent(&intent);
    let given = settings.of(&intent);
    let reasons = |kind: ClaimKind| -> Vec<String> {
        view.iter()
            .flat_map(|view| view.reasons.iter().chain(&view.costs))
            .filter(|card| card.kind == kind)
            .map(|card| card.text.value.clone())
            .collect()
    };
    let why = Why {
        capability: view.as_ref().and_then(|view| Some(view.capability.as_ref()?.value.clone())),
        strategy: view.as_ref().and_then(|view| Some(view.strategy.as_ref()?.value.clone())),
        threats: reasons(ClaimKind::Threat),
        expectations: reasons(ClaimKind::Expectation),
        tradeoffs: reasons(ClaimKind::Cost),
    };
    let mut value = json::standing(&standing);
    value["looked_at_through"] = json!(through.as_deref().map(json::through));
    value["capability"] = json!(why.capability);
    value["strategy"] = json!(why.strategy);
    value["threats"] = json!(why.threats);
    value["shared_expectations"] = json!(why.expectations);
    value["tradeoffs"] = json!(why.tradeoffs);
    value["evidence"] = view
        .iter()
        .flat_map(|view| &view.evidence)
        .map(|evidence| {
            json!({
                "description": evidence.description.as_ref().map(|text| &text.value),
                "kind": evidence.kind,
                "required": evidence.required,
                "language": evidence.language,
                "run": evidence.run,
                "tool": evidence.tool,
                "rules": evidence.rules,
                "pack": evidence.pack,
                "runs_here": evidence.runs_in(&ecosystems),
            })
        })
        .collect();
    value["settings"] = json!(given);
    let [codebase, catalogue] =
        json::places(&session.model, session.codebase()?, session.catalogue.is_working_files());
    let json = json::report(
        "show",
        json!({"codebase": codebase, "catalogue": catalogue, "intent": value}),
    );
    let through = through.unwrap_or_default();
    let text = text(&standing, &through, &why, view.as_ref(), &ecosystems, &given);
    Ok(Answer::new(common.json, text, &json, notices))
}

/// Why an intent matters, from the catalogue.
struct Why {
    capability: Option<String>,
    strategy: Option<String>,
    threats: Vec<String>,
    expectations: Vec<String>,
    tradeoffs: Vec<String>,
}

fn text(
    standing: &Standing,
    through: &[Standing],
    why: &Why,
    view: Option<&IntentView>,
    ecosystems: &BTreeSet<String>,
    settings: &Map<String, Value>,
) -> String {
    let mut text = format!("{}\n{}\n", standing.title, key(&standing.intent));
    let mut section = |heading: &str, lines: &[String]| {
        if !lines.is_empty() {
            text.push_str(&format!("\n{heading}\n"));
            for line in lines {
                text.push_str(&format!("  {line}\n"));
            }
        }
    };
    let closed = |texts: &[String]| texts.iter().map(|text| close(text)).collect::<Vec<_>>();
    section("What it gives us", &closed(why.capability.as_slice()));
    section("What we do", &closed(why.strategy.as_slice()));
    section("What goes wrong otherwise", &closed(&why.threats));
    section("What we expect", &closed(&why.expectations));
    section("What it costs", &closed(&why.tradeoffs));

    text.push_str("\nHere\n");
    let mut here = line(&standing.sentence());
    if let Some(decided) = &standing.decided {
        here.push_str(&line(decided));
    }
    here.push_str(&words::own_terms(standing));
    if let Some(strategy) = &standing.strategy {
        here.push_str(&line(&format!("What we do here: {}", close(&strategy.value))));
    }
    for threat in &standing.threats {
        here.push_str(&line(&format!("What goes wrong here otherwise: {}", close(&threat.text))));
    }
    for cost in &standing.costs {
        here.push_str(&line(&format!("What it costs here: {}", close(&cost.text))));
    }
    if let Some(latest) = &standing.observation {
        here.push_str(&line(&latest.sentence()));
        if let Some(note) = &latest.note {
            here.push_str(&line(note));
        }
        for measure in &latest.measures {
            here.push_str(&line(&format!("  {}", measure.words())));
        }
        for finding in words::findings(latest, true) {
            here.push_str(&line(&format!("  {finding}")));
        }
        for doubt in latest.doubts() {
            here.push_str(&line(doubt.sentence()));
        }
        for note in &latest.pointer_notes {
            here.push_str(&line(note));
        }
    }
    if !through.is_empty() {
        here.push_str(&line(&format!(
            "Only a part of this was looked at, through {}. That does not show whether it is held.",
            words::through(through, words::state)
        )));
    }
    text.push_str(&here.lines().map(|line| format!("{}\n", &line[2..])).collect::<String>());

    text.push_str("\nHow it is shown\n");
    let evidence = view.map_or(&[][..], |view| &view.evidence);
    for item in evidence {
        let about = item
            .description
            .as_ref()
            .map_or_else(|| "Not described.".into(), |text| close(&text.value));
        text.push_str(&format!("  {about}\n"));
        let required = match item.required {
            Some(true) => "Required",
            Some(false) => "Optional",
            None => "Not said to be required",
        };
        let by = item.check().map(|check| match check {
            NamedCheck::Program(run) => run.to_owned(),
            NamedCheck::Lint { tool, rules } => {
                format!("reading whether the settings of {tool} switch on {}", rules.join(", "))
            }
        });
        let how = match (by, &item.language) {
            (Some(by), Some(language)) => format!(
                "Checked by {by}, for {language}{}. {}",
                item.from_pack().map(|pack| format!(", {pack}")).unwrap_or_default(),
                if ecosystems.is_empty() {
                    "Whether it runs here is not known."
                } else if item.runs_in(ecosystems) {
                    "It runs here."
                } else {
                    "It does not run here."
                }
            ),
            _ => "A person looks.".into(),
        };
        text.push_str(&format!("    {required}. {how}\n"));
    }
    if evidence.is_empty() {
        text.push_str("  Nothing says how.\n");
    }
    if !settings.is_empty() {
        text.push_str(&format!("\nWhat {FILE} gives its check\n"));
        for (name, value) in settings {
            text.push_str(&format!("  {name} = {value}\n"));
        }
    }
    text
}
