//! A catalogue and a codebase on disk, and the app's window on them. The worker
//! answers in the test's own thread, so every step is the same in every run.
#![allow(dead_code)]
use alloy_desktop::{AlloyApp, Opener, Worker, opener};
use alloy_graph::env::Clock;
use alloy_workbench::Places;
use chrono::{DateTime, TimeZone, Utc};
use eframe::egui::{self, accesskit::Role};
use egui_kittest::{
    Harness, HarnessBuilder,
    kittest::{NodeT, Queryable},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

pub const AUTHOR: &str = "Test Author";
pub const BROAD_THREAT: &str = "People cannot change the system safely.";

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 1, 9, 30, 0).unwrap()
    }
}

/// The fixtures that the graph library is tested with.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/alloy-graph/tests/fixtures")
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Run git in a folder, without the settings of whoever runs the tests.
pub fn git(folder: &Path, arguments: &[&str]) {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for variable in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(variable);
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {output:?}");
}

/// Make a folder a git repository whose commits have a name of their own.
pub fn repository(folder: &Path) {
    git(folder, &["init", "--quiet", "--initial-branch=main"]);
    git(folder, &["config", "user.name", AUTHOR]);
    git(folder, &["config", "user.email", "test@example.com"]);
}

pub fn commit(folder: &Path) {
    git(folder, &["add", "--all"]);
    git(folder, &["commit", "--quiet", "--message", "Change"]);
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

/// A copy of the fixture catalogue and of the fixture codebase.
pub struct World {
    folder: TempDir,
}

impl World {
    pub fn new() -> Self {
        let world = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        copy(&fixtures().join("atlas"), &world.catalogue());
        copy(&fixtures().join("repo"), &world.codebase());
        repository(&world.codebase());
        world
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn catalogue(&self) -> PathBuf {
        self.folder.path().join("catalogue")
    }

    pub fn codebase(&self) -> PathBuf {
        self.folder.path().join("sample")
    }

    /// Put an intent in the catalogue, as a person does with an editor.
    pub fn teach(&self, key: &str, text: &str) {
        let file = self.intent_file(key);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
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
            let file = self.claim_file(key);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
    }

    /// The path of a claim that stands on its own.
    pub fn claim_file(&self, key: &str) -> PathBuf {
        self.catalogue().join("claims").join(format!("{key}.toml"))
    }

    pub fn claim(&self, key: &str) -> String {
        fs::read_to_string(self.claim_file(key)).unwrap()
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
        fs::write(self.record_file("threats.ttl"), text).unwrap();
    }

    /// The path of a record file of the codebase.
    pub fn record_file(&self, name: &str) -> PathBuf {
        self.codebase().join(".intent").join(name)
    }

    pub fn record(&self, name: &str) -> String {
        fs::read_to_string(self.record_file(name)).unwrap()
    }

    /// Every record file with its text.
    pub fn records(&self) -> Vec<(PathBuf, String)> {
        let mut files: Vec<_> = fs::read_dir(self.codebase().join(".intent"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| (path.clone(), fs::read_to_string(path).unwrap()))
            .collect();
        files.sort();
        files
    }

    pub fn places(&self) -> Places {
        Places {
            repo: Some(self.codebase()),
            catalogue: Some(self.catalogue()),
        }
    }

    /// Move both to folders whose paths do not fit on a line, and change the
    /// catalogue after its last commit.
    pub fn move_to_long_paths(&self) -> Places {
        repository(&self.catalogue());
        commit(&self.catalogue());
        self.teach("craftsperson/rust/sparse", "title = \"A record with one field\"\n# Changed.\n");
        let parent = self.path().join("departments/engineering/shared-services/guidance");
        fs::create_dir_all(&parent).unwrap();
        let (catalogue, codebase) =
            (parent.join("engineering-intents"), parent.join("shipment-rates"));
        fs::rename(self.catalogue(), &catalogue).unwrap();
        fs::rename(self.codebase(), &codebase).unwrap();
        Places {
            repo: Some(codebase),
            catalogue: Some(catalogue),
        }
    }

    /// The path of a record of the catalogue.
    pub fn intent_file(&self, key: &str) -> PathBuf {
        self.catalogue().join("intents").join(format!("{key}.toml"))
    }

    /// The text of a record of the catalogue.
    pub fn intent(&self, key: &str) -> String {
        fs::read_to_string(self.intent_file(key)).unwrap()
    }

    /// The window on the catalogue and the codebase.
    pub fn window(&self) -> Window {
        Window::open(opener(self.places(), false))
    }

    /// The window on the catalogue alone.
    pub fn window_on_the_catalogue(&self) -> Window {
        Window::open(opener(self.places(), true))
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
    pub fn open(open: Opener) -> Self {
        let mut window = Self::before_reading(open);
        window.wait();
        window
    }

    /// The window while the worker has not answered yet.
    pub fn before_reading(open: Opener) -> Self {
        Self::build(open, egui::vec2(1400.0, 900.0), |builder| builder)
    }

    pub fn build(
        open: Opener,
        size: egui::Vec2,
        configure: impl FnOnce(HarnessBuilder<Bench>) -> HarnessBuilder<Bench>,
    ) -> Self {
        let (app, worker) = AlloyApp::new(open, Box::new(FixedClock));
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

    /// Let the worker answer. The window shows that it is waiting until then, so
    /// it is stepped and not run until it comes to rest.
    pub fn wait(&mut self) {
        self.harness.run_steps(2);
        self.harness.state_mut().worker.catch_up();
        self.harness.run();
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
        self.harness.run();
        find(&self.harness, text).click();
        // Saving and reading leave the window waiting, so it is not run until it
        // comes to rest.
        self.harness.run_steps(6);
    }

    /// Type into the box with this name, in place of what is there.
    #[track_caller]
    pub fn fill(&mut self, role: Role, label: &str, text: &str) {
        self.harness.get_by_role_and_label(role, label).focus();
        self.harness.run();
        self.harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.harness.run();
        self.harness.get_by_role_and_label(role, label).type_text(text);
        self.harness.run();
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
