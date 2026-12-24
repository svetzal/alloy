//! The dialogs: one question each, in plain words. A dialog returns the
//! command to run. The app keeps it open and shows the reason when the
//! command is refused.
use super::{
    Act, Dialog, FoundForm, IntentPurpose, LocalText, NewIntentForm, StatusForm, claims, count,
    ecosystem_words, matches,
};
use crate::{
    atoms::{self, ActionStyle, Tone},
    foundations::{self, Palette},
    layouts, molecules,
    worker::Plan,
};
use alloy_graph::{
    DomainModel, Written,
    domain::{
        self, ClaimKind, Decision, GENERAL, Measure, MeasureValue, Outcome, Status,
        commands::{Command, FindingInput},
        describe::Sentence,
        new_intent::{self, EvidenceInput, NewIntent},
    },
    model::NamedNode,
};
use eframe::egui::{self, RichText, Ui};

/// What every dialog needs besides its own fields.
pub(crate) struct Context<'a> {
    pub(crate) model: &'a DomainModel,
    /// The unsaved changes, for the save dialog.
    pub(crate) pending: &'a [Sentence],
    /// The files they would be written to, when that is known.
    pub(crate) plan: Option<&'a Plan>,
    /// Why the last command was refused.
    pub(crate) error: Option<&'a str>,
    pub(crate) p: Palette,
}

pub(super) fn heading(ui: &mut Ui, title: &str, explanation: &str, p: Palette) {
    ui.label(atoms::section_title(title));
    atoms::muted(ui, explanation, p);
    ui.add_space(foundations::SPACE);
}

/// The refusal, when there is one, then the two buttons. Returns true for the
/// main button and false for the other.
pub(super) fn footer(ui: &mut Ui, context: &Context, confirm: &str, cancel: &str) -> Option<bool> {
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

pub(super) fn finish(chosen: Option<bool>, command: impl FnOnce() -> Command) -> Option<Act> {
    chosen.map(|confirmed| {
        if confirmed {
            Act::Run(command())
        } else {
            Act::CloseDialog
        }
    })
}

pub(super) fn kind_choice(ui: &mut Ui, kind: &mut ClaimKind, kinds: &[ClaimKind]) {
    ui.label(RichText::new("What kind of claim is it?").size(foundations::SMALL_TEXT));
    for choice in kinds {
        ui.radio_value(kind, *choice, choice.heading());
    }
    ui.add_space(foundations::SPACE / 2.0);
}

/// Say when a search finds nothing, or more than is shown.
pub(super) fn matching(ui: &mut Ui, found: usize, none: &str, p: Palette) {
    if found == 0 {
        atoms::muted(ui, none, p);
    } else if found > foundations::PICKER_MATCHES {
        atoms::muted(
            ui,
            &format!(
                "{} more match. Type more words to narrow them down.",
                found - foundations::PICKER_MATCHES
            ),
            p,
        );
    }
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
    matching(ui, found.len(), "No intent matches.", p);
    act.or(footer(ui, context, "", "Cancel").map(|_| Act::CloseDialog))
}

/// What is left to do after a save, in words.
fn commit_them(files: &Written) -> &'static str {
    match (files.catalogue.is_empty(), files.codebase.is_empty()) {
        (false, false) => {
            "Saving changes these files and commits nothing. The catalogue and this codebase are two repositories. Commit the files in git in both of them."
        }
        (false, true) => {
            "Saving changes these files and commits nothing. Commit them in git, in the repository of the catalogue."
        }
        _ => {
            "Saving changes these files and commits nothing. Commit them in git, in the repository of this codebase."
        }
    }
}

fn save(ui: &mut Ui, context: &Context) -> Option<Act> {
    let p = context.p;
    let changes = count(context.pending.len(), "change", "changes");
    heading(ui, "Save changes", "This is what will change.", p);
    egui::ScrollArea::vertical()
        .max_height(foundations::SAVE_HEIGHT)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for sentence in context.pending {
                atoms::body(ui, &domain::close(&sentence.text));
            }
        });
    let confirm = format!("Save {changes}");
    let chosen = match context.plan {
        Some(Err(why)) => {
            ui.add_space(foundations::SPACE);
            molecules::notice(ui, "This cannot be saved as it is", why, Tone::Error, p);
            footer(ui, context, "", "Keep editing")
        }
        Some(Ok(files)) => {
            for (home, files) in [
                ("In the catalogue", &files.catalogue),
                ("In this codebase", &files.codebase),
            ] {
                if files.is_empty() {
                    continue;
                }
                ui.add_space(foundations::SPACE);
                ui.label(atoms::emphasis(home));
                ui.push_id(home, |ui| {
                    egui::ScrollArea::vertical().max_height(foundations::SAVE_HEIGHT / 2.0).show(
                        ui,
                        |ui| {
                            ui.set_width(ui.available_width());
                            for file in files {
                                atoms::mono(ui, file, p.ink);
                            }
                        },
                    );
                });
            }
            ui.add_space(foundations::SPACE);
            atoms::muted(ui, commit_them(files), p);
            footer(ui, context, &confirm, "Keep editing")
        }
        None => footer(ui, context, &confirm, "Keep editing"),
    };
    chosen.map(|confirmed| {
        if confirmed {
            Act::Save
        } else {
            Act::CloseDialog
        }
    })
}

