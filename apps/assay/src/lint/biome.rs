//! The settings of Biome, in the `biome.json` files of a project.
//!
//! A rule is on when settings name it, with a level that is not `off`. A rule that
//! only a preset or a group switches on is left for a person to name, because what
//! those hold changes with the version of Biome.
//!
//! The files are put together as Biome 2.5.4 does. That version reads four names,
//! of which the first one in a folder counts. It goes on with its own defaults, and
//! says nothing, when a file that ends in `.json` has a comment in it. So such a
//! file gives no verdict here.
//!
//! A gate is most often a script of a `package.json`, so those are followed. What a
//! rule is called here is `group/rule`. Everything here works on texts.
use super::{File, LIMITS, cannot_be_used, commands, few, listed, shown};
use crate::checks::{Answered, ToJudge};
use alloy_graph::domain::check::{Location, Verdict, WHERE};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Component, Path, PathBuf},
};

/// The name that intents use for it.
pub const NAME: &str = "biome";
/// The files that hold its settings. The first one that a folder has counts.
pub const SETTINGS: [&str; 4] = ["biome.json", "biome.jsonc", ".biome.json", ".biome.jsonc"];
/// The file that lists what a project depends on, and its scripts.
pub const PACKAGE: &str = "package.json";

/// What a project depends on to have Biome.
const DEPENDENCY: &str = "@biomejs/biome";
/// What settings extend to take over those of the folder around them.
const AROUND: &str = "//";

/// A rule, as the catalogue names it.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rule<'a> {
    group: &'a str,
    name: &'a str,
}

impl<'a> Rule<'a> {
    fn of(text: &'a str) -> Result<Self, String> {
        let is_name = |part: &str| {
            !part.is_empty() && part.chars().all(|letter| letter.is_ascii_alphanumeric())
        };
        text.split_once('/')
            .filter(|(group, name)| is_name(group) && is_name(name))
            .map(|(group, name)| Self { group, name })
            .ok_or_else(|| {
                format!(
                    "The catalogue names a rule of {NAME} as '{text}'. It has to be group/rule, such as suspicious/noExplicitAny"
                )
            })
    }

    /// What to add to the settings to switch it on.
    fn setting(&self) -> String {
        format!("\"{}\": \"error\" under linter.rules.{}", self.name, self.group)
    }
}

impl fmt::Display for Rule<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}/{}", self.group, self.name)
    }
}

/// The parts of a file with settings that matter here.
#[derive(Default, Deserialize)]
struct Says {
    root: Option<bool>,
    extends: Option<Value>,
    #[serde(flatten)]
    switches: Switches,
    overrides: Option<Vec<Override>>,
}

/// What switches rules on and off, for every file or for those of an override.
#[derive(Clone, Default, Deserialize)]
struct Switches {
    linter: Option<Linter>,
    javascript: Option<Language>,
}

#[derive(Clone, Default, Deserialize)]
struct Linter {
    enabled: Option<bool>,
    rules: Option<Rules>,
    domains: Option<BTreeMap<String, Value>>,
}

#[derive(Clone, Default, Deserialize)]
struct Rules {
    recommended: Option<bool>,
    preset: Option<String>,
    /// Read only for the rules that are asked about.
    #[serde(flatten)]
    groups: BTreeMap<String, Value>,
}

#[derive(Clone, Deserialize)]
struct Language {
    linter: Option<LanguageLinter>,
}

#[derive(Clone, Deserialize)]
struct LanguageLinter {
    enabled: Option<bool>,
}

#[derive(Clone, Deserialize)]
struct Override {
    includes: Option<Vec<String>>,
    #[serde(flatten)]
    switches: Switches,
}

