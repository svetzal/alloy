//! A catalogue and a codebase on a computer in memory, and the app's window on them. The
//! worker answers in the test's own thread, so every step is the same in every run.
#![allow(dead_code, reason = "each test program uses some of it")]
#[path = "../../../../crates/alloy-graph/tests/common/fixtures.rs"]
mod fixtures;

use alloy_desktop::{AlloyApp, Cli, Opener, Worker, opener};
use alloy_graph::{
    env::Clock,
    files::{Content, FileGateway},
};
use alloy_workbench::{
    Places,
    computer::{Computer, MemoryComputer},
};
use eframe::egui::{self, accesskit::Role};
use egui_kittest::{
    Harness, HarnessBuilder,
    kittest::{NodeT, Queryable},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const AUTHOR: &str = "Test Author";
pub const BROAD_THREAT: &str = "People cannot change the system safely.";

/// Everything a person has.
const WORK: &str = "/work";

/// A folder with a path that does not fit on a line.
const DEEP: &str = "/work/regions-and-subsidiaries/northern-operations/departments/engineering/shared-services/guidance";

/// The files of the small catalogue, each by its path from there.
pub fn catalogue_files() -> impl Iterator<Item = (&'static str, &'static str)> {
    fixtures_in("atlas/")
}

/// The files of the small codebase, each by its path from there.
pub fn codebase_files() -> impl Iterator<Item = (&'static str, &'static str)> {
    fixtures_in("repo/")
}

fn fixtures_in(folder: &str) -> impl Iterator<Item = (&'static str, &'static str)> {
    fixtures::FIXTURES
        .into_iter()
        .filter_map(move |(path, text)| Some((path.strip_prefix(folder)?, text)))
}

/// A computer in memory with nothing on it. It is half past nine there on 1 December
/// 2026.
pub fn empty_computer() -> MemoryComputer {
    let computer = MemoryComputer::default();
    computer.set_time("2026-12-01T09:30:00Z".parse().unwrap());
    computer
}

/// A text with the one line that starts like this replaced.
pub fn replace_line(text: &str, start: &str, with: &str) -> String {
    let line = text.lines().find(|line| line.starts_with(start)).unwrap();
    text.replacen(line, with, 1)
}

/// A text with a line added after the one that starts like this.
pub fn after_line(text: &str, start: &str, added: &str) -> String {
    let line = text.lines().find(|line| line.starts_with(start)).unwrap();
    text.replacen(line, &format!("{line}\n{added}"), 1)
}

/// The small catalogue, which is not in git, and the small codebase, which is in git
/// and has no commit, on a computer in memory.
pub struct World {
    pub computer: MemoryComputer,
    catalogue: PathBuf,
    codebase: PathBuf,
}

impl World {
    pub fn new() -> Self {
        Self::at("/work/catalogue", "/work/sample")
    }

    /// Both in folders whose paths do not fit on a line. The catalogue has changes that
    /// are not committed.
    pub fn at_long_paths() -> Self {
        let folder = Path::new(DEEP);
        let world = Self::at(folder.join("engineering-intents"), folder.join("shipment-rates"));
        world.commit_catalogue();
        world
            .teach("craftsperson/rust/sparse", "title = \"A record with one field\"\n# Changed.\n");
        world
    }

    fn at(catalogue: impl Into<PathBuf>, codebase: impl Into<PathBuf>) -> Self {
        let world = Self {
            computer: empty_computer(),
            catalogue: catalogue.into(),
            codebase: codebase.into(),
        };
        for (path, text) in catalogue_files() {
            world.put(world.catalogue.join(path), text);
        }
        for (path, text) in codebase_files() {
            world.put(world.codebase.join(path), text);
        }
        world.computer.start_checkout(&world.codebase);
        world.computer.set_name_in_git(&world.codebase, AUTHOR);
        world
    }

    /// The folder that everything is in.
    pub fn path(&self) -> &Path {
        Path::new(WORK)
    }

    pub fn catalogue(&self) -> PathBuf {
        self.catalogue.clone()
    }

    pub fn codebase(&self) -> PathBuf {
        self.codebase.clone()
    }

    /// Write a file, as a person does with an editor.
    pub fn put(&self, path: impl AsRef<Path>, text: impl Into<String>) {
        self.computer.files.put(path, text.into());
    }

    /// Take out a file, or a folder with everything in it.
    pub fn take_out(&self, path: impl AsRef<Path>) {
        self.computer.files.take_out(path);
    }

    /// Give a folder of files another path.
    pub fn rename(&self, from: impl AsRef<Path>, to: impl AsRef<Path>) {
        for (path, content) in self.computer.files.contents(&from) {
            match content {
                Content::File { bytes, .. } => {
                    self.computer.files.put(to.as_ref().join(path), bytes)
                }
                Content::Link(target) => {
                    self.computer.files.put_link(to.as_ref().join(path), target)
                }
            }
        }
        self.take_out(from);
    }

    fn read(&self, path: impl AsRef<Path>) -> String {
        self.computer.files.read(path.as_ref()).unwrap()
    }

    pub fn is_there(&self, path: impl AsRef<Path>) -> bool {
        self.computer.files.is_there(path.as_ref())
    }

    /// Commit the catalogue as it is now.
    pub fn commit_catalogue(&self) {
        self.computer.commit(&self.catalogue);
    }

    /// Every file a person has. Two of these are the same when nothing was written,
    /// made or removed between them.
    pub fn everything(&self) -> BTreeMap<PathBuf, Content> {
        self.computer.files.contents(WORK)
    }

    /// Every record file of the codebase.
    pub fn records(&self) -> BTreeMap<PathBuf, Content> {
        self.computer.files.contents(self.codebase.join(".intent"))
    }

    /// Put an intent in the catalogue, as a person does with an editor.
    pub fn teach(&self, key: &str, text: &str) {
        self.put(self.intent_file(key), text);
    }

    /// Say that the codebase is written in Rust, which the small catalogue does not know.
    pub fn write_in_rust(&self) {
        let known = "[rust]\nsignatures = [{ file = \"Cargo.toml\" }]\n";
        self.put(self.catalogue().join("ecosystems.toml"), known);
        self.put(self.codebase().join("assay.toml"), "ecosystems = [\"rust\"]\n");
    }

    /// Put two threats in the catalogue that stand on their own, one a case of the
    /// other.
    pub fn teach_claims(&self) {
        for (key, text) in [
            (
                "comprehension/understanding",
                "kind = \"threat\"\ntext = \"Code that is hard to understand is hard to change.\"\n",
            ),
            (
                "comprehension/purpose",
                "kind = \"threat\"
text = \"A reader cannot tell what the code is for.\"
case_of = [\"comprehension/understanding\"]
",
            ),
        ] {
            self.put(self.claim_file(key), text);
        }
    }

    /// The path of a claim that stands on its own.
    pub fn claim_file(&self, key: &str) -> PathBuf {
        self.catalogue().join("claims").join(format!("{key}.toml"))
    }

    pub fn claim(&self, key: &str) -> String {
        self.read(self.claim_file(key))
    }

    /// Gather two threats of the catalogue under a broader one, in a record file
    /// of the codebase.
    pub fn gather_threats(&self) {
        let text = format!(
            "@prefix k: <https://vetzal.com/ns/knowledge#> .
@prefix claim: <https://vetzal.com/id/claim/> .
claim:broad a k:Threat ; k:statement \"{BROAD_THREAT}\" ;
  k:supportedBy \"Two teams said so.\" .
claim:craftsperson.isolate-functional-core.threat k:caseOf claim:broad .
claim:craftsperson.rust.isolate-functional-core.threat k:caseOf claim:broad .
"
        );
        self.put(self.record_file("threats.ttl"), text);
    }

    /// The path of a record file of the codebase.
    pub fn record_file(&self, name: &str) -> PathBuf {
        self.codebase().join(".intent").join(name)
    }

    pub fn record(&self, name: &str) -> String {
        self.read(self.record_file(name))
    }

    pub fn places(&self) -> Places {
        Places {
            repo: Some(self.codebase()),
            catalogue: Some(self.catalogue()),
        }
    }

    /// The path of a record of the catalogue.
    pub fn intent_file(&self, key: &str) -> PathBuf {
        self.catalogue().join("intents").join(format!("{key}.toml"))
    }

    /// The text of a record of the catalogue.
    pub fn intent(&self, key: &str) -> String {
        self.read(self.intent_file(key))
    }

    pub fn computer(&self) -> Arc<dyn Computer> {
        Arc::new(self.computer.clone())
    }

    /// What the app opens on this computer for these options.
    pub fn opener(&self, places: Places, no_repo: bool) -> Opener {
        opener(Cli { places, no_repo }, &self.computer()).unwrap()
    }

    /// The window for these options, with what it read.
    pub fn open(&self, places: Places, no_repo: bool) -> Window {
        Window::open(self.opener(places, no_repo), self.computer.clock())
    }

    /// The window on the catalogue and the codebase.
    pub fn window(&self) -> Window {
        self.open(self.places(), false)
    }

    /// The window on the catalogue alone.
    pub fn window_on_the_catalogue(&self) -> Window {
        self.open(self.places(), true)
    }

    /// The window on both while the worker has not answered yet.
    pub fn window_before_reading(&self) -> Window {
        Window::before_reading(self.opener(self.places(), false), self.computer.clock())
    }
}

/// The app with its worker.
pub struct Bench {
    app: AlloyApp,
    worker: Worker,
    /// What the app told its window to do.
    told: Vec<egui::ViewportCommand>,
}

impl Bench {
    fn draw(&mut self, ui: &mut egui::Ui) {
        self.app.draw(ui);
        let told = ui.ctx().viewport(|window| window.commands.clone());
        self.told.extend(told);
    }
}

/// A window, used as a person uses it: by what is written in it.
pub struct Window {
    pub harness: Harness<'static, Bench>,
}

impl Window {
    pub fn open(open: Opener, clock: Box<dyn Clock>) -> Self {
        let mut window = Self::before_reading(open, clock);
        window.wait();
        window
    }

    /// The window while the worker has not answered yet.
    pub fn before_reading(open: Opener, clock: Box<dyn Clock>) -> Self {
        Self::build(open, clock, egui::vec2(1400.0, 900.0), |builder| builder)
    }

    pub fn build(
        open: Opener,
        clock: Box<dyn Clock>,
        size: egui::Vec2,
        configure: impl FnOnce(HarnessBuilder<Bench>) -> HarnessBuilder<Bench>,
    ) -> Self {
        let (app, worker) = AlloyApp::new(open, clock);
        let builder = Harness::builder().with_size(size).with_context_setup(AlloyApp::dress);
        let mut harness = configure(builder).build_ui_state(
            |ui, bench: &mut Bench| bench.draw(ui),
            Bench {
                app,
                worker,
                told: vec![],
            },
        );
        harness.run_steps(2);
        Self { harness }
    }

    /// Draw until the window comes to rest. `Harness::run` does the same, and looks on
    /// disk for its settings.
    #[track_caller]
    pub fn settle(&mut self) {
        assert!(self.harness.run_ok().is_some(), "the window does not come to rest");
    }

    /// Let the worker answer. The window shows that it is waiting until then, so
    /// it is stepped and not run until it comes to rest.
    pub fn wait(&mut self) {
        self.harness.run_steps(2);
        self.harness.state_mut().worker.catch_up();
        self.settle();
    }

    /// Ask the window to close, as its close button does. Returns true when it
    /// closes and false when it stays open.
    pub fn close(&mut self) -> bool {
        let root = |harness: &mut Harness<'static, Bench>, events: Vec<egui::ViewportEvent>| {
            harness.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events =
                events;
        };
        self.harness.state_mut().told.clear();
        root(&mut self.harness, vec![egui::ViewportEvent::Close]);
        self.harness.step();
        root(&mut self.harness, vec![]);
        let stays = self.told_to(&egui::ViewportCommand::CancelClose);
        self.harness.run_steps(6);
        !stays
    }

    /// True when the app told its window to do this since it was last asked to
    /// close.
    pub fn told_to(&self, command: &egui::ViewportCommand) -> bool {
        self.harness.state().told.contains(command)
    }

    /// True when something on screen has exactly this text.
    pub fn shows(&self, label: &str) -> bool {
        self.count(label) > 0
    }

    pub fn count(&self, label: &str) -> usize {
        self.harness.query_all_by_label(label).count()
    }

    #[track_caller]
    pub fn expect(&self, label: &str) {
        assert!(
            self.shows(label),
            "the window should show '{label}', and shows {:#?}",
            self.texts()
        );
    }

    #[track_caller]
    pub fn expect_part(&self, part: &str) {
        assert!(
            self.texts().iter().any(|text| text.contains(part)),
            "the window should show '{part}', and shows {:#?}",
            self.texts()
        );
    }

    /// Click the last thing with this text, which is the one drawn on top.
    #[track_caller]
    pub fn click(&mut self, label: &str) {
        self.expect(label);
        self.click_last(label, |harness, label| harness.query_all_by_label(label).last().unwrap());
    }

    /// Click the first thing with this text from the top of the window.
    #[track_caller]
    pub fn click_first(&mut self, label: &str) {
        self.expect(label);
        self.click_last(label, |harness, label| harness.query_all_by_label(label).next().unwrap());
    }

    /// Click a button, where other things have the same text.
    #[track_caller]
    pub fn press(&mut self, label: &str) {
        self.click_last(label, |harness, label| {
            harness.query_all_by_role_and_label(Role::Button, label).last().unwrap()
        });
    }

    /// Click the last button whose text starts like this, such as a row of a
    /// list.
    #[track_caller]
    pub fn choose(&mut self, start: &str) {
        self.click_last(start, |harness, start| {
            harness
                .query_all_by_role(Role::Button)
                .rfind(|node| {
                    node.accesskit_node().label().is_some_and(|label| label.starts_with(start))
                })
                .unwrap_or_else(|| panic!("no button starts with '{start}'"))
        });
    }

    /// Bring something into view, then click it. A click on something that is
    /// scrolled out of view does nothing, as for a person.
    fn click_last(
        &mut self,
        text: &str,
        find: impl for<'a> Fn(&'a Harness<'static, Bench>, &'a str) -> egui_kittest::Node<'a>,
    ) {
        find(&self.harness, text).scroll_to_me();
        self.settle();
        find(&self.harness, text).click();
        // Saving and reading leave the window waiting, so it is not run until it
        // comes to rest.
        self.harness.run_steps(6);
    }

    /// Type into the box with this name, in place of what is there.
    #[track_caller]
    pub fn fill(&mut self, role: Role, label: &str, text: &str) {
        self.harness.get_by_role_and_label(role, label).focus();
        self.settle();
        self.harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.settle();
        self.harness.get_by_role_and_label(role, label).type_text(text);
        self.settle();
    }

    /// What a box holds.
    pub fn value(&self, role: Role, label: &str) -> String {
        self.harness
            .get_by_role_and_label(role, label)
            .accesskit_node()
            .value()
            .unwrap_or_default()
    }

    pub fn is_enabled(&self, button: &str) -> bool {
        !self
            .harness
            .get_by_role_and_label(Role::Button, button)
            .accesskit_node()
            .is_disabled()
    }

    /// Go to a page by its name in the rail.
    #[track_caller]
    pub fn go_to(&mut self, page: &str) {
        self.click_last(page, |harness, page| {
            harness
                .query_all_by_role(Role::Button)
                .find(|node| {
                    node.accesskit_node()
                        .label()
                        .is_some_and(|label| label.trim_start_matches("•  ") == page)
                })
                .unwrap_or_else(|| panic!("the rail has no '{page}'"))
        });
    }

    #[track_caller]
    pub fn open_intent(&mut self, title: &str) {
        self.go_to("Intents");
        self.choose(&format!("{title}, "));
    }

    #[track_caller]
    pub fn open_claim(&mut self, text: &str) {
        self.go_to("Knowledge");
        self.choose(&format!("{text}, "));
    }

    /// Save the unsaved changes, and let the worker do it.
    #[track_caller]
    pub fn save(&mut self, confirm: &str) {
        self.click("Review and save");
        self.click(confirm);
        self.wait();
    }

    /// Every piece of text the window shows.
    pub fn texts(&self) -> Vec<String> {
        self.harness
            .root()
            .children_recursive()
            .flat_map(|node| {
                let node = node.accesskit_node();
                [node.label(), node.value()]
            })
            .flatten()
            .collect()
    }
}
