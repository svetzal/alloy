//! What takes time: reading the catalogue and the codebase, and saving. The
//! worker owns what was opened. The app sends requests and receives replies.
use alloy_graph::{DomainModel, Draft};
use alloy_workbench::{Session, author};
use anyhow::{Error, Result, anyhow};
use std::sync::mpsc::{Receiver, Sender};

/// Reads the catalogue, with a codebase when there is one.
pub type Opener = Box<dyn FnMut() -> Result<Session> + Send>;

pub(crate) enum Request {
    /// Read the catalogue and the codebase as they are on disk now.
    Read,
    /// Write changes to the codebase's records.
    Save(Draft),
}

/// What the app shows of one reading.
pub(crate) struct Snapshot {
    pub(crate) model: DomainModel,
    /// Who decides about the codebase. `None` when none is open.
    pub(crate) author: Option<String>,
    /// True when the catalogue has changes that are not committed.
    pub(crate) uncommitted: bool,
    /// What could not be read, each in a sentence.
    pub(crate) notices: Vec<String>,
}

pub(crate) enum Reply {
    Read(Box<Snapshot>),
    NotRead(String),
    /// The changes are in these files, and everything was read again after.
    Saved {
        files: Vec<String>,
        read: Result<Box<Snapshot>, String>,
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
    pub fn run(mut self, wake: impl Fn()) {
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
                Err(error) => Reply::NotRead(sentence(&error)),
            },
            Request::Save(draft) => match self.save(&draft) {
                Ok(files) => Reply::Saved {
                    files,
                    read: self.read().map_err(|error| sentence(&error)),
                },
                Err(error) => Reply::NotSaved(sentence(&error)),
            },
        }
    }

    /// Read everything again. What was open stays open when that fails.
    fn read(&mut self) -> Result<Box<Snapshot>> {
        let session = (self.open)()?;
        let snapshot = Snapshot {
            model: session.model.clone(),
            author: match session.model.codebase() {
                Some(_) => Some(author(session.root()?)?),
                None => None,
            },
            uncommitted: session.catalogue.has_uncommitted_changes(),
            notices: session.notices(),
        };
        self.session = Some(session);
        Ok(Box::new(snapshot))
    }

    fn save(&mut self, draft: &Draft) -> Result<Vec<String>> {
        self.session
            .as_mut()
            .ok_or_else(|| anyhow!("nothing is open, so there is nowhere to save this"))?
            .save(draft, true)
    }
}

/// An error as a sentence of its own. The libraries start theirs with a small
/// letter, for the command lines to put after "error:".
fn sentence(error: &Error) -> String {
    let text = format!("{error:#}");
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + letters.as_str()
    })
}