/// JSON without the comments and trailing commas that a `.jsonc` file can have.
/// Spaces take their place, so that every line stays where it is.
fn plain_json(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut left = text.chars().peekable();
    // What came last that is no space, and where a comma is that can be trailing.
    let mut before = None;
    let mut comma = None;
    while let Some(letter) = left.next() {
        match (letter, left.peek()) {
            ('"', _) => {
                plain.push(letter);
                while let Some(inside) = left.next() {
                    plain.push(inside);
                    match inside {
                        '\\' => plain.extend(left.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            ('/', Some('/')) => {
                while left.next_if(|next| *next != '\n').is_some() {
                    plain.push(' ');
                }
                continue;
            }
            ('/', Some('*')) => {
                left.next();
                let mut last = ' ';
                for inside in left.by_ref() {
                    plain.push(if inside == '\n' { '\n' } else { ' ' });
                    if (last, inside) == ('*', '/') {
                        break;
                    }
                    last = inside;
                }
                continue;
            }
            _ => {
                if matches!(letter, '}' | ']')
                    && let Some(at) = comma
                {
                    plain.replace_range(at..=at, " ");
                }
                plain.push(letter);
            }
        }
        if letter.is_whitespace() {
            continue;
        }
        // A comma after nothing is a mistake, and stays one.
        comma = (letter == ',' && !matches!(before, None | Some('[' | '{' | ',' | ':')))
            .then(|| plain.len() - 1);
        before = Some(letter);
    }
    plain
}

/// What a file says, by the rules for its name.
fn read(file: &File) -> Result<Says, String> {
    let text = file.text.as_ref().map_err(|why| cannot_be_used(&file.path, why))?;
    let text = text.trim_start_matches('\u{feff}');
    // Biome takes an empty file for one that says nothing.
    if text.trim().is_empty() {
        return Ok(Says::default());
    }
    let plain = plain_json(text);
    let with_comments = file.path.extension().is_some_and(|kind| kind == "jsonc");
    if !with_comments
        && serde_json::from_str::<Value>(text).is_err()
        && serde_json::from_str::<Value>(&plain).is_ok()
    {
        return Err(cannot_be_used(
            &file.path,
            "it has a comment or a trailing comma, which only a .jsonc file can have, and Biome can ignore such a file without a word",
        ));
    }
    serde_json::from_str(&plain).map_err(|error| cannot_be_used(&file.path, &error.to_string()))
}

fn folder(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// Something that settings extend by name.
enum Extended {
    /// A file of the codebase. A name that does not start with a dot can also be
    /// that of a package.
    File {
        path: PathBuf,
        can_be_package: bool,
    },
    /// What is installed, and is not part of the codebase.
    Package,
    Outside,
}

impl Extended {
    fn of(settings: &Path, name: &str) -> Self {
        let mut path = folder(settings).to_owned();
        for part in Path::new(name).components() {
            match part {
                Component::Normal(name) => path.push(name),
                Component::CurDir => {}
                Component::ParentDir => {
                    if !path.pop() {
                        return Self::Outside;
                    }
                }
                Component::RootDir | Component::Prefix(_) => return Self::Outside,
            }
        }
        if path.iter().any(|part| part == "node_modules") {
            return Self::Package;
        }
        Self::File {
            path,
            can_be_package: !name.starts_with('.'),
        }
    }
}

/// What a file extends.
enum Extends {
    Nothing,
    /// The settings of the folder around it.
    Around,
    Names(Vec<String>),
}

impl Extends {
    fn of(path: &Path, says: &Says) -> Result<Self, String> {
        match &says.extends {
            None => Ok(Self::Nothing),
            Some(Value::String(name)) if name == AROUND => Ok(Self::Around),
            Some(names) => Vec::deserialize(names)
                .map(Self::Names)
                .map_err(|_| cannot_be_used(path, "its extends is not \"//\" or a list of names")),
        }
    }
}

/// The files that these settings extend, by their paths from the root of the
/// codebase. Some can be missing.
pub fn extended(settings: &[File]) -> BTreeSet<PathBuf> {
    settings
        .iter()
        .filter_map(|file| {
            // What cannot be used is told when a project needs it.
            match Extends::of(&file.path, &read(file).ok()?).ok()? {
                Extends::Names(names) => Some((file, names)),
                Extends::Nothing | Extends::Around => None,
            }
        })
        .flat_map(|(file, names)| {
            names
                .into_iter()
                .filter_map(|name| match Extended::of(&file.path, &name) {
                    Extended::File { path, .. } => Some(path),
                    Extended::Package | Extended::Outside => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// One file among those that make up the settings of a folder.
struct Layer {
    path: String,
    says: Says,
}

/// The files with settings, and those they extend.
struct Files<'a> {
    settings: &'a [File],
    extended: &'a [File],
}

impl<'a> Files<'a> {
    /// The file that counts in a folder.
    fn in_folder(&self, folder: &Path) -> Option<&'a File> {
        SETTINGS
            .iter()
            .find_map(|name| self.settings.iter().find(|file| file.path == folder.join(name)))
    }

    /// The nearest file for a folder, in it or around it.
    fn nearest(&self, folder: &Path) -> Option<&'a File> {
        folder.ancestors().find_map(|folder| self.in_folder(folder))
    }

    fn around(&self, file: &File) -> Option<&'a File> {
        self.nearest(folder(&file.path).parent()?)
    }

    /// What makes up the settings in a file. A later layer goes over an earlier one.
    fn layers(&self, file: &File) -> Result<Vec<Layer>, String> {
        let says = read(file)?;
        let extends = Extends::of(&file.path, &says)?;
        let takes_over = matches!(extends, Extends::Around);
        if takes_over && says.root == Some(true) {
            return Err(cannot_be_used(
                &file.path,
                "it extends \"//\" and says root: true, and Biome refuses both together",
            ));
        }
        let around = self.around(file);
        if (takes_over || says.root == Some(false)) && !self.has_root(around)? {
            return Err(cannot_be_used(
                &file.path,
                "it is not the root of the settings, and no settings around it are, so Biome ignores it when it runs there",
            ));
        }
        let mut layers = match (extends, around) {
            (Extends::Nothing, _) | (Extends::Around, None) => vec![],
            (Extends::Around, Some(around)) => self.layers(around)?,
            // Biome does not look at what an extended file extends itself.
            (Extends::Names(names), _) => names
                .iter()
                .map(|name| self.extended_by(&file.path, name))
                .collect::<Result<_, _>>()?,
        };
        layers.push(Layer {
            path: shown(&file.path),
            says,
        });
        Ok(layers)
    }

    /// Whether this file, or one around it, is the root of its settings.
    fn has_root(&self, mut file: Option<&'a File>) -> Result<bool, String> {
        while let Some(now) = file {
            let says = read(now)?;
            if says.root != Some(false)
                && !matches!(Extends::of(&now.path, &says)?, Extends::Around)
            {
                return Ok(true);
            }
            file = self.around(now);
        }
        Ok(false)
    }

    fn extended_by(&self, settings: &Path, name: &str) -> Result<Layer, String> {
        let because = |why: &str| cannot_be_used(settings, &format!("it extends '{name}', {why}"));
        match Extended::of(settings, name) {
            Extended::Package => {
                Err(because("which is in a package, and packages are not part of the codebase"))
            }
            Extended::Outside => Err(because("which is outside the codebase")),
            Extended::File {
                path,
                can_be_package,
            } => match self.extended.iter().find(|file| file.path == path) {
                Some(file) if file.text.is_ok() || !can_be_package => Ok(Layer {
                    path: shown(&path),
                    says: read(file)?,
                }),
                _ => Err(because(
                    "which is no file of the codebase. What is in a package cannot be read",
                )),
            },
        }
    }
}

/// What a rule does when it finds something.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Off,
    Info,
    /// `warn`, or `on`, which is the level that Biome gives the rule itself.
    Warns,
    Fails,
}

/// The level that a rule or a group has in settings, as `"warn"` or as
/// `{ "level": "warn" }`.
fn level(path: &str, name: &str, value: &Value) -> Result<Level, String> {
    match value.get("level").unwrap_or(value) {
        Value::String(level) if level == "off" => Ok(Level::Off),
        Value::String(level) if level == "info" => Ok(Level::Info),
        Value::String(level) if level == "warn" || level == "on" => Ok(Level::Warns),
        Value::String(level) if level == "error" => Ok(Level::Fails),
        other => Err(cannot_be_used(
            Path::new(path),
            &format!("it sets {name} to {other}, which is not a level"),
        )),
    }
}

/// What is wrong, in the order it is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    NoBiome,
    LinterOff,
    SwitchedOff,
    NotOn,
}

/// How a rule stands in settings.
enum Standing {
    Named(Level),
    /// A preset, a group or a domain decides.
    Unnamed,
    /// Off, for this reason, in this file.
    Off(Fault, String),
}

/// How a rule stands after some settings, the later over the earlier.
fn standing<'a>(
    layers: impl IntoIterator<Item = (&'a str, &'a Switches)>,
    rule: &Rule,
) -> Result<Standing, String> {
    let mut linter_off = None;
    // Each with the file that said it last.
    let mut named: Option<(Level, &str)> = None;
    let mut whole_group: Option<(Level, &str)> = None;
    let mut group_preset: Option<(bool, &str)> = None;
    let mut group_recommended: Option<(bool, &str)> = None;
    let mut preset: Option<(bool, &str)> = None;
    let mut recommended: Option<(bool, &str)> = None;
    let mut domains = BTreeMap::new();
    for (path, switches) in layers {
        let Some(linter) = &switches.linter else {
            continue;
        };
        if let Some(enabled) = linter.enabled {
            linter_off = (!enabled).then_some(path);
        }
        domains.extend(linter.domains.iter().flatten());
        let Some(rules) = &linter.rules else { continue };
        let is_some = |preset: &str| (preset != "none", path);
        preset = rules.preset.as_deref().map(is_some).or(preset);
        recommended = rules.recommended.map(|on| (on, path)).or(recommended);
        match rules.groups.get(rule.group) {
            None | Some(Value::Null) => {}
            Some(Value::Object(group)) => {
                group_preset =
                    group.get("preset").and_then(Value::as_str).map(is_some).or(group_preset);
                group_recommended = group
                    .get("recommended")
                    .and_then(Value::as_bool)
                    .map(|on| (on, path))
                    .or(group_recommended);
                if let Some(value) = group.get(rule.name).filter(|value| !value.is_null()) {
                    named = Some((level(path, &rule.to_string(), value)?, path));
                }
            }
            // One word for a group takes the place of all that was said in it.
            Some(word) => {
                whole_group = Some((level(path, rule.group, word)?, path));
                (named, group_preset, group_recommended) = (None, None, None);
            }
        }
    }
    let off = |fault, path: &str| Ok(Standing::Off(fault, path.to_owned()));
    if let Some(path) = linter_off {
        return off(Fault::LinterOff, path);
    }
    if let Some((level, path)) = named.or(whole_group) {
        return match level {
            Level::Off => off(Fault::SwitchedOff, path),
            level if named.is_some() => Ok(Standing::Named(level)),
            _ => Ok(Standing::Unnamed),
        };
    }
    // For a group its preset counts over `recommended`. For all rules together, one
    // of the two is enough to have none.
    let nothing_on = match group_preset.or(group_recommended) {
        Some((on, path)) => (!on).then_some(path),
        None => [preset, recommended]
            .into_iter()
            .flatten()
            .find_map(|(on, path)| (!on).then_some(path)),
    };
    // A domain can still switch it on, and which rules it holds changes too.
    let domain_on = domains.values().any(|value| **value != "none" && !value.is_null());
    match nothing_on {
        Some(path) if !domain_on => off(Fault::NotOn, path),
        _ => Ok(Standing::Unnamed),
    }
}

/// One fault, in this file, about this rule. No file is named when there is none.
type Faults = BTreeSet<(Fault, Option<String>, String)>;

/// What the settings leave open when nothing is wrong in them.
#[derive(Default)]
struct Open {
    /// Rules that only presets, groups and domains decide about.
    unnamed: BTreeSet<String>,
    /// Where those can be named.
    to_name_in: Vec<Location>,
    /// What to add for them.
    to_add: BTreeSet<String>,
    /// Rules that are off for every file outside an override.
    partly_on: BTreeSet<String>,
    /// Rules with a finding that is a warning.
    warns: BTreeSet<String>,
    /// Rules with a finding that is only information, and where.
    informs: BTreeSet<String>,
    informs_in: Vec<Location>,
    /// About overrides, domains and languages.
    questions: Vec<ToJudge>,
}

fn in_file(path: &str) -> Location {
    Location {
        path: path.to_owned(),
        line: None,
    }
}

fn add<T: PartialEq>(all: &mut Vec<T>, one: T) {
    if !all.contains(&one) {
        all.push(one);
    }
}

fn names<'s>(rules: impl IntoIterator<Item = &'s String>) -> Vec<String> {
    rules.into_iter().cloned().collect()
}

impl Open {
    fn note_level(&mut self, rule: &Rule, level: Level, path: &str) {
        match level {
            Level::Warns => {
                self.warns.insert(rule.to_string());
            }
            Level::Info => {
                self.informs.insert(rule.to_string());
                add(&mut self.informs_in, in_file(path));
            }
            Level::Off | Level::Fails => {}
        }
    }

    fn ask(&mut self, text: String, path: &str) {
        add(
            &mut self.questions,
            ToJudge {
                text,
                locations: vec![in_file(path)],
            },
        );
    }

    fn ask_about_overrides(&mut self, differs: Differs<'_>) {
        for InOverride {
            path,
            includes,
            rules,
        } in differs.off_for
        {
            self.ask(
                format!(
                    "Is it right that {} is off for some files? An override in {path} switches it off for {}.",
                    listed(&rules, "and"),
                    few(includes.to_vec())
                ),
                path,
            );
        }
        for InOverride {
            path,
            includes,
            rules,
        } in differs.only_for
        {
            self.ask(
                format!(
                    "Does an override cover all the code that matters? The settings switch {} on only for {}, in an override in {path}.",
                    listed(&rules, "and"),
                    few(includes.to_vec())
                ),
                path,
            );
        }
    }

    /// A domain that is set to none switches off its rules, and the settings do
    /// not say which rules those are.
    fn ask_about_domains(&mut self, rules: &[String], path: &str, switches: &Switches) {
        let none: Vec<String> = switches
            .linter
            .iter()
            .flat_map(|linter| linter.domains.iter().flatten())
            .filter(|(_, value)| **value == "none")
            .map(|(domain, _)| domain.clone())
            .collect();
        if !none.is_empty() {
            self.ask(
                format!(
                    "Is {} in the domain {}? {path} sets that to none, which switches off its rules, also those that the settings name.",
                    listed(rules, "or"),
                    listed(&none, "or")
                ),
                path,
            );
        }
    }

    fn ask_about_language(&mut self, rules: &[String], path: &str, switches: &Switches) {
        let language = switches.javascript.as_ref().and_then(|language| language.linter.as_ref());
        if language.is_some_and(|linter| linter.enabled == Some(false)) {
            self.ask(
                format!(
                    "Is {} for another language than JavaScript and TypeScript? {path} switches the linter off for those, under javascript.linter.",
                    listed(rules, "or")
                ),
                path,
            );
        }
    }
}

/// Look at the settings of one folder, which has at least one layer.
fn look_at(
    layers: &[Layer],
    rules: &BTreeSet<Rule>,
    faults: &mut Faults,
    open: &mut Open,
) -> Result<(), String> {
    let mut differs = Differs::default();
    for rule in rules {
        look_at_rule(layers, rule, faults, open, &mut differs)?;
    }
    open.ask_about_overrides(differs);
    let rules: Vec<String> = rules.iter().map(Rule::to_string).collect();
    let in_overrides = overrides(layers).map(|(path, _, switches)| (path, switches));
    for (path, switches) in base(layers).chain(in_overrides) {
        open.ask_about_domains(&rules, path, switches);
        open.ask_about_language(&rules, path, switches);
    }
    Ok(())
}

/// What the layers say for every file, each with its path.
fn base(layers: &[Layer]) -> impl Iterator<Item = (&str, &Switches)> {
    layers.iter().map(|layer| (layer.path.as_str(), &layer.says.switches))
}

/// The overrides of the layers, each with the path of its file and its patterns.
/// Without a pattern, an override is for no file.
fn overrides(layers: &[Layer]) -> impl Iterator<Item = (&str, &[String], &Switches)> {
    layers.iter().flat_map(|layer| {
        layer
            .says
            .overrides
            .iter()
            .flatten()
            .filter_map(|one| Some((layer.path.as_str(), one.includes.as_deref()?, &one.switches)))
            .filter(|(_, includes, _)| !includes.is_empty())
    })
}

/// The rules that stand otherwise in an override than everywhere else.
#[derive(Default)]
struct Differs<'a> {
    off_for: Vec<InOverride<'a>>,
    only_for: Vec<InOverride<'a>>,
}

/// Rules, with the file and the patterns of the override that is about them.
struct InOverride<'a> {
    path: &'a str,
    includes: &'a [String],
    rules: Vec<String>,
}

