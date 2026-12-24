//! What takes time: reading the catalogue and the codebase, and saving. The
//! worker owns what was opened. The app sends requests and receives replies.
use alloy_graph::{DomainModel, Draft, Written, ecosystems::Project};
use alloy_workbench::{Folders, Reading, Session};
use anyhow::{Error, Result, anyhow};
use std::sync::mpsc::{Receiver, Sender};

/// Reads the catalogue, with a codebase when there is one.
pub type Opener = Box<dyn FnMut() -> Reading + Send>;

pub(crate) enum Request {
    /// Read the catalogue and the codebase as they are on disk now.
    Read,
    /// Say which files a save of these changes would write, and write nothing.
    Plan {
        /// The number of the changes, which the answer has too.
        number: u64,
        changes: Draft,
    },
    /// Write changes to the files of the catalogue and the codebase.
    Save(Draft),
}

/// What the app shows of one reading.
pub(crate) struct Snapshot {
    pub(crate) model: DomainModel,
    /// The folders it was read from.
    pub(crate) folders: Folders,
    /// The projects of the codebase, or why they are not known.
    pub(crate) projects: Result<Vec<Project>, String>,
    /// Who decides about the codebase. `None` when none is open.
    pub(crate) author: Option<String>,
    /// True when the catalogue has changes that are not committed.
    pub(crate) uncommitted: bool,
    /// What could not be read, each in a sentence.
    pub(crate) notices: Vec<String>,
}

/// A reading that failed.
pub(crate) struct NotRead {
    pub(crate) message: String,
    /// Where it looked.
    pub(crate) folders: Folders,
}

/// The files that a save would write, or why it would be refused.
pub(crate) type Plan = Result<Written, String>;

pub(crate) enum Reply {
    Read(Box<Snapshot>),
    NotRead(NotRead),
    Planned {
        number: u64,
        plan: Plan,
    },
    /// The changes are in these files, and everything was read again after.
    Saved {
        files: Written,
        read: Result<Box<Snapshot>, NotRead>,
    },
    NotSaved(String),
}

/// Answers what the window asks for.
pub struct Worker {
    open: Opener,
    session: Option<Session>,
    requests: Receiver<Request>,
    replies: Sender<Reply>,
}

impl Worker {
    pub(crate) fn new(open: Opener, requests: Receiver<Request>, replies: Sender<Reply>) -> Self {
        Self {
            open,
            session: None,
            requests,
            replies,
        }
    }

    /// Answer until the window goes away. `wake` is called after each answer, so
    /// that the window shows it.
    pub(crate) fn run(mut self, wake: impl Fn()) {
        while let Ok(request) = self.requests.recv() {
            let reply = self.carry_out(request);
            if self.replies.send(reply).is_err() {
                break;
            }
            wake();
        }
    }

    /// Answer what was asked so far, and return.
    pub fn catch_up(&mut self) {
        while let Ok(request) = self.requests.try_recv() {
            let reply = self.carry_out(request);
            if self.replies.send(reply).is_err() {
                break;
            }
        }
    }

    fn carry_out(&mut self, request: Request) -> Reply {
        match request {
            Request::Read => match self.read() {
                Ok(snapshot) => Reply::Read(snapshot),
                Err(failure) => Reply::NotRead(failure),
            },
            Request::Plan { number, changes } => Reply::Planned {
                number,
                plan: self.save(&changes, false).map_err(|error| sentence(&error)),
            },
            Request::Save(draft) => match self.save(&draft, true) {
                Ok(files) => Reply::Saved {
                    files,
                    read: self.read(),
                },
                Err(error) => Reply::NotSaved(sentence(&error)),
            },
        }
    }

    /// Read everything again. What was open stays open when that fails.
    fn read(&mut self) -> Result<Box<Snapshot>, NotRead> {
        let Reading { folders, session } = (self.open)();
        session
            .map_err(Error::from)
            .and_then(|session| self.keep(session, folders.clone()))
            .map_err(|error| NotRead {
                message: sentence(&error),
                folders,
            })
    }

    fn keep(&mut self, session: Session, folders: Folders) -> Result<Box<Snapshot>> {
        let snapshot = Snapshot {
            model: session.model.clone(),
            folders,
            projects: session.projects().map_err(|error| sentence(&error.into())),
            author: match session.model.codebase() {
                Some(_) => Some(session.author()?),
                None => None,
            },
            uncommitted: session.catalogue.has_uncommitted_changes(),
            notices: session.notices(),
        };
        self.session = Some(session);
        Ok(Box::new(snapshot))
    }

    fn save(&mut self, draft: &Draft, apply: bool) -> Result<Written> {
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| anyhow!("nothing is open, so there is nowhere to save this"))?;
        Ok(session.save(draft, apply)?)
    }
}

/// An error as a sentence of its own. The libraries start theirs with a small
/// letter, for the command lines to put after "error:". The name of a file stays
/// as it is.
fn sentence(error: &Error) -> String {
    let text = format!("{error:#}");
    let starts_with_a_word = text
        .split(' ')
        .next()
        .is_some_and(|first| first.chars().all(char::is_alphabetic));
    let mut letters = text.chars();
    match letters.next() {
        Some(first) if starts_with_a_word => {
            first.to_uppercase().collect::<String>() + letters.as_str()
        }
        _ => text,
    }
}
