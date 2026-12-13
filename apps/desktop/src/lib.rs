//! The Alloy desktop app: read a catalogue of intents, and decide about them in
//! a codebase.
//!
//! This is a front end. `alloy-graph` says what the catalogue and the records
//! mean, and `alloy-workbench` finds them, opens them and saves changes. What is
//! here is the window. Its layers follow Atomic Design: foundations (tokens),
//! atoms, molecules, organisms, templates and pages, and then the app, which
//! owns the state. A worker does what takes time, on a thread of its own.
//!
//! The tests in `tests/` use the window as a person does, with the worker
//! answering in the same thread.
mod app;
mod atoms;
mod foundations;
mod layouts;
mod molecules;
mod organisms;
mod pages;
mod templates;
mod worker;

pub use app::AlloyApp;
pub use worker::{Opener, Worker};

use alloy_graph::env::{Clock, SystemClock};
use alloy_workbench::{
    Places, Session,
    catalogue::{Catalogue, State, user_cache},
};
use eframe::egui;

/// Whether the window offers to change the catalogue: the intents and the claims
/// that every codebase shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueEdits {
    /// The catalogue is only read. Nothing on screen offers to change it.
    NotOffered,
    /// Every change to an intent or a claim is offered where it is shown.
    Offered,
}

/// The one place that says whether the app offers to change the catalogue. The
/// library cannot write to the catalogue's files yet, so a change could be
/// made and not saved.
pub const CATALOGUE_EDITS: CatalogueEdits = CatalogueEdits::NotOffered;

/// What opens the catalogue, with a codebase when there is one. It reads the
/// catalogue's files as they are on disk, each time it is called.
pub fn opener(places: Places, no_repo: bool) -> Opener {
    Box::new(move || {
        let root = if no_repo {
            None
        } else {
            places.codebase_with_records()?
        };
        let catalogue = Catalogue::open(places.checkout()?, &State::WorkingFiles, user_cache)?;
        Session::read(root, catalogue)
    })
}

/// Show the window until it is closed.
pub fn run(open: Opener) -> anyhow::Result<()> {
    eframe::run_native(
        "Alloy",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1360.0, 860.0])
                .with_min_inner_size([900.0, 560.0]),
            ..Default::default()
        },
        Box::new(move |creation| {
            AlloyApp::dress(&creation.egui_ctx);
            let clock: Box<dyn Clock> = Box::new(SystemClock);
            let (app, worker) = AlloyApp::new(open, clock, CATALOGUE_EDITS);
            let window = creation.egui_ctx.clone();
            std::thread::spawn(move || worker.run(|| window.request_repaint()));
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| anyhow::anyhow!("the window cannot be opened: {error}"))
}
