//! The state of the window, what it asks the worker, and which page is shown.
//! Components return what the person asked for. This module decides what
//! happens.
//!
//! Pages read the domain model with the unsaved changes laid over it, and change
//! it through commands.
use crate::{
    atoms::Tone,
    foundations::{self, Palette, Theme},
    molecules, organisms,
    pages::{self, Act, ClaimFilter, Dialog, Editor, IntentFilter, count, dialogs},
    templates::{self, Page, Shell},
    worker::{NotRead, Opener, Plan, Reply, Request, Snapshot, Worker},
};
use alloy_graph::{
    DomainModel, Written,
    domain::{ClaimView, IntentView, commands::Command, describe::Sentence},
    ecosystems::Project,
    env::Clock,
    model::NamedNode,
};
use alloy_workbench::{Edit, Folders};
use eframe::egui;
use std::sync::mpsc::{self, Receiver, Sender};

/// Why "Read again" is not offered while changes wait.
const SAVE_FIRST: &str = "Save or discard your changes first.";

/// What was read, with the unsaved changes.
struct Open {
    snapshot: Snapshot,
    /// The unsaved changes, and the model with them made.
    edit: Edit,
    /// The unsaved changes as sentences.
    pending: Vec<Sentence>,
    /// The files that a save of them would write. `None` until the worker has
    /// said.
    plan: Option<Plan>,
}

impl Open {
    fn new(snapshot: Snapshot) -> Self {
        Self {
            edit: Edit::new(&snapshot.model),
            pending: vec![],
            plan: None,
            snapshot,
        }
    }

    fn model(&self) -> &DomainModel {
        &self.edit.model
    }
}

/// A list with a filter, and the page of what is chosen in it.
struct Browse<Filter, View> {
    filter: Filter,
    /// The rows that pass a filter, kept until the filter or the model changes.
    shown: Option<(Filter, Vec<usize>)>,
    chosen: Option<NamedNode>,
    view: Option<View>,
}

impl<Filter: Default, View> Default for Browse<Filter, View> {
    fn default() -> Self {
        Self {
            filter: Filter::default(),
            shown: None,
            chosen: None,
            view: None,
        }
    }
}

impl<Filter: Clone + PartialEq, View> Browse<Filter, View> {
    fn rows(&mut self, select: impl FnOnce(&Filter) -> Vec<usize>) -> &[usize] {
        if self.shown.as_ref().is_none_or(|(filter, _)| *filter != self.filter) {
            self.shown = Some((self.filter.clone(), select(&self.filter)));
        }
        self.shown.as_ref().map_or(&[], |(_, rows)| rows)
    }
}

/// Something that did not work.
struct Problem {
    title: &'static str,
    message: String,
}

/// How far closing the window has come.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Closing {
    No,
    /// The person is asked what to do with what would be lost.
    Asking,
    /// The window closes when the changes are saved.
    WhenSaved,
    /// Nothing is in the way.
    Now,
    /// The window was told to close.
    Told,
}

/// Where a save went, as a sentence for each repository.
fn saved(files: &Written) -> String {
    let homes = pages::pending::by_home(files, usize::MAX);
    format!("Saved. {}", homes.join(" "))
}

/// The window's state.
pub struct AlloyApp {
    requests: Sender<Request>,
    replies: Receiver<Reply>,
    /// Requests sent and not answered yet.
    outstanding: usize,
    clock: Box<dyn Clock>,
    /// True while changes are being written.
    saving: bool,
    closing: Closing,
    /// Goes up with every change, so that an answer about earlier changes is
    /// known to be one.
    number: u64,
    /// `None` until the first reading worked.
    open: Option<Open>,
    /// Where what is on screen was read from and is saved to. While nothing is
    /// on screen, where the last reading looked. `None` until the first answer.
    folders: Option<Folders>,
    status: String,
    problem: Option<Problem>,
    page: Page,
    theme: Theme,
    /// The theme that was last applied to the window.
    applied_theme: Option<Theme>,
    intents: Browse<IntentFilter, IntentView>,
    claims: Browse<ClaimFilter, ClaimView>,
    editing: Editor,
    dialog: Option<Dialog>,
    /// Why what the open dialog asked for was refused.
    refusal: Option<String>,
}

