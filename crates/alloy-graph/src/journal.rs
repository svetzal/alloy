//! The append-only journal of change sets: every edit that does not belong to
//! a repository's own records.
use crate::{error::Error, statement::Statement};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
};
use uuid::Uuid;

/// One committed edit: a line of the journal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeSet {
    /// Identifies the change set and names its graph.
    pub id: Uuid,
    /// When it was committed.
    pub timestamp: DateTime<Utc>,
    /// Who committed it.
    pub agent: String,
    /// Why, in the author's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Statements added to the change set's own graph.
    #[serde(default)]
    pub adds: Vec<Statement>,
    /// Statements deleted from every graph that held them.
    #[serde(default)]
    pub removes: Vec<Statement>,
}

/// Read every change set in file order. A missing file is an empty journal.
pub fn read(path: &Path) -> Result<Vec<ChangeSet>, Error> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(Error::io(path, e)),
    };
    let mut change_sets = vec![];
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| Error::io(path, e))?;
        if line.trim().is_empty() {
            continue;
        }
        change_sets.push(serde_json::from_str(&line).map_err(|e| Error::Journal {
            path: path.into(),
            line: index + 1,
            message: e.to_string(),
        })?);
    }
    Ok(change_sets)
}

/// Append one change set as one line, creating the file and its directory when
/// needed.
pub fn append(path: &Path, change_set: &ChangeSet) -> Result<(), Error> {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let mut line = serde_json::to_string(change_set).map_err(Error::store)?;
    line.push('\n');
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| Error::io(path, e))?;
    file.write_all(line.as_bytes()).map_err(|e| Error::io(path, e))?;
    file.sync_all().map_err(|e| Error::io(path, e))
}
