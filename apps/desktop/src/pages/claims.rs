//! The dialogs about claims that stand on their own: choose one, make one, and
//! go from an intent's own words to a shared claim and back.
use super::{
    Act, ClaimFile, ClaimPurpose, Dialog, Joining, NewClaimForm,
    dialogs::{Context, finish, footer, heading, kind_choice, matching},
    matches,
};
use crate::{atoms, foundations, molecules};
use alloy_graph::{
    DomainModel,
    domain::{
        ClaimKind, ClaimRow, ReasonCard,
        commands::Command,
        shared::{NewClaim, proposed_claim_name},
    },
    model::NamedNode,
};
use eframe::egui::{self, Ui};

/// What a person says when an intent takes the words of a claim.
const MEANS_THE_SAME: &str = "Pick one only when it means the same. The intent then says what the claim says, and a codebase that checked the intent on its own words stays checked.";

/// Where the words of a claim are: what tells two with the same text apart.
fn whereabouts(model: &DomainModel, row: &ClaimRow) -> String {
    if row.stands_alone {
        let mut parts = vec!["Stands on its own".to_owned()];
        if row.used_by > 0 {
            parts.push(format!("used by {}", super::count(row.used_by, "intent", "intents")));
        }
        if row.cases > 0 {
            parts.push(super::count(row.cases, "case", "cases"));
        }
        return parts.join(" · ");
    }
    match model.intent_stating(&row.iri) {
        Some(intent) => format!("In '{}'", model.title(&intent)),
        None => "In this codebase's own records".into(),
    }
}

/// The claim of a kind that an intent has.
fn present(model: &DomainModel, intent: &NamedNode, kind: ClaimKind) -> Option<ReasonCard> {
    let view = model.intent(intent)?;
    view.reasons.into_iter().chain(view.costs).find(|card| card.kind == kind)
}

pub(super) fn pick(
    ui: &mut Ui,
    purpose: &ClaimPurpose,
    search: &mut String,
    context: &Context,
) -> Option<Act> {
    let (model, p) = (context.model, context.p);
    let (title, explanation, offered) = match purpose {
        ClaimPurpose::Broader(threat) => (
            "Choose a broader threat",
            format!(
                "Pick the threat that this is one case of: '{}' It does not change what any intent asks.",
                model.claim_text(threat)
            ),
            model.possible_broader(threat),
        ),
        ClaimPurpose::Case(threat) => (
            "Add a case",
            format!(
                "Pick a threat that is one way in which this comes about: '{}' It does not change what any intent asks.",
                model.claim_text(threat)
            ),
            model.possible_cases(threat),
        ),
        ClaimPurpose::Use(intent, kind) => {
            let now = present(model, intent, *kind);
            let explanation = match &now {
                Some(card) if card.stands_alone => format!(
                    "It uses this claim now: '{}' Pick another one to use in its place. A codebase that checked the intent while it used this claim has to check it again.",
                    card.text.value
                ),
                Some(card) => {
                    format!("Its own words are: '{}' {MEANS_THE_SAME}", card.text.value)
                }
                None => "The intent does not say this yet. Pick the claim that says it.".into(),
            };
            let offered = model
                .claims_to_use(*kind)
                .filter(|row| now.as_ref().is_none_or(|card| card.claim != row.iri))
                .collect();
            ("Use a shared claim", explanation, offered)
        }
    };
    heading(ui, title, &explanation, p);
    let label = ui.label(egui::RichText::new("Search claims").size(foundations::SMALL_TEXT));
    atoms::input(ui, search, "Type a few words").labelled_by(label.id);
    let found: Vec<&ClaimRow> =
        offered.into_iter().filter(|row| matches(&row.text, search)).collect();
    let mut act = None;
    let room = ui.ctx().content_rect().height() - foundations::DIALOG_CHROME;
    egui::ScrollArea::vertical()
        .max_height(room.max(foundations::SAVE_HEIGHT))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, row) in found.iter().take(foundations::PICKER_MATCHES).enumerate() {
                let secondary = whereabouts(model, row);
                let chosen =
                    ui.push_id(index, |ui| molecules::text_row(ui, &row.text, &secondary, p)).inner;
                if chosen {
                    let chosen = row.iri.clone();
                    act = Some(Act::Run(match purpose {
                        ClaimPurpose::Broader(threat) => Command::MarkCaseOf {
                            threat: threat.clone(),
                            broader: chosen,
                        },
                        ClaimPurpose::Case(broader) => Command::MarkCaseOf {
                            threat: chosen,
                            broader: broader.clone(),
                        },
                        ClaimPurpose::Use(intent, _) => Command::UseClaim {
                            intent: intent.clone(),
                            claim: chosen,
                        },
                    }));
                }
            }
        });
    matching(ui, found.len(), "No claim matches.", p);
    if let ClaimPurpose::Broader(threat) = purpose
        && atoms::small_action(ui, "Make a new one", "Make a new broader threat", true, p).clicked()
    {
        act = Some(Act::Ask(Dialog::NewClaim(Box::new(NewClaimForm::new(Some(threat.clone()))))));
    }
    act.or(footer(ui, context, "", "Cancel").map(|_| Act::CloseDialog))
}

