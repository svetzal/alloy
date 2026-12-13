//! Small named controls and text treatments; appearance comes only from tokens.
use crate::foundations::{self, Palette};
use eframe::egui::{self, Response, RichText, Stroke, Ui};

#[derive(Clone, Copy)]
pub(crate) enum ActionStyle {
    Primary,
    Secondary,
}

#[derive(Clone, Copy)]
pub(crate) enum Tone {
    Neutral,
    Success,
    Warning,
    Error,
}

pub(crate) fn action(
    ui: &mut Ui,
    label: &str,
    style: ActionStyle,
    enabled: bool,
    p: Palette,
) -> Response {
    let (fill, ink, border) = match style {
        ActionStyle::Primary => (p.accent, p.on_accent, p.accent),
        ActionStyle::Secondary => (p.paper, p.ink, p.border),
    };
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).color(ink))
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .min_size(egui::vec2(0.0, foundations::CONTROL)),
    );
    focus_ring(ui, &response, p.focus);
    response
}

/// Text in the heavier face, for names of things inside a page.
pub(crate) fn emphasis(text: &str) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name(foundations::EMPHASIS.into()))
}

/// The one title of a page.
pub(crate) fn page_title(text: &str) -> RichText {
    emphasis(text).size(foundations::TITLE_TEXT)
}

/// The heading of a section of a page.
pub(crate) fn section_title(text: &str) -> RichText {
    emphasis(text).size(foundations::SECTION_TEXT)
}

/// Running text, wrapped at a readable measure.
pub(crate) fn body(ui: &mut Ui, text: &str) -> Response {
    measured(ui, RichText::new(text))
}

/// Text that leads a page or a card, wrapped at a readable measure.
pub(crate) fn lead(ui: &mut Ui, text: &str) -> Response {
    measured(ui, RichText::new(text).size(foundations::LEAD_TEXT))
}

fn measured(ui: &mut Ui, text: RichText) -> Response {
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(foundations::MEASURE));
        ui.add(egui::Label::new(text).wrap())
    })
    .inner
}

/// A filled bar for a share from 0 to 1, with the number beside it so the
/// bar is never the only signal.
pub(crate) fn meter(ui: &mut Ui, label: &str, fraction: f32, p: Palette) -> Response {
    let fraction = fraction.clamp(0.0, 1.0);
    let percent = format!("{:.0}%", fraction * 100.0);
    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(foundations::METER_WIDTH, foundations::METER_HEIGHT),
            egui::Sense::hover(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::ProgressIndicator,
                true,
                format!("{label}: {percent}"),
            )
        });
        let radius = foundations::METER_HEIGHT / 2.0;
        ui.painter().rect_filled(rect, radius, p.line);
        let mut filled = rect;
        filled.set_width(rect.width() * fraction);
        ui.painter().rect_filled(filled, radius, p.accent);
        ui.label(emphasis(&percent));
        response
    })
    .inner
}

/// A choice that is on or off, for list filters.
pub(crate) fn toggle_chip(ui: &mut Ui, label: &str, on: &mut bool, p: Palette) -> Response {
    let (ink, fill, border) = if *on {
        (p.on_accent, p.accent, p.accent)
    } else {
        (p.ink, p.paper, p.border)
    };
    let response = ui.add(
        egui::Button::new(RichText::new(label).size(foundations::SMALL_TEXT).color(ink))
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .min_size(egui::vec2(0.0, foundations::COMPACT))
            .selected(*on),
    );
    if response.clicked() {
        *on = !*on;
    }
    focus_ring(ui, &response, p.focus);
    response
}

/// Source code or a command, in the fixed-width face on a recessed ground.
pub(crate) fn code(ui: &mut Ui, text: &str, p: Palette) {
    egui::Frame::new()
        .fill(p.recessed)
        .corner_radius(foundations::BADGE_RADIUS)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(
                egui::Label::new(RichText::new(text.trim_end()).monospace().color(p.ink)).wrap(),
            );
        });
}

pub(crate) fn muted(ui: &mut Ui, text: &str, p: Palette) {
    ui.add(egui::Label::new(RichText::new(text).color(p.muted)).wrap());
}

pub(crate) fn badge(ui: &mut Ui, label: &str, tone: Tone, p: Palette) -> Response {
    let (ink, fill) = tone_colors(tone, p);
    egui::Frame::new()
        .fill(fill)
        .corner_radius(foundations::BADGE_RADIUS)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            // A badge is as tall as its text, not as tall as a control.
            ui.spacing_mut().interact_size.y = 0.0;
            ui.label(RichText::new(label).size(foundations::SMALL_TEXT).color(ink));
        })
        .response
}

