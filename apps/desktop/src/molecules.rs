//! Composed rows, fields, headings and notices; callers own data and selection.
use crate::{
    atoms::{self, Tone},
    foundations::{self, Palette},
    layouts,
};
use alloy_workbench::Folder;
use eframe::egui::{self, RichText, Ui};
use std::path::MAIN_SEPARATOR;

pub(crate) fn heading(ui: &mut Ui, title: &str, description: &str, p: Palette) {
    layouts::stack(ui, |ui| {
        ui.heading(title);
        if !description.is_empty() {
            atoms::muted(ui, description, p);
        }
    });
    ui.add_space(foundations::SPACE);
}

/// A labelled single-line input. The label names the input for assistive
/// technology and for tests.
pub(crate) fn field(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut String,
    hint: &str,
    width: f32,
) {
    layouts::stack(ui, |ui| {
        ui.set_max_width(width);
        let label_response = ui.label(RichText::new(label).size(foundations::SMALL_TEXT));
        ui.push_id(id, |ui| atoms::input(ui, value, hint))
            .inner
            .labelled_by(label_response.id);
    });
}

pub(crate) fn notice(ui: &mut Ui, title: &str, message: &str, tone: Tone, p: Palette) {
    let (ink, fill) = atoms::tone_colors(tone, p);
    egui::Frame::new()
        .fill(fill)
        .corner_radius(foundations::RADIUS)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(atoms::emphasis(title).color(ink));
            ui.add(egui::Label::new(RichText::new(message).color(ink)).wrap());
        });
}

/// A raised area for a group of controls or one record.
pub(crate) fn card<R>(ui: &mut Ui, p: Palette, contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.paper)
        .stroke(egui::Stroke::new(1.0, p.line))
        .corner_radius(foundations::RADIUS)
        .inner_margin(foundations::CARD_INSET)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// A fully clickable list row with a label line and a secondary line. It can
/// carry a marker: a few words at the right of the label
/// line that say what needs attention. The words carry the meaning; the tone
/// only supports them.
pub(crate) fn list_row(
    ui: &mut Ui,
    label: &str,
    secondary: &str,
    marker: Option<(&str, Tone)>,
    selected: bool,
    p: Palette,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), foundations::ROW_HEIGHT),
        egui::Sense::click(),
    );
    response.widget_info(|| {
        let name = match marker {
            Some((words, _)) => format!("{label}, {secondary}, {words}"),
            None => format!("{label}, {secondary}"),
        };
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, name)
    });
    if ui.is_rect_visible(rect) {
        let fill = if selected {
            p.selected
        } else if response.hovered() {
            p.hover
        } else {
            p.paper
        };
        ui.painter().rect_filled(rect, 0, fill);
        if selected {
            let cue = egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
            ui.painter().rect_filled(cue, 0, p.accent);
        }
        let left = rect.left() + foundations::ROW_INSET;
        let right = rect.right() - foundations::ROW_INSET;
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let mut title_right = right;
        if let Some((words, tone)) = marker {
            let (ink, ground) = atoms::tone_colors(tone, p);
            let galley = ui.painter().layout_no_wrap(
                words.to_owned(),
                egui::FontId::proportional(foundations::SMALL_TEXT),
                ink,
            );
            let pill = egui::Rect::from_min_size(
                egui::pos2(right - galley.size().x - 12.0, rect.top() + 5.0),
                galley.size() + egui::vec2(12.0, 4.0),
            );
            painter.rect_filled(pill, foundations::BADGE_RADIUS, ground);
            painter.galley(pill.min + egui::vec2(6.0, 2.0), galley, ink);
            title_right = pill.left() - foundations::SPACE;
        }
        let title = atoms::truncated_text(
            ui,
            label,
            egui::FontId::new(
                foundations::BODY_TEXT,
                egui::FontFamily::Name(foundations::EMPHASIS.into()),
            ),
            p.ink,
            (title_right - left).max(0.0),
        );
        let detail = atoms::truncated_text(
            ui,
            secondary,
            egui::FontId::proportional(foundations::SMALL_TEXT),
            p.muted,
            (right - left).max(0.0),
        );
        painter.galley(egui::pos2(left, rect.top() + 4.0), title, p.ink);
        painter.galley(egui::pos2(left, rect.top() + 24.0), detail, p.muted);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(1.5),
                0,
                egui::Stroke::new(2.0, p.focus),
                egui::StrokeKind::Inside,
            );
        }
    }
    response.clicked()
}