impl AlloyApp {
    /// The window's state, and the worker that answers it. The app asks the
    /// worker to read everything at once. `clock` says when a decision was made.
    pub fn new(open: Opener, clock: Box<dyn Clock>) -> (Self, Worker) {
        let (requests, asked) = mpsc::channel();
        let (answers, replies) = mpsc::channel();
        let mut app = Self {
            requests,
            replies,
            outstanding: 0,
            clock,
            saving: false,
            closing: Closing::No,
            number: 0,
            open: None,
            folders: None,
            status: String::new(),
            problem: None,
            page: Page::default(),
            theme: Theme::default(),
            applied_theme: None,
            intents: Browse::default(),
            claims: Browse::default(),
            editing: None,
            dialog: None,
            refusal: None,
        };
        app.send(Request::Read);
        (app, Worker::new(open, asked, answers))
    }

    /// Give a window the app's typefaces and colours.
    pub fn dress(window: &egui::Context) {
        foundations::install_fonts(window);
        Theme::default().apply(window);
    }

    fn busy(&self) -> bool {
        self.outstanding > 0
    }

    fn send(&mut self, request: Request) {
        match self.requests.send(request) {
            Ok(()) => self.outstanding += 1,
            Err(_) => self.worker_stopped(),
        }
    }

    fn worker_stopped(&mut self) {
        self.saving = false;
        self.problem = Some(Problem {
            title: "Alloy has to be started again",
            message: "The part of it that reads and saves has stopped.".into(),
        });
    }

    fn has_changes(&self) -> bool {
        self.open.as_ref().is_some_and(|open| !open.edit.draft.is_empty())
    }

    /// True when something was typed that is not part of the changes yet.
    fn is_typing(&self) -> bool {
        self.editing.is_some() || self.dialog.as_ref().is_some_and(Dialog::holds_input)
    }

    /// Ask the worker which files a save would write. What it said before stays
    /// on screen until it answers.
    fn plan(&mut self) {
        let Some(open) = self.open.as_ref().filter(|open| !open.edit.draft.is_empty()) else {
            return;
        };
        let request = Request::Plan {
            number: self.number,
            changes: open.edit.draft.clone(),
        };
        // This is no reason to wait: the changes can go on meanwhile.
        if self.requests.send(request).is_err() {
            self.worker_stopped();
        }
    }

    /// Write the unsaved changes.
    fn save(&mut self) {
        self.dialog = None;
        self.refusal = None;
        self.problem = None;
        if let Some(open) = &self.open {
            let draft = open.edit.draft.clone();
            self.saving = true;
            self.send(Request::Save(draft));
        }
    }

    /// True when the window can close now. Otherwise the person is asked first,
    /// or it closes when a save that goes on is done.
    fn may_close(&mut self) -> bool {
        if matches!(self.closing, Closing::Now | Closing::Told) {
            return true;
        }
        if self.saving {
            self.closing = Closing::WhenSaved;
            return false;
        }
        if !self.has_changes() && !self.is_typing() {
            return true;
        }
        self.closing = Closing::Asking;
        self.plan();
        false
    }

    /// Bring what is shown up to date with the model.
    fn refresh(&mut self) {
        let Some(open) = &mut self.open else {
            return;
        };
        open.pending = open.edit.model.describe_draft(&open.edit.draft);
        let model = open.model();
        self.intents.shown = None;
        self.claims.shown = None;
        self.intents.view = self.intents.chosen.as_ref().and_then(|iri| model.intent(iri));
        self.claims.view = self.claims.chosen.as_ref().and_then(|iri| model.claim(iri));
    }

