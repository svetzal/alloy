//! The dialogs: one question each, in plain words. A dialog returns the
//! command to run. The app keeps it open and shows the reason when the
//! command is refused.
use super::{Act, ClaimPurpose, Dialog, IntentPurpose, LocalText, count, matches};
use crate::{
    atoms::{self, ActionStyle, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::{
    DomainModel,
    domain::{
        self, ClaimKind, ClaimRow, Decision, GENERAL, Measure, MeasureValue, Outcome, Status,
        commands::{BackingInput, Command, FindingInput, Stance},
        describe::Sentence,
    },
    model::NamedNode,
};
use eframe::egui::{self, RichText, Ui};

/// What every dialog needs besides its own fields.
pub(crate) struct Context<'a> {
    pub(crate) model: &'a DomainModel,
    /// The unsaved changes, for the save dialog.
    pub(crate) pending: &'a [Sentence],
    /// Why the last command was refused.
    pub(crate) error: Option<&'a str>,
    pub(crate) p: Palette,
}

fn heading(ui: &mut Ui, title: &str, explanation: &str, p: Palette) {
    ui.label(atoms::section_title(title));
    atoms::muted(ui, explanation, p);
    ui.add_space(foundations::SPACE);
}

/// The refusal, when there is one, then the two buttons. Returns true for the
/// main button and false for the other.
fn footer(ui: &mut Ui, context: &Context, confirm: &str, cancel: &str) -> Option<bool> {
    let p = context.p;
    if let Some(error) = context.error {
        ui.add_space(foundations::SPACE);
        molecules::notice(ui, "That cannot be done", error, Tone::Error, p);
    }
    ui.add_space(foundations::SPACE);
    let mut chosen = None;
    layouts::cluster(ui, |ui| {
        if !confirm.is_empty()
            && atoms::action(ui, confirm, ActionStyle::Primary, true, p).clicked()
        {
            chosen = Some(true);
        }
        if atoms::action(ui, cancel, ActionStyle::Secondary, true, p).clicked() {
            chosen = Some(false);
        }
    });
    chosen
}

fn finish(chosen: Option<bool>, command: impl FnOnce() -> Command) -> Option<Act> {
    chosen.map(|confirmed| {
        if confirmed {
            Act::Run(command())
        } else {
            Act::CloseDialog
        }
    })
}

fn kind_choice(ui: &mut Ui, kind: &mut ClaimKind, kinds: &[ClaimKind]) {
    ui.label(RichText::new("What kind of claim is it?").size(foundations::SMALL_TEXT));
    for choice in kinds {
        ui.radio_value(kind, *choice, choice.heading());
    }
    ui.add_space(foundations::SPACE / 2.0);
}

/// Claims that already say something like the text being typed.
fn similar<'a>(model: &'a DomainModel, text: &str, cost: bool) -> Vec<&'a ClaimRow> {
    if text.trim().chars().count() < 4 {
        return vec![];
    }
    // Claims that say the same thing word for word are offered once.
    let mut seen = std::collections::HashSet::new();
    model
        .claim_rows()
        .iter()
        .filter(|row| (row.kind == ClaimKind::Cost) == cost && matches(&row.text, text))
        .filter(|row| seen.insert(row.text.to_lowercase()))
        .take(3)
        .collect()
}

/// Offer the claims that already say this, so one idea is recorded once.
fn offer_existing(
    ui: &mut Ui,
    found: &[&ClaimRow],
    use_it: impl Fn(&NamedNode) -> Command,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    if !found.is_empty() {
        ui.add_space(foundations::SPACE / 2.0);
        ui.label(atoms::emphasis("Already recorded. Use one of these instead?"));
        for row in found {
            if atoms::link(ui, &row.text, p).clicked() {
                act = Some(Act::Run(use_it(&row.iri)));
            }
        }
    }
    act
}

