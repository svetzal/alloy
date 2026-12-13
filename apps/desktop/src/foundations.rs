//! Armature-derived semantic tokens, Barlow typography, and theme installation.
use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, TextStyle};

pub(crate) const SPACE: f32 = 8.0;
pub(crate) const SECTION: f32 = 24.0;
pub(crate) const INSET: i8 = 20;
pub(crate) const RADIUS: u8 = 6;
pub(crate) const BADGE_RADIUS: u8 = 4;
pub(crate) const CONTROL: f32 = 36.0;
/// Height of a small action.
pub(crate) const SMALL_CONTROL: f32 = 20.0;
/// Row height for badges and small actions.
pub(crate) const COMPACT: f32 = 24.0;
/// Height of a row in a list: a label line and a line of detail.
pub(crate) const ROW_HEIGHT: f32 = 44.0;
pub(crate) const ROW_INSET: f32 = 10.0;
pub(crate) const RAIL_WIDTH: f32 = 196.0;
pub(crate) const LIST_WIDTH: f32 = 340.0;
pub(crate) const LIST_MIN_WIDTH: f32 = 220.0;
/// One of the three fields of a finding, or half the name of a count, so a
/// row and its Remove action fit a dialog.
pub(crate) const FINDING_FIELD: f32 = 124.0;
pub(crate) const SMALL_TEXT: f32 = 12.0;
pub(crate) const BRAND_TEXT: f32 = 23.0;
/// Most matches a dialog lists to choose from.
pub(crate) const PICKER_MATCHES: usize = 8;
pub(crate) const BODY_TEXT: f32 = 15.0;
pub(crate) const EMPHASIS: &str = "Barlow emphasis";
/// Widest line of running text, so a line stays easy to read.
pub(crate) const MEASURE: f32 = 620.0;
/// Widest column of a page: cards and sections.
pub(crate) const PAGE_WIDTH: f32 = 760.0;
pub(crate) const TITLE_TEXT: f32 = 28.0;
pub(crate) const SECTION_TEXT: f32 = 19.0;
/// Text that leads a page or a card, such as the wording of a claim.
pub(crate) const LEAD_TEXT: f32 = 17.0;
/// Space between cards and between rows of a section.
pub(crate) const GAP: f32 = 12.0;
pub(crate) const CARD_INSET: i8 = 14;
pub(crate) const METER_WIDTH: f32 = 240.0;
pub(crate) const METER_HEIGHT: f32 = 10.0;
pub(crate) const DIALOG_WIDTH: f32 = 520.0;
/// The height that a dialog with a long form leaves for its heading, its buttons
/// and the edge of the window.
pub(crate) const DIALOG_CHROME: f32 = 320.0;
/// Most height of the list of changes in the save dialog.
pub(crate) const SAVE_HEIGHT: f32 = 280.0;
pub(crate) const TILE_WIDTH: f32 = 176.0;
pub(crate) const STAT_TEXT: f32 = 30.0;
/// Most sentences the unsaved changes bar lists before it counts the rest.
pub(crate) const BAR_SENTENCES: usize = 3;
/// How many files of each repository the unsaved changes bar names.
pub(crate) const BAR_FILES: usize = 3;
/// Most rows a section of the Overview lists before it links to the rest.
pub(crate) const OVERVIEW_ROWS: usize = 6;
/// Width of a filter choice in a list panel.
pub(crate) const FILTER_WIDTH: f32 = 150.0;
/// Rows of a text box for a sentence or two.
pub(crate) const TEXT_ROWS: usize = 3;
pub(crate) const RAIL: Color32 = Color32::from_rgb(23, 60, 50);
pub(crate) const RAIL_TEXT: Color32 = Color32::from_rgb(222, 234, 223);
pub(crate) const RAIL_SELECTED: Color32 = Color32::from_rgb(228, 237, 219);
pub(crate) const RAIL_INK: Color32 = Color32::from_rgb(22, 61, 48);

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub(crate) canvas: Color32,
    pub(crate) recessed: Color32,
    pub(crate) paper: Color32,
    pub(crate) ink: Color32,
    pub(crate) muted: Color32,
    pub(crate) accent: Color32,
    pub(crate) on_accent: Color32,
    pub(crate) line: Color32,
    pub(crate) border: Color32,
    pub(crate) focus: Color32,
    pub(crate) hover: Color32,
    pub(crate) selected: Color32,
    pub(crate) success: Color32,
    pub(crate) success_bg: Color32,
    pub(crate) warning: Color32,
    pub(crate) warning_bg: Color32,
    pub(crate) error: Color32,
    pub(crate) error_bg: Color32,
}

