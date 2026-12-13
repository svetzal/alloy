//! The Intents list and the page of one intent.
use super::{
    Act, ClaimPurpose, Dialog, EditTarget, Editor, InlineEdit, IntentFilter, IntentPurpose,
    TextStyle, count, editable, intent_links, origin_mark, outside_the_catalogue,
};
use crate::{
    atoms::{self, ActionStyle, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::{
    DomainModel,
    domain::{
        ClaimKind, EvidenceView, IntentFlags, IntentIssue, IntentRow, IntentView, Origin,
        ReasonCard, Status, Text,
        commands::{Command, IntentField},
        status_words,
    },
    model::NamedNode,
};
use eframe::egui::{self, RichText, Ui};

/// The few words a list row shows for the most pressing thing about an intent.
fn marker(flags: IntentFlags) -> Option<(&'static str, Tone)> {
    if flags.replaced {
        Some(("Replaced", Tone::Warning))
    } else if flags.contested {
        Some(("Contested reason", Tone::Warning))
    } else if flags.specializes_replaced {
        Some(("Parent replaced", Tone::Warning))
    } else if flags.no_reasons {
        Some(("No reasons", Tone::Neutral))
    } else {
        None
    }
}

fn secondary(row: &IntentRow) -> String {
    let mut parts = vec![row.ecosystem.clone()];
    parts.extend(row.category.clone());
    parts.push(count(row.reasons, "reason", "reasons"));
    if row.edited {
        parts.push("edited".into());
    }
    parts.join(" · ")
}

/// One filter choice: a named list with "any" at the top.
fn choice(ui: &mut Ui, name: &str, any: &str, value: &mut Option<String>, options: &[String]) {
    let label = ui.label(RichText::new(name).size(foundations::SMALL_TEXT));
    egui::ComboBox::from_id_salt(name)
        .width(foundations::FILTER_WIDTH)
        .selected_text(value.clone().unwrap_or_else(|| any.to_owned()))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, any);
            for option in options {
                ui.selectable_value(value, Some(option.clone()), option);
            }
        })
        .response
        .labelled_by(label.id);
}

/// The search, the filters and the intents that pass them. The caller owns
/// the filter and recomputes `shown` when it changes.
pub(crate) fn list(
    ui: &mut Ui,
    model: &DomainModel,
    shown: &[usize],
    filter: &mut IntentFilter,
    selected: Option<&NamedNode>,
    offered: bool,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    let rows = model.intent_rows();
    layouts::cluster(ui, |ui| {
        ui.label(atoms::section_title("Intents"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if offered && atoms::action(ui, "New intent", ActionStyle::Secondary, true, p).clicked()
            {
                act = Some(Act::Ask(Dialog::NewIntent {
                    title: String::new(),
                    ecosystem: String::new(),
                }));
            }
        });
    });
    let search = ui.label(RichText::new("Search").size(foundations::SMALL_TEXT));
    atoms::input(ui, &mut filter.text, "Search titles").labelled_by(search.id);
    egui::Grid::new("intent-filters")
        .num_columns(2)
        .spacing([foundations::SPACE, foundations::SPACE / 2.0])
        .show(ui, |ui| {
            choice(ui, "Ecosystem", "Any ecosystem", &mut filter.ecosystem, &model.ecosystems());
            ui.end_row();
            choice(ui, "Category", "Any category", &mut filter.category, &model.categories());
            ui.end_row();
            choice(ui, "Tag", "Any tag", &mut filter.tag, &model.tags());
            ui.end_row();
        });
    layouts::compact_cluster(ui, |ui| {
        atoms::toggle_chip(ui, "No reasons", &mut filter.no_reasons, p);
        atoms::toggle_chip(ui, "Contested reason", &mut filter.contested, p);
        atoms::toggle_chip(ui, "Replaced", &mut filter.replaced, p);
    });
    atoms::muted(ui, &format!("{} of {}", shown.len(), rows.len()), p);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("intent-list")
            .auto_shrink([false, false])
            .show_rows(ui, foundations::ROW_HEIGHT, shown.len(), |ui, visible| {
                for index in visible {
                    let row = &rows[shown[index]];
                    let chosen = ui
                        .push_id(index, |ui| {
                            molecules::list_row(
                                ui,
                                &row.title,
                                &secondary(row),
                                marker(row.flags),
                                selected == Some(&row.iri),
                                p,
                            )
                        })
                        .inner;
                    if chosen {
                        act = Some(Act::OpenIntent(row.iri.clone()));
                    }
                }
            });
    });
    act
}