/// Look at how one rule stands, everywhere and in each override.
fn look_at_rule<'a>(
    layers: &'a [Layer],
    rule: &Rule,
    faults: &mut Faults,
    open: &mut Open,
    differs: &mut Differs<'a>,
) -> Result<(), String> {
    let everywhere = standing(base(layers), rule)?;
    let mut on_somewhere = false;
    for (path, includes, switches) in overrides(layers) {
        let there = standing(base(layers).chain([(path, switches)]), rule)?;
        if let Standing::Named(level) = there {
            open.note_level(rule, level, path);
        }
        let told = match (&everywhere, there) {
            (Standing::Off(..), Standing::Off(..)) => continue,
            (Standing::Off(..), _) => {
                on_somewhere = true;
                &mut differs.only_for
            }
            (_, Standing::Off(..)) => &mut differs.off_for,
            _ => continue,
        };
        match told.iter_mut().find(|one| (one.path, one.includes) == (path, includes)) {
            Some(one) => add(&mut one.rules, rule.to_string()),
            None => told.push(InOverride {
                path,
                includes,
                rules: vec![rule.to_string()],
            }),
        }
    }
    let own = &layers.last().expect("the file itself is always a layer").path;
    match everywhere {
        Standing::Named(level) => open.note_level(rule, level, own),
        Standing::Unnamed => {
            open.unnamed.insert(rule.to_string());
            open.to_add.insert(rule.setting());
            add(&mut open.to_name_in, in_file(own));
        }
        Standing::Off(..) if on_somewhere => {
            open.partly_on.insert(rule.to_string());
        }
        Standing::Off(fault, path) => {
            faults.insert((fault, Some(path), rule.to_string()));
        }
    }
    Ok(())
}

/// A file that lists what a project depends on, as far as it can be read.
struct Package<'a> {
    path: &'a Path,
    says: Result<Value, String>,
}

impl<'a> Package<'a> {
    fn of(file: &'a File) -> Self {
        let says =
            file.text
                .as_ref()
                .map_err(|why| cannot_be_used(&file.path, why))
                .and_then(|text| {
                    serde_json::from_str(text.trim_start_matches('\u{feff}'))
                        .map_err(|error| cannot_be_used(&file.path, &error.to_string()))
                });
        Self {
            path: &file.path,
            says,
        }
    }

    fn lists_biome(&self) -> Result<bool, String> {
        let says = self.says.as_ref().map_err(Clone::clone)?;
        Ok(["dependencies", "devDependencies", "optionalDependencies"]
            .iter()
            .any(|list| says[*list].get(DEPENDENCY).is_some()))
    }

    fn script(&self, name: &str) -> Option<&str> {
        self.says.as_ref().ok()?["scripts"].get(name)?.as_str()
    }
}

/// The package around or in a project that lists Biome. When none does, it is an
/// error if one of them cannot be read.
fn listing<'p>(folder: &Path, packages: &'p [Package]) -> Result<Option<&'p Path>, String> {
    let mut unread = None;
    for package in packages.iter().filter(|package| {
        folder.starts_with(self::folder(package.path)) || package.path.starts_with(folder)
    }) {
        match package.lists_biome() {
            Ok(true) => return Ok(Some(package.path)),
            Ok(false) => {}
            Err(why) => unread = Some(why),
        }
    }
    unread.map_or(Ok(None), Err)
}