fn pick_claim(
    ui: &mut Ui,
    purpose: &ClaimPurpose,
    search: &mut String,
    context: &Context,
) -> Option<Act> {
    let p = context.p;
    let model = context.model;
    let (title, explanation) = match purpose {
        ClaimPurpose::LinkReason(_) => (
            "Use an existing reason",
            "Pick a claim that is already recorded. The intent will rest on it too.",
        ),
        ClaimPurpose::AcceptCost(_) => (
            "Accept an existing cost",
            "Pick a cost that is already recorded. The intent will accept it too.",
        ),
        ClaimPurpose::MergeInto(_) => (
            "Merge into...",
            "Pick the claim that should stay. Every intent that uses this one will use that one, and this one goes away. Merging two claims of the same kind says that both texts, as they are now, say the same thing. A codebase that checked an intent under the old wording stays checked.",
        ),
        ClaimPurpose::Back(_, Stance::Supports) => {
            ("Add support", "Pick the claim that gives a reason to hold this one.")
        }
        ClaimPurpose::Back(_, Stance::Contests) => {
            ("This is contested", "Pick the claim that gives a reason to doubt this one.")
        }
        ClaimPurpose::Broader(_) => {
            ("Add a broader threat", "Pick the threat that this one is a way to bring about.")
        }
        ClaimPurpose::Case(_) => {
            ("Add a case", "Pick a threat that is one way this one comes about.")
        }
    };
    heading(ui, title, explanation, p);
    let own = match purpose {
        ClaimPurpose::MergeInto(claim) | ClaimPurpose::Back(claim, _) => Some(claim),
        _ => None,
    };
    let own_kind = own.and_then(|claim| model.claim_kind(claim));
    // Claims that may be the same idea come first when merging.
    let twins: Vec<NamedNode> = match purpose {
        ClaimPurpose::MergeInto(claim) => model
            .claim(claim)
            .map(|view| view.same_idea.into_iter().map(|(other, _)| other.iri).collect())
            .unwrap_or_default(),
        _ => vec![],
    };
    let fits = |row: &ClaimRow| {
        Some(&row.iri) != own
            && match purpose {
                ClaimPurpose::LinkReason(_) => row.kind != ClaimKind::Cost,
                ClaimPurpose::AcceptCost(_) => row.kind == ClaimKind::Cost,
                ClaimPurpose::MergeInto(_) => {
                    (row.kind == ClaimKind::Cost) == (own_kind == Some(ClaimKind::Cost))
                }
                ClaimPurpose::Back(..) | ClaimPurpose::Broader(_) | ClaimPurpose::Case(_) => true,
            }
            && matches(&row.text, search)
    };
    // Only a threat can be a case of another, and never in a circle, so the
    // model says which are left to choose from.
    let choices: Vec<&ClaimRow> = match purpose {
        ClaimPurpose::Broader(threat) => model.possible_broader(threat),
        ClaimPurpose::Case(threat) => model.possible_cases(threat),
        _ => model.claim_rows().iter().collect(),
    };
    let mut found: Vec<&ClaimRow> = choices.into_iter().filter(|row| fits(row)).collect();
    found.sort_by_key(|row| !twins.contains(&row.iri));
    let label = ui.label(RichText::new("Search what claims say").size(foundations::SMALL_TEXT));
    atoms::input(ui, search, "Type a few words").labelled_by(label.id);
    let mut act = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for row in found.iter().take(foundations::PICKER_MATCHES) {
            let secondary = format!(
                "{} · used by {}",
                row.kind.name(),
                count(row.used_by, "intent", "intents")
            );
            if molecules::list_row(ui, &row.text, &secondary, None, false, p) {
                let claim = row.iri.clone();
                act = Some(Act::Run(match purpose {
                    ClaimPurpose::LinkReason(intent) => Command::LinkReason {
                        intent: intent.clone(),
                        claim,
                    },
                    ClaimPurpose::AcceptCost(intent) => Command::AcceptCost {
                        intent: intent.clone(),
                        claim,
                    },
                    ClaimPurpose::MergeInto(from) => Command::MergeClaims {
                        from: from.clone(),
                        into: claim,
                    },
                    ClaimPurpose::Back(about, stance) => Command::Back {
                        claim: about.clone(),
                        stance: *stance,
                        by: BackingInput::Claim(claim),
                    },
                    ClaimPurpose::Broader(threat) => Command::MarkCaseOf {
                        threat: threat.clone(),
                        broader: claim,
                    },
                    ClaimPurpose::Case(broader) => Command::MarkCaseOf {
                        threat: claim,
                        broader: broader.clone(),
                    },
                }));
            }
        }
    });
    match found.len() {
        0 => atoms::muted(ui, "No claim matches.", p),
        n if n > foundations::PICKER_MATCHES => atoms::muted(
            ui,
            &format!(
                "{} more match. Type more words to narrow them down.",
                n - foundations::PICKER_MATCHES
            ),
            p,
        ),
        _ => {}
    }
    act.or(footer(ui, context, "", "Cancel").map(|_| Act::CloseDialog))
}