fn issue_notice(ui: &mut Ui, issue: &IntentIssue, p: Palette) -> Option<Act> {
    let mut act = None;
    let (title, tone) = match issue {
        IntentIssue::NoReasons => ("No recorded reasons", Tone::Neutral),
        IntentIssue::RestsOnContested { .. } => ("Rests on a contested reason", Tone::Warning),
        IntentIssue::Replaced { .. } => ("This intent has been replaced", Tone::Warning),
        IntentIssue::SpecializesReplaced { .. } => ("Specializes a replaced intent", Tone::Warning),
    };
    molecules::notice(ui, title, &issue.sentence(), tone, p);
    let targets = match issue {
        IntentIssue::Replaced { by } => by.as_slice(),
        IntentIssue::SpecializesReplaced { replacements, .. } => replacements.as_slice(),
        _ => &[],
    };
    if !targets.is_empty() {
        layouts::cluster(ui, |ui| {
            atoms::muted(ui, "Go to", p);
            for target in targets {
                if atoms::link(ui, &target.title, p).clicked() {
                    act = Some(Act::OpenIntent(target.iri.clone()));
                }
            }
        });
    }
    act
}

/// A reason or a cost: what kind of claim it is, what it says, who else uses
/// it and whether it is contested.
fn reason_card(
    ui: &mut Ui,
    intent: &NamedNode,
    card: &ReasonCard,
    is_cost: bool,
    offered: bool,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    molecules::card(ui, p, |ui| {
        // A cost sits under the heading that already says what it is.
        if card.kind != ClaimKind::Cost {
            ui.label(
                RichText::new(card.kind.heading()).size(foundations::SMALL_TEXT).color(p.muted),
            );
        }
        atoms::lead(ui, &card.text.value);
        layouts::compact_cluster(ui, |ui| {
            if !card.contested_by.is_empty() {
                let by: Vec<&str> = card.contested_by.iter().map(|b| b.text()).collect();
                atoms::badge(ui, "Contested", Tone::Warning, p)
                    .on_hover_text(format!("Contested by: {}", by.join("; ")));
            }
            if card.shared_with > 0 {
                atoms::badge(
                    ui,
                    &format!(
                        "Shared with {}",
                        count(card.shared_with, "other intent", "other intents")
                    ),
                    Tone::Neutral,
                    p,
                )
                .on_hover_text("Weakening this claim affects every intent that uses it.");
            }
            origin_mark(ui, &card.text.origin, p);
            if card.link.is_changed() && !card.text.origin.is_changed() {
                origin_mark(ui, &card.link, p);
            }
            if atoms::small_action(
                ui,
                "Open in Knowledge",
                "See everything about this claim",
                true,
                p,
            )
            .clicked()
            {
                act = Some(Act::OpenClaim(card.claim.clone()));
            }
            if !offered {
                return;
            }
            let (label, hint, command) = if is_cost {
                (
                    "Stop accepting",
                    "This intent no longer accepts the cost. The claim stays in Knowledge.",
                    Command::StopAccepting {
                        intent: intent.clone(),
                        claim: card.claim.clone(),
                    },
                )
            } else {
                (
                    "Remove",
                    "This intent no longer rests on the reason. The claim stays in Knowledge.",
                    Command::RemoveReason {
                        intent: intent.clone(),
                        claim: card.claim.clone(),
                    },
                )
            };
            if atoms::small_action(ui, label, hint, true, p).clicked() {
                act = Some(Act::Run(command));
            }
        });
    });
    ui.add_space(foundations::GAP - foundations::SPACE);
    act
}