/// A line that has Biome lint the code.
struct Gate {
    place: Location,
    fails_on_warnings: bool,
}

/// The name of a program or a package, without its folder and version.
fn program(word: &str) -> &str {
    let name = word.rsplit('/').next().unwrap_or(word);
    name.split('@').next().unwrap_or(name)
}

/// The commands on a line, each as its words.
fn on_line(line: &str) -> Vec<Vec<&str>> {
    line.split(['&', '|', ';'])
        .map(|command| {
            command
                .split(|c: char| c.is_whitespace() || "\"'`,()[]{}".contains(c))
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|words| !words.is_empty())
        .collect()
}

/// Whether an option has a value, after `=` or as the next word.
fn has_option(words: &[&str], option: &str, value: &str) -> bool {
    words.windows(2).any(|pair| pair == [option, value])
        || words.iter().any(|word| {
            word.strip_prefix(option).and_then(|rest| rest.strip_prefix('=')) == Some(value)
        })
}

/// Whether a command has Biome lint the code, and then whether a warning makes it
/// fail.
fn lints(words: &[&str]) -> Option<bool> {
    let runs = words.iter().enumerate().any(|(at, word)| {
        program(word) == NAME
            && words[at + 1..]
                .iter()
                .find(|word| !word.starts_with('-'))
                .is_some_and(|command| ["check", "ci", "lint"].contains(command))
    });
    (runs && !has_option(words, "--linter-enabled", "false")).then(|| {
        words.contains(&"--error-on-warnings")
            // Then warnings are not counted.
            && !has_option(words, "--diagnostic-level", "error")
    })
}

/// The script of a package that a command runs.
fn script_of<'w>(words: &[&'w str]) -> Option<&'w str> {
    /// Options with a value in the next word.
    const WITH_VALUE: [&str; 6] = ["--cwd", "--dir", "--filter", "--prefix", "-C", "-F"];
    /// Commands of Bun, which are no scripts without `run`.
    const OF_BUN: [&str; 4] = ["build", "exec", "test", "x"];
    let at = words
        .iter()
        .position(|word| ["bun", "npm", "pnpm", "yarn"].contains(&program(word)))?;
    let runner = program(words[at]);
    let mut said = vec![];
    let mut left = words[at + 1..].iter().take_while(|word| **word != "--");
    while let Some(word) = left.next() {
        if WITH_VALUE.contains(word) {
            left.next();
        } else if !word.starts_with('-') {
            said.push(*word);
        }
    }
    match (runner, &said[..]) {
        (_, ["run" | "run-script", name, ..]) => Some(name),
        ("npm", ["test" | "t" | "tst", ..]) => Some("test"),
        ("npm", _) => None,
        ("yarn", ["workspace", _, "run", name, ..] | ["workspace", _, name, ..]) => Some(name),
        ("bun", [name, ..]) if OF_BUN.contains(name) => None,
        (_, [name, ..]) => Some(name),
        _ => None,
    }
}

/// Whether these commands have Biome lint the code, by themselves or through the
/// scripts of a package, and then whether a warning makes one of them fail.
fn run_biome<'t>(
    commands: &[Vec<&'t str>],
    package: Option<&'t Package>,
    seen: &mut BTreeSet<String>,
) -> Option<bool> {
    let mut found = None;
    for words in commands {
        let mut keep = |fails: Option<bool>| {
            if let Some(fails) = fails {
                found = Some(found.unwrap_or(false) || fails);
            }
        };
        keep(lints(words));
        let (Some(package), Some(name)) = (package, script_of(words)) else {
            continue;
        };
        // What runs before and after a script by its name.
        for name in [format!("pre{name}"), name.to_owned(), format!("post{name}")] {
            let Some(script) = package.script(&name) else {
                continue;
            };
            if !seen.insert(name) {
                continue;
            }
            let mut within = on_line(script);
            // Options after the name of a script go to its last command.
            if let Some(last) = within.last_mut() {
                last.extend(words.iter().filter(|word| word.starts_with("--")).copied());
            }
            keep(run_biome(&within, Some(package), seen));
        }
    }
    found
}

/// The lines that have Biome lint the code, in the files that say what runs on
/// every change. A line can do it through a script of a package in this folder or
/// around it.
fn gates(files: &[File], folder: &Path, packages: &[Package]) -> Vec<Gate> {
    let packages: Vec<&Package> = packages
        .iter()
        .filter(|package| folder.starts_with(self::folder(package.path)))
        .collect();
    commands(files)
        .filter(|(_, line)| {
            // What a step is called is not what it does.
            let line = line.trim_start_matches("- ");
            !["name:", "\"name\":"].iter().any(|key| line.starts_with(key))
        })
        .filter_map(|(place, line)| {
            let commands = on_line(line);
            let alone = run_biome(&commands, None, &mut BTreeSet::new());
            let fails_on_warnings = packages
                .iter()
                .map(|package| run_biome(&commands, Some(package), &mut BTreeSet::new()))
                .fold(alone, Option::max)?;
            Some(Gate {
                place,
                fails_on_warnings,
            })
        })
        .collect()
}

/// What settings cannot show about where Biome runs. It is never a fault,
/// because the gate can be somewhere that is not looked in.
fn about_gates(open: &Open, gates: Vec<Gate>) -> Vec<ToJudge> {
    if gates.is_empty() {
        return vec![ToJudge {
            text: "Does something run Biome on every change? No line that runs biome check, biome ci or biome lint was found in .github/workflows or .hone-gates.json, by itself or through a script of package.json.".into(),
            locations: vec![],
        }];
    }
    let mut questions = vec![];
    if !open.warns.is_empty() && !gates.iter().any(|gate| gate.fails_on_warnings) {
        questions.push(ToJudge {
            text: format!(
                "Does a warning from Biome stop a change? No line that runs it has --error-on-warnings, and the settings do not set {} to \"error\".",
                listed(&names(&open.warns), "or")
            ),
            locations: gates.into_iter().map(|gate| gate.place).collect(),
        });
    }
    if !open.informs.is_empty() {
        questions.push(ToJudge {
            text: format!(
                "Does a finding of {} stop a change? The settings give the level \"info\", so Biome passes in spite of it, also with --error-on-warnings.",
                listed(&names(&open.informs), "or")
            ),
            locations: open.informs_in.clone(),
        });
    }
    questions
}

fn not_held(faults: Faults, rules: &BTreeSet<Rule>, mut signals: Map<String, Value>) -> Answered {
    let mut together: BTreeMap<(Fault, Option<String>), Vec<String>> = BTreeMap::new();
    for (fault, path, rule) in &faults {
        together.entry((*fault, path.clone())).or_default().push(rule.clone());
    }
    let settings = |chosen: &[String]| {
        let settings: Vec<String> = rules
            .iter()
            .filter(|rule| chosen.contains(&rule.to_string()))
            .map(Rule::setting)
            .collect();
        listed(&settings, "and")
    };
    let mut evidence = vec![];
    for ((fault, path), named) in &together {
        let file = path.as_deref().unwrap_or(PACKAGE);
        evidence.push(match fault {
            Fault::NoBiome => {
                let start = if path.is_some() {
                    format!("{file} does not list {DEPENDENCY}")
                } else {
                    format!("No {PACKAGE} lists {DEPENDENCY}")
                };
                let all: Vec<String> = rules.iter().map(Rule::to_string).collect();
                format!(
                    "{start}, and there are no settings of Biome. Add {DEPENDENCY} to devDependencies, and a biome.json with {}.",
                    settings(&all)
                )
            }
            Fault::LinterOff => format!(
                "{file} switches the linter of Biome off. Take \"enabled\": false out of linter, and add {}.",
                settings(named)
            ),
            Fault::SwitchedOff => format!(
                "{file} switches off {}. Take out what does that, and add {}.",
                listed(named, "and"),
                settings(named)
            ),
            Fault::NotOn => format!(
                "{file} switches off the recommended rules, and nothing switches on {}. Add {}.",
                listed(named, "or"),
                settings(named)
            ),
        });
    }
    for (kind, name) in [
        (Fault::NoBiome, "missing_dependencies"),
        (Fault::LinterOff, "disabled_linters"),
        (Fault::SwitchedOff, "disabled_rules"),
        (Fault::NotOn, "rules_not_set"),
    ] {
        let found: Vec<Value> = faults
            .iter()
            .filter(|(fault, ..)| *fault == kind)
            .map(|(_, path, rule)| match path {
                Some(path) => json!({"name": rule, WHERE: path}),
                None => json!({"name": rule}),
            })
            .collect();
        signals.insert(name.to_owned(), found.into());
    }
    Answered {
        evidence,
        signals,
        locations: faults.iter().filter_map(|(_, path, _)| path.as_deref().map(in_file)).collect(),
        ..Answered::of(Verdict::NotHeld)
    }
}