fn pick_intent(
    ui: &mut Ui,
    purpose: &IntentPurpose,
    search: &mut String,
    context: &Context,
) -> Option<Act> {
    let p = context.p;
    let (title, explanation, own) = match purpose {
        IntentPurpose::Replace(own) => (
            "Replace this intent",
            "Pick the intent that takes its place. This one stays on record, marked as replaced.",
            own,
        ),
        IntentPurpose::Specializes(own) => (
            "Choose what it specializes",
            "Pick the more general intent this one is a special case of.",
            own,
        ),
        IntentPurpose::Related(own) => {
            ("Mark as related", "Pick an intent worth reading alongside this one.", own)
        }
    };
    heading(ui, title, explanation, p);
    let label = ui.label(RichText::new("Search titles").size(foundations::SMALL_TEXT));
    atoms::input(ui, search, "Type a few words").labelled_by(label.id);
    let found: Vec<_> = context
        .model
        .intent_rows()
        .iter()
        .filter(|row| row.iri != *own && matches(&row.title, search))
        .collect();
    let mut act = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for row in found.iter().take(foundations::PICKER_MATCHES) {
            if molecules::list_row(ui, &row.title, &row.ecosystem, None, false, p) {
                let chosen = row.iri.clone();
                act = Some(Act::Run(match purpose {
                    IntentPurpose::Replace(old) => Command::ReplaceIntent {
                        old: old.clone(),
                        new: chosen,
                    },
                    IntentPurpose::Specializes(intent) => Command::SetSpecializes {
                        intent: intent.clone(),
                        parent: Some(chosen),
                    },
                    IntentPurpose::Related(intent) => Command::MarkRelated {
                        intent: intent.clone(),
                        other: chosen,
                    },
                }));
            }
        }
    });
    match found.len() {
        0 => atoms::muted(ui, "No intent matches.", p),
        n if n > foundations::PICKER_MATCHES => atoms::muted(
            ui,
            &format!(
                "{} more match. Type more words to narrow them down.",
                n - foundations::PICKER_MATCHES
            ),
            p,
        ),
        _ => {}
    }
    act.or(footer(ui, context, "", "Cancel").map(|_| Act::CloseDialog))
}

fn save(ui: &mut Ui, context: &Context) -> Option<Act> {
    let p = context.p;
    let changes = count(context.pending.len(), "change", "changes");
    heading(
        ui,
        "Save changes",
        "This is what will be written to the records in this codebase's .intent folder. Commit that folder afterwards.",
        p,
    );
    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for sentence in context.pending {
            atoms::body(ui, &domain::close(&sentence.text));
        }
    });
    footer(ui, context, &format!("Save {changes}"), "Keep editing").map(|confirmed| {
        if confirmed {
            Act::Save
        } else {
            Act::CloseDialog
        }
    })
}