fn evidence_card(
    ui: &mut Ui,
    intent: &NamedNode,
    evidence: &EvidenceView,
    offered: bool,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    let description = evidence.description.as_ref();
    molecules::card(ui, p, |ui| {
        atoms::body(ui, description.map_or("No description recorded.", |text| &text.value));
        if let Some(run) = &evidence.run {
            atoms::muted(ui, &format!("Checked by {run}"), p);
        }
        layouts::compact_cluster(ui, |ui| {
            match evidence.required {
                Some(true) => atoms::badge(ui, "Required", Tone::Success, p),
                Some(false) => atoms::badge(ui, "Optional", Tone::Neutral, p),
                None => atoms::badge(ui, "Not said if required", Tone::Neutral, p),
            };
            if let Some(kind) = &evidence.kind {
                atoms::badge(ui, kind, Tone::Neutral, p);
            }
            if let Some(language) = &evidence.language {
                atoms::badge(ui, language, Tone::Neutral, p);
            }
            if let Some(text) = description {
                origin_mark(ui, &text.origin, p);
            }
            if !offered {
                return;
            }
            if atoms::small_action(ui, "Edit", "Change this evidence", true, p).clicked() {
                act = Some(Act::Ask(Dialog::Evidence {
                    intent: intent.clone(),
                    editing: Some(evidence.iri.clone()),
                    description: description.map(|t| t.value.clone()).unwrap_or_default(),
                    required: evidence.required.unwrap_or(true),
                }));
            }
            if atoms::small_action(ui, "Remove", "Stop asking for this evidence", true, p).clicked()
            {
                act = Some(Act::Run(Command::RemoveEvidence {
                    intent: intent.clone(),
                    evidence: evidence.iri.clone(),
                }));
            }
        });
    });
    ui.add_space(foundations::GAP - foundations::SPACE);
    act
}

/// A text section: the text, or an invitation to write it when that is offered.
fn text_section(
    ui: &mut Ui,
    name: &str,
    text: Option<&Text>,
    invitation: &str,
    target: &EditTarget,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let being_edited = editor.editing.as_ref().is_some_and(|edit| edit.target == *target);
    match text {
        Some(text) => editable(ui, name, text, TextStyle::Lead, target, editor, p),
        None if being_edited => {
            let empty = Text {
                value: String::new(),
                origin: Origin::Imported,
            };
            editable(ui, name, &empty, TextStyle::Lead, target, editor, p)
        }
        None if !editor.offered => {
            atoms::muted(ui, invitation, p);
            None
        }
        None => molecules::invitation(ui, invitation, "Add one", p).then(|| {
            Act::BeginEdit(InlineEdit {
                target: target.clone(),
                text: String::new(),
            })
        }),
    }
}

fn header(ui: &mut Ui, view: &IntentView, editor: &mut Editor, p: Palette) -> Option<Act> {
    let mut act = None;
    let target = EditTarget::Intent(view.iri.clone(), IntentField::Title);
    act = act.or(editable(ui, "Title", &view.title, TextStyle::Title, &target, editor, p));
    layouts::cluster(ui, |ui| {
        if view.specializes.is_empty() {
            atoms::muted(ui, "Specializes nothing.", p);
        } else {
            atoms::muted(ui, "Specializes", p);
            act = act.take().or(intent_links(ui, &view.specializes, p));
        }
        if !editor.offered {
            return;
        }
        let label = if view.specializes.is_empty() {
            "Choose what it specializes"
        } else {
            "Change"
        };
        if atoms::small_action(ui, label, "Pick the more general intent", true, p).clicked() {
            act = Some(Act::Ask(Dialog::PickIntent {
                purpose: IntentPurpose::Specializes(view.iri.clone()),
                search: String::new(),
            }));
        }
        if !view.specializes.is_empty()
            && atoms::small_action(ui, "Clear", "It specializes nothing", true, p).clicked()
        {
            act = Some(Act::Run(Command::SetSpecializes {
                intent: view.iri.clone(),
                parent: None,
            }));
        }
    });
    if !view.specialized_by.is_empty() {
        layouts::cluster(ui, |ui| {
            atoms::muted(ui, "Specialized by", p);
            act = act.take().or(intent_links(ui, &view.specialized_by, p));
        });
    }
    layouts::compact_cluster(ui, |ui| {
        atoms::badge(ui, &view.ecosystem, Tone::Success, p).on_hover_text("Ecosystem");
        if let Some(category) = &view.category {
            atoms::badge(ui, category, Tone::Neutral, p).on_hover_text("Category");
        }
        for tag in view.tags.iter().filter(|tag| **tag != view.ecosystem) {
            atoms::badge(ui, tag, Tone::Neutral, p).on_hover_text("Tag");
        }
    });
    act
}

