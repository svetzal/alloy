//! The unsaved changes bar: what is waiting, in sentences, with save and
//! discard.
use super::{Act, Dialog, count};
use crate::{
    atoms::{self, ActionStyle},
    foundations::{self, Palette},
    layouts,
};
use alloy_graph::domain::{self, describe::Sentence};
use eframe::egui::{self, Ui};

pub(crate) fn bar(ui: &mut Ui, sentences: &[Sentence], p: Palette) -> Option<Act> {
    let mut act = None;
    ui.horizontal_top(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if atoms::action(ui, "Discard", ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::Discard);
            }
            if atoms::action(ui, "Review and save", ActionStyle::Primary, true, p).clicked() {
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
                });
            });
        });
    });
    act
}