/// What the open codebase is called, and what it is.
fn describe(
    ui: &mut Ui,
    title: &mut String,
    description: &mut String,
    context: &Context,
) -> Option<Act> {
    heading(
        ui,
        "Describe this codebase",
        "Its name is shown wherever its records are. Say in a sentence or two what it does.",
        context.p,
    );
    let width = ui.available_width();
    molecules::field(ui, "title", "Name", title, "Rate card", width);
    molecules::text_area(
        ui,
        "description",
        "What it is",
        description,
        "Works out what a shipment costs.",
    );
    finish(footer(ui, context, "Use this description", "Cancel"), || {
        Command::DescribeCodebase {
            title: title.clone(),
            description: description.clone(),
        }
    })
}

fn body(ui: &mut Ui, dialog: &mut Dialog, context: &Context) -> Option<Act> {
    let p = context.p;
    match dialog {
        Dialog::NewIntent { title, ecosystem } => {
            heading(
                ui,
                "New intent",
                "Give it a title. You can say what we do, why and what it costs on its page.",
                p,
            );
            let width = ui.available_width();
            molecules::field(ui, "title", "Title", title, "What we intend, in a few words", width);
            let label = ui.label(RichText::new("Ecosystem").size(foundations::SMALL_TEXT));
            egui::ComboBox::from_id_salt("new-intent-ecosystem")
                .selected_text(if ecosystem.is_empty() {
                    GENERAL
                } else {
                    ecosystem.as_str()
                })
                .show_ui(ui, |ui| {
                    for name in context.model.ecosystems() {
                        let value = if name == GENERAL {
                            String::new()
                        } else {
                            name.clone()
                        };
                        ui.selectable_value(ecosystem, value, name);
                    }
                })
                .response
                .labelled_by(label.id);
            finish(footer(ui, context, "Create the intent", "Cancel"), || Command::CreateIntent {
                title: title.clone(),
                ecosystem: Some(ecosystem.clone()),
            })
        }
        Dialog::NewClaim { text, kind } => {
            heading(
                ui,
                "New claim",
                "A claim is a threat, an expectation or a cost. Intents can rest on it or accept it.",
                p,
            );
            kind_choice(ui, kind, &ClaimKind::ALL);
            molecules::text_area(ui, "text", "What it says", text, "One or two sentences");
            finish(footer(ui, context, "Create the claim", "Cancel"), || Command::CreateClaim {
                text: text.clone(),
                kind: *kind,
            })
        }
        Dialog::NewReason { intent, text, kind } => {
            heading(
                ui,
                "Add a reason",
                "Say why this intent exists. A reason is a claim, and other intents can rest on it too.",
                p,
            );
            kind_choice(ui, kind, &[ClaimKind::Threat, ClaimKind::Expectation]);
            molecules::text_area(ui, "text", "The reason", text, "One or two sentences");
            let offered = offer_existing(
                ui,
                &similar(context.model, text, false),
                |claim| Command::LinkReason {
                    intent: intent.clone(),
                    claim: claim.clone(),
                },
                p,
            );
            offered.or(finish(footer(ui, context, "Add the reason", "Cancel"), || {
                Command::AddReason {
                    intent: intent.clone(),
                    text: text.clone(),
                    kind: *kind,
                }
            }))
        }
        Dialog::NewCost { intent, text } => {
            heading(
                ui,
                "Record a cost",
                "Say what this intent costs us and we accept. Other intents can accept the same cost.",
                p,
            );
            molecules::text_area(ui, "text", "The cost", text, "One or two sentences");
            let offered = offer_existing(
                ui,
                &similar(context.model, text, true),
                |claim| Command::AcceptCost {
                    intent: intent.clone(),
                    claim: claim.clone(),
                },
                p,
            );
            offered.or(finish(footer(ui, context, "Record the cost", "Cancel"), || {
                Command::RecordCost {
                    intent: intent.clone(),
                    text: text.clone(),
                }
            }))
        }
        Dialog::Evidence {
            intent,
            editing,
            description,
            required,
        } => {
            let (title, confirm) = if editing.is_some() {
                ("Change evidence", "Change the evidence")
            } else {
                ("Add evidence", "Add the evidence")
            };
            heading(ui, title, "Say what would show that this intent is held.", p);
            molecules::text_area(
                ui,
                "description",
                "What must be shown",
                description,
                "For example: a test fails when the rule is broken",
            );
            ui.checkbox(required, "Required. Without it the intent is not held.");
            finish(footer(ui, context, confirm, "Cancel"), || match editing {
                Some(evidence) => Command::EditEvidence {
                    evidence: evidence.clone(),
                    description: description.clone(),
                    required: *required,
                },
                None => Command::AddEvidence {
                    intent: intent.clone(),
                    description: description.clone(),
                    required: *required,
                },
            })
        }
        Dialog::Backing {
            claim,
            stance,
            note,
        } => {
            let (title, explanation, confirm) = match stance {
                Stance::Supports => (
                    "Add support",
                    "Say what gives a reason to hold this claim: a source, an observation, a result.",
                    "Record the support",
                ),
                Stance::Contests => (
                    "This is contested",
                    "Say what gives a reason to doubt this claim. Intents that rest on it will be flagged.",
                    "Record the contest",
                ),
            };
            heading(ui, title, explanation, p);
            molecules::text_area(
                ui,
                "note",
                "A note about the source",
                note,
                "What it is and what it says",
            );
            if atoms::link(ui, "Choose another claim instead", p).clicked() {
                return Some(Act::Ask(Dialog::PickClaim {
                    purpose: ClaimPurpose::Back(claim.clone(), *stance),
                    search: String::new(),
                }));
            }
            finish(footer(ui, context, confirm, "Cancel"), || Command::Back {
                claim: claim.clone(),
                stance: *stance,
                by: BackingInput::Note(note.clone()),
            })
        }
        Dialog::Status {
            intent,
            status,
            confidence,
            has_confidence,
        } => {
            heading(
                ui,
                "Status and confidence",
                "Say where this intent is in its life and how confident we are that it is right.",
                p,
            );
            let label = ui.label(RichText::new("Status").size(foundations::SMALL_TEXT));
            egui::ComboBox::from_id_salt("intent-status")
                .selected_text(status.map_or("Not said", Status::name))
                .show_ui(ui, |ui| {
                    ui.selectable_value(status, None, "Not said");
                    for choice in Status::ALL {
                        ui.selectable_value(status, Some(choice), choice.name())
                            .on_hover_text(choice.meaning());
                    }
                })
                .response
                .labelled_by(label.id);
            if let Some(status) = status {
                atoms::muted(ui, status.meaning(), p);
            }
            ui.checkbox(has_confidence, "Record a confidence");
            if *has_confidence {
                let label = ui.label(RichText::new("Confidence").size(foundations::SMALL_TEXT));
                ui.add(
                    egui::Slider::new(confidence, 0.0..=1.0)
                        .step_by(0.05)
                        .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)),
                )
                .labelled_by(label.id);
            }
            finish(footer(ui, context, "Save", "Cancel"), || Command::SetStatus {
                intent: intent.clone(),
                status: *status,
                // Round to hundredths so 0.9 stays 0.9.
                confidence: has_confidence
                    .then(|| (f64::from(*confidence) * 100.0).round() / 100.0),
            })
        }
        Dialog::PickClaim { purpose, search } => pick_claim(ui, purpose, search, context),
        Dialog::PickIntent { purpose, search } => pick_intent(ui, purpose, search, context),
        Dialog::Save => save(ui, context),
        Dialog::Describe { title, description } => describe(ui, title, description, context),
        Dialog::Decide {
            intent,
            stance,
            reason,
        } => {
            let title = context.model.title(intent);
            let (heading_text, explanation, confirm) = match stance {
                Decision::Declined => (
                    "Not for this codebase",
                    format!(
                        "Say why this codebase decides against '{title}'. The reason is kept as what this codebase expects."
                    ),
                    "Record the decision",
                ),
                _ => (
                    "Later",
                    format!(
                        "Say why this codebase puts off '{title}', and what would bring it back. The reason is kept as what this codebase expects."
                    ),
                    "Put it off",
                ),
            };
            heading(ui, heading_text, &explanation, p);
            molecules::text_area(ui, "reason", "Why", reason, "One or two sentences");
            footer(ui, context, confirm, "Cancel").map(|confirmed| {
                if confirmed {
                    Act::Decide {
                        intent: intent.clone(),
                        stance: *stance,
                        reason: Some(reason.clone()),
                    }
                } else {
                    Act::CloseDialog
                }
            })
        }
        Dialog::Found {
            intent,
            outcome,
            note,
            counts,
            findings,
        } => found(ui, intent, outcome, note, counts, findings, context),
        Dialog::Local { intent, what, text } => {
            let (title, explanation, label, confirm) = match what {
                LocalText::Strategy => (
                    "How we do it here",
                    "Say how this codebase does it, when that differs from the shared strategy. Leave it empty to go back to the shared one.",
                    "What we do here",
                    "Save it",
                ),
                LocalText::Reason(_) => (
                    "What we expect here",
                    "Say what this codebase expects that makes this matter here, or what goes wrong here otherwise. It is kept with this codebase, not with the shared intent.",
                    "What it says",
                    "Add it",
                ),
                LocalText::Paths => (
                    "Where it applies here",
                    "Name the paths in this codebase this applies to, from the root of the codebase, one to a line. Leave it empty when it applies to all of it.",
                    "Paths",
                    "Save it",
                ),
                LocalText::Cost => (
                    "A cost of our own",
                    "Say what this costs this codebase. It is kept with this codebase, not with the shared intent.",
                    "The cost",
                    "Record the cost",
                ),
            };
            heading(ui, title, explanation, p);
            if let LocalText::Reason(kind) = what {
                kind_choice(ui, kind, &[ClaimKind::Threat, ClaimKind::Expectation]);
            }
            let hint = if *what == LocalText::Paths {
                "crates/server"
            } else {
                "One or two sentences"
            };
            molecules::text_area(ui, "text", label, text, hint);
            finish(footer(ui, context, confirm, "Cancel"), || match what {
                LocalText::Strategy => Command::SetLocalStrategy {
                    intent: intent.clone(),
                    text: text.clone(),
                },
                LocalText::Reason(kind) => Command::AddLocalReason {
                    intent: intent.clone(),
                    text: text.clone(),
                    kind: *kind,
                },
                LocalText::Cost => Command::RecordLocalCost {
                    intent: intent.clone(),
                    text: text.clone(),
                },
                LocalText::Paths => Command::SetLocalScope {
                    intent: intent.clone(),
                    paths: text.lines().map(str::to_owned).collect(),
                },
            })
        }
    }
}