    fn show(&mut self, snapshot: Box<Snapshot>) {
        self.folders = Some(snapshot.folders.clone());
        self.open = Some(Open::new(*snapshot));
        self.editing = None;
        self.problem = None;
        self.refresh();
    }

    fn open_intent(&mut self, iri: NamedNode) {
        self.page = Page::Intents;
        self.editing = None;
        self.intents.chosen = Some(iri);
        self.refresh();
    }

    fn open_claim(&mut self, iri: NamedNode) {
        self.page = Page::Knowledge;
        self.editing = None;
        self.claims.chosen = Some(iri);
        self.refresh();
    }

    /// Add a command to the unsaved changes. A refusal is shown in the open
    /// dialog when there is one, and at the foot of the window otherwise.
    /// Nothing changes on a refusal.
    fn run(&mut self, command: &Command) {
        let Some(open) = &mut self.open else {
            return;
        };
        let created = match open.edit.make(command).map_err(anyhow::Error::from) {
            Ok(created) => created,
            Err(refusal) if self.dialog.is_some() => {
                self.refusal = Some(format!("{refusal:#}"));
                return;
            }
            Err(refusal) => {
                self.problem = Some(Problem {
                    title: "That cannot be done",
                    message: format!("{refusal:#}"),
                });
                return;
            }
        };
        self.editing = None;
        self.dialog = None;
        self.refusal = None;
        self.problem = None;
        self.number += 1;
        open.plan = None;
        self.refresh();
        self.plan();
        match (command, created) {
            (Command::CreateIntent(_), Some(intent)) => self.open_intent(intent),
            // A broader threat that is made for a case shows on the page of the
            // case, and so do shared words on the page of the intent.
            (Command::CreateClaim(new), Some(claim)) if new.cases.is_empty() => {
                self.open_claim(claim);
            }
            (Command::ShareClaim { .. }, Some(claim)) if self.page == Page::Knowledge => {
                self.open_claim(claim);
            }
            _ => {}
        }
    }

    /// Who is deciding. Only a codebase is decided about, so one is open.
    fn author(&self) -> String {
        self.open
            .as_ref()
            .and_then(|open| open.snapshot.author.clone())
            .unwrap_or_default()
    }

    fn handle(&mut self, act: Act) {
        match act {
            Act::OpenIntent(iri) => self.open_intent(iri),
            Act::OpenClaim(iri) => self.open_claim(iri),
            Act::ShowIntents(filter) => {
                self.intents.filter = filter;
                self.page = Page::Intents;
            }
            Act::ShowClaims(filter) => {
                self.claims.filter = filter;
                self.page = Page::Knowledge;
            }
            Act::ShowCodebase => self.page = Page::Codebase,
            Act::Run(command) => self.run(&command),
            Act::Decide {
                intent,
                stance,
                reason,
            } => self.run(&Command::TakeStance {
                intent,
                stance,
                reason,
                by: self.author(),
                at: self.clock.now(),
            }),
            Act::Found {
                intent,
                outcome,
                note,
                measures,
                findings,
            } => self.run(&Command::RecordObservation {
                intent,
                outcome,
                note: Some(note).filter(|note| !note.trim().is_empty()),
                measures,
                findings,
                by: self.author(),
                at: self.clock.now(),
            }),
            Act::Ask(dialog) => {
                self.refusal = None;
                if matches!(dialog, Dialog::Save) {
                    // Files may have changed since the last answer.
                    self.plan();
                }
                self.dialog = Some(dialog);
            }
            Act::CloseDialog => {
                self.dialog = None;
                self.refusal = None;
            }
            Act::BeginEdit(edit) => self.editing = Some(edit),
            Act::CancelEdit => self.editing = None,
            Act::Discard => {
                if let Some(open) = &mut self.open {
                    open.edit = Edit::new(&open.snapshot.model);
                    open.plan = None;
                }
                self.number += 1;
                self.editing = None;
                self.problem = None;
                self.refresh();
            }
            Act::Save => self.save(),
            Act::KeepOpen => self.closing = Closing::No,
            Act::CloseWithoutSaving => self.closing = Closing::Now,
            Act::SaveAndClose => {
                self.editing = None;
                self.save();
                self.closing = Closing::WhenSaved;
            }
            Act::ReadAgain => {
                self.status = "Reading again.".into();
                self.send(Request::Read);
            }
        }
    }

