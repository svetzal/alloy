//! The levels of lints in the `Cargo.toml` files of a project.
//!
//! [`clippy`](super::clippy) and [`rustc`](super::rustc) both have theirs there,
//! each in a table of its own. What differs between the two is a [`Linter`].
//! Attributes in the source and flags on a command line are not read. The
//! catalogue can write a name with `-` or with `_`, and so can a manifest.
//!
//! Everything here works on texts.
use super::{File, LIMITS, cannot_be_used, commands, few, listed, shown};
use crate::checks::{Answered, ToJudge};
use alloy_graph::domain::check::{Location, Verdict, WHERE};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use toml::Spanned;

/// The file that holds the settings.
pub const MANIFEST: &str = "Cargo.toml";

/// The edition of a package that names none.
const FIRST_EDITION: u16 = 2015;

/// What is different about one linter. Names of rules have `_` in them.
pub struct Linter {
    /// Its name in a sentence.
    pub name: &'static str,
    /// Its table under `lints`, as it is written and as it is read.
    pub table: &'static str,
    pub levels: fn(&Lints) -> &Levels,
    /// The commands that run it.
    pub commands: &'static [&'static str],
    /// Whether what a manifest calls by the first name is a group with the second
    /// in it.
    pub holds: fn(&str, &str) -> bool,
    /// The setting that gives another level to every rule that ends at `warn`.
    pub all_warnings: Option<&'static str>,
    /// What it does with a rule in an edition when no setting is about it. A newer
    /// edition is never weaker.
    pub by_itself: fn(&str, u16) -> ByItself,
}

/// What a linter does with a rule that no setting is about.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ByItself {
    /// Nothing, or nothing that is known here.
    Off,
    On(Level),
    /// It refuses the code, and no setting can change that.
    Always,
}

/// A level, from weak to strong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Allow,
    Warn,
    Deny,
    Forbid,
}

/// The levels that a manifest gives rules, by the names it writes.
pub type Levels = BTreeMap<String, Spanned<Setting>>;

#[derive(Deserialize)]
struct Manifest {
    package: Option<Package>,
    #[serde(default)]
    lints: Lints,
    workspace: Option<Workspace>,
}

#[derive(Default, Deserialize)]
struct Package {
    /// A year, or a table that takes it from the workspace.
    edition: Option<toml::Value>,
}

impl Package {
    fn year(&self) -> Option<u16> {
        self.edition.as_ref()?.as_str()?.parse().ok()
    }
}

/// The tables of lints of a package or of a workspace.
#[derive(Default, Deserialize)]
pub struct Lints {
    #[serde(default)]
    workspace: bool,
    #[serde(default)]
    pub clippy: Levels,
    #[serde(default)]
    pub rust: Levels,
}

#[derive(Deserialize)]
struct Workspace {
    #[serde(default)]
    lints: Lints,
    #[serde(default)]
    package: Package,
}

/// What a manifest gives one name: a level, or a table with a level in it.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Setting {
    Level(String),
    Table {
        level: String,
        #[serde(default)]
        priority: i64,
    },
}

impl Setting {
    fn level(&self) -> &str {
        let (Self::Level(level) | Self::Table { level, .. }) = self;
        level
    }

    fn priority(&self) -> i64 {
        match self {
            Self::Level(_) => 0,
            Self::Table { priority, .. } => *priority,
        }
    }
}

/// How a rule stands in a package.
#[derive(Clone, PartialEq, Eq)]
enum Rule {
    /// Off, and no setting is about it.
    NotSet,
    /// Off, by a setting on this line. `with` is what to change there.
    Allowed { line: u64, with: String },
    On {
        /// At `deny` or `forbid`, so that it fails a build by itself.
        fails: bool,
        /// No setting switches it on.
        by_itself: bool,
    },
}

/// A manifest that was read.
struct Read<'a> {
    path: &'a Path,
    text: &'a str,
    says: Manifest,
}

/// The table that gives a package its levels.
struct Source<'a> {
    manifest: &'a Read<'a>,
    levels: &'a Levels,
    /// The oldest edition of the packages with these levels. What is on in that
    /// one is on in them all.
    edition: u16,
    heading: String,
    /// The manifest of the workspace, for a package that says nothing of its own
    /// while the workspace switches every rule on.
    could_inherit: Option<&'a Path>,
}