/// Ask what to do with what would be lost, before the window closes.
/// `unfinished` says that something typed is not part of the changes yet.
pub(crate) fn closing(window: &egui::Context, context: &Context, unfinished: bool) -> Option<Act> {
    let p = context.p;
    let mut act = None;
    let modal = egui::Modal::new(egui::Id::unique("closing")).show(window, |ui| {
        egui::Frame::new().inner_margin(foundations::CARD_INSET).show(ui, |ui| {
            ui.set_width(foundations::DIALOG_WIDTH);
            let mut said = vec![];
            if !context.pending.is_empty() {
                said.push(format!(
                    "You have {} that {} not saved.",
                    count(context.pending.len(), "change", "changes"),
                    if context.pending.len() == 1 {
                        "is"
                    } else {
                        "are"
                    }
                ));
            }
            if unfinished {
                said.push(
                    "What you are typing is not part of a change yet, and is lost when you close."
                        .into(),
                );
            }
            heading(ui, "Close Alloy?", &said.join(" "), p);
            let mut can_save = !context.pending.is_empty();
            if let Some(Err(why)) = context.plan {
                molecules::notice(ui, "This cannot be saved as it is", why, Tone::Error, p);
                ui.add_space(foundations::SPACE);
                can_save = false;
            }
            layouts::cluster(ui, |ui| {
                for (label, style, chosen) in [
                    ("Save and close", ActionStyle::Primary, Act::SaveAndClose),
                    ("Close without saving", ActionStyle::Secondary, Act::CloseWithoutSaving),
                    ("Keep editing", ActionStyle::Secondary, Act::KeepOpen),
                ] {
                    let offered = can_save || !matches!(chosen, Act::SaveAndClose);
                    if offered && atoms::action(ui, label, style, true, p).clicked() {
                        act = Some(chosen);
                    }
                }
            });
        });
    });
    if act.is_none() && modal.should_close() {
        act = Some(Act::KeepOpen);
    }
    act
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

/// A choice from a list of names.
fn choose(ui: &mut Ui, id: &str, label: &str, shown: &str, contents: impl FnOnce(&mut Ui)) {
    let label = ui.label(RichText::new(label).size(foundations::SMALL_TEXT));
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, contents)
        .response
        .labelled_by(label.id);
}

/// What sort of evidence it is, what must be shown, and whether the intent needs
/// it.
fn evidence(ui: &mut Ui, input: &mut EvidenceInput) {
    molecules::text_area(
        ui,
        "description",
        "What must be shown",
        &mut input.description,
        "For example: a test fails when the rule is broken",
    );
    let width = ui.available_width();
    molecules::field(
        ui,
        "evidence-kind",
        "Kind of evidence, such as review, test, gate or static-check",
        &mut input.kind,
        "review",
        width,
    );
    for (required, words) in [
        (true, "Required. Without it the intent is not held."),
        (false, "Optional"),
    ] {
        ui.radio_value(&mut input.required, Some(required), words);
    }
}

/// The category of a new intent: one that the catalogue has, or another one.
fn category(ui: &mut Ui, form: &mut NewIntentForm, model: &DomainModel) {
    const ANOTHER: &str = "Another one";
    let shown = if form.new_category {
        ANOTHER
    } else if form.category.is_empty() {
        "Choose one"
    } else {
        form.category.as_str()
    }
    .to_owned();
    choose(ui, "new-intent-category", "Category", &shown, |ui| {
        for name in model.categories() {
            let chosen = !form.new_category && form.category == name;
            if ui.selectable_label(chosen, &name).clicked() {
                form.new_category = false;
                form.category = name;
            }
        }
        if ui.selectable_label(form.new_category, ANOTHER).clicked() && !form.new_category {
            form.new_category = true;
            form.category.clear();
        }
    });
}