fn status(ui: &mut Ui, view: &IntentView, offered: bool, p: Palette) -> Option<Act> {
    let ask = || {
        Act::Ask(Dialog::Status {
            intent: view.iri.clone(),
            status: view.status.as_ref().and_then(|status| Status::from_word(&status.value)),
            confidence: view.confidence.as_ref().map_or(0.5, |(value, _)| *value as f32),
            has_confidence: view.confidence.is_some(),
        })
    };
    if view.status.is_none() && view.confidence.is_none() {
        const NONE: &str = "No status or confidence recorded yet.";
        if !offered {
            atoms::muted(ui, NONE, p);
            return None;
        }
        return molecules::invitation(ui, NONE, "Set the status", p).then(ask);
    }
    let mut act = None;
    if let Some(status) = &view.status {
        atoms::lead(ui, &status_words(&status.value));
    }
    if let Some((value, _)) = &view.confidence {
        ui.label(RichText::new("Confidence").size(foundations::SMALL_TEXT).color(p.muted));
        atoms::meter(ui, "Confidence", *value as f32, p);
    }
    layouts::compact_cluster(ui, |ui| {
        if let Some(status) = &view.status {
            origin_mark(ui, &status.origin, p);
        } else if let Some((_, origin)) = &view.confidence {
            origin_mark(ui, origin, p);
        }
        if offered
            && atoms::small_action(ui, "Change", "Change the status or the confidence", true, p)
                .clicked()
        {
            act = Some(ask());
        }
    });
    act
}

fn provenance(ui: &mut Ui, view: &IntentView, p: Palette) {
    for source in &view.sources {
        molecules::card(ui, p, |ui| {
            atoms::body(ui, source.summary.as_deref().unwrap_or("A source with no summary."));
            layouts::compact_cluster(ui, |ui| {
                if let Some(kind) = &source.kind {
                    atoms::badge(ui, kind, Tone::Neutral, p);
                }
                if let Some(trust) = source.confidence {
                    atoms::badge(ui, &format!("Trusted {:.0}%", trust * 100.0), Tone::Neutral, p);
                }
                if let Some(reference) = &source.reference {
                    atoms::muted(ui, reference, p);
                }
            });
        });
        ui.add_space(foundations::GAP - foundations::SPACE);
    }
    if let Some(record) = &view.imported_from {
        atoms::muted(ui, &format!("From the catalogue record {record}."), p);
    } else {
        atoms::muted(ui, outside_the_catalogue(&view.title.origin), p);
    }
    if let Some(project) = &view.project {
        atoms::muted(ui, &format!("Scoped to the project {project}."), p);
    }
    if !view.applies_to.is_empty() {
        atoms::muted(ui, &format!("Applies to {}.", view.applies_to.join(", ")), p);
    }
}

