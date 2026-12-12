//! Which ecosystems a codebase belongs to.
//!
//! The catalogue says how to recognize each ecosystem, in `ecosystems.toml` at
//! its root. An ecosystem is there when any of its signatures is, and then so
//! is every ecosystem it implies. Only the root of the codebase is looked at.
use anyhow::{Context, Result, anyhow, bail};
use glob::Pattern;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path},
};

/// The file in the catalogue that declares the ecosystems.
pub const FILE: &str = "ecosystems.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ecosystem {
    #[serde(default)]
    implies: Vec<String>,
    signatures: Vec<Signature>,
}

/// One way to recognize an ecosystem.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signature {
    /// A file or folder that exists, by its path from the root.
    file: Option<String>,
    /// Text that the file holds.
    contains: Option<String>,
    /// A pattern that the name of something at the root matches.
    glob: Option<String>,
}

impl Signature {
    fn is_there(&self, root: &Path) -> Result<bool> {
        match (&self.file, &self.contains, &self.glob) {
            (Some(file), text, None) => {
                let inside = Path::new(file)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
                if file.is_empty() || !inside {
                    bail!("the file '{file}' is not a path inside a codebase");
                }
                let path = root.join(file);
                Ok(match text {
                    None => path.exists(),
                    Some(text) => {
                        fs::read_to_string(path).is_ok_and(|content| content.contains(text))
                    }
                })
            }
            (None, None, Some(pattern)) => {
                let pattern = Pattern::new(pattern)
                    .map_err(|error| anyhow!("the glob '{pattern}' is not valid: {error}"))?;
                Ok(fs::read_dir(root)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|entry| pattern.matches(&entry.file_name().to_string_lossy())))
            }
            _ => bail!("a signature is a file, a file with contains, or a glob"),
        }
    }
}

/// The ecosystems a catalogue declares.
#[derive(Debug, Default)]
pub struct Ecosystems(BTreeMap<String, Ecosystem>);

impl Ecosystems {
    /// Read what a catalogue declares. One that declares none recognizes none.
    pub fn read(catalogue: &Path) -> Result<Self> {
        let path = catalogue.join(FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let problem = || format!("{FILE} of the catalogue cannot be used");
        let text = fs::read_to_string(&path).with_context(problem)?;
        let declared: BTreeMap<String, Ecosystem> = toml::from_str(&text).with_context(problem)?;
        for (name, ecosystem) in &declared {
            if let Some(unknown) =
                ecosystem.implies.iter().find(|name| !declared.contains_key(*name))
            {
                return Err(anyhow!("{name} implies {unknown}, which is not declared"))
                    .with_context(problem);
            }
        }
        Ok(Self(declared))
    }

    /// The names declared.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The ecosystems whose signatures a codebase has, with all they imply.
    pub fn detect(&self, root: &Path) -> Result<BTreeSet<String>> {
        let mut found = vec![];
        for (name, ecosystem) in &self.0 {
            for signature in &ecosystem.signatures {
                if signature
                    .is_there(root)
                    .with_context(|| format!("{FILE} of the catalogue cannot be used: {name}"))?
                {
                    found.push(name.clone());
                    break;
                }
            }
        }
        Ok(self.with_implied(found))
    }

    /// These ecosystems and every one they imply.
    pub fn with_implied(&self, mut names: Vec<String>) -> BTreeSet<String> {
        let mut all = BTreeSet::new();
        while let Some(name) = names.pop() {
            if let Some(ecosystem) = self.0.get(&name) {
                names.extend(ecosystem.implies.iter().filter(|name| !all.contains(*name)).cloned());
            }
            all.insert(name);
        }
        all
    }
}