fn no_fault(
    rules: &BTreeSet<Rule>,
    open: Open,
    gates: Vec<Gate>,
    signals: Map<String, Value>,
) -> Answered {
    let on: Vec<String> = rules
        .iter()
        .map(Rule::to_string)
        .filter(|rule| !open.unnamed.contains(rule) && !open.partly_on.contains(rule))
        .collect();
    let mut evidence = vec![];
    if !on.is_empty() {
        evidence.push(format!("The settings switch on {} of Biome.", listed(&on, "and")));
    }
    if !open.partly_on.is_empty() {
        evidence.push(format!(
            "The settings switch on {} of Biome for some files only.",
            listed(&names(&open.partly_on), "and")
        ));
    }
    let mut to_judge = vec![];
    if !open.unnamed.is_empty() {
        let unnamed = names(&open.unnamed);
        evidence.push(format!(
            "The settings do not name {}, so the presets and groups of Biome decide, and those change with its version.",
            listed(&unnamed, "or")
        ));
        to_judge.push(ToJudge {
            text: format!(
                "Does Biome switch on {} by itself, and does a finding stop a change? To settle both, add {} to the settings.",
                listed(&unnamed, "and"),
                listed(&names(&open.to_add), "and")
            ),
            locations: open.to_name_in.clone(),
        });
    }
    evidence.push(LIMITS.into());
    to_judge.extend(about_gates(&open, gates));
    to_judge.extend(open.questions);
    Answered {
        evidence,
        signals,
        to_judge,
        ..Answered::of(Verdict::FoundNoFault)
    }
}

