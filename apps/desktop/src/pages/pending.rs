//! The unsaved changes: what is waiting, in sentences, and the files it will be
//! written to.
use super::{Act, Dialog, count};
use crate::{
    atoms::{self, ActionStyle},
    foundations::{self, Palette},
    layouts,
    worker::Plan,
};
use alloy_graph::{
    Written,
    domain::{self, describe::Sentence},
};
use eframe::egui::{self, Ui};

/// Some files on one line. The rest are counted when there are more than `most`.
fn line(files: &[String], most: usize) -> String {
    let mut line = files.iter().take(most).map(String::as_str).collect::<Vec<_>>().join(", ");
    if files.len() > most {
        line.push_str(&format!(" and {} more", files.len() - most));
    }
    line
}

/// The files by the repository they are in, a line for each repository.
pub(crate) fn by_home(files: &Written, most: usize) -> Vec<String> {
    [
        ("the catalogue", &files.catalogue),
        ("this codebase", &files.codebase),
    ]
    .into_iter()
    .filter(|(_, files)| !files.is_empty())
    .map(|(home, files)| format!("In {home}: {}.", line(files, most)))
    .collect()
}

/// The bar with the unsaved changes, with save and discard.
pub(crate) fn bar(
    ui: &mut Ui,
    sentences: &[Sentence],
    plan: Option<&Plan>,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    ui.horizontal_top(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if atoms::action(ui, "Discard", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Discard);
            }
            let can_save = !matches!(plan, Some(Err(_)));
            if atoms::action(ui, "Review and save", ActionStyle::Primary, can_save, p).clicked() {
                act = Some(Act::Ask(Dialog::Save));
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                layouts::stack(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(atoms::emphasis(&format!(
                        "{}. Nothing is written until you save.",
                        count(sentences.len(), "unsaved change", "unsaved changes")
                    )));
                    for sentence in sentences.iter().take(foundations::BAR_SENTENCES) {
                        atoms::muted(ui, &domain::close(&sentence.text), p);
                    }
                    if sentences.len() > foundations::BAR_SENTENCES {
                        atoms::muted(
                            ui,
                            &format!("And {} more.", sentences.len() - foundations::BAR_SENTENCES),
                            p,
                        );
                    }
                    match plan {
                        Some(Ok(files)) => {
                            for line in by_home(files, foundations::BAR_FILES) {
                                atoms::muted(ui, &line, p);
                            }
                        }
                        Some(Err(why)) => {
                            ui.label(atoms::emphasis("This cannot be saved as it is."));
                            atoms::body(ui, why);
                        }
                        None => {}
                    }
                });
            });
        });
    });
    act
}