fn same_name(rule: &str) -> String {
    rule.replace('-', "_")
}

impl<'a> Read<'a> {
    fn of(file: &'a File) -> Result<Self, String> {
        let text = file.text.as_ref().map_err(|why| cannot_be_used(&file.path, why))?;
        let says =
            toml::from_str(text).map_err(|error| cannot_be_used(&file.path, error.message()))?;
        Ok(Self {
            path: &file.path,
            text,
            says,
        })
    }

    fn folder(&self) -> &'a Path {
        self.path.parent().unwrap_or(Path::new(""))
    }

    /// The line on which the level of a setting is.
    fn line(&self, setting: &Spanned<Setting>) -> u64 {
        let before = self.text.get(..setting.span().start).unwrap_or_default();
        before.matches('\n').count() as u64 + 1
    }

    /// The level that a setting gives.
    fn level(&self, name: &str, setting: &Spanned<Setting>) -> Result<Level, String> {
        match setting.get_ref().level() {
            "allow" => Ok(Level::Allow),
            "warn" => Ok(Level::Warn),
            "deny" => Ok(Level::Deny),
            "forbid" => Ok(Level::Forbid),
            other => Err(cannot_be_used(
                self.path,
                &format!("it sets {} to '{other}', which is not a level", same_name(name)),
            )),
        }
    }

    /// The setting that decides about a rule, and its level. Cargo passes them on
    /// by priority, and from the last name to the first where that is equal. The
    /// last one counts, but nothing undoes `forbid`.
    fn deciding<'l>(
        &self,
        linter: &Linter,
        levels: &'l Levels,
        rule: &str,
    ) -> Result<Option<(&'l str, Level)>, String> {
        let mut about: Vec<_> = levels
            .iter()
            .filter(|(name, _)| {
                let name = same_name(name);
                name == rule || (linter.holds)(&name, rule)
            })
            .collect();
        about.sort_by_key(|(name, setting)| (setting.get_ref().priority(), Reverse(*name)));
        let mut deciding = None;
        for (name, setting) in about {
            let level = self.level(name, setting)?;
            if !matches!(deciding, Some((_, Level::Forbid))) {
                deciding = Some((name.as_str(), level));
            }
        }
        Ok(deciding)
    }

    /// How a rule stands with some levels of this manifest.
    fn rule(
        &self,
        linter: &Linter,
        levels: &Levels,
        edition: u16,
        rule: &str,
    ) -> Result<Rule, String> {
        let set = self.deciding(linter, levels, rule)?;
        let by_itself = set.is_none();
        let (mut name, mut level) = match (set, (linter.by_itself)(rule, edition)) {
            (_, ByItself::Always) => {
                return Ok(Rule::On {
                    fails: true,
                    by_itself: true,
                });
            }
            (Some(set), _) => set,
            (None, ByItself::On(level)) => (rule, level),
            (None, ByItself::Off) => return Ok(Rule::NotSet),
        };
        if level == Level::Warn
            && let Some((all, setting)) =
                linter.all_warnings.and_then(|all| levels.get_key_value(all))
        {
            (name, level) = (all, self.level(all, setting)?);
        }
        if level != Level::Allow {
            return Ok(Rule::On {
                fails: level != Level::Warn,
                by_itself,
            });
        }
        let with = if same_name(name) == rule {
            "\"allow\"".to_owned()
        } else {
            format!("{name} = \"allow\"")
        };
        Ok(levels.get(name).map_or(Rule::NotSet, |setting| Rule::Allowed {
            line: self.line(setting),
            with,
        }))
    }
}

impl Source<'_> {
    fn rule(&self, linter: &Linter, rule: &str) -> Result<Rule, String> {
        self.manifest.rule(linter, self.levels, self.edition, rule)
    }
}