/// A fully clickable row that shows all of a text, with a secondary line. For a
/// choice between texts whose first words are alike.
pub(crate) fn text_row(ui: &mut Ui, label: &str, secondary: &str, p: Palette) -> bool {
    let width = ui.available_width();
    let lay = |ui: &Ui, text: &str, size, color| {
        ui.painter().layout(
            text.to_owned(),
            egui::FontId::proportional(size),
            color,
            (width - 2.0 * foundations::ROW_INSET).max(0.0),
        )
    };
    let title = lay(ui, label, foundations::BODY_TEXT, p.ink);
    let detail = lay(ui, secondary, foundations::SMALL_TEXT, p.muted);
    let inset = foundations::SPACE * 0.75;
    let height = title.size().y + detail.size().y + 2.0 * inset;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    response.widget_info(|| {
        let name = format!("{label}, {secondary}");
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, foundations::BADGE_RADIUS, p.hover);
        }
        let at = rect.min + egui::vec2(foundations::ROW_INSET, inset);
        let below = at + egui::vec2(0.0, title.size().y);
        painter.galley(at, title, p.ink);
        painter.galley(below, detail, p.muted);
        painter.hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, p.line));
        if response.has_focus() {
            painter.rect_stroke(
                rect.shrink(1.5),
                0,
                egui::Stroke::new(2.0, p.focus),
                egui::StrokeKind::Inside,
            );
        }
    }
    response.clicked()
}

/// A titled part of a page, set apart from the part above it.
pub(crate) fn section<R>(ui: &mut Ui, title: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(foundations::SECTION);
    ui.label(atoms::section_title(title));
    ui.add_space(foundations::SPACE / 2.0);
    contents(ui)
}

/// What to show where nothing is recorded yet: a plain sentence and the
/// action that fills the gap. Returns true when the action is chosen.
pub(crate) fn invitation(ui: &mut Ui, text: &str, action: &str, p: Palette) -> bool {
    layouts::cluster(ui, |ui| {
        ui.label(RichText::new(text).color(p.muted));
        atoms::link(ui, action, p).clicked()
    })
}

/// A count with what it counts.
pub(crate) fn stat_tile(ui: &mut Ui, value: usize, label: &str, p: Palette) {
    egui::Frame::new()
        .fill(p.paper)
        .stroke(egui::Stroke::new(1.0, p.line))
        .corner_radius(foundations::RADIUS)
        .inner_margin(foundations::CARD_INSET)
        .show(ui, |ui| {
            ui.set_width(foundations::TILE_WIDTH);
            layouts::stack(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(atoms::emphasis(&value.to_string()).size(foundations::STAT_TEXT));
                ui.label(RichText::new(label).color(p.muted));
            });
        });
}