    fn summary(snapshot: &Snapshot) -> String {
        let overview = snapshot.model.overview();
        let mut parts = vec![
            count(overview.intents, "intent", "intents"),
            count(overview.claims, "claim", "claims"),
        ];
        if !snapshot.notices.is_empty() {
            parts.push(format!(
                "{} left out",
                count(snapshot.notices.len(), "part of the catalogue", "parts of the catalogue")
            ));
        }
        parts.join(", ")
    }

    fn receive(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            if let Reply::Planned { number, plan } = reply {
                if let Some(open) = self.open.as_mut().filter(|_| number == self.number) {
                    open.plan = Some(plan);
                }
                continue;
            }
            self.outstanding = self.outstanding.saturating_sub(1);
            match &reply {
                Reply::Saved { .. } if self.closing == Closing::WhenSaved => {
                    self.closing = Closing::Now;
                }
                Reply::NotSaved(_) if self.closing == Closing::WhenSaved => {
                    self.closing = Closing::No;
                }
                _ => {}
            }
            self.saving &= !matches!(reply, Reply::Saved { .. } | Reply::NotSaved(_));
            match reply {
                Reply::Planned { .. } => {}
                Reply::Read(snapshot) => {
                    self.status = Self::summary(&snapshot);
                    self.show(snapshot);
                }
                Reply::NotRead(NotRead {
                    mut message,
                    folders,
                }) => {
                    // What was read before can still be looked at.
                    self.status = self.open.as_ref().map_or_else(String::new, |open| {
                        format!("{}, as read earlier", Self::summary(&open.snapshot))
                    });
                    if self.open.is_none() {
                        self.folders = Some(folders);
                    } else if self.folders.as_ref() != Some(&folders) {
                        // Such as a link to the catalogue that now leads elsewhere.
                        let tried = organisms::folder_names(&folders).join(". ");
                        message = format!("{message}. This was tried: {tried}.");
                    }
                    self.problem = Some(Problem {
                        title: "Nothing could be read",
                        message,
                    });
                }
                Reply::Saved {
                    files,
                    read: Ok(snapshot),
                } => {
                    self.status = format!("{} {}", saved(&files), Self::summary(&snapshot));
                    self.show(snapshot);
                }
                Reply::Saved {
                    files,
                    read: Err(NotRead { message, folders }),
                } => {
                    // What is on screen no longer matches the records.
                    self.open = None;
                    self.folders = Some(folders);
                    self.status = saved(&files);
                    self.problem = Some(Problem {
                        title: "Your changes were saved, and then nothing could be read",
                        message,
                    });
                }
                Reply::NotSaved(message) => {
                    self.problem = Some(Problem {
                        title: "Your changes were not saved",
                        message,
                    });
                }
            }
        }
    }

    /// What the status line says on hover: the records that were left out.
    fn left_out(&self) -> String {
        match &self.open {
            Some(open) if !open.snapshot.notices.is_empty() => open.snapshot.notices.join("\n"),
            Some(_) => "Everything in the catalogue was read.".into(),
            None => String::new(),
        }
    }

    fn status_bar(&self, ui: &mut egui::Ui, p: Palette) {
        ui.horizontal_wrapped(|ui| {
            ui.set_min_height(22.0);
            ui.allocate_ui(egui::vec2(20.0, 20.0), |ui| {
                if self.busy() {
                    ui.spinner();
                }
            });
            ui.label(&self.status).on_hover_text(self.left_out());
            if self.open.as_ref().is_some_and(|open| open.snapshot.uncommitted) {
                ui.separator();
                ui.label(
                    "The catalogue has changes that are not committed. They are shown here too.",
                );
            }
        });
        if let Some(problem) = self.problem.as_ref().filter(|_| self.open.is_some()) {
            molecules::notice(ui, problem.title, &problem.message, Tone::Error, p);
        }
        if let Some(folders) = &self.folders {
            organisms::folders(ui, folders);
        }
    }

    /// What is shown before anything could be read.
    fn nothing_open(&self, ui: &mut egui::Ui, p: Palette) {
        match &self.problem {
            Some(problem) => {
                molecules::notice(ui, problem.title, &problem.message, Tone::Error, p);
            }
            None => molecules::heading(
                ui,
                "Reading the catalogue",
                "The intents, and what this codebase decided about them.",
                p,
            ),
        }
    }

    /// The unsaved changes and the page. Nothing can be changed while the worker
    /// saves or reads, because what it answers takes the place of what is shown.
    fn page(&mut self, ui: &mut egui::Ui, page: Page, p: Palette) -> Option<Act> {
        if self.busy() {
            ui.disable();
        }
        let Some(open) = &self.open else {
            egui::CentralPanel::default()
                .frame(page_frame(p))
                .show(ui, |ui| self.nothing_open(ui, p));
            return None;
        };
        let mut act = None;
        if !open.edit.draft.is_empty() {
            egui::Panel::bottom("unsaved-changes")
                .frame(
                    egui::Frame::new()
                        .fill(p.warning_bg)
                        .inner_margin(egui::Margin::symmetric(foundations::INSET, 12)),
                )
                .show(ui, |ui| {
                    act = pages::pending::bar(ui, &open.pending, open.plan.as_ref(), p);
                });
        }
        let model = open.model();
        let editor = &mut self.editing;
        let found = match page {
            Page::Overview => {
                egui::CentralPanel::default()
                    .frame(page_frame(p))
                    .show(ui, |ui| {
                        pages::column(ui, "overview", |ui| pages::overview::page(ui, model, p))
                    })
                    .inner
            }
            Page::Codebase => {
                egui::CentralPanel::default()
                    .frame(page_frame(p))
                    .show(ui, |ui| {
                        pages::column(ui, "codebase", |ui| {
                            model
                                .codebase()
                                .and_then(|codebase| pages::codebase::page(ui, codebase, p))
                        })
                    })
                    .inner
            }
            Page::Intents => {
                let projects = open.snapshot.projects.as_deref().map_err(String::as_str);
                intents(ui, model, projects, &mut self.intents, editor, p)
            }
            Page::Knowledge => knowledge(ui, model, &mut self.claims, editor, p),
        };
        act.or(found)
    }

    fn dialog(&mut self, window: &egui::Context, p: Palette) -> Option<Act> {
        let typing = self.is_typing();
        let open = self.open.as_ref()?;
        let context = dialogs::Context {
            model: open.model(),
            pending: &open.pending,
            plan: open.plan.as_ref(),
            error: self.refusal.as_deref(),
            p,
        };
        let act = self.dialog.as_mut().and_then(|dialog| dialogs::show(window, dialog, &context));
        if self.closing == Closing::Asking {
            return dialogs::closing(window, &context, typing);
        }
        act
    }

    /// One frame: take what the worker answered, then draw the window.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.receive();
        let window = ui.ctx().clone();
        let quit =
            window.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Q));
        if quit {
            window.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if window.input(|input| input.viewport().close_requested()) && !self.may_close() {
            window.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let theme = self.theme.resolve(&window);
        if Some(theme) != self.applied_theme {
            self.theme.apply(&window);
            self.applied_theme = Some(theme);
        }
        let p = self.theme.palette_for(&window);
        egui::Panel::bottom("status")
            .frame(egui::Frame::new().fill(p.paper).inner_margin(8))
            .show(ui, |ui| self.status_bar(ui, p));

        let codebase = self
            .open
            .as_ref()
            .and_then(|open| open.model().codebase())
            .map(|c| c.title.clone());
        // The page of the codebase exists only while one is open.
        if codebase.is_none() && self.page == Page::Codebase {
            self.page = Page::Overview;
        }
        let shell = Shell {
            page: self.page,
            theme: self.theme,
            enabled: self.open.is_some(),
            codebase: codebase.as_deref(),
            can_read_again: !self.busy(),
            why_not: (self.has_changes() || self.editing.is_some()).then_some(SAVE_FIRST),
        };
        let (asked, mut act) = templates::shell(ui, &shell, p, |ui, page| self.page(ui, page, p));
        if asked.read_again {
            act = Some(Act::ReadAgain);
        }
        if let Some(page) = asked.page {
            self.page = page;
        }
        if asked.theme != self.theme {
            self.theme = asked.theme;
            // Apply the theme before the next frame is drawn.
            window.request_repaint();
        }
        let answered = self.dialog(&window, p);
        if let Some(act) = act.or(answered) {
            self.handle(act);
            window.request_repaint();
        }
        if self.closing == Closing::Now {
            self.closing = Closing::Told;
            window.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for AlloyApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

fn page_frame(p: Palette) -> egui::Frame {
    egui::Frame::new().fill(p.canvas).inner_margin(foundations::INSET)
}

fn list_panel(id: &'static str, p: Palette) -> egui::Panel {
    egui::Panel::left(id)
        .default_size(foundations::LIST_WIDTH)
        .min_size(foundations::LIST_MIN_WIDTH)
        .frame(egui::Frame::new().fill(p.paper).inner_margin(16))
}

fn intents(
    ui: &mut egui::Ui,
    model: &DomainModel,
    projects: Result<&[Project], &str>,
    browse: &mut Browse<IntentFilter, IntentView>,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let shown = browse.rows(|filter| filter.apply(model.intent_rows())).to_vec();
    let chosen = list_panel("intent-list", p)
        .show(ui, |ui| {
            pages::intents::list(ui, model, &shown, &mut browse.filter, browse.chosen.as_ref(), p)
        })
        .inner;
    let asked = egui::CentralPanel::default()
        .frame(page_frame(p))
        .show(ui, |ui| {
            pages::column(ui, "intent-page", |ui| match &browse.view {
                Some(view) => pages::intents::page(ui, model, projects, view, editor, p),
                None => {
                    molecules::heading(
                        ui,
                        "Choose an intent",
                        "Pick one from the list to read what we do, why, what it costs and how we know it is held.",
                        p,
                    );
                    None
                }
            })
        })
        .inner;
    chosen.or(asked)
}

fn knowledge(
    ui: &mut egui::Ui,
    model: &DomainModel,
    browse: &mut Browse<ClaimFilter, ClaimView>,
    editor: &mut Editor,
    p: Palette,
) -> Option<Act> {
    let shown = browse.rows(|filter| filter.apply(model.claim_rows())).to_vec();
    let chosen = list_panel("claim-list", p)
        .show(ui, |ui| {
            pages::knowledge::list(ui, model, &shown, &mut browse.filter, browse.chosen.as_ref(), p)
        })
        .inner;
    let asked = egui::CentralPanel::default()
        .frame(page_frame(p))
        .show(ui, |ui| {
            pages::column(ui, "claim-page", |ui| match &browse.view {
                Some(view) => pages::knowledge::page(ui, model, view, editor, p),
                None => {
                    molecules::heading(
                        ui,
                        "Choose a claim",
                        "Pick one from the list to read what it says, what backs it and which intents depend on it.",
                        p,
                    );
                    None
                }
            })
        })
        .inner;
    chosen.or(asked)
}