/// Ask where the file of a new claim goes. Returns its key.
fn file_of(
    ui: &mut Ui,
    file: &mut ClaimFile,
    text: &str,
    broader: &[NamedNode],
    context: &Context,
) -> String {
    let width = ui.available_width();
    let part = |ui: &mut Ui, id, label, hint, proposed: String, typed: &mut Option<String>| {
        let mut value = typed.clone().unwrap_or_else(|| proposed.clone());
        molecules::field(ui, id, label, &mut value, hint, width);
        if typed.is_some() || value != proposed {
            *typed = Some(value.clone());
        }
        value.trim().to_owned()
    };
    let folder = context.model.proposed_claim_folder(broader);
    let folder = part(ui, "folder", "Folder", "comprehension", folder, &mut file.folder);
    let name = proposed_claim_name(text);
    let name = part(ui, "name", "Name of the file", "purpose", name, &mut file.name);
    let key = format!("{folder}/{name}");
    if !folder.is_empty() && !name.is_empty() {
        atoms::muted(ui, &format!("The file is claims/{key}.toml."), context.p);
    }
    key
}

pub(super) fn new_claim(ui: &mut Ui, form: &mut NewClaimForm, context: &Context) -> Option<Act> {
    let (model, p) = (context.model, context.p);
    if let Some(case) = &form.case {
        let words = model.claim_text(case);
        let explanation = format!(
            "Say what goes wrong in general. It gets a file of its own in the catalogue, and this becomes a case of it: '{words}'"
        );
        heading(ui, "New broader threat", &explanation, p);
    } else {
        heading(
            ui,
            "New claim",
            "It gets a file of its own in the catalogue. Intents can use it as a reason that they share. Other threats can be cases of it when it says what goes wrong.",
            p,
        );
        kind_choice(ui, &mut form.kind, &ClaimKind::ALL);
    }
    molecules::text_area(ui, "text", "What it says", &mut form.text, "One sentence");
    let key = file_of(ui, &mut form.file, &form.text, &[], context);
    finish(footer(ui, context, "Create the claim", "Cancel"), || {
        Command::CreateClaim(Box::new(NewClaim {
            key,
            kind: form.kind,
            text: form.text.clone(),
            case_of: vec![],
            cases: form.case.iter().cloned().collect(),
        }))
    })
}

/// Ask how to share the words of one intent. The intents that say the same word
/// for word are chosen from the start.
pub(super) fn share_dialog(model: &DomainModel, claim: &NamedNode) -> Dialog {
    let words = model.claim_text(claim);
    let others = model
        .others_that_say(claim)
        .into_iter()
        .map(|(other, intent)| Joining {
            claim: other.iri,
            chosen: other.text == words,
            words: other.text,
            title: intent.title,
        })
        .collect();
    Dialog::Share {
        claim: claim.clone(),
        file: ClaimFile::default(),
        others,
    }
}

pub(super) fn share(
    ui: &mut Ui,
    claim: &NamedNode,
    file: &mut ClaimFile,
    others: &mut [Joining],
    context: &Context,
) -> Option<Act> {
    let (model, p) = (context.model, context.p);
    let words = model.claim_text(claim);
    heading(
        ui,
        "Share these words",
        &format!(
            "They get a file of their own in the catalogue, and other intents can use them: '{words}' A codebase that checked this intent stays checked."
        ),
        p,
    );
    let broader: Vec<NamedNode> = model
        .claim(claim)
        .and_then(|view| view.threat)
        .map(|threat| threat.broader.into_iter().map(|broader| broader.iri).collect())
        .unwrap_or_default();
    let key = file_of(ui, file, &words, &broader, context);
    if !others.is_empty() {
        ui.add_space(foundations::SPACE);
        ui.label(atoms::emphasis("Who else says this"));
        atoms::muted(
            ui,
            "Each intent you choose uses these words too. That says that its own words mean the same, so a codebase that checked it on them stays checked.",
            p,
        );
        egui::ScrollArea::vertical()
            .max_height(foundations::SAVE_HEIGHT)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (index, other) in others.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.checkbox(&mut other.chosen, &other.title);
                        let said = if other.words == words {
                            "Word for word".to_owned()
                        } else {
                            format!("In these words: '{}'", other.words)
                        };
                        atoms::muted(ui, &said, p);
                    });
                }
            });
    }
    finish(footer(ui, context, "Share them", "Cancel"), || Command::ShareClaim {
        claim: claim.clone(),
        key,
        with: others
            .iter()
            .filter(|other| other.chosen)
            .map(|other| other.claim.clone())
            .collect(),
    })
}

/// Ask for the words of an intent in place of a shared claim. They start as
/// those it had before, or as those of the claim.
pub(super) fn own_words_dialog(
    model: &DomainModel,
    intent: &NamedNode,
    claim: &NamedNode,
    kind: ClaimKind,
) -> Dialog {
    let earlier = model.earlier_words(intent, claim);
    Dialog::OwnWords {
        intent: intent.clone(),
        kind,
        text: earlier.clone().unwrap_or_else(|| model.claim_text(claim)),
        earlier,
    }
}

pub(super) fn own_words(
    ui: &mut Ui,
    intent: &NamedNode,
    kind: ClaimKind,
    text: &mut String,
    earlier: Option<&str>,
    context: &Context,
) -> Option<Act> {
    let explanation = match earlier {
        Some(_) => {
            "The intent stops using the shared claim. These are the words it had before: a codebase that checked it on them stays checked, and one that checked it on the shared claim has to check it again. Nothing changes for other intents."
        }
        None => {
            "The intent stops using the shared claim. A codebase that checked it has to check it again. Nothing changes for other intents."
        }
    };
    heading(ui, "Use our own words", explanation, context.p);
    molecules::text_area(ui, "text", "What it says", text, "One or two sentences");
    finish(footer(ui, context, "Use these words", "Cancel"), || Command::UseOwnWords {
        intent: intent.clone(),
        kind,
        text: text.clone(),
    })
}
