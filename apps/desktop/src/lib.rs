//! The Alloy desktop app: read and edit a catalogue of intents, and decide about
//! them in a codebase.
//!
//! This is a front end. `alloy-graph` says what the catalogue and the records
//! mean, and `alloy-workbench` finds them, opens them and saves changes. What is
//! here is the window. Its layers follow Atomic Design: foundations (tokens),
//! atoms, molecules, organisms, templates and pages, and then the app, which
//! owns the state. A worker does what takes time, on a thread of its own.
//!
//! The tests in `tests/` use the window as a person does, on a computer in memory and
//! with the worker answering in the same thread.
mod app;
mod atoms;
mod cli;
mod foundations;
mod layouts;
mod molecules;
mod organisms;
mod pages;
mod templates;
mod worker;

pub use app::AlloyApp;
pub use cli::Cli;
pub use worker::{Opener, Worker};

use alloy_workbench::{Reading, computer::Computer};
use anyhow::Result;
use eframe::egui;
use std::sync::Arc;

/// What opens the catalogue, with a codebase when there is one, on a computer. It
/// reads the catalogue's files as they are, each time it is called.
///
/// It is an error when no catalogue is named, because nothing can be shown without
/// one. A catalogue that is named and cannot be read is no error here. The window says
/// what is wrong with it.
///
/// ```
/// use alloy_desktop::{Cli, opener};
/// use alloy_workbench::{
///     Places,
///     computer::{Computer, MemoryComputer},
/// };
/// use std::sync::Arc;
///
/// // The program gives a `ThisComputer`. This one is in memory.
/// let memory = MemoryComputer::default();
/// memory.files.put(
///     "/work/catalogue/intents/team/small-modules.toml",
///     "title = \"Keep modules small\"",
/// );
/// let computer: Arc<dyn Computer> = Arc::new(memory);
/// let mut cli = Cli {
///     places: Places {
///         repo: None,
///         catalogue: Some("/work/catalogue".into()),
///     },
///     no_repo: true,
/// };
/// let mut open = opener(cli.clone(), &computer)?;
/// assert_eq!(open().session?.model.intent_rows().len(), 1);
///
/// cli.places.catalogue = None;
/// assert!(opener(cli, &computer).is_err());
/// # Ok::<(), anyhow::Error>(())
/// ```
pub fn opener(cli: Cli, computer: &Arc<dyn Computer>) -> Result<Opener> {
    cli.places.checkout()?;
    let computer = computer.clone();
    Ok(Box::new(move || Reading::of_working_files(&cli.places, cli.no_repo, &computer)))
}

/// Show the window until it is closed. No window opens when no catalogue is named.
pub fn run(cli: Cli, computer: &Arc<dyn Computer>) -> Result<()> {
    let open = opener(cli, computer)?;
    let clock = computer.clock();
    eframe::run_native(
        "Alloy",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1360.0, 860.0])
                .with_min_inner_size([900.0, 560.0]),
            // The menu that macOS gets by default has a Quit that ends the app at
            // once. Without it the keys for Quit reach the app, which asks about
            // unsaved changes.
            #[cfg(target_os = "macos")]
            event_loop_builder: Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_default_menu(false);
            })),
            ..Default::default()
        },
        Box::new(move |creation| {
            AlloyApp::dress(&creation.egui_ctx);
            let (app, worker) = AlloyApp::new(open, clock);
            let window = creation.egui_ctx.clone();
            std::thread::spawn(move || worker.run(|| window.request_repaint()));
            Ok(Box::new(app))
        }),
    )
    .map_err(|error| anyhow::anyhow!("the window cannot be opened: {error}"))
}