/// The ecosystem, the category and the status of a new intent.
fn classification(ui: &mut Ui, form: &mut NewIntentForm, model: &DomainModel) {
    layouts::cluster(ui, |ui| {
        let shown = if form.ecosystem.is_empty() {
            GENERAL
        } else {
            form.ecosystem.as_str()
        };
        let shown = ecosystem_words(shown);
        choose(ui, "new-intent-ecosystem", "Ecosystem", &shown, |ui| {
            for name in model.ecosystems() {
                let value = if name == GENERAL {
                    String::new()
                } else {
                    name.clone()
                };
                let words = ecosystem_words(&name);
                ui.selectable_value(&mut form.ecosystem, value, words);
            }
        });
        category(ui, form, model);
    });
    // In a row of its own, so that long names above it do not part it from its label.
    layouts::cluster(ui, |ui| {
        choose(ui, "new-intent-status", "Status", form.status.name(), |ui| {
            for choice in Status::ALL {
                ui.selectable_value(&mut form.status, choice, choice.name())
                    .on_hover_text(choice.meaning());
            }
        });
    });
    if form.new_category {
        let name = &mut form.category;
        let width = ui.available_width();
        molecules::field(ui, "category", "Name of the category", name, "architecture", width);
    }
}

/// The name of the file of a new intent, which follows the title until it is
/// typed, and where that puts the file.
fn file_name(ui: &mut Ui, form: &mut NewIntentForm, model: &DomainModel, p: Palette) {
    let width = ui.available_width();
    let proposed = new_intent::proposed_name(&form.title);
    let mut name = form.name.clone().unwrap_or_else(|| proposed.clone());
    molecules::field(ui, "name", "Name of the file", &mut name, "keep-the-core-pure", width);
    if form.name.is_some() || name != proposed {
        form.name = Some(name.clone());
    }
    if !name.is_empty() && !form.collection.is_empty() {
        let key = model.key_for(&form.collection, &form.ecosystem, &name);
        atoms::muted(
            ui,
            &format!(
                "The file is {}, and the id is {}.",
                model.record_path(&key),
                model.proposed_id(&key)
            ),
            p,
        );
    }
}

/// What a new intent says: what we do and why, what it costs, and how we know
/// it is held.
fn content(ui: &mut Ui, form: &mut NewIntentForm) {
    const HINT: &str = "One or two sentences";
    for (id, label, text) in [
        ("strategy", "What we do", &mut form.strategy),
        ("capability", "What it gives us", &mut form.capability),
        ("threat", ClaimKind::Threat.heading(), &mut form.threat),
        ("expectation", ClaimKind::Expectation.heading(), &mut form.expectation),
        ("cost", "What it costs", &mut form.cost),
    ] {
        molecules::text_area(ui, id, label, text, HINT);
    }
    ui.add_space(foundations::SPACE);
    ui.label(atoms::emphasis("How we know it is held"));
    evidence(ui, &mut form.evidence);
}

/// The intent that was typed.
fn typed_intent(form: &NewIntentForm, model: &DomainModel) -> NewIntent {
    let name = form.name.clone().unwrap_or_else(|| new_intent::proposed_name(&form.title));
    let key = model.key_for(&form.collection, &form.ecosystem, &name);
    NewIntent {
        id: model.proposed_id(&key),
        key,
        title: form.title.clone(),
        category: form.category.clone(),
        status: form.status,
        confidence: None,
        capability: form.capability.clone(),
        threat: form.threat.clone(),
        expectation: form.expectation.clone(),
        strategy: form.strategy.clone(),
        tradeoff: form.cost.clone(),
        evidence: form.evidence.clone(),
    }
}

fn new_intent(ui: &mut Ui, form: &mut NewIntentForm, context: &Context) -> Option<Act> {
    let (p, model) = (context.p, context.model);
    heading(
        ui,
        "New intent",
        "It becomes a file of its own in the catalogue. Say everything below. You can change it later on the page of the intent, and say there what it specializes.",
        p,
    );
    let collections = model.collections();
    if let [only] = collections.as_slice() {
        form.collection.clone_from(only);
    }
    let room = ui.ctx().content_rect().height() - foundations::DIALOG_CHROME;
    egui::ScrollArea::vertical()
        .max_height(room.max(foundations::SAVE_HEIGHT))
        .show(ui, |ui| {
            let width = ui.available_width() - foundations::SPACE;
            ui.set_width(width);
            let title = &mut form.title;
            molecules::field(ui, "title", "Title", title, "What we intend, in a few words", width);
            classification(ui, form, model);
            if collections.len() != 1 {
                let hint = collections.join(", ");
                let name = &mut form.collection;
                molecules::field(ui, "collection", "Collection", name, &hint, width);
            }
            file_name(ui, form, model, p);
            content(ui, form);
        });
    finish(footer(ui, context, "Create the intent", "Cancel"), || {
        Command::CreateIntent(Box::new(typed_intent(form, model)))
    })
}

