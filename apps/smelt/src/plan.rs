//! What the files should hold, beside what they hold now. `smelt write` and
//! `smelt status` both start here, so they cannot disagree.
use crate::{
    cli::{DEFAULT_FILE, Target},
    files::{self, Details},
    section, words,
};
use alloy_graph::{domain::Guidance, files::FileGateway, repository::FOLDER};
use alloy_workbench::{Common, Session, computer::Computer, key, session::NO_RECORDS};
use anyhow::{Result, anyhow, bail};
use serde_json::{Map, Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// The version of the shape of the JSON reports. `book/src/reference/smelt.md` describes them.
const VERSION: u32 = 1;

/// How a file differs from what it should hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// It does not.
    UpToDate,
    /// It, or its section, is not there.
    Missing,
    /// It holds something else.
    OutOfDate,
    /// It, or its section, is there and there is nothing to say.
    NotNeeded,
}

impl State {
    /// The state in a sentence about the file.
    pub fn words(self) -> &'static str {
        match self {
            Self::UpToDate => "up to date",
            Self::Missing => "the guidance is missing",
            Self::OutOfDate => "out of date",
            Self::NotNeeded => "has guidance, and nothing decided here asks for any",
        }
    }

    fn json(self) -> &'static str {
        match self {
            Self::UpToDate => "up_to_date",
            Self::Missing => "missing",
            Self::OutOfDate => "out_of_date",
            Self::NotNeeded => "not_needed",
        }
    }
}

/// One file, as it is and as it should be.
#[derive(Debug)]
pub struct File {
    /// Its path from the root of the codebase.
    pub shown: String,
    path: PathBuf,
    /// The link that leads to it, when that goes with it.
    link: Option<PathBuf>,
    /// What it holds. `None` when there is no file.
    pub before: Option<String>,
    /// What it should hold. `None` when there should be no file.
    pub after: Option<String>,
    pub state: State,
}

impl File {
    fn write(&self, files: &dyn FileGateway) -> Result<()> {
        match &self.after {
            _ if self.before == self.after => Ok(()),
            Some(text) => files::write(files, &self.path, &self.shown, text),
            None => {
                // The link goes first. When the file cannot be removed after that,
                // nothing is left that leads nowhere.
                if let Some(link) = &self.link {
                    files::remove(files, link, &self.shown)?;
                }
                files::remove(
                    files,
                    &self.path,
                    self.also_removed().as_deref().unwrap_or(&self.shown),
                )
            }
        }
    }

    /// The path of the file that is removed with the link to it, when the one that
    /// is shown is a link and there should be no file.
    pub fn also_removed(&self) -> Option<String> {
        let folder = self.link.as_ref().filter(|_| self.is_removed())?.parent()?;
        let name = self.path.strip_prefix(folder).ok()?;
        Some(format!("{FOLDER}/{}", name.display()))
    }

    fn is_removed(&self) -> bool {
        self.before.is_some() && self.after.is_none()
    }
}

/// The guidance of a codebase, and its files.
pub struct Plan {
    title: String,
    guidance: Guidance,
    catalogue: Value,
    /// The file that agents read, then the details.
    pub files: [File; 2],
    /// For the person at the terminal.
    pub notices: Vec<String>,
    /// How to write it.
    pub command: String,
}

impl Plan {
    /// Work out what the files should hold.
    pub fn make(common: &Common, target: &Target, computer: &Arc<dyn Computer>) -> Result<Self> {
        let session = Session::open(common, computer)?;
        let codebase = session.codebase()?;
        // With no records there is no decision, whatever the code is written in.
        let projects = if codebase.declared {
            session.projects()?
        } else {
            vec![]
        };
        let guidance = session.model.guidance(&projects);
        let mut notices = session.notices();
        for intent in &guidance.unknown {
            notices.push(format!(
                "Left out {}. This codebase decided about it, and the catalogue does not have it. If another intent took its place, decide about that one.",
                key(intent)
            ));
        }
        let nothing_to_say = guidance.adopted.is_empty() && guidance.declined.is_empty();
        if nothing_to_say && !guidance.unknown.is_empty() {
            bail!(
                "the catalogue has none of the intents that this codebase decided about, such as {}. Name the catalogue that has them with --catalogue DIR",
                key(&guidance.unknown[0])
            );
        }
        if !codebase.declared {
            notices.push(format!("There is nothing to tell agents: {NO_RECORDS}"));
        } else if guidance.adopted.is_empty() {
            notices.push(
                "This codebase has adopted no intents. See what its code holds with `assay check`, and adopt an intent with: assay adopt INTENT --apply"
                    .into(),
            );
        }

        let details = format!("{FOLDER}/{}", files::DETAILS);
        let command = words::command(&target.file, DEFAULT_FILE);
        let (gateway, root) = (computer.files(), session.root()?);
        let files = [
            section_file(
                &*gateway,
                root,
                &target.file,
                words::section(&guidance, &details, &command).as_deref(),
            )?,
            details_file(&*gateway, root, details, words::details(&guidance, &command).as_deref())?,
        ];
        Ok(Self {
            title: codebase.title.clone(),
            catalogue: json!({
                "revision": session.model.context().atlas_revision,
                "working_files": session.catalogue.is_working_files(),
            }),
            guidance,
            files,
            notices,
            command,
        })
    }

