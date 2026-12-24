//! The Intents list and the page of one intent.
use super::{
    Act, ClaimPurpose, Dialog, EditTarget, Editor, Field, InlineEdit, IntentFilter, IntentPurpose,
    StatusForm, TextStyle, claims, count, ecosystem_words, editable, intent_links, new_evidence,
    note_on_sharing, origin_mark, outside_the_catalogue,
};
use crate::{
    atoms::{self, ActionStyle, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::{
    DomainModel,
    domain::{
        ClaimKind, EvidenceView, IntentFlags, IntentIssue, IntentRef, IntentRow, IntentView,
        NamedCheck, Origin, ReasonCard, Status, Text, close,
        commands::{Command, IntentField},
        new_intent::EvidenceInput,
        status_words,
    },
    ecosystems::Project,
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

/// One filter choice: a named list with "any" at the top. `words` is how an option reads.
fn choice(
    ui: &mut Ui,
    [name, any]: [&str; 2],
    value: &mut Option<String>,
    options: &[String],
    words: fn(&str) -> String,
) {
    let label = ui.label(RichText::new(name).size(foundations::SMALL_TEXT));
    egui::ComboBox::from_id_salt(name)
        .width(foundations::FILTER_WIDTH)
        .selected_text(value.as_deref().map_or_else(|| any.to_owned(), words))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, any);
            for option in options {
                ui.selectable_value(value, Some(option.clone()), words(option));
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
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    let rows = model.intent_rows();
    layouts::cluster(ui, |ui| {
        ui.label(atoms::section_title("Intents"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if atoms::action(ui, "New intent", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Ask(Dialog::NewIntent(Box::default())));
            }
        });
    });
    let search = ui.label(RichText::new("Search").size(foundations::SMALL_TEXT));
    atoms::input(ui, &mut filter.text, "Search titles").labelled_by(search.id);
    egui::Grid::new("intent-filters")
        .num_columns(2)
        .spacing([foundations::SPACE, foundations::SPACE / 2.0])
        .show(ui, |ui| {
            let ecosystem = &mut filter.ecosystem;
            let names = ["Ecosystem", "Any ecosystem"];
            choice(ui, names, ecosystem, &model.ecosystems(), ecosystem_words);
            ui.end_row();
            let names = ["Category", "Any category"];
            choice(ui, names, &mut filter.category, &model.categories(), str::to_owned);
            ui.end_row();
            choice(ui, ["Tag", "Any tag"], &mut filter.tag, &model.tags(), str::to_owned);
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

/// Offer the claims that stand on their own, when there is another one of this
/// kind than the intent uses now.
fn shared_claims(
    ui: &mut Ui,
    model: &DomainModel,
    intent: &NamedNode,
    kind: ClaimKind,
    now: Option<&ReasonCard>,
    p: Palette,
) -> Option<Act> {
    let mut others = model.claims_to_use(kind);
    if !others.any(|row| now.is_none_or(|card| card.claim != row.iri)) {
        return None;
    }
    let label = if now.is_some_and(|card| card.stands_alone) {
        "Use another shared claim"
    } else {
        "Use a shared claim"
    };
    atoms::small_action(ui, label, "Say it with a claim that other intents use too", true, p)
        .clicked()
        .then(|| {
            Act::Ask(Dialog::PickClaim {
                purpose: ClaimPurpose::Use(intent.clone(), kind),
                search: String::new(),
            })
        })
}

/// Go from the words of an intent to a shared claim, and back.
fn words_or_claim(
    ui: &mut Ui,
    model: &DomainModel,
    intent: &NamedNode,
    card: &ReasonCard,
    p: Palette,
) -> Option<Act> {
    let own = model.intent_stating(&card.claim).as_ref() == Some(intent);
    if !own && !card.stands_alone {
        return None;
    }
    let mut act = shared_claims(ui, model, intent, card.kind, Some(card), p);
    if own {
        let hint = "Give these words a file of their own, so that other intents can use them";
        if atoms::small_action(ui, "Share these words", hint, true, p).clicked() {
            act = Some(Act::Ask(claims::share_dialog(model, &card.claim)));
        }
    } else {
        let hint = "Say it in words of this intent alone";
        if atoms::small_action(ui, "Use our own words", hint, true, p).clicked() {
            act = Some(Act::Ask(claims::own_words_dialog(model, intent, &card.claim, card.kind)));
        }
    }
    act
}

/// A reason or a cost: what kind of claim it is, what it says, who else uses
/// it and whether it is contested.
fn reason_card(
    ui: &mut Ui,
    model: &DomainModel,
    intent: &NamedNode,
    card: &ReasonCard,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let name = match card.kind {
        ClaimKind::Cost => "The cost",
        kind => kind.heading(),
    };
    let beside = |ui: &mut Ui| {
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
            .on_hover_text("Changing this claim affects every intent that uses it.");
        }
        if card.link.is_changed() && !card.text.origin.is_changed() {
            origin_mark(ui, &card.link, p);
        }
        let open = "Open in Knowledge";
        let opened =
            atoms::small_action(ui, open, "See everything about this claim", true, p).clicked();
        words_or_claim(ui, model, intent, card, p)
            .or_else(|| opened.then(|| Act::OpenClaim(card.claim.clone())))
    };
    let act = molecules::card(ui, p, |ui| {
        let words = Field {
            name,
            target: EditTarget::Claim(card.claim.clone()),
            style: TextStyle::Lead,
            note: note_on_sharing(card.shared_with + 1),
        };
        let is_edited = editor.as_ref().is_some_and(|edit| edit.target == words.target);
        // A cost sits under the heading that already says what it is, and the
        // editor has the name itself.
        if card.kind != ClaimKind::Cost && !is_edited {
            ui.label(RichText::new(name).size(foundations::SMALL_TEXT).color(p.muted));
        }
        editable(ui, &words, &card.text, editor, beside, p)
    });
    ui.add_space(foundations::GAP - foundations::SPACE);
    act
}

/// Invite what an intent does not say yet: a threat, an expectation or a cost.
fn missing_claim(
    ui: &mut Ui,
    model: &DomainModel,
    intent: &NamedNode,
    kind: ClaimKind,
    words: &str,
    p: Palette,
) -> Option<Act> {
    let say_it = molecules::invitation(ui, words, "Say it", p).then(|| {
        Act::Ask(Dialog::Claim {
            intent: intent.clone(),
            kind,
            text: String::new(),
        })
    });
    ui.push_id(kind.name(), |ui| shared_claims(ui, model, intent, kind, None, p))
        .inner
        .or(say_it)
}

fn evidence_card(
    ui: &mut Ui,
    intent: &NamedNode,
    evidence: &EvidenceView,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    let description = evidence.description.as_ref();
    molecules::card(ui, p, |ui| {
        atoms::body(ui, description.map_or("No description recorded.", |text| &text.value));
        match evidence.check() {
            Some(NamedCheck::Program(run)) => atoms::muted(ui, &format!("Checked by {run}"), p),
            Some(NamedCheck::Lint { tool, rules }) => {
                atoms::muted(ui, &format!("Checked by rules of {tool}: {}", rules.join(", ")), p);
            }
            None => {}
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
            // People write a pack by hand, so nothing here changes what it says.
            if let Some(from) = evidence.from_pack() {
                atoms::muted(ui, &format!("This check is {from}."), p);
                return;
            }
            if let Some(text) = description {
                origin_mark(ui, &text.origin, p);
            }
            if atoms::small_action(ui, "Edit", "Change this evidence", true, p).clicked() {
                act = Some(Act::Ask(Dialog::Evidence {
                    intent: intent.clone(),
                    editing: Some(evidence.iri.clone()),
                    input: EvidenceInput {
                        kind: evidence.recorded_kind.clone().unwrap_or_default(),
                        description: description.map(|t| t.value.clone()).unwrap_or_default(),
                        required: evidence.required,
                    },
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

/// A text section: the text, or an invitation to write it.
fn text_section(
    ui: &mut Ui,
    field: &Field,
    text: Option<&Text>,
    invitation: &str,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let being_edited = editor.as_ref().is_some_and(|edit| edit.target == field.target);
    match text {
        Some(text) => editable(ui, field, text, editor, |_| None, p),
        None if being_edited => {
            let empty = Text {
                value: String::new(),
                origin: Origin::Imported,
            };
            editable(ui, field, &empty, editor, |_| None, p)
        }
        None => molecules::invitation(ui, invitation, "Add one", p).then(|| {
            Act::BeginEdit(InlineEdit {
                target: field.target.clone(),
                text: String::new(),
            })
        }),
    }
}

fn header(ui: &mut Ui, view: &IntentView, editor: &mut Editor, p: Palette) -> Option<Act> {
    let mut act = None;
    let title = Field {
        name: "Title",
        target: EditTarget::Intent(view.iri.clone(), IntentField::Title),
        style: TextStyle::Title,
        note: None,
    };
    act = act.or(editable(ui, &title, &view.title, editor, |_| None, p));
    layouts::cluster(ui, |ui| {
        if view.specializes.is_empty() {
            atoms::muted(ui, "Specializes nothing.", p);
        } else {
            atoms::muted(ui, "Specializes", p);
            act = act.take().or(intent_links(ui, &view.specializes, p));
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

fn status(ui: &mut Ui, view: &IntentView, p: Palette) -> Option<Act> {
    let ask = || {
        Act::Ask(Dialog::Status(StatusForm {
            intent: view.iri.clone(),
            status: view.status.as_ref().and_then(|status| Status::from_word(&status.value)),
            recorded: view.confidence.as_ref().map(|(value, _)| *value),
            confidence: view.confidence.as_ref().map_or(0.5, |(value, _)| *value),
            has_confidence: view.confidence.is_some(),
        }))
    };
    if view.status.is_none() && view.confidence.is_none() {
        const NONE: &str = "No status or confidence recorded yet.";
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
        if atoms::small_action(ui, "Change", "Change the status or the confidence", true, p)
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

/// The intents that this one is linked to, each with the action that takes the
/// link away.
fn relations(ui: &mut Ui, view: &IntentView, p: Palette) -> Option<Act> {
    let own = &view.iri;
    let unrelated = |other: &IntentRef| Command::UnmarkRelated {
        intent: own.clone(),
        other: other.iri.clone(),
    };
    let not_replacing = |other: &IntentRef| Command::UndoReplacement {
        old: other.iri.clone(),
        new: own.clone(),
    };
    let not_replaced = |other: &IntentRef| Command::UndoReplacement {
        old: own.clone(),
        new: other.iri.clone(),
    };
    type Undo<'a> = &'a dyn Fn(&IntentRef) -> Command;
    let groups: [(&str, &[IntentRef], Undo); 3] = [
        ("Related to", &view.related, &unrelated),
        ("Replaces", &view.supersedes, &not_replacing),
        ("Replaced by", &view.superseded_by, &not_replaced),
    ];
    let mut act = None;
    if view.serves.is_empty() && groups.iter().all(|(_, intents, _)| intents.is_empty()) {
        atoms::muted(ui, "No related intents recorded yet.", p);
    }
    for (label, intents, undo) in groups {
        if intents.is_empty() {
            continue;
        }
        atoms::muted(ui, label, p);
        for intent in intents {
            ui.push_id((label, intent.iri.as_str()), |ui| {
                layouts::cluster(ui, |ui| {
                    let one = std::slice::from_ref(intent);
                    act = act.take().or(intent_links(ui, one, p));
                    let hint = format!("Take away the link to '{}'", intent.title);
                    if atoms::small_action(ui, "Remove", &hint, true, p).clicked() {
                        act = Some(Act::Run(undo(intent)));
                    }
                });
            });
        }
    }
    if !view.serves.is_empty() {
        atoms::muted(ui, "Serves", p);
        act = act.take().or(intent_links(ui, &view.serves, p));
    }
    act
}

/// Why the intent exists: its threats and its expectations.
fn reasons(
    ui: &mut Ui,
    model: &DomainModel,
    view: &IntentView,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    if view.reasons.is_empty() {
        atoms::muted(ui, "No reason recorded yet. Nothing says why this intent exists.", p);
    }
    for card in &view.reasons {
        act = act.take().or(reason_card(ui, model, &view.iri, card, editor, p));
    }
    for (kind, words) in [
        (ClaimKind::Threat, "What goes wrong otherwise is not recorded."),
        (ClaimKind::Expectation, "What we expect to be true is not recorded."),
    ] {
        if !view.reasons.iter().any(|card| card.kind == kind) {
            act = act.take().or(missing_claim(ui, model, &view.iri, kind, words, p));
        }
    }
    act
}

/// What the intent costs.
fn costs(
    ui: &mut Ui,
    model: &DomainModel,
    view: &IntentView,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    for card in &view.costs {
        act = act.take().or(reason_card(ui, model, &view.iri, card, editor, p));
    }
    if view.costs.is_empty() {
        let words = "No cost recorded yet. Most choices have one.";
        act = act.take().or(missing_claim(ui, model, &view.iri, ClaimKind::Cost, words, p));
    }
    act
}

/// What would show that the intent is held.
fn evidence(ui: &mut Ui, view: &IntentView, p: Palette) -> Option<Act> {
    let mut act = None;
    if view.evidence.is_empty() {
        atoms::muted(ui, "No evidence asked for yet.", p);
    }
    for evidence in &view.evidence {
        act = act.take().or(evidence_card(ui, &view.iri, evidence, p));
    }
    if atoms::action(ui, "Add evidence", ActionStyle::Secondary, true, p).clicked() {
        act = Some(Act::Ask(Dialog::Evidence {
            intent: view.iri.clone(),
            editing: None,
            input: new_evidence(),
        }));
    }
    act
}

/// Code that keeps to the intent and code that does not, for each language.
fn examples(ui: &mut Ui, view: &IntentView, p: Palette) {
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
}

/// Add a link from the intent to another one.
fn add_relation(ui: &mut Ui, intent: &NamedNode, p: Palette) -> Option<Act> {
    let mut act = None;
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
    act
}

/// The page of one intent, as sections a person reads from top to bottom.
pub(crate) fn page(
    ui: &mut Ui,
    model: &DomainModel,
    projects: Result<&[Project], &str>,
    view: &IntentView,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let mut act = header(ui, view, editor, p);
    let intent = &view.iri;
    for issue in &view.issues {
        // The missing reasons are invited in the Why section instead.
        if *issue != IntentIssue::NoReasons {
            ui.add_space(foundations::SPACE);
            act = act.or(issue_notice(ui, issue, p));
        }
    }

    if let Some(standing) = &view.here {
        act = act.or(super::codebase::section(ui, standing, p, |ui| {
            if view.specialized_by.is_empty() {
                return None;
            }
            match projects {
                Ok(projects) => {
                    let through = model.looked_at_through(intent, projects);
                    super::codebase::looked_at_through(ui, &through, p)
                }
                Err(why) => {
                    let words = format!(
                        "Whether a part of this was looked at is not known. {}",
                        close(why)
                    );
                    atoms::muted(ui, &words, p);
                    None
                }
            }
        }));
    }

    for (name, kind, text, invitation) in [
        ("What we do", IntentField::Strategy, &view.strategy, "No strategy recorded yet."),
        (
            "What it gives us",
            IntentField::Capability,
            &view.capability,
            "Nothing says what this gives us yet.",
        ),
    ] {
        molecules::section(ui, name, |ui| {
            let field = Field {
                name,
                target: EditTarget::Intent(intent.clone(), kind),
                style: TextStyle::Lead,
                note: None,
            };
            act = act.take().or(text_section(ui, &field, text.as_ref(), invitation, editor, p));
        });
    }

    molecules::section(ui, "Why", |ui| {
        act = act.take().or(reasons(ui, model, view, editor, p));
    });

    molecules::section(ui, "What it costs", |ui| {
        act = act.take().or(costs(ui, model, view, editor, p));
    });

    molecules::section(ui, "How we know it is held", |ui| {
        act = act.take().or(evidence(ui, view, p));
    });

    if !view.examples.is_empty() {
        molecules::section(ui, "Examples", |ui| examples(ui, view, p));
    }

    molecules::section(ui, "Status and confidence", |ui| {
        act = act.take().or(status(ui, view, p));
    });

    molecules::section(ui, "Related", |ui| {
        act = act.take().or(relations(ui, view, p));
        act = act.take().or(add_relation(ui, intent, p));
    });

    molecules::section(ui, "Where this came from", |ui| provenance(ui, view, p));
    act
}
