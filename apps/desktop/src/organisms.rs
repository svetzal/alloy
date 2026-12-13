//! The navigation and the context bar. Each draws from what it is given and
//! returns what the person asked for.
use crate::{
    atoms::{self, ActionStyle},
    foundations::{self, Palette},
    layouts, molecules,
    templates::{Asked, Page, Shell},
};
use alloy_workbench::Folders;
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

const INTENTS_FROM: &str = "Intents from ";
const CODEBASE: &str = "Codebase ";
const NO_CODEBASE: &str = "No codebase is open";

/// The folders in words, in the order that the window shows them.
pub(crate) fn folder_names(folders: &Folders) -> Vec<String> {
    let catalogue =
        folders.catalogue.iter().map(|folder| format!("{INTENTS_FROM}{}", folder.short));
    let codebase = folders
        .codebase
        .as_ref()
        .map_or_else(|| NO_CODEBASE.into(), |folder| format!("{CODEBASE}{}", folder.short));
    catalogue.chain([codebase]).collect()
}

/// The folders on a line of their own, so that they take no room from anything
/// else. The folder of the catalogue gives way only to what the codebase needs,
/// up to half of the line.
pub(crate) fn folders(ui: &mut Ui, folders: &Folders) {
    // The line is as tall as its text, not as tall as a control.
    ui.spacing_mut().interact_size.y = 0.0;
    ui.horizontal(|ui| {
        ui.add_space(foundations::SPACE);
        let codebase_width =
            folder_names(folders).last().map_or(0.0, |name| atoms::text_width(ui, name));
        if let Some(catalogue) = &folders.catalogue {
            let line = ui.available_width() - foundations::SECTION;
            let width = line - codebase_width.min(line / 2.0);
            molecules::folder(ui, INTENTS_FROM, catalogue, width);
            ui.separator();
        }
        match &folders.codebase {
            Some(codebase) => molecules::folder(ui, CODEBASE, codebase, ui.available_width()),
            None => {
                ui.label(NO_CODEBASE);
            }
        }
    });
}
