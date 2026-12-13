//! The navigation and the context bar. Each draws from what it is given and
//! returns what the person asked for.
use crate::{
    atoms::{self, ActionStyle},
    foundations::{self, Palette},
    layouts, molecules,
    templates::{Asked, Page, Shell},
};
use eframe::egui::{self, RichText, Ui};

pub(crate) fn app_navigation(ui: &mut Ui, shell: &Shell) -> Option<Page> {
    ui.add_space(foundations::SPACE);
    ui.label(
        RichText::new("Alloy")
            .size(foundations::BRAND_TEXT)
            .strong()
            .color(foundations::RAIL_TEXT),
    );
    ui.label(
        RichText::new("Intents and their reasons")
            .size(foundations::SMALL_TEXT)
            .color(foundations::RAIL_TEXT),
    );
    ui.add_space(foundations::SECTION);
    let mut chosen = None;
    for page in Page::ALL {
        if page == Page::Codebase && shell.codebase.is_none() {
            continue;
        }
        if atoms::nav_item(ui, page.label(), page == shell.page, shell.enabled).clicked() {
            chosen = Some(page);
        }
    }
    chosen
}

pub(crate) fn context_bar(ui: &mut Ui, shell: &Shell, asked: &mut Asked, p: Palette) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        molecules::theme_switch(ui, &mut asked.theme, p);
        let enabled = shell.can_read_again && shell.why_not.is_none();
        asked.read_again = atoms::action(ui, "Read again", ActionStyle::Secondary, enabled, p)
            .on_hover_text("Read the catalogue and the codebase's records as they are on disk now")
            .clicked();
        if let Some(reason) = shell.why_not {
            ui.label(RichText::new(reason).size(foundations::SMALL_TEXT).color(p.muted));
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            layouts::cluster(ui, |ui| {
                if let Some(name) = shell.codebase {
                    ui.label(atoms::emphasis(name))
                        .on_hover_text("The codebase whose records are open");
                    ui.separator();
                }
                atoms::muted(ui, shell.page.context(), p);
            });
        });
    });
}