/// Say the threat, the expectation or the cost that an intent does not have yet.
fn claim(
    ui: &mut Ui,
    intent: &NamedNode,
    kind: ClaimKind,
    text: &mut String,
    context: &Context,
) -> Option<Act> {
    let (title, explanation) = match kind {
        ClaimKind::Threat => (kind.heading(), "Say what goes wrong when this intent is not held."),
        ClaimKind::Expectation => {
            (kind.heading(), "Say what we expect to be true that makes this worth doing.")
        }
        ClaimKind::Cost => ("What it costs", "Say what this intent costs us and we accept."),
    };
    heading(ui, title, explanation, context.p);
    molecules::text_area(ui, "text", "What it says", text, "One or two sentences");
    finish(footer(ui, context, "Add it", "Cancel"), || match kind {
        ClaimKind::Cost => Command::RecordCost {
            intent: intent.clone(),
            text: text.clone(),
        },
        _ => Command::AddReason {
            intent: intent.clone(),
            text: text.clone(),
            kind,
        },
    })
}

/// Ask an intent for evidence, or change the evidence it asks for.
fn ask_evidence(
    ui: &mut Ui,
    intent: &NamedNode,
    editing: Option<&NamedNode>,
    input: &mut EvidenceInput,
    context: &Context,
) -> Option<Act> {
    let (title, confirm) = if editing.is_some() {
        ("Change evidence", "Change the evidence")
    } else {
        ("Add evidence", "Add the evidence")
    };
    heading(ui, title, "Say what would show that this intent is held.", context.p);
    evidence(ui, input);
    finish(footer(ui, context, confirm, "Cancel"), || match editing {
        Some(evidence) => Command::EditEvidence {
            evidence: evidence.clone(),
            input: input.clone(),
        },
        None => Command::AddEvidence {
            intent: intent.clone(),
            input: input.clone(),
        },
    })
}

