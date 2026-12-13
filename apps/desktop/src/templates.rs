//! The shell of the window, put together from the navigation and the context
//! bar.
use crate::{
    foundations::{self, Palette, Theme},
    organisms,
};
use eframe::egui::{self, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Page {
    #[default]
    Overview,
    /// How the intents stand in the open codebase. Shown only when one is open.
    Codebase,
    Intents,
    Knowledge,
}

impl Page {
    pub(crate) const ALL: [Self; 4] = [
        Self::Overview,
        Self::Codebase,
        Self::Intents,
        Self::Knowledge,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Codebase => "This codebase",
            Self::Intents => "Intents",
            Self::Knowledge => "Knowledge",
        }
    }

    pub(crate) fn context(self) -> &'static str {
        match self {
            Self::Overview => "What needs attention",
            Self::Codebase => "How the intents stand in this codebase",
            Self::Intents => "What we intend, and why",
            Self::Knowledge => "The claims our intents rest on",
        }
    }
}

/// What the shell shows around the page.
pub(crate) struct Shell<'a> {
    pub(crate) page: Page,
    pub(crate) theme: Theme,
    /// False while there is nothing to show a page of.
    pub(crate) enabled: bool,
    /// The name of the open codebase.
    pub(crate) codebase: Option<&'a str>,
    /// False while something is being read or saved.
    pub(crate) can_read_again: bool,
    /// Why reading again is not offered, when that is for the person to settle.
    pub(crate) why_not: Option<&'a str>,
}

/// What a person asked of the shell.
pub(crate) struct Asked {
    pub(crate) page: Option<Page>,
    pub(crate) theme: Theme,
    pub(crate) read_again: bool,
}

/// Draw the rail, the context bar and the page. The caller draws the page.
pub(crate) fn shell<R>(
    ui: &mut Ui,
    shell: &Shell,
    p: Palette,
    contents: impl FnOnce(&mut Ui, Page) -> R,
) -> (Asked, R) {
    let mut asked = Asked {
        page: None,
        theme: shell.theme,
        read_again: false,
    };
    egui::Panel::left("app-navigation")
        .resizable(false)
        .default_size(foundations::RAIL_WIDTH)
        .frame(egui::Frame::new().fill(foundations::RAIL).inner_margin(16))
        .show(ui, |ui| asked.page = organisms::app_navigation(ui, shell));
    egui::Panel::top("context-bar")
        .frame(egui::Frame::new().fill(p.paper).inner_margin(12))
        .show(ui, |ui| organisms::context_bar(ui, shell, &mut asked, p));
    let drawn = egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.canvas).inner_margin(0))
        .show(ui, |ui| contents(ui, asked.page.unwrap_or(shell.page)))
        .inner;
    (asked, drawn)
}
