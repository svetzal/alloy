//! Arrangements without domain meaning or visual styling.
use crate::foundations;
use eframe::egui::{self, Ui};

pub(crate) fn stack<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(contents).inner
}

pub(crate) fn cluster<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal_wrapped(contents).inner
}

/// A cluster of badges and small actions, with rows shorter than a control.
pub(crate) fn compact_cluster<R>(ui: &mut Ui, contents: impl FnOnce(&mut Ui) -> R) -> R {
    // The row height is read when the row starts, so set it before the row.
    ui.scope(|ui| {
        ui.spacing_mut().interact_size.y = foundations::COMPACT;
        ui.horizontal_wrapped(contents).inner
    })
    .inner
}

pub(crate) fn scroll<R>(ui: &mut Ui, id: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, contents)
        .inner
}