/// Where a package gets its levels. The manifests are those that can matter to
/// it, with the workspaces around it.
fn source<'a>(
    linter: &Linter,
    package: &'a Read<'a>,
    manifests: &'a [Read<'a>],
    rules: &BTreeSet<String>,
) -> Result<Source<'a>, String> {
    let around = manifests
        .iter()
        .filter(|other| package.folder().starts_with(other.folder()))
        .filter_map(|other| Some((other, other.says.workspace.as_ref()?)))
        .max_by_key(|(other, _)| other.folder().components().count());
    let edition = match &package.says.package {
        Some(own) if own.edition.as_ref().is_some_and(toml::Value::is_table) => {
            around.and_then(|(_, workspace)| workspace.package.year())
        }
        own => own.as_ref().and_then(Package::year),
    }
    .unwrap_or(FIRST_EDITION);
    let around = around.map(|(other, workspace)| (other, (linter.levels)(&workspace.lints)));
    let own = &package.says.lints;
    if own.workspace {
        let (manifest, levels) = around.ok_or_else(|| {
            cannot_be_used(
                package.path,
                "it takes its lints from a workspace, and no Cargo.toml around it has one",
            )
        })?;
        return Ok(Source {
            manifest,
            levels,
            edition,
            heading: format!("[workspace.lints.{}]", linter.table),
            could_inherit: None,
        });
    }
    let is_on = |manifest: &Read, levels, rule| {
        matches!(manifest.rule(linter, levels, edition, rule), Ok(Rule::On { .. }))
    };
    Ok(Source {
        manifest: package,
        levels: (linter.levels)(own),
        edition,
        heading: format!("[lints.{}]", linter.table),
        could_inherit: around
            // Cargo refuses levels beside those of the workspace.
            .filter(|_| own.clippy.is_empty() && own.rust.is_empty())
            .filter(|(manifest, levels)| rules.iter().all(|rule| is_on(manifest, levels, rule)))
            .map(|(manifest, _)| manifest.path),
    })
}

/// What is wrong in the settings, for a person and for the records.
#[derive(Default)]
struct Faults {
    sentences: Vec<String>,
    not_set: Vec<Value>,
    allowed: Vec<Value>,
    locations: Vec<Location>,
}

impl Faults {
    fn of(linter: &Linter, sources: &[Source], rules: &BTreeSet<String>) -> Result<Self, String> {
        let mut faults = Self::default();
        // Manifests that lack the same rules and need the same change are told
        // together.
        let mut lacking: BTreeMap<(Vec<String>, String), Vec<String>> = BTreeMap::new();
        for source in sources {
            let path = shown(source.manifest.path);
            let mut not_set = vec![];
            // By what switches them off.
            let mut allowed: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for rule in rules {
                let line = match source.rule(linter, rule)? {
                    Rule::NotSet => {
                        not_set.push(rule.clone());
                        faults.not_set.push(json!({"name": rule, WHERE: path}));
                        None
                    }
                    Rule::Allowed { line, with } => {
                        allowed.entry(with).or_default().push(rule.clone());
                        let place = format!("{path}:{line}");
                        faults.allowed.push(json!({"name": rule, WHERE: place}));
                        Some(line)
                    }
                    Rule::On { .. } => continue,
                };
                faults.locations.push(Location {
                    path: path.clone(),
                    line,
                });
            }
            for (with, rules) in allowed {
                faults.sentences.push(format!(
                    "{path} switches off {} with {with}. Change that to \"warn\" or \"deny\".",
                    listed(&rules, "and")
                ));
            }
            if !not_set.is_empty() {
                let fix = match source.could_inherit {
                    Some(workspace) => format!(
                        "{} does, for a package that takes its lints from the workspace: add workspace = true under [lints].",
                        shown(workspace)
                    ),
                    None => {
                        let lines: Vec<String> =
                            not_set.iter().map(|rule| format!("{rule} = \"warn\"")).collect();
                        format!("Add {} under {}.", listed(&lines, "and"), source.heading)
                    }
                };
                lacking.entry((not_set, fix)).or_default().push(path);
            }
        }
        for ((rules, fix), paths) in lacking {
            let does = if paths.len() == 1 { "does" } else { "do" };
            faults.sentences.push(format!(
                "{} {does} not set {}. {fix}",
                few(paths),
                listed(&rules, "or")
            ));
        }
        Ok(faults)
    }
}

/// A line that runs the linter.
struct Gate {
    place: Location,
    fails_on_warnings: bool,
}

/// The lines that run the linter in the files that say what runs on every change.
fn gates(linter: &Linter, files: &[File]) -> Vec<Gate> {
    commands(files)
        .filter(|(_, line)| linter.commands.iter().any(|command| line.contains(command)))
        .map(|(place, line)| Gate {
            place,
            fails_on_warnings: ["-D warnings", "-Dwarnings", "--deny warnings"]
                .iter()
                .any(|flag| line.contains(flag)),
        })
        .collect()
}