/// Whether the settings for a project, and those in the folders below it, switch
/// these rules on. The files that the settings extend are those of [`extended`].
pub fn look(
    rules: &[String],
    project: &Path,
    settings: &[File],
    extended: &[File],
    packages: &[File],
    gate_files: &[File],
) -> Result<Answered, String> {
    let rules: BTreeSet<Rule> =
        rules.iter().map(|rule| Rule::of(rule)).collect::<Result<_, _>>()?;
    let packages: Vec<Package> = packages.iter().map(Package::of).collect();
    let files = Files { settings, extended };

    let nearest = files.nearest(project);
    let mut sources: Vec<&File> = nearest.into_iter().collect();
    for file in settings.iter().filter(|file| file.path.starts_with(project)) {
        let counts = files.in_folder(folder(&file.path)).is_some_and(|one| one.path == file.path);
        if counts && sources.iter().all(|known| known.path != file.path) {
            sources.push(file);
        }
    }

    let mut faults = Faults::new();
    let mut open = Open::default();
    for source in &sources {
        look_at(&files.layers(source)?, &rules, &mut faults, &mut open)?;
    }
    if nearest.is_none() {
        let listing = listing(project, &packages);
        if sources.is_empty() && listing.clone()?.is_none() {
            let nearest = packages
                .iter()
                .filter(|package| project.starts_with(folder(package.path)))
                .max_by_key(|package| package.path.components().count())
                .or_else(|| packages.iter().find(|package| package.path.starts_with(project)));
            let path = nearest.map(|package| shown(package.path));
            faults.insert((Fault::NoBiome, path, DEPENDENCY.to_owned()));
        } else {
            // Its own defaults are for the code that no settings are for.
            for rule in &rules {
                open.unnamed.insert(rule.to_string());
                open.to_add.insert(rule.setting());
            }
            if let Ok(Some(path)) = listing {
                add(&mut open.to_name_in, in_file(&shown(path)));
            }
        }
    }

    let signals = Map::from_iter([
        ("biome_settings".to_owned(), sources.len().into()),
        ("rules".to_owned(), rules.len().into()),
        ("unnamed_rules".to_owned(), names(&open.unnamed).into()),
    ]);
    if !faults.is_empty() {
        return Ok(not_held(faults, &rules, signals));
    }
    Ok(no_fault(&rules, open, gates(gate_files, project, &packages), signals))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: &str = "suspicious/noExplicitAny";
    const BANG: &str = "style/noNonNullAssertion";
    const LISTS: &str = r#"{"devDependencies": {"@biomejs/biome": "^2.5.0"}}"#;
    const STRICT: &str = "run: bunx biome check --error-on-warnings .\n";

    fn files(texts: &[(&str, &str)]) -> Vec<File> {
        texts
            .iter()
            .map(|(path, text)| File {
                path: path.into(),
                text: Ok((*text).to_owned()),
            })
            .collect()
    }

    /// The answer about rules, for a project in this folder of a codebase with these
    /// files, and with this in a workflow.
    fn ask(
        rules: &[&str],
        project: &str,
        texts: &[(&str, &str)],
        gate: &str,
    ) -> Result<Answered, String> {
        let all = files(texts);
        let named = |wanted: &dyn Fn(&str) -> bool| -> Vec<File> {
            let chosen: Vec<(&str, &str)> = texts
                .iter()
                .filter(|(path, _)| wanted(path.rsplit('/').next().unwrap()))
                .copied()
                .collect();
            files(&chosen)
        };
        let settings = named(&|name| SETTINGS.contains(&name));
        let extended: Vec<File> = extended(&settings)
            .into_iter()
            .map(|path| {
                let text = all
                    .iter()
                    .find(|file| file.path == path)
                    .map_or(Err("No such file".to_owned()), |file| file.text.clone());
                File { path, text }
            })
            .collect();
        look(
            &rules.iter().map(|rule| (*rule).to_owned()).collect::<Vec<_>>(),
            Path::new(project),
            &settings,
            &extended,
            &named(&|name| name == PACKAGE),
            &files(&[(".github/workflows/ci.yml", gate)]),
        )
    }

    /// The answer about `noExplicitAny` at the root, where a warning stops a change.
    fn any(texts: &[(&str, &str)]) -> Result<Answered, String> {
        ask(&[ANY], "", texts, STRICT)
    }

    /// Settings with this under `linter.rules`.
    fn rules(rules: &str) -> String {
        format!(r#"{{"linter": {{"rules": {rules}}}}}"#)
    }

    /// Settings that give `noExplicitAny` this level.
    fn at(level: &str) -> String {
        rules(&format!(r#"{{"suspicious": {{"noExplicitAny": {level}}}}}"#))
    }

    fn places(answered: &Answered) -> Vec<&str> {
        answered.locations.iter().map(|place| place.path.as_str()).collect()
    }

    /// What is asked, each by its first words.
    fn asked(answered: &Answered) -> Vec<&str> {
        assert_eq!(answered.verdict, Verdict::FoundNoFault, "{:?}", answered.evidence);
        let kinds = [
            "Does Biome switch on",
            "Does something run Biome",
            "Does a warning",
            "Does a finding",
            "Is it right",
            "Does an override",
            "Is suspicious/noExplicitAny in the domain",
            "Is suspicious/noExplicitAny for another language",
        ];
        answered
            .to_judge
            .iter()
            .map(|one| *kinds.iter().find(|kind| one.text.starts_with(**kind)).unwrap())
            .collect()
    }

    #[test]
    fn a_rule_that_is_named_with_a_level_is_on() {
        for level in [
            r#""error""#,
            r#""warn""#,
            r#""on""#,
            r#"{"level": "error", "options": {}}"#,
        ] {
            let answered = any(&[("biome.json", &at(level))]).unwrap();
            assert_eq!(answered.verdict, Verdict::FoundNoFault, "{level}");
            assert_eq!(
                answered.evidence,
                [
                    "The settings switch on suspicious/noExplicitAny of Biome.",
                    "Only settings were read, so this cannot tell whether the code passes, or where the code switches a rule off."
                ]
            );
            assert_eq!(answered.to_judge, [], "{level}");
        }
    }

    #[test]
    fn a_rule_that_is_named_is_on_whatever_the_presets_say() {
        for says in [
            r#"{"recommended": false, "suspicious": {"noExplicitAny": "error"}}"#,
            r#"{"suspicious": {"preset": "none", "noExplicitAny": "error"}}"#,
        ] {
            assert_eq!(asked(&any(&[("biome.json", &rules(says))]).unwrap()), [""; 0], "{says}");
        }
    }

    #[test]
    fn what_is_switched_off_is_a_fault_that_says_what_to_add() {
        for (settings, said, signal) in [
            (
                at(r#""off""#),
                "biome.json switches off suspicious/noExplicitAny. Take out what does that, and add \"noExplicitAny\": \"error\" under linter.rules.suspicious.",
                "disabled_rules",
            ),
            (
                rules(r#"{"suspicious": "off"}"#),
                "biome.json switches off suspicious/noExplicitAny. Take out what does that, and add \"noExplicitAny\": \"error\" under linter.rules.suspicious.",
                "disabled_rules",
            ),
            (
                r#"{"linter": {"enabled": false, "rules": {"suspicious": {"noExplicitAny": "error"}}}}"#.to_owned(),
                "biome.json switches the linter of Biome off. Take \"enabled\": false out of linter, and add \"noExplicitAny\": \"error\" under linter.rules.suspicious.",
                "disabled_linters",
            ),
            (
                rules(r#"{"recommended": false}"#),
                "biome.json switches off the recommended rules, and nothing switches on suspicious/noExplicitAny. Add \"noExplicitAny\": \"error\" under linter.rules.suspicious.",
                "rules_not_set",
            ),
        ] {
            let answered = any(&[("biome.json", &settings)]).unwrap();
            assert_eq!(answered.verdict, Verdict::NotHeld, "{settings}");
            assert_eq!(answered.evidence, [said]);
            assert_eq!(places(&answered), ["biome.json"]);
            assert_eq!(answered.signals[signal], json!([{"name": ANY, "where": "biome.json"}]));
        }
    }

    #[test]
    fn presets_and_groups_leave_the_rule_for_a_person_to_name() {
        for says in [
            "{}",
            r#"{"recommended": true}"#,
            r#"{"preset": "recommended"}"#,
            r#"{"preset": "all"}"#,
            r#"{"suspicious": "error"}"#,
            r#"{"suspicious": "on", "recommended": false}"#,
            r#"{"suspicious": {"recommended": true}, "preset": "none"}"#,
            r#"{"suspicious": {"preset": "all", "recommended": false}}"#,
            r#"{"suspicious": {"noExplicitAny": null}}"#,
        ] {
            let answered = any(&[("biome.json", &rules(says))]).unwrap();
            assert_eq!(asked(&answered), ["Does Biome switch on"], "{says}");
            assert_eq!(answered.signals["unnamed_rules"], json!([ANY]));
        }
        let answered = any(&[("biome.json", "")]).unwrap();
        assert_eq!(
            answered.evidence[0],
            "The settings do not name suspicious/noExplicitAny, so the presets and groups of Biome decide, and those change with its version."
        );
        assert_eq!(
            answered.to_judge,
            [ToJudge {
                text: "Does Biome switch on suspicious/noExplicitAny by itself, and does a finding stop a change? To settle both, add \"noExplicitAny\": \"error\" under linter.rules.suspicious to the settings.".into(),
                locations: vec![in_file("biome.json")],
            }]
        );
    }

    #[test]
    fn a_preset_of_none_wins_as_it_does_in_biome() {
        for says in [
            r#"{"preset": "none"}"#,
            r#"{"preset": "none", "recommended": true}"#,
            r#"{"preset": "recommended", "recommended": false}"#,
            r#"{"suspicious": {"recommended": false}}"#,
            r#"{"suspicious": {"preset": "none", "recommended": true}}"#,
        ] {
            let answered = any(&[("biome.json", &rules(says))]).unwrap();
            assert_eq!(answered.verdict, Verdict::NotHeld, "{says}");
        }
    }

    #[test]
    fn a_domain_can_switch_a_rule_on_or_off() {
        let domain = |word: &str, rules: &str| {
            format!(r#"{{"linter": {{"domains": {{"test": "{word}"}}, "rules": {rules}}}}}"#)
        };
        let on = domain("all", r#"{"preset": "none"}"#);
        assert_eq!(asked(&any(&[("biome.json", &on)]).unwrap()), ["Does Biome switch on"]);
        let off = domain("none", r#"{"suspicious": {"noExplicitAny": "error"}}"#);
        let answered = any(&[("biome.json", &off)]).unwrap();
        assert_eq!(asked(&answered), ["Is suspicious/noExplicitAny in the domain"]);
    }

    #[test]
    fn the_linter_of_a_language_can_be_off() {
        let says = r#"{"linter": {"rules": {"suspicious": {"noExplicitAny": "error"}}}, "javascript": {"linter": {"enabled": false}}}"#;
        let answered = any(&[("biome.json", says)]).unwrap();
        assert_eq!(asked(&answered), ["Is suspicious/noExplicitAny for another language"]);
    }

    /// Settings with a level for every file, and an override that has this.
    fn with_override(level: &str, switches: &str) -> String {
        format!(
            r#"{{"linter": {{"rules": {{"suspicious": {{"noExplicitAny": "{level}"}}}}}}, "overrides": [{{{switches}}}]}}"#
        )
    }

    #[test]
    fn an_override_that_switches_the_rule_off_is_a_question() {
        for off in [
            r#""rules": {"suspicious": {"noExplicitAny": "off"}}"#,
            r#""rules": {"suspicious": "off"}"#,
            r#""enabled": false"#,
        ] {
            let settings = with_override(
                "error",
                &format!(r#""includes": ["**/*.test.ts", "tests/**"], "linter": {{{off}}}"#),
            );
            let answered = any(&[("biome.json", &settings)]).unwrap();
            assert_eq!(
                answered.to_judge,
                [ToJudge {
                    text: "Is it right that suspicious/noExplicitAny is off for some files? An override in biome.json switches it off for **/*.test.ts and tests/**.".into(),
                    locations: vec![in_file("biome.json")],
                }],
                "{off}"
            );
        }
    }

    #[test]
    fn an_override_that_leaves_the_rule_on_is_no_question() {
        for quiet in [
            r#""includes": ["a/**"], "linter": {"rules": {"preset": "none"}}"#,
            r#""includes": ["a/**"], "linter": {"rules": {"style": "off"}}"#,
            r#""includes": ["a/**"]"#,
            // It is for no file.
            r#""linter": {"enabled": false}"#,
            r#""includes": [], "linter": {"enabled": false}"#,
        ] {
            let answered = any(&[("biome.json", &with_override("error", quiet))]).unwrap();
            assert_eq!(asked(&answered), [""; 0], "{quiet}");
        }
    }

    #[test]
    fn a_rule_that_only_an_override_switches_on_is_a_question_and_no_fault() {
        let settings = with_override(
            "off",
            r#""includes": ["src/**"], "linter": {"rules": {"suspicious": {"noExplicitAny": "error"}}}"#,
        );
        let answered = any(&[("biome.json", &settings)]).unwrap();
        assert_eq!(asked(&answered), ["Does an override"]);
        assert_eq!(
            answered.evidence[0],
            "The settings switch on suspicious/noExplicitAny of Biome for some files only."
        );
        // The rule alone does not switch on a linter that is off.
        let settings = r#"{"linter": {"enabled": false}, "overrides": [{"includes": ["src/**"], "linter": {"rules": {"suspicious": {"noExplicitAny": "error"}}}}]}"#;
        assert_eq!(any(&[("biome.json", settings)]).unwrap().verdict, Verdict::NotHeld);
    }

    #[test]
    fn an_override_can_weaken_the_level() {
        let settings = with_override(
            "error",
            r#""includes": ["a/**"], "linter": {"rules": {"suspicious": {"noExplicitAny": "warn"}}}"#,
        );
        let answered = ask(&[ANY], "", &[("biome.json", &settings)], "run: biome ci").unwrap();
        assert_eq!(asked(&answered), ["Does a warning"]);
    }

    #[test]
    fn the_first_name_in_a_folder_counts() {
        for (index, first) in SETTINGS.iter().enumerate() {
            for second in &SETTINGS[index + 1..] {
                let (on, off) = (at(r#""error""#), at(r#""off""#));
                // In the order that finding them does not promise.
                let answered = any(&[(second, &off), (first, &on)]).unwrap();
                assert_eq!(answered.verdict, Verdict::FoundNoFault, "{first} {second}");
                assert_eq!(answered.signals["biome_settings"], 1);
            }
        }
    }

    #[test]
    fn a_project_takes_the_nearest_settings_around_it() {
        let texts = [
            ("biome.json", at(r#""error""#)),
            ("apps/web/biome.json", at(r#""off""#)),
            ("apps/web-old/biome.json", "not json".to_owned()),
        ];
        let texts: Vec<(&str, &str)> =
            texts.iter().map(|(path, text)| (*path, text.as_str())).collect();
        let look = |project| ask(&[ANY], project, &texts, STRICT);
        assert_eq!(look("apps/api").unwrap().verdict, Verdict::FoundNoFault);
        assert_eq!(places(&look("apps/web/ui").unwrap()), ["apps/web/biome.json"]);
        let reason = look("").unwrap_err();
        assert!(reason.starts_with("apps/web-old/biome.json cannot be used: "), "{reason}");
    }

    #[test]
    fn settings_below_a_project_are_looked_at_too() {
        let root = at(r#""error""#);
        for (below, expected) in [
            // It starts from the defaults of Biome, not from the settings around it.
            (r#"{"root": false}"#, &["Does Biome switch on"][..]),
            (r#"{"root": false, "extends": "//"}"#, &[]),
            (r#"{"extends": "//"}"#, &[]),
        ] {
            let answered = any(&[("biome.json", &root), ("a/biome.jsonc", below)]).unwrap();
            assert_eq!(asked(&answered), expected, "{below}");
            assert_eq!(answered.signals["biome_settings"], 2);
        }
        let off = r#"{"root": false, "extends": "//", "linter": {"rules": {"suspicious": {"noExplicitAny": "off"}}}}"#;
        let answered = any(&[("biome.json", &root), ("a/biome.json", off)]).unwrap();
        assert_eq!(places(&answered), ["a/biome.json"]);
    }

    #[test]
    fn settings_taken_over_from_around_are_the_nearest_ones() {
        let middle = r#"{"root": false, "linter": {"rules": {"suspicious": "off"}}}"#;
        let answered = any(&[
            ("biome.json", &at(r#""error""#)),
            ("a/biome.json", middle),
            ("a/b/biome.json", r#"{"root": false, "extends": "//"}"#),
        ])
        .unwrap();
        // Both have the fault of one file, so it is told once.
        assert_eq!(places(&answered), ["a/biome.json"]);
    }

    #[test]
    fn a_file_that_is_extended_comes_before_the_file_itself() {
        let (on, off) = (at(r#""error""#), at(r#""off""#));
        let extends = |names: &str| format!(r#"{{"extends": {names}}}"#);
        for (settings, expected) in [
            (extends(r#"["./one.json"]"#), Verdict::FoundNoFault),
            (extends(r#"["shared/on.jsonc"]"#), Verdict::FoundNoFault),
            (extends(r#"["./one.json", "./two.json"]"#), Verdict::NotHeld),
            (extends(r#"["./two.json", "./one.json"]"#), Verdict::FoundNoFault),
            (
                r#"{"extends": ["./one.json"], "linter": {"rules": {"suspicious": "off"}}}"#.into(),
                Verdict::NotHeld,
            ),
            (
                r#"{"extends": ["./two.json"], "linter": {"rules": {"suspicious": {"noExplicitAny": "warn"}}}}"#.into(),
                Verdict::FoundNoFault,
            ),
        ] {
            let answered = any(&[
                ("biome.json", &settings),
                ("one.json", &on),
                ("two.json", &off),
                ("shared/on.jsonc", &on),
            ])
            .unwrap();
            assert_eq!(answered.verdict, expected, "{settings}");
        }
        // Biome does not follow what an extended file extends.
        let answered = any(&[
            ("biome.json", &extends(r#"["./two.json"]"#)),
            ("two.json", &extends(r#"["./one.json"]"#)),
            ("one.json", &on),
        ])
        .unwrap();
        assert_eq!(asked(&answered), ["Does Biome switch on"]);
    }

    #[test]
    fn what_a_folder_below_extends_is_found_from_there() {
        let answered = any(&[
            ("biome.json", &at(r#""error""#)),
            ("a/biome.json", r#"{"root": false, "extends": ["../shared.json"]}"#),
            ("shared.json", &at(r#""error""#)),
        ])
        .unwrap();
        assert_eq!(asked(&answered), [""; 0]);
    }

    #[test]
    fn settings_that_cannot_be_used_give_no_verdict() {
        let package = "which is no file of the codebase. What is in a package cannot be read";
        for (text, why) in [
            ("{", ""),
            (r#"{"linter": {"enabled": "no"}}"#, ""),
            (
                &at(r#""loud""#),
                "it sets suspicious/noExplicitAny to \"loud\", which is not a level",
            ),
            (
                &rules(r#"{"suspicious": "loud"}"#),
                "it sets suspicious to \"loud\", which is not a level",
            ),
            (r#"{"extends": "./one.json"}"#, "its extends is not \"//\" or a list of names"),
            (
                r#"{"extends": ["@acme/lint/biome"]}"#,
                &format!("it extends '@acme/lint/biome', {package}"),
            ),
            (r#"{"extends": ["./gone.json"]}"#, ""),
            (
                r#"{"extends": ["./node_modules/lint/biome.json"]}"#,
                "it extends './node_modules/lint/biome.json', which is in a package, and packages are not part of the codebase",
            ),
            (
                r#"{"extends": ["../b.json"]}"#,
                "it extends '../b.json', which is outside the codebase",
            ),
            (
                r#"{"extends": ["/b.json"]}"#,
                "it extends '/b.json', which is outside the codebase",
            ),
            (
                r#"{"root": false}"#,
                "it is not the root of the settings, and no settings around it are, so Biome ignores it when it runs there",
            ),
            (
                r#"{"root": true, "extends": "//"}"#,
                "it extends \"//\" and says root: true, and Biome refuses both together",
            ),
        ] {
            let reason = any(&[("biome.json", text)]).unwrap_err();
            assert!(reason.contains(" cannot be used: "), "{reason}");
            assert!(reason.contains(why), "{reason}");
            assert!(!reason.contains('\n'), "{reason}");
        }
    }

    #[test]
    fn a_comment_is_only_for_the_files_that_can_have_one() {
        let text = format!("// Why\n{}", at(r#""error""#));
        assert_eq!(any(&[("biome.jsonc", &text)]).unwrap().verdict, Verdict::FoundNoFault);
        assert_eq!(
            any(&[("biome.json", &text)]).unwrap_err(),
            "biome.json cannot be used: it has a comment or a trailing comma, which only a .jsonc file can have, and Biome can ignore such a file without a word"
        );
    }

    #[test]
    fn comments_and_trailing_commas_are_taken_out_and_text_is_not() {
        for (with, without) in [
            (r#"{"a": 1, /* b, */ } // c"#, r#"{"a": 1}"#),
            ("[1, // two\n 2,\n]", "[1, 2]"),
            (r#"{"a": "// no /* no */ ,]"}"#, r#"{"a": "// no /* no */ ,]"}"#),
            (r#"{"a": "\\", "b": "\"//,}",}"#, r#"{"a": "\\", "b": "\"//,}"}"#),
            ("[[1,],]", "[[1]]"),
            ("/***/[1]", "[1]"),
            ("[\"\u{e9}\", /* \u{e9} */ ]", "[\"\u{e9}\"]"),
        ] {
            let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
            assert_eq!(read(&plain_json(with)), read(without), "{with}");
            assert_eq!(plain_json(with).lines().count(), with.lines().count());
        }
        for (wrong, why) in [
            ("[,]", "expected value"),
            ("[1,,]", "expected value"),
            ("{,}", "key must be a string"),
            ("[1 /* ", "EOF while parsing a list"),
            ("[\"a]", "EOF while parsing a string"),
            ("[1] /", "trailing characters"),
            ("{\"a\":,}", "expected value"),
        ] {
            let error = serde_json::from_str::<Value>(&plain_json(wrong)).unwrap_err().to_string();
            assert!(error.starts_with(why), "{wrong}: {error}");
        }
    }

    #[test]
    fn with_no_settings_it_matters_whether_biome_is_installed() {
        assert_eq!(asked(&any(&[(PACKAGE, LISTS)]).unwrap()), ["Does Biome switch on"]);
        let answered =
            ask(&[ANY], "a", &[(PACKAGE, "{}"), ("a/package.json", "{}")], STRICT).unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "a/package.json does not list @biomejs/biome, and there are no settings of Biome. Add @biomejs/biome to devDependencies, and a biome.json with \"noExplicitAny\": \"error\" under linter.rules.suspicious."
            ]
        );
        assert_eq!(places(&answered), ["a/package.json"]);

        let answered = any(&[]).unwrap();
        assert!(answered.evidence[0].starts_with("No package.json lists @biomejs/biome, and"));
        assert_eq!(places(&answered), [""; 0]);

        assert!(any(&[(PACKAGE, "{")]).unwrap_err().starts_with("package.json cannot be used: "));
        // It does not matter beside settings.
        assert!(any(&[(PACKAGE, "{"), ("biome.json", "{}")]).is_ok());
    }

    #[test]
    fn code_that_only_some_settings_below_are_for_is_left_to_a_person() {
        let answered = any(&[
            ("a/biome.json", &at(r#""error""#)),
            ("a/package.json", LISTS),
        ])
        .unwrap();
        assert_eq!(asked(&answered), ["Does Biome switch on"]);
    }

    #[test]
    fn a_rule_is_named_with_its_group() {
        for wrong in [
            "noExplicitAny",
            "lint/suspicious/noExplicitAny",
            "suspicious/",
            "/a",
            "a b/c",
        ] {
            assert_eq!(
                ask(&[ANY, wrong], "", &[], "").unwrap_err(),
                format!(
                    "The catalogue names a rule of biome as '{wrong}'. It has to be group/rule, such as suspicious/noExplicitAny"
                )
            );
        }
    }

    #[test]
    fn rules_with_one_fault_are_told_together() {
        let answered =
            ask(&[ANY, BANG], "", &[("biome.json", r#"{"linter": {"enabled": false}}"#)], "")
                .unwrap();
        assert_eq!(
            answered.evidence,
            [
                "biome.json switches the linter of Biome off. Take \"enabled\": false out of linter, and add \"noNonNullAssertion\": \"error\" under linter.rules.style and \"noExplicitAny\": \"error\" under linter.rules.suspicious."
            ]
        );
        assert_eq!(answered.locations.len(), 2);
    }

    /// What is asked about a rule at a level, with this gate and these scripts.
    fn left(level: &str, gate: &str, scripts: &str) -> Vec<String> {
        let package = format!(r#"{{"scripts": {scripts}}}"#);
        let texts = [
            ("biome.json", &*at(&format!("\"{level}\""))),
            (PACKAGE, &*package),
        ];
        let answered = ask(&[ANY], "", &texts, gate).unwrap();
        asked(&answered).into_iter().map(str::to_owned).collect()
    }

    #[test]
    fn lines_that_lint_with_biome_are_gates() {
        for gate in [
            "run: bunx biome check src/",
            "run: npx --yes @biomejs/biome@2.5.4 ci .",
            r#""command": "$HOME/.bun/bin/bunx biome lint","#,
            r#"{"name": "lint", "command": "./node_modules/.bin/biome check"}"#,
            "- run: bun install && pnpm exec biome --colors=off check",
        ] {
            assert_eq!(left("error", gate, "{}"), [""; 0], "{gate}");
        }
        for gate in [
            "",
            "# run: biome check",
            "- name: biome check",
            "run: biome format .",
            "run: biome check --linter-enabled=false",
            "run: biome check --linter-enabled false",
            "uses: biomejs/setup-biome@v2",
            "run: bun add -d @biomejs/biome",
        ] {
            assert_eq!(left("error", gate, "{}"), ["Does something run Biome"], "{gate}");
        }
    }

    #[test]
    fn a_gate_can_run_a_script_of_the_package() {
        let scripts = r#"{
            "lint": "biome check .", "test": "vitest && npm run lint", "format": "biome format .",
            "all": "bun run typecheck && yarn test", "typecheck": "tsc", "a": "npm run b",
            "b": "npm run a", "prebundle": "biome ci", "bundle": "tsc"
        }"#;
        for gate in [
            "run: bun run lint",
            "run: npm run --silent lint",
            "run: pnpm --filter web lint",
            "run: yarn lint",
            "run: npm test",
            "run: npm ci && npm t",
            "run: bun run all",
            "run: bun run bundle",
            r#"{"name": "test", "command": "npm test"}"#,
        ] {
            assert_eq!(left("error", gate, scripts), [""; 0], "{gate}");
        }
        for gate in [
            "run: bun run format",
            // The runner of Bun, and no script.
            "run: bun test",
            "run: npm lint",
            "run: bun run src/cli.ts lint",
            "run: npm run gone",
            // These two run each other.
            "run: npm run a",
        ] {
            assert_eq!(left("error", gate, scripts), ["Does something run Biome"], "{gate}");
        }
    }

    #[test]
    fn scripts_are_those_of_the_project_and_of_what_is_around_it() {
        let lint = r#"{"scripts": {"lint": "biome check"}}"#;
        let settings = at(r#""error""#);
        for (package, expected) in [
            (PACKAGE, &[][..]),
            ("apps/web/package.json", &[]),
            ("apps/api/package.json", &["Does something run Biome"]),
        ] {
            let texts = [("biome.json", &*settings), (package, lint)];
            let answered = ask(&[ANY], "apps/web", &texts, "run: npm run lint").unwrap();
            assert_eq!(asked(&answered), expected, "{package}");
        }
    }

    #[test]
    fn a_person_judges_whether_a_warning_stops_a_change() {
        let lint = r#"{"lint": "biome check .", "strict": "biome check --error-on-warnings"}"#;
        for level in ["warn", "on"] {
            for weak in [
                "run: biome check",
                "run: npm run lint",
                "run: biome ci --error-on-warnings --diagnostic-level=error",
            ] {
                assert_eq!(left(level, weak, lint), ["Does a warning"], "{level} {weak}");
            }
            for strong in [
                "run: biome check --error-on-warnings",
                "run: npm run strict",
                "run: npm run lint -- --error-on-warnings",
                "run: biome check\nrun: npm run strict",
            ] {
                assert_eq!(left(level, strong, lint), [""; 0], "{level} {strong}");
            }
        }
        let texts = [("biome.json", &*at(r#""warn""#))];
        assert_eq!(
            ask(&[ANY], "", &texts, "steps:\n  - run: biome ci\n").unwrap().to_judge,
            [ToJudge {
                text: "Does a warning from Biome stop a change? No line that runs it has --error-on-warnings, and the settings do not set suspicious/noExplicitAny to \"error\".".into(),
                locations: vec![Location {
                    path: ".github/workflows/ci.yml".into(),
                    line: Some(2),
                }],
            }]
        );
    }

    #[test]
    fn information_never_stops_a_change() {
        for gate in ["run: biome check", STRICT] {
            assert_eq!(left("info", gate, "{}"), ["Does a finding"], "{gate}");
        }
    }
}