/// The dialog for what a person found when they looked.
fn found(
    ui: &mut Ui,
    intent: &NamedNode,
    outcome: &mut Outcome,
    note: &mut String,
    counts: &mut Vec<(String, u64)>,
    findings: &mut Vec<FindingInput>,
    context: &Context,
) -> Option<Act> {
    let p = context.p;
    // A codebase keeps one observation of an intent, so say what this one
    // takes the place of.
    let replaces = context
        .model
        .standing(intent)
        .and_then(|standing| standing.observation)
        .map_or_else(String::new, |earlier| {
            format!(" It takes the place of what is recorded now: {}", earlier.sentence())
        });
    heading(
        ui,
        "Record what you found",
        &format!(
            "You looked at this codebase for '{}'. Say what you found. It is recorded with your name, today's date and the revision the codebase is at.{replaces}",
            context.model.title(intent)
        ),
        p,
    );
    ui.label(RichText::new("What did you find?").size(foundations::SMALL_TEXT));
    for choice in Outcome::ALL {
        ui.radio_value(outcome, choice, choice.words());
    }
    ui.add_space(foundations::SPACE / 2.0);
    molecules::text_area(ui, "note", "A note", note, "What you looked at and what you saw");
    ui.label(RichText::new("Things you counted").size(foundations::SMALL_TEXT));
    let mut removed = None;
    for (index, (name, number)) in counts.iter_mut().enumerate() {
        ui.push_id(("count", index), |ui| {
            layouts::cluster(ui, |ui| {
                let width = foundations::FINDING_FIELD * 2.0;
                molecules::field(ui, "name", "What you counted", name, "core crates", width);
                let label = ui.label("How many");
                ui.add(egui::DragValue::new(number).range(0..=1_000_000)).labelled_by(label.id);
                if atoms::small_action(ui, "Remove", "Remove this count", true, p).clicked() {
                    removed = Some(index);
                }
            });
        });
    }
    if let Some(index) = removed {
        counts.remove(index);
    }
    if atoms::small_action(ui, "Add a count", "Add one thing you counted", true, p).clicked() {
        counts.push((String::new(), 0));
    }
    ui.add_space(foundations::SPACE / 2.0);
    ui.label(RichText::new("Places you saw it").size(foundations::SMALL_TEXT));
    let mut removed = None;
    for (index, finding) in findings.iter_mut().enumerate() {
        ui.push_id(("finding", index), |ui| {
            layouts::cluster(ui, |ui| {
                let width = foundations::FINDING_FIELD;
                molecules::field(
                    ui,
                    "kind",
                    "Kind of thing",
                    &mut finding.kind,
                    "core crate",
                    width,
                );
                let value = finding.value.get_or_insert_default();
                molecules::field(ui, "value", "What", value, "pricing", width);
                let path = finding.path.get_or_insert_default();
                molecules::field(ui, "path", "File", path, "crates/pricing/Cargo.toml", width);
                if atoms::small_action(ui, "Remove", "Remove this one", true, p).clicked() {
                    removed = Some(index);
                }
            });
        });
    }
    if let Some(index) = removed {
        findings.remove(index);
    }
    if atoms::small_action(ui, "Add a place", "Add one place you saw it", true, p).clicked() {
        findings.push(FindingInput::default());
    }
    footer(ui, context, "Record it", "Cancel").map(|confirmed| {
        if !confirmed {
            return Act::CloseDialog;
        }
        let filled = |text: &Option<String>| {
            text.as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        Act::Found {
            intent: intent.clone(),
            outcome: *outcome,
            note: note.clone(),
            measures: counts
                .iter()
                .map(|(name, number)| Measure {
                    name: name.clone(),
                    value: MeasureValue::Count(*number),
                })
                .collect(),
            findings: findings
                .iter()
                .map(|finding| FindingInput {
                    value: filled(&finding.value),
                    path: filled(&finding.path),
                    ..finding.clone()
                })
                .collect(),
        }
    })
}

/// Draw the open dialog over the page.
pub(crate) fn show(ctx: &egui::Context, dialog: &mut Dialog, context: &Context) -> Option<Act> {
    let mut act = None;
    let modal = egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| {
        egui::Frame::new().inner_margin(foundations::CARD_INSET).show(ui, |ui| {
            ui.set_width(foundations::DIALOG_WIDTH);
            act = body(ui, dialog, context);
        });
    });
    if act.is_none() && modal.should_close() {
        act = Some(Act::CloseDialog);
    }
    act
}