impl Theme {
    pub(crate) fn palette(self) -> Palette {
        let c = Color32::from_rgb;
        match self {
            Self::Light | Self::System => Palette {
                recessed: c(235, 233, 223),
                canvas: c(244, 242, 233),
                paper: c(255, 254, 251),
                ink: c(35, 59, 52),
                muted: c(88, 105, 94),
                accent: c(36, 94, 73),
                on_accent: c(255, 254, 251),
                line: c(197, 207, 194),
                border: c(104, 124, 108),
                focus: c(132, 86, 0),
                hover: c(237, 242, 231),
                selected: c(226, 236, 217),
                success: c(45, 90, 59),
                success_bg: c(230, 239, 226),
                warning: c(107, 79, 18),
                warning_bg: c(251, 239, 214),
                error: c(156, 59, 47),
                error_bg: c(250, 230, 224),
            },
            Self::Dark => Palette {
                recessed: c(20, 38, 32),
                canvas: c(23, 42, 35),
                paper: c(32, 56, 47),
                ink: c(225, 234, 223),
                muted: c(187, 204, 188),
                accent: c(168, 211, 180),
                on_accent: c(23, 42, 35),
                line: c(101, 122, 107),
                border: c(154, 175, 159),
                focus: c(241, 191, 100),
                hover: c(48, 79, 62),
                selected: c(54, 92, 67),
                success: c(181, 220, 191),
                success_bg: c(41, 74, 54),
                warning: c(240, 208, 143),
                warning_bg: c(81, 67, 41),
                error: c(244, 179, 167),
                error_bg: c(85, 51, 47),
            },
        }
    }

    pub(crate) fn resolve(self, ctx: &egui::Context) -> Self {
        if self == Self::System {
            if ctx.system_theme() == Some(egui::Theme::Dark) {
                Self::Dark
            } else {
                Self::Light
            }
        } else {
            self
        }
    }

    pub(crate) fn palette_for(self, ctx: &egui::Context) -> Palette {
        self.resolve(ctx).palette()
    }

    pub(crate) fn apply(self, ctx: &egui::Context) {
        let p = self.palette_for(ctx);
        // Resolve system appearance here so egui's automatic theme switch cannot
        // replace our shared style with its default theme on the next frame.
        ctx.set_theme(match self.resolve(ctx) {
            Self::Light | Self::System => egui::Theme::Light,
            Self::Dark => egui::Theme::Dark,
        });
        let mut style = egui::Style {
            text_styles: [
                (TextStyle::Heading, FontId::new(24.0, FontFamily::Name(EMPHASIS.into()))),
                (TextStyle::Body, FontId::proportional(BODY_TEXT)),
                (TextStyle::Button, FontId::new(14.0, FontFamily::Name(EMPHASIS.into()))),
                (TextStyle::Small, FontId::proportional(SMALL_TEXT)),
                (TextStyle::Monospace, FontId::monospace(13.0)),
            ]
            .into(),
            ..Default::default()
        };
        style.spacing.item_spacing = egui::vec2(SPACE, SPACE);
        style.spacing.button_padding = egui::vec2(12.0, 8.0);
        style.spacing.interact_size.y = CONTROL;
        style.visuals = match self.resolve(ctx) {
            Self::Light | Self::System => egui::Visuals::light(),
            Self::Dark => egui::Visuals::dark(),
        };
        style.visuals.override_text_color = Some(p.ink);
        style.visuals.panel_fill = p.canvas;
        style.visuals.window_fill = p.paper;
        style.visuals.extreme_bg_color = p.paper;
        style.visuals.faint_bg_color = p.hover;
        style.visuals.selection.bg_fill = p.selected;
        style.visuals.selection.stroke = Stroke::new(2.0, p.accent);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
        style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.ink);
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            widget.bg_fill = p.paper;
            widget.weak_bg_fill = p.paper;
            widget.bg_stroke = Stroke::new(1.0, p.border);
            widget.fg_stroke = Stroke::new(1.0, p.ink);
            widget.corner_radius = RADIUS.into();
        }
        // The outline keeps its width. A button that sets its own outline would
        // get smaller under the pointer, and could move to another row.
        style.visuals.widgets.hovered.bg_fill = p.hover;
        style.visuals.widgets.hovered.weak_bg_fill = p.hover;
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.focus);
        style.visuals.widgets.active.bg_fill = p.selected;
        style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.focus);
        ctx.set_global_style(style);
    }
}

pub(crate) fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Barlow".into(),
        egui::FontData::from_static(include_bytes!("../assets/Barlow-400.ttf")).into(),
    );
    fonts.font_data.insert(
        "Barlow emphasis".into(),
        egui::FontData::from_static(include_bytes!("../assets/Barlow-600.ttf")).into(),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "Barlow".into());
    fonts.families.insert(
        FontFamily::Name(EMPHASIS.into()),
        vec!["Barlow emphasis".into(), "Barlow".into()],
    );
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_appearance_follows_changed_platform_preference() {
        let ctx = egui::Context::default();
        for (system, expected) in [
            (egui::Theme::Dark, Theme::Dark),
            (egui::Theme::Light, Theme::Light),
        ] {
            ctx.run_ui(
                egui::RawInput {
                    system_theme: Some(system),
                    ..Default::default()
                },
                |_| {},
            )
            .drop_without_applying_deltas();
            assert!(Theme::System.resolve(&ctx) == expected);
            assert!(Theme::Light.resolve(&ctx) == Theme::Light);
        }
    }
}