    /// True when nothing has to be written.
    pub fn up_to_date(&self) -> bool {
        self.files.iter().all(|file| file.state == State::UpToDate)
    }

    /// Write the files that differ. The details are there before anything
    /// points at them, and are taken away after.
    pub fn write(&self, files: &dyn FileGateway) -> Result<()> {
        let [section, details] = &self.files;
        let order = if details.after.is_some() {
            [details, section]
        } else {
            [section, details]
        };
        order.into_iter().try_for_each(|file| file.write(files))
    }

    /// Whose guidance it is and how much there is, as the first line.
    pub fn heading(&self) -> String {
        let adopted = self.guidance.adopted.len();
        format!(
            "{}: {adopted} adopted {}, {} decided against\n",
            self.title,
            if adopted == 1 { "intent" } else { "intents" },
            self.guidance.declined.len(),
        )
    }

    /// A report of one command, with what every report has.
    pub fn json(&self, report: &str, fields: Value) -> Value {
        let intents = |guides: &[alloy_graph::domain::Guide]| -> Vec<Value> {
            guides
                .iter()
                .map(|guide| {
                    json!({
                        "key": key(&guide.intent),
                        "title": guide.title,
                        "category": guide.category,
                        "paths": guide.paths,
                        "stands_for": guide.stands_for,
                    })
                })
                .collect()
        };
        let mut all = Map::new();
        all.insert("report".into(), report.into());
        all.insert("version".into(), VERSION.into());
        all.insert("smelt".into(), env!("CARGO_PKG_VERSION").into());
        all.insert("codebase".into(), json!({"name": self.title}));
        all.insert("catalogue".into(), self.catalogue.clone());
        all.insert("adopted".into(), intents(&self.guidance.adopted).into());
        all.insert("declined".into(), intents(&self.guidance.declined).into());
        all.insert(
            "not_in_catalogue".into(),
            self.guidance.unknown.iter().map(key).collect::<Vec<_>>().into(),
        );
        all.insert(
            "files".into(),
            self.files
                .iter()
                .map(|file| json!({"path": file.shown, "state": file.state.json()}))
                .collect(),
        );
        if let Value::Object(fields) = fields {
            all.extend(fields);
        }
        Value::Object(all)
    }
}

fn section_file(
    files: &dyn FileGateway,
    root: &Path,
    shown: &str,
    section: Option<&str>,
) -> Result<File> {
    let path = files::place_for_section(files, root, shown)?;
    let before = files::read(files, &path, shown)?;
    let after = section::put(before.as_deref(), section)
        .map_err(|why| anyhow!("{shown} cannot be used: {why}"))?;
    // Without its section, the file is what it would be if smelt had not been
    // there. It differs only when there is one.
    let has_section = section::put(before.as_deref(), None)
        .map_err(|why| anyhow!("{shown} cannot be used: {why}"))?
        != before;
    Ok(File {
        state: state(before == after, has_section, section.is_some()),
        shown: shown.to_owned(),
        path,
        link: None,
        before,
        after,
    })
}

fn details_file(
    files: &dyn FileGateway,
    root: &Path,
    shown: String,
    text: Option<&str>,
) -> Result<File> {
    let Details { file: path, link } = if files.is_folder(&root.join(FOLDER)) {
        files::place_for_details(files, root)?
    } else {
        // With no records there is nothing to say and no file.
        Details {
            file: root.join(&shown),
            link: None,
        }
    };
    let before = files::read(files, &path, &shown)?;
    let after = text.map(|text| section::with_endings_of(before.as_deref(), text));
    Ok(File {
        state: state(before == after, before.is_some(), after.is_some()),
        shown,
        path,
        link,
        before,
        after,
    })
}

fn state(same: bool, there: bool, wanted: bool) -> State {
    match (same, there, wanted) {
        (true, ..) => State::UpToDate,
        (_, false, _) => State::Missing,
        (_, true, true) => State::OutOfDate,
        (_, true, false) => State::NotNeeded,
    }
}