fn status_choice(ui: &mut Ui, status: &mut Option<Status>, p: Palette) {
    let label = ui.label(RichText::new("Status").size(foundations::SMALL_TEXT));
    egui::ComboBox::from_id_salt("intent-status")
        .selected_text(status.map_or("Not said", Status::name))
        .show_ui(ui, |ui| {
            // A record that says its status has to go on saying one.
            if status.is_none() {
                ui.selectable_value(status, None, "Not said");
            }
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
}

/// Whether to record a confidence, and how high it is.
fn confidence_choice(ui: &mut Ui, form: &mut StatusForm, p: Palette) {
    ui.checkbox(&mut form.has_confidence, "Record a confidence");
    if form.has_confidence {
        let label = ui.label(RichText::new("Confidence").size(foundations::SMALL_TEXT));
        ui.scope(|ui| {
            // The rail of a slider has the colour of a control, which is
            // the colour of the dialog.
            ui.visuals_mut().widgets.inactive.bg_fill = p.border;
            ui.spacing_mut().slider_width = foundations::METER_WIDTH;
            ui.add(
                egui::Slider::new(&mut form.confidence, 0.0..=1.0)
                    .custom_formatter(|value, _| format!("{:.0}%", value * 100.0)),
            )
            .labelled_by(label.id);
        });
    }
}

/// The dialog for the status and the confidence of an intent.
fn status(ui: &mut Ui, form: &mut StatusForm, context: &Context) -> Option<Act> {
    let p = context.p;
    heading(
        ui,
        "Status and confidence",
        "Say where this intent is in its life and how confident we are that it is right.",
        p,
    );
    status_choice(ui, &mut form.status, p);
    confidence_choice(ui, form, p);
    finish(footer(ui, context, "Save", "Cancel"), || Command::SetStatus {
        intent: form.intent.clone(),
        status: form.status,
        // A number that was not changed stays exactly as it is.
        confidence: form.has_confidence.then(|| {
            form.recorded
                .filter(|recorded| *recorded == form.confidence)
                .unwrap_or_else(|| (form.confidence * 100.0).round() / 100.0)
        }),
    })
}

/// Ask why the codebase decides against an intent or puts it off.
fn decide(
    ui: &mut Ui,
    intent: &NamedNode,
    stance: Decision,
    reason: &mut String,
    context: &Context,
) -> Option<Act> {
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
    heading(ui, heading_text, &explanation, context.p);
    molecules::text_area(ui, "reason", "Why", reason, "One or two sentences");
    footer(ui, context, confirm, "Cancel").map(|confirmed| {
        if confirmed {
            Act::Decide {
                intent: intent.clone(),
                stance,
                reason: Some(reason.clone()),
            }
        } else {
            Act::CloseDialog
        }
    })
}

/// Say something that holds in this codebase alone about an intent.
fn local(
    ui: &mut Ui,
    intent: &NamedNode,
    what: &mut LocalText,
    text: &mut String,
    context: &Context,
) -> Option<Act> {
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
    heading(ui, title, explanation, context.p);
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

/// What the person counted, each as a few words and a number.
fn counted(ui: &mut Ui, counts: &mut Vec<(String, u64)>, p: Palette) {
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
}

/// The places where the person saw it.
fn places(ui: &mut Ui, findings: &mut Vec<FindingInput>, p: Palette) {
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
}

/// What the person found, as it was typed. A box that was left empty says nothing.
fn typed_finding(form: &FoundForm) -> Act {
    let filled = |text: &Option<String>| {
        text.as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    Act::Found {
        intent: form.intent.clone(),
        outcome: form.outcome,
        note: form.note.clone(),
        measures: form
            .counts
            .iter()
            .map(|(name, number)| Measure {
                name: name.clone(),
                value: MeasureValue::Count(*number),
            })
            .collect(),
        findings: form
            .findings
            .iter()
            .map(|finding| FindingInput {
                value: filled(&finding.value),
                path: filled(&finding.path),
                ..finding.clone()
            })
            .collect(),
    }
}

/// The dialog for what a person found when they looked.
fn found(ui: &mut Ui, form: &mut FoundForm, context: &Context) -> Option<Act> {
    let p = context.p;
    // A codebase keeps one observation of an intent, so say what this one
    // takes the place of.
    let replaces = context
        .model
        .standing(&form.intent)
        .and_then(|standing| standing.observation)
        .map_or_else(String::new, |earlier| {
            format!(" It takes the place of what is recorded now: {}", earlier.sentence())
        });
    heading(
        ui,
        "Record what you found",
        &format!(
            "You looked at this codebase for '{}'. Say what you found. It is recorded with your name, today's date and the revision the codebase is at.{replaces}",
            context.model.title(&form.intent)
        ),
        p,
    );
    ui.label(RichText::new("What did you find?").size(foundations::SMALL_TEXT));
    for choice in Outcome::ALL {
        ui.radio_value(&mut form.outcome, choice, choice.words());
    }
    ui.add_space(foundations::SPACE / 2.0);
    molecules::text_area(
        ui,
        "note",
        "A note",
        &mut form.note,
        "What you looked at and what you saw",
    );
    counted(ui, &mut form.counts, p);
    ui.add_space(foundations::SPACE / 2.0);
    places(ui, &mut form.findings, p);
    footer(ui, context, "Record it", "Cancel").map(|confirmed| {
        if confirmed {
            typed_finding(form)
        } else {
            Act::CloseDialog
        }
    })
}

fn body(ui: &mut Ui, dialog: &mut Dialog, context: &Context) -> Option<Act> {
    match dialog {
        Dialog::NewIntent(form) => new_intent(ui, form, context),
        Dialog::Claim { intent, kind, text } => claim(ui, intent, *kind, text, context),
        Dialog::Evidence {
            intent,
            editing,
            input,
        } => ask_evidence(ui, intent, editing.as_ref(), input, context),
        Dialog::Status(form) => status(ui, form, context),
        Dialog::PickIntent { purpose, search } => pick_intent(ui, purpose, search, context),
        Dialog::PickClaim { purpose, search } => claims::pick(ui, purpose, search, context),
        Dialog::NewClaim(form) => claims::new_claim(ui, form, context),
        Dialog::Share {
            claim,
            file,
            others,
        } => claims::share(ui, claim, file, others, context),
        Dialog::OwnWords {
            intent,
            kind,
            text,
            earlier,
        } => claims::own_words(ui, intent, *kind, text, earlier.as_deref(), context),
        Dialog::Save => save(ui, context),
        Dialog::Describe { title, description } => describe(ui, title, description, context),
        Dialog::Decide {
            intent,
            stance,
            reason,
        } => decide(ui, intent, *stance, reason, context),
        Dialog::Found(form) => found(ui, form, context),
        Dialog::Local { intent, what, text } => local(ui, intent, what, text, context),
    }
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
