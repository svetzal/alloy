//! The levels of lints in the `Cargo.toml` files of a project.
//!
//! [`clippy`](super::clippy) and [`rustc`](super::rustc) both have theirs there,
//! each in a table of its own. What differs between the two is a [`Linter`].
//! Attributes in the source and flags on a command line are not read. The
//! catalogue can write a name with `-` or with `_`, and so can a manifest.
//!
//! Everything here works on texts.
use super::{File, LIMITS, cannot_be_used, commands, few, line_at, listed, rustc::RUSTC, shown};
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

/// The lint of rustc about any unsafe code. An attribute in the source can undo
/// it at `deny`, and nothing can at `forbid`.
const UNSAFE_CODE: &str = "unsafe_code";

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
    /// Its rules that have nothing to judge in a package that forbids unsafe code.
    pub about_unsafe: &'static [&'static str],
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
    /// The package forbids unsafe code, which is all that the rule is about.
    NothingToJudge,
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
    lints: &'a Lints,
    /// The oldest edition of the packages with these levels. What is on in that
    /// one is on in them all.
    edition: u16,
    /// Where its tables are: `lints` or `workspace.lints`.
    tables: &'static str,
    /// The workspace, for a package that says nothing of its own while the
    /// workspace leaves no rule at fault.
    could_inherit: Option<Inheritable<'a>>,
}