/// What settings cannot show about where the linter runs. It is never a fault,
/// because the gate can be somewhere that is not looked in.
fn to_judge(linter: &Linter, only_warn: &[String], gates: Vec<Gate>) -> Option<ToJudge> {
    let name = linter.name;
    if gates.is_empty() {
        let commands: Vec<String> =
            linter.commands.iter().map(|command| (*command).to_owned()).collect();
        return Some(ToJudge {
            text: format!(
                "Does something run {name} on every change? No line with {} was found in .github/workflows or .hone-gates.json.",
                listed(&commands, "or")
            ),
            locations: vec![],
        });
    }
    if only_warn.is_empty() || gates.iter().any(|gate| gate.fails_on_warnings) {
        return None;
    }
    Some(ToJudge {
        text: format!(
            "Does a warning from {name} stop a change? No line that runs it has -D warnings, and the settings only warn for {}.",
            listed(only_warn, "and")
        ),
        locations: gates.into_iter().map(|gate| gate.place).collect(),
    })
}

/// Whether the manifests in a folder and below it switch these rules on.
pub fn look(
    linter: &Linter,
    rules: &[String],
    folder: &Path,
    manifests: &[File],
    gate_files: &[File],
) -> Result<Answered, String> {
    let rules: BTreeSet<String> = rules.iter().map(|rule| same_name(rule)).collect();
    // A package can take its levels from a workspace around the project.
    let manifests: Vec<Read> = manifests
        .iter()
        .filter(|file| {
            let own = file.path.parent().unwrap_or(Path::new(""));
            own.starts_with(folder) || folder.starts_with(own)
        })
        .map(Read::of)
        .collect::<Result<_, _>>()?;
    let mut sources: Vec<Source> = vec![];
    let mut packages: u64 = 0;
    for package in manifests
        .iter()
        .filter(|manifest| manifest.says.package.is_some() && manifest.path.starts_with(folder))
    {
        packages += 1;
        let source = source(linter, package, &manifests, &rules)?;
        // Packages that take their levels from one workspace have one source.
        let known = sources.iter_mut().find(|other| {
            other.manifest.path == source.manifest.path && other.heading == source.heading
        });
        match known {
            Some(known) => known.edition = known.edition.min(source.edition),
            None => sources.push(source),
        }
    }
    if packages == 0 {
        return Ok(Answered::of(Verdict::DoesNotApply));
    }
    let faults = Faults::of(linter, &sources, &rules)?;
    let signals = Map::from_iter([
        ("packages".to_owned(), packages.into()),
        ("rules".to_owned(), rules.len().into()),
        ("rules_not_set".to_owned(), faults.not_set.into()),
        ("allowed_rules".to_owned(), faults.allowed.into()),
    ]);
    if !faults.sentences.is_empty() {
        return Ok(Answered {
            evidence: faults.sentences,
            signals,
            locations: faults.locations,
            ..Answered::of(Verdict::NotHeld)
        });
    }
    let (mut only_warn, mut set, mut by_themselves) = (vec![], vec![], vec![]);
    for rule in rules {
        let stands: Vec<Rule> = sources
            .iter()
            .map(|source| source.rule(linter, &rule))
            .collect::<Result<_, _>>()?;
        if stands.iter().any(|stands| matches!(stands, Rule::On { fails: false, .. })) {
            only_warn.push(rule.clone());
        }
        if stands.iter().any(|stands| {
            matches!(
                stands,
                Rule::On {
                    by_itself: true,
                    ..
                }
            )
        }) {
            by_themselves.push(rule);
        } else {
            set.push(rule);
        }
    }
    let mut evidence = vec![];
    if !set.is_empty() {
        evidence.push(format!(
            "The settings of every package switch on {} of {}.",
            listed(&set, "and"),
            linter.name
        ));
    }
    if !by_themselves.is_empty() {
        evidence.push(format!(
            "Where no setting switches on {}, {} does so by itself.",
            listed(&by_themselves, "or"),
            linter.name
        ));
    }
    evidence.push(LIMITS.into());
    Ok(Answered {
        evidence,
        signals,
        to_judge: to_judge(linter, &only_warn, gates(linter, gate_files)).into_iter().collect(),
        ..Answered::of(Verdict::FoundNoFault)
    })
}