/// A labelled text box for a sentence or two.
pub(crate) fn text_area(ui: &mut Ui, id: &str, label: &str, value: &mut String, hint: &str) {
    layouts::stack(ui, |ui| {
        let label_response = ui.label(RichText::new(label).size(foundations::SMALL_TEXT));
        ui.push_id(id, |ui| {
            ui.add(
                egui::TextEdit::multiline(value)
                    .hint_text(hint)
                    .desired_rows(foundations::TEXT_ROWS)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner
        .labelled_by(label_response.id);
    });
}

/// Three-way appearance control adapted from Armature's raised-thumb pill.
pub(crate) fn theme_switch(ui: &mut Ui, theme: &mut foundations::Theme, p: Palette) {
    let (track, _) = ui.allocate_exact_size(egui::vec2(122.0, 34.0), egui::Sense::hover());
    ui.painter().rect_filled(track, 17, p.recessed);
    let choices = [
        (foundations::Theme::System, "System"),
        (foundations::Theme::Light, "Light"),
        (foundations::Theme::Dark, "Dark"),
    ];
    let mut navigated = false;
    for (index, (choice, label)) in choices.into_iter().enumerate() {
        let offset = [0.0, 39.0, 78.0][index];
        let rect = egui::Rect::from_min_size(
            track.min + egui::vec2(4.0 + offset, 4.0),
            egui::vec2(36.0, 26.0),
        );
        let response =
            ui.interact(rect, ui.scope_id().with(("theme-choice", label)), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::RadioButton,
                ui.is_enabled(),
                *theme == choice,
                format!("Appearance: {label}"),
            )
        });
        if response.clicked() {
            *theme = choice;
        }
        if response.has_focus() && !navigated {
            let direction = ui.input(|input| {
                if input.key_pressed(egui::Key::ArrowRight) {
                    1
                } else if input.key_pressed(egui::Key::ArrowLeft) {
                    -1
                } else {
                    0
                }
            });
            if direction != 0 {
                navigated = true;
                let next = match (index, direction) {
                    (0, -1) | (1, 1) => 2,
                    (0, 1) | (2, -1) => 1,
                    _ => 0,
                };
                *theme = choices[next].0;
                ui.memory_mut(|memory| {
                    memory.request_focus(ui.scope_id().with(("theme-choice", choices[next].1)));
                });
            }
        }
        let selected = *theme == choice;
        if selected {
            ui.painter().rect_filled(rect.translate(egui::vec2(0.0, 1.0)), 13, p.line);
            ui.painter().rect_filled(rect, 13, p.paper);
            ui.painter().rect_stroke(
                rect,
                13,
                egui::Stroke::new(1.0, p.border),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(rect, 13, p.hover);
        }
        atoms::theme_icon(
            ui,
            egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(17.0)),
            choice,
            if selected { p.ink } else { p.muted },
        );
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand(3.0),
                16,
                egui::Stroke::new(2.0, p.focus),
                egui::StrokeKind::Outside,
            );
        }
        response.on_hover_text(format!("{label} appearance"));
    }
}

/// What a folder is for and its path, on one line no wider than `width`. The
/// whole path is on hover.
pub(crate) fn folder(ui: &mut Ui, label: &str, folder: &Folder, width: f32) {
    let path = path_that_fits(&folder.short, |path| {
        atoms::text_width(ui, &format!("{label}{path}")) <= width
    });
    ui.scope(|ui| {
        ui.set_max_width(width);
        let response = ui.add(egui::Label::new(format!("{label}{path}")).truncate());
        // Assistive technology gets the path that is not cut.
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{label}{}", folder.short))
        });
        response.on_hover_text(folder.full.display().to_string());
    });
}

/// The path, or an ellipsis and as many of its last folders as fit. The last
/// folder stays even when it does not fit.
fn path_that_fits(path: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(path) {
        return path.into();
    }
    let mut rest = path;
    while let Some((_, after)) = rest.split_once(MAIN_SEPARATOR) {
        rest = after;
        let shown = format!("…{MAIN_SEPARATOR}{rest}");
        if fits(&shown) {
            return shown;
        }
    }
    rest.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_path_loses_its_first_folders_and_keeps_the_last() {
        let path = ["~", "work", "teams", "rates"].join(std::path::MAIN_SEPARATOR_STR);
        for (room, shown) in [
            (18, "~/work/teams/rates"),
            (17, "…/teams/rates"),
            (12, "…/rates"),
            (7, "…/rates"),
            (3, "rates"),
        ] {
            let found = path_that_fits(&path, |text| text.chars().count() <= room);
            assert_eq!(found.replace(MAIN_SEPARATOR, "/"), shown, "{room}");
        }
    }
}