/// A workspace whose levels would do for a package.
struct Inheritable<'a> {
    manifest: &'a Path,
    /// It does so, for one rule or more, by forbidding unsafe code.
    forbids_unsafe: bool,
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
        line_at(self.text, setting.span().start)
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

    /// The level that these lints give to any unsafe code, when they set one.
    fn unsafe_code(&self, lints: &Lints) -> Result<Option<Level>, String> {
        let deciding = self.deciding(&RUSTC, &lints.rust, UNSAFE_CODE)?;
        Ok(deciding.map(|(_, level)| level))
    }

    /// How a rule stands with some lints of this manifest.
    fn rule(
        &self,
        linter: &Linter,
        lints: &Lints,
        edition: u16,
        rule: &str,
    ) -> Result<Rule, String> {
        if linter.about_unsafe.contains(&rule) && self.unsafe_code(lints)? == Some(Level::Forbid) {
            return Ok(Rule::NothingToJudge);
        }
        let levels = (linter.levels)(lints);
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
        self.manifest.rule(linter, self.lints, self.edition, rule)
    }

    /// What to change so that these rules, which are not set, are no fault.
    fn fix(&self, linter: &Linter, not_set: &[String]) -> Result<String, String> {
        if let Some(workspace) = &self.could_inherit {
            let does = if workspace.forbids_unsafe {
                "forbids unsafe code"
            } else {
                "does"
            };
            return Ok(format!(
                "{} {does}, for a package that takes its lints from the workspace: add workspace = true under [lints].",
                shown(workspace.manifest)
            ));
        }
        let lines: Vec<String> = not_set.iter().map(|rule| format!("{rule} = \"warn\"")).collect();
        let tables = self.tables;
        let add = format!("Add {} under [{tables}.{}]", listed(&lines, "and"), linter.table);
        let forbid_would_do =
            not_set.iter().all(|rule| linter.about_unsafe.contains(&rule.as_str()))
                && self.manifest.unsafe_code(self.lints)?.is_none();
        Ok(if forbid_would_do {
            format!(
                "{add}, or {UNSAFE_CODE} = \"forbid\" under [{tables}.{}] if no code is unsafe.",
                RUSTC.table
            )
        } else {
            format!("{add}.")
        })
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
    let around = around.map(|(other, workspace)| (other, &workspace.lints));
    let own = &package.says.lints;
    if own.workspace {
        let (manifest, lints) = around.ok_or_else(|| {
            cannot_be_used(
                package.path,
                "it takes its lints from a workspace, and no Cargo.toml around it has one",
            )
        })?;
        return Ok(Source {
            manifest,
            lints,
            edition,
            tables: "workspace.lints",
            could_inherit: None,
        });
    }
    // None when the workspace leaves a rule at fault.
    let would_do = |(manifest, lints): (&'a Read<'a>, &Lints)| {
        let mut forbids_unsafe = false;
        for rule in rules {
            match manifest.rule(linter, lints, edition, rule) {
                Ok(Rule::On { .. }) => {}
                Ok(Rule::NothingToJudge) => forbids_unsafe = true,
                _ => return None,
            }
        }
        Some(Inheritable {
            manifest: manifest.path,
            forbids_unsafe,
        })
    };
    Ok(Source {
        manifest: package,
        lints: own,
        edition,
        tables: "lints",
        could_inherit: around
            // Cargo refuses levels beside those of the workspace.
            .filter(|_| own.clippy.is_empty() && own.rust.is_empty())
            .and_then(would_do),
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
                    Rule::On { .. } | Rule::NothingToJudge => continue,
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
                let fix = source.fix(linter, &not_set)?;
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

/// Why a rule is no fault in some of the packages, in the order it is told.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    NothingToJudge,
    Set,
    ByItself,
}

/// What is in order in the settings.
#[derive(Default)]
struct InOrder {
    /// The rules by reason, and by whether some package forbids unsafe code while
    /// another does not.
    reasons: BTreeMap<(Reason, bool), Vec<String>>,
    only_warn: Vec<String>,
}

impl InOrder {
    /// For settings without a fault.
    fn of(linter: &Linter, sources: &[Source], rules: &BTreeSet<String>) -> Result<Self, String> {
        let mut in_order = Self::default();
        for rule in rules {
            let (mut nothing, mut on, mut warns, mut by_itself) = (false, false, false, false);
            for source in sources {
                match source.rule(linter, rule)? {
                    Rule::NothingToJudge => nothing = true,
                    Rule::On {
                        fails,
                        by_itself: alone,
                    } => {
                        on = true;
                        warns |= !fails;
                        by_itself |= alone;
                    }
                    Rule::NotSet | Rule::Allowed { .. } => {}
                }
            }
            let mut told = |reason| {
                in_order.reasons.entry((reason, nothing && on)).or_default().push(rule.clone());
            };
            if nothing {
                told(Reason::NothingToJudge);
            }
            if on {
                told(if by_itself {
                    Reason::ByItself
                } else {
                    Reason::Set
                });
            }
            if warns {
                in_order.only_warn.push(rule.clone());
            }
        }
        Ok(in_order)
    }

    /// Whether no rule needs its linter, because no package can have unsafe code.
    fn needs_only_a_compiler(&self) -> bool {
        self.reasons.keys().all(|reason| *reason == (Reason::NothingToJudge, false))
    }

    fn evidence(&self, linter: &Linter) -> Vec<String> {
        let name = linter.name;
        let sentence = |((reason, mixed), rules): (&(Reason, bool), &Vec<String>)| {
            let (and, or) = (listed(rules, "and"), listed(rules, "or"));
            match (reason, mixed) {
                (Reason::NothingToJudge, false) => format!(
                    "Every package sets {UNSAFE_CODE} = \"forbid\", so there is no unsafe code for {or} of {name} to judge."
                ),
                (Reason::NothingToJudge, true) => format!(
                    "Where a package sets {UNSAFE_CODE} = \"forbid\", there is no unsafe code for {or} of {name} to judge."
                ),
                (Reason::Set, false) => {
                    format!("The settings of every package switch on {and} of {name}.")
                }
                (Reason::Set, true) => {
                    format!("The settings of every other package switch on {and} of {name}.")
                }
                (Reason::ByItself, false) => {
                    format!("Where no setting switches on {or}, {name} does so by itself.")
                }
                (Reason::ByItself, true) => format!(
                    "Where no setting of another package switches on {or}, {name} does so by itself."
                ),
            }
        };
        self.reasons.iter().map(sentence).chain([LIMITS.to_owned()]).collect()
    }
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
            other.manifest.path == source.manifest.path && other.tables == source.tables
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
    let in_order = InOrder::of(linter, &sources, &rules)?;
    // Forbid fails whatever compiles the code, so Clippy does not have to run.
    let runs = if in_order.needs_only_a_compiler() {
        &RUSTC
    } else {
        linter
    };
    Ok(Answered {
        evidence: in_order.evidence(linter),
        signals,
        to_judge: to_judge(runs, &in_order.only_warn, gates(runs, gate_files))
            .into_iter()
            .collect(),
        ..Answered::of(Verdict::FoundNoFault)
    })
}