/// A name that opens what it names when clicked. It wraps to the width it is
/// given.
pub(crate) fn link(ui: &mut Ui, label: &str, p: Palette) -> Response {
    let response = ui.add(
        egui::Button::new(RichText::new(label).color(p.accent).underline())
            .frame(false)
            .wrap_mode(egui::TextWrapMode::Wrap),
    );
    focus_ring(ui, &response, p.focus);
    response
}

/// A low-emphasis action that sits beside what it is about.
pub(crate) fn small_action(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    enabled: bool,
    p: Palette,
) -> Response {
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(foundations::SMALL_TEXT).color(p.ink))
            .small()
            .min_size(egui::vec2(0.0, foundations::SMALL_CONTROL))
            .fill(p.paper)
            .stroke(Stroke::new(1.0, p.line)),
    );
    focus_ring(ui, &response, p.focus);
    response.on_hover_text(hint)
}

/// Text in the fixed-width face, for paths and code.
pub(crate) fn mono(ui: &mut Ui, text: &str, color: egui::Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text).monospace().color(color)).wrap())
}

pub(crate) fn tone_colors(tone: Tone, p: Palette) -> (egui::Color32, egui::Color32) {
    match tone {
        Tone::Neutral => (p.muted, p.hover),
        Tone::Success => (p.success, p.success_bg),
        Tone::Warning => (p.warning, p.warning_bg),
        Tone::Error => (p.error, p.error_bg),
    }
}

pub(crate) fn input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY)
            .min_size(egui::vec2(0.0, foundations::CONTROL)),
    )
}

pub(crate) fn nav_item(ui: &mut Ui, label: &str, selected: bool, enabled: bool) -> Response {
    let ink = if selected {
        foundations::RAIL_INK
    } else {
        foundations::RAIL_TEXT
    };
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(
            RichText::new(if selected {
                format!("•  {label}")
            } else {
                label.into()
            })
            .color(ink),
        )
        .fill(if selected {
            foundations::RAIL_SELECTED
        } else {
            foundations::RAIL
        })
        .stroke(Stroke::NONE)
        .min_size(egui::vec2(ui.available_width(), foundations::ROW_HEIGHT))
        .selected(selected),
    );
    focus_ring(
        ui,
        &response,
        if selected {
            foundations::Theme::Light.palette().focus
        } else {
            foundations::Theme::Dark.palette().focus
        },
    );
    response
}

pub(crate) fn focus_ring(ui: &Ui, response: &Response, color: egui::Color32) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(2.0),
            foundations::RADIUS,
            Stroke::new(3.0, color),
            egui::StrokeKind::Outside,
        );
    }
}

/// How wide a text of the body face is on one line.
pub(crate) fn text_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter()
        .layout_no_wrap(text.into(), font, egui::Color32::PLACEHOLDER)
        .size()
        .x
}

/// One line with width-aware ellipsis, including unbroken paths and Unicode.
pub(crate) fn truncated_text(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.into(), font, color, width.max(0.0));
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.break_on_newline = false;
    ui.painter().layout_job(job)
}

/// Vector icons keep appearance choices independent of installed fonts.
pub(crate) fn theme_icon(
    ui: &Ui,
    rect: egui::Rect,
    theme: foundations::Theme,
    color: egui::Color32,
) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.5, color);
    let point = |x: f32, y: f32| rect.min + egui::vec2(x * rect.width(), y * rect.height());
    match theme {
        foundations::Theme::System => {
            let screen = egui::Rect::from_min_max(point(0.08, 0.12), point(0.92, 0.70));
            painter.rect_stroke(screen, 2, stroke, egui::StrokeKind::Inside);
            painter.line_segment([point(0.5, 0.70), point(0.5, 0.92)], stroke);
            painter.line_segment([point(0.3, 0.92), point(0.7, 0.92)], stroke);
        }
        foundations::Theme::Light => {
            painter.circle_stroke(rect.center(), rect.width() * 0.19, stroke);
            for index in 0_u8..8 {
                let angle = std::f32::consts::TAU * f32::from(index) / 8.0;
                let direction = egui::vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [
                        rect.center() + direction * rect.width() * 0.33,
                        rect.center() + direction * rect.width() * 0.46,
                    ],
                    stroke,
                );
            }
        }
        foundations::Theme::Dark => {
            for points in [
                [
                    point(0.55, 0.08),
                    point(-0.10, 0.10),
                    point(-0.08, 1.10),
                    point(0.88, 0.72),
                ],
                [
                    point(0.88, 0.72),
                    point(0.35, 0.90),
                    point(0.20, 0.30),
                    point(0.55, 0.08),
                ],
            ] {
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    points,
                    false,
                    egui::Color32::TRANSPARENT,
                    stroke,
                ));
            }
        }
    }
}