/// The page of one intent, as sections a person reads from top to bottom.
pub(crate) fn page(ui: &mut Ui, view: &IntentView, editor: &mut Editor, p: Palette) -> Option<Act> {
    let mut act = header(ui, view, editor, p);
    let intent = &view.iri;
    let offered = editor.offered;
    for issue in &view.issues {
        // The missing reasons are invited in the Why section instead.
        if *issue != IntentIssue::NoReasons {
            ui.add_space(foundations::SPACE);
            act = act.or(issue_notice(ui, issue, p));
        }
    }

    if let Some(standing) = &view.here {
        act = act.or(super::codebase::section(ui, standing, p));
    }

    molecules::section(ui, "What we do", |ui| {
        let target = EditTarget::Intent(intent.clone(), IntentField::Strategy);
        let found = text_section(
            ui,
            "What we do",
            view.strategy.as_ref(),
            "No strategy recorded yet.",
            &target,
            editor,
            p,
        );
        act = act.take().or(found);
    });

    molecules::section(ui, "What it gives us", |ui| {
        let target = EditTarget::Intent(intent.clone(), IntentField::Capability);
        let found = text_section(
            ui,
            "What it gives us",
            view.capability.as_ref(),
            "Nothing says what this gives us yet.",
            &target,
            editor,
            p,
        );
        act = act.take().or(found);
    });

    molecules::section(ui, "Why", |ui| {
        if view.reasons.is_empty() {
            atoms::muted(ui, "No reason recorded yet. Nothing says why this intent exists.", p);
        }
        for card in &view.reasons {
            act = act.take().or(reason_card(ui, intent, card, false, offered, p));
        }
        if !offered {
            return;
        }
        layouts::cluster(ui, |ui| {
            if atoms::action(ui, "Add a reason", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Ask(Dialog::NewReason {
                    intent: intent.clone(),
                    text: String::new(),
                    kind: ClaimKind::Threat,
                }));
            }
            if atoms::action(ui, "Use an existing reason", ActionStyle::Secondary, true, p)
                .clicked()
            {
                act = Some(Act::Ask(Dialog::PickClaim {
                    purpose: ClaimPurpose::LinkReason(intent.clone()),
                    search: String::new(),
                }));
            }
        });
    });

    molecules::section(ui, "What it costs", |ui| {
        if view.costs.is_empty() {
            atoms::muted(ui, "No cost recorded yet. Most choices have one.", p);
        }
        for card in &view.costs {
            act = act.take().or(reason_card(ui, intent, card, true, offered, p));
        }
        if !offered {
            return;
        }
        layouts::cluster(ui, |ui| {
            if atoms::action(ui, "Record a cost", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Ask(Dialog::NewCost {
                    intent: intent.clone(),
                    text: String::new(),
                }));
            }
            if atoms::action(ui, "Accept an existing cost", ActionStyle::Secondary, true, p)
                .clicked()
            {
                act = Some(Act::Ask(Dialog::PickClaim {
                    purpose: ClaimPurpose::AcceptCost(intent.clone()),
                    search: String::new(),
                }));
            }
        });
    });

    molecules::section(ui, "How we know it is held", |ui| {
        if view.evidence.is_empty() {
            atoms::muted(ui, "No evidence asked for yet.", p);
        }
        for evidence in &view.evidence {
            act = act.take().or(evidence_card(ui, intent, evidence, offered, p));
        }
        if offered && atoms::action(ui, "Add evidence", ActionStyle::Secondary, true, p).clicked() {
            act = Some(Act::Ask(Dialog::Evidence {
                intent: intent.clone(),
                editing: None,
                description: String::new(),
                required: true,
            }));
        }
    });

    if !view.examples.is_empty() {
        molecules::section(ui, "Examples", |ui| {
            for example in &view.examples {
                ui.label(atoms::emphasis(&example.language));
                for (label, text) in [("Good", &example.good), ("Bad", &example.bad)] {
                    if let Some(text) = text {
                        ui.label(RichText::new(label).size(foundations::SMALL_TEXT).color(p.muted));
                        atoms::code(ui, text, p);
                    }
                }
                ui.add_space(foundations::SPACE);
            }
        });
    }

    molecules::section(ui, "Status and confidence", |ui| {
        act = act.take().or(status(ui, view, offered, p));
    });

    molecules::section(ui, "Related", |ui| {
        let groups = [
            ("Related to", &view.related),
            ("Replaces", &view.supersedes),
            ("Replaced by", &view.superseded_by),
            ("Serves", &view.serves),
        ];
        if groups.iter().all(|(_, intents)| intents.is_empty()) {
            atoms::muted(ui, "No related intents recorded yet.", p);
        }
        for (label, intents) in groups {
            if !intents.is_empty() {
                atoms::muted(ui, label, p);
                act = act.take().or(intent_links(ui, intents, p));
            }
        }
        if !offered {
            return;
        }
        layouts::cluster(ui, |ui| {
            if atoms::action(ui, "Mark as related", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Ask(Dialog::PickIntent {
                    purpose: IntentPurpose::Related(intent.clone()),
                    search: String::new(),
                }));
            }
            if atoms::action(ui, "Replace this intent", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Ask(Dialog::PickIntent {
                    purpose: IntentPurpose::Replace(intent.clone()),
                    search: String::new(),
                }));
            }
        });
    });

    molecules::section(ui, "Where this came from", |ui| provenance(ui, view, p));
    act
}
