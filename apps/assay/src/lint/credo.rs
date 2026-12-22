//! The settings of Credo, in the `.credo.exs` files of a project.
//!
//! Those files are Elixir code. Nothing here runs it. The code is parsed, and
//! only what is written out in full is read. When a part that matters is worked
//! out by code, there is no telling.
//!
//! The files are put together as Credo 1.7.19 does in its `Credo.ConfigFile`,
//! with two differences. It starts at the root of the disk, and this starts at
//! the root of the codebase. It starts with its own defaults, and this knows only
//! that there are some, because they change with the version of Credo.
//!
//! What a rule is called here is a check in the words of Credo. Everything here
//! works on texts.
use super::{File, LIMITS, cannot_be_used, commands, few, listed, shown};
use crate::checks::{Answered, ToJudge};
use alloy_graph::domain::check::{Location, Verdict, WHERE};
use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, path::Path};
use tree_sitter::{Node, Parser, Tree};

/// The name that intents use for it.
pub const NAME: &str = "credo";
/// The file that holds its settings.
pub const SETTINGS: &str = ".credo.exs";
/// The file that makes a folder a project of Mix.
pub const PROJECT: &str = "mix.exs";

/// The configuration that Credo uses when a command line names none.
const CONFIGURATION: &str = "default";

/// A file of Elixir code that has no syntax errors.
struct Code<'a> {
    path: &'a Path,
    text: &'a str,
    tree: Tree,
}

impl<'a> Code<'a> {
    fn of(file: &'a File) -> Result<Self, String> {
        let text = file.text.as_ref().map_err(|why| cannot_be_used(&file.path, why))?;
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_elixir::LANGUAGE.into())
            .expect("the grammar fits this version of the parser, and both are built in");
        let tree = parser
            .parse(text, None)
            .expect("a parser with a language and no way to cancel always gives a tree");
        let code = Self {
            path: &file.path,
            text,
            tree,
        };
        if code.tree.root_node().has_error() {
            return Err(cannot_be_used(&file.path, "it has a syntax error"));
        }
        Ok(code)
    }

    fn text(&self, node: Node) -> &'a str {
        self.text.get(node.byte_range()).unwrap_or_default()
    }

    fn place(&self, node: Node) -> Location {
        Location {
            path: shown(self.path),
            line: Some(node.start_position().row as u64 + 1),
        }
    }

    /// Why there is no telling, when something else was needed here.
    fn unreadable(&self, node: Node) -> String {
        let line = node.start_position().row + 1;
        let why = if is_literal(node) {
            format!("line {line} has something that Credo does not expect there")
        } else {
            format!("line {line} holds code that cannot be read without running it")
        };
        cannot_be_used(self.path, &why)
    }

    /// What is between quotes, when nothing in it has to be worked out.
    fn quoted(&self, node: Node) -> Option<&'a str> {
        match parts(node)[..] {
            [] => Some(""),
            [only] if only.kind() == "quoted_content" => Some(self.text(only)),
            _ => None,
        }
    }

    /// The name that an atom or the key of a pair stands for. There is none for
    /// another literal, and it fails for code.
    fn atom(&self, node: Node) -> Result<Option<&'a str>, String> {
        let name = match node.kind() {
            "alias" => Some(self.text(node)),
            "atom" => Some(self.text(node).trim_start_matches(':')),
            "keyword" => Some(self.text(node).trim_end().trim_end_matches(':')),
            "quoted_atom" | "quoted_keyword" => self.quoted(node),
            _ if is_literal(node) => return Ok(None),
            _ => None,
        };
        let name = name.ok_or_else(|| self.unreadable(node))?;
        Ok(Some(name.trim_start_matches("Elixir.")))
    }

    /// The values of a map by their atoms. A key of another kind is left out.
    fn map<'t>(&self, map: Node<'t>) -> Result<Vec<(&'a str, Node<'t>)>, String> {
        let mut fields = vec![];
        if map.kind() != "map" {
            return Err(self.unreadable(map));
        }
        for content in parts(map) {
            // A struct has its name here.
            if content.kind() != "map_content" {
                return Err(self.unreadable(content));
            }
            for part in parts(content) {
                let pairs = if part.kind() == "keywords" {
                    parts(part)
                } else {
                    vec![part]
                };
                for pair in pairs {
                    let (key, value) = self.pair(pair)?;
                    fields.extend(self.atom(key)?.map(|name| (name, value)));
                }
            }
        }
        Ok(fields)
    }

    /// The two sides of `key: value` or `key => value`.
    fn pair<'t>(&self, node: Node<'t>) -> Result<(Node<'t>, Node<'t>), String> {
        let (key, value) = match node.kind() {
            "pair" => ("key", "value"),
            "binary_operator"
                if node
                    .child_by_field_name("operator")
                    .is_some_and(|operator| operator.kind() == "=>") =>
            {
                ("left", "right")
            }
            _ => return Err(self.unreadable(node)),
        };
        node.child_by_field_name(key)
            .zip(node.child_by_field_name(value))
            .ok_or_else(|| self.unreadable(node))
    }

    /// A list of rules. Something else that is written out in full is no list to
    /// Credo either.
    fn entries(&self, list: Option<Node>) -> Result<Option<Vec<Entry>>, String> {
        let Some(list) = list else { return Ok(None) };
        if list.kind() != "list" {
            return if is_literal(list) {
                Ok(None)
            } else {
                Err(self.unreadable(list))
            };
        }
        let mut entries = vec![];
        for item in parts(list) {
            match item.kind() {
                "tuple" => match parts(item)[..] {
                    [name] => entries.push(self.entry(item, name, None)?),
                    [name, says] => entries.push(self.entry(item, name, Some(says))?),
                    _ => return Err(self.unreadable(item)),
                },
                // A list can end in pairs, which are tuples too.
                "keywords" => {
                    for pair in parts(item) {
                        let (name, says) = self.pair(pair)?;
                        entries.push(self.entry(pair, name, Some(says))?);
                    }
                }
                _ => return Err(self.unreadable(item)),
            }
        }
        Ok(Some(entries))
    }

    /// One rule, and what is said of it: `false`, or its params.
    fn entry(&self, whole: Node, name: Node, says: Option<Node>) -> Result<Entry, String> {
        let params = match says {
            Some(says) if !is_literal(says) => return Err(self.unreadable(says)),
            Some(says) if says.kind() == "list" => {
                parts(says).into_iter().filter(|part| part.kind() == "keywords").collect()
            }
            Some(says) if says.kind() == "keywords" => vec![says],
            _ => vec![],
        };
        // Code in the params does not matter, so a pair that is odd is left out.
        let status = params
            .into_iter()
            .flat_map(parts)
            .filter_map(|pair| self.pair(pair).ok())
            .find(|(key, _)| self.atom(*key) == Ok(Some("exit_status")));
        Ok(Entry {
            name: self.atom(name)?.ok_or_else(|| self.unreadable(name))?.to_owned(),
            on: says.is_none_or(|says| self.text(says) != "false"),
            lets_pass: status.is_some_and(|(_, value)| self.text(value) == "0"),
            place: self.place(whole),
        })
    }

    /// What the configuration with the name that counts says. A file without one
    /// says nothing.
    fn says(&self) -> Result<Says, String> {
        let expressions = parts(self.tree.root_node());
        let Some(value) = expressions.last() else {
            return Ok(Says::default());
        };
        let Some(configurations) = last(&self.map(*value)?, "configs") else {
            return Ok(Says::default());
        };
        // One map stands for a list with only that map.
        let configurations = match configurations.kind() {
            "list" => parts(configurations),
            "nil" => vec![],
            _ => vec![configurations],
        };
        for configuration in configurations {
            let fields = self.map(configuration)?;
            let Some(name) = last(&fields, "name") else {
                continue;
            };
            if !is_literal(name) || (name.kind() == "string" && self.quoted(name).is_none()) {
                return Err(self.unreadable(name));
            }
            // The first one of the name counts.
            if name.kind() == "string" && self.quoted(name) == Some(CONFIGURATION) {
                if last(&fields, "checks").is_some()
                    && let Some(renames) = expressions.iter().find(|node| self.renames(**node))
                {
                    return Err(self.unreadable(*renames));
                }
                return self.configuration(&fields);
            }
        }
        Ok(Says::default())
    }

    /// Whether this makes a name stand for another module in the code after it.
    fn renames(&self, node: Node) -> bool {
        let calls = |name| {
            node.child_by_field_name("target")
                .is_some_and(|target| self.text(target) == name)
        };
        node.kind() == "call"
            && (calls("alias") || (calls("require") && self.text(node).contains("as:")))
    }

    fn configuration(&self, fields: &[(&str, Node)]) -> Result<Says, String> {
        let strict = match last(fields, "strict") {
            Some(value) if !is_literal(value) => return Err(self.unreadable(value)),
            Some(value) if value.kind() == "boolean" => Some(self.text(value) == "true"),
            _ => None,
        };
        let mut says = Says {
            strict,
            ..Says::default()
        };
        match last(fields, "checks") {
            Some(checks) if checks.kind() == "map" => {
                let checks = self.map(checks)?;
                says.enabled = self.entries(last(&checks, "enabled"))?;
                // Credo does not look at these beside `enabled:`.
                if says.enabled.is_none() {
                    says.extra = self.entries(last(&checks, "extra"))?.unwrap_or_default();
                }
                says.disabled = self.entries(last(&checks, "disabled"))?.unwrap_or_default();
            }
            checks => says.extra = self.entries(checks)?.unwrap_or_default(),
        }
        Ok(says)
    }

    /// Whether a project lists Credo among its dependencies, as
    /// `{:credo, "~> 1.7"}` or as `credo: "~> 1.7"`.
    fn lists_credo(&self) -> bool {
        let mut left = vec![self.tree.root_node()];
        while let Some(node) = left.pop() {
            let within = parts(node);
            let listed = match (node.kind(), &within[..]) {
                ("tuple", [name, _, ..]) => self.text(*name) == ":credo",
                ("pair", [name, version]) => {
                    self.atom(*name) == Ok(Some(NAME)) && version.kind() == "string"
                }
                _ => false,
            };
            if listed {
                return true;
            }
            left.extend(within);
        }
        false
    }
}

/// What a piece of code is made of, without its comments.
fn parts(node: Node) -> Vec<Node> {
    node.named_children(&mut node.walk())
        .filter(|part| part.kind() != "comment")
        .collect()
}

/// Whether something is written out in full, at least on its outside.
fn is_literal(node: Node) -> bool {
    match node.kind() {
        "alias" | "atom" | "boolean" | "char" | "float" | "integer" | "keywords" | "list"
        | "map" | "nil" | "tuple" => true,
        "charlist" | "quoted_atom" | "string" => {
            parts(node).iter().all(|part| part.kind() != "interpolation")
        }
        _ => false,
    }
}

/// The value of a key. The last one counts, as it does in Elixir.
fn last<'t>(fields: &[(&str, Node<'t>)], name: &str) -> Option<Node<'t>> {
    fields.iter().rev().find(|(key, _)| *key == name).map(|(_, value)| *value)
}

/// A rule in a list of rules.
#[derive(Clone)]
struct Entry {
    name: String,
    on: bool,
    /// Whether Credo passes in spite of what this rule finds.
    lets_pass: bool,
    place: Location,
}

/// What one file says.
#[derive(Default)]
struct Says {
    /// Put in place of every rule before it, those of Credo too.
    enabled: Option<Vec<Entry>>,
    extra: Vec<Entry>,
    disabled: Vec<Entry>,
    strict: Option<bool>,
}

/// What the files of one project say together.
#[derive(Default)]
struct Settings {
    /// The rules that are named, on or off.
    entries: Vec<Entry>,
    /// The file that put its list in place of the defaults of Credo.
    enabled_in: Option<String>,
    strict: bool,
}

impl Settings {
    fn of(files: &[&File]) -> Result<Self, String> {
        let mut settings = Self::default();
        for file in files {
            let says = Code::of(file)?.says()?;
            if let Some(enabled) = says.enabled {
                settings.entries = enabled;
                settings.enabled_in = Some(shown(&file.path));
            }
            settings.put(says.extra);
            settings
                .put(says.disabled.into_iter().map(|entry| Entry { on: false, ..entry }).collect());
            settings.strict = says.strict.unwrap_or(settings.strict);
        }
        Ok(settings)
    }

    /// Put entries in place of those that name the same rules.
    fn put(&mut self, entries: Vec<Entry>) {
        self.entries.retain(|old| entries.iter().all(|new| new.name != old.name));
        self.entries.extend(entries);
    }

    /// What is said of a rule. Credo runs each entry of a list, so one that is on
    /// is enough.
    fn entry(&self, rule: &str) -> Option<&Entry> {
        let named = || self.entries.iter().filter(|entry| entry.name == rule);
        named().find(|entry| entry.on).or_else(|| named().next_back())
    }
}

/// Where a project of Mix gets what it does with Credo.
#[derive(PartialEq)]
enum Source<'a> {
    /// From these files, the later over the earlier.
    Files(Vec<&'a Path>),
    /// From Credo alone, which this file lists.
    Defaults(&'a Path),
    /// Nowhere, because no file lists Credo. This is the outermost.
    Missing(&'a Path),
}

fn folder(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new(""))
}

/// The files with settings for a project in this folder, in the order that Credo
/// puts them together.
fn settings_for<'a>(place: &Path, settings: &'a [File]) -> Vec<&'a File> {
    let mut around: Vec<&Path> = place.ancestors().collect();
    around.reverse();
    around
        .into_iter()
        .flat_map(|folder| [folder.join(SETTINGS), folder.join("config").join(SETTINGS)])
        .filter_map(|path| settings.iter().find(|file| file.path == path))
        .collect()
}

/// Where a project with no settings gets Credo from.
fn dependency<'a>(place: &Path, mixes: &'a [File]) -> Result<Source<'a>, String> {
    let mut around: Vec<&File> =
        mixes.iter().filter(|mix| place.starts_with(folder(&mix.path))).collect();
    around.sort_by_key(|mix| mix.path.components().count());
    let mut unread = None;
    for mix in &around {
        match Code::of(mix) {
            Ok(code) if code.lists_credo() => return Ok(Source::Defaults(&mix.path)),
            Ok(_) => {}
            Err(why) => unread = Some(why),
        }
    }
    match (unread, around.first()) {
        (Some(why), _) => Err(why),
        (None, Some(outermost)) => Ok(Source::Missing(&outermost.path)),
        (None, None) => unreachable!("the project itself has such a file"),
    }
}

/// What is wrong, in the order it is told.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    NoCredo,
    SwitchedOff,
    NotListed,
}

/// One fault, in this file and on this line, about this rule.
type Faults = BTreeSet<(Fault, String, Option<u64>, String)>;

/// The entry that switches a rule on.
fn entry_for(rule: &String) -> String {
    format!("{{{rule}, []}}")
}

fn not_held(faults: Faults, mut signals: Map<String, Value>) -> Answered {
    let paths = |kind: Fault| -> BTreeSet<String> {
        faults
            .iter()
            .filter(|(fault, ..)| *fault == kind)
            .map(|(_, path, ..)| path.clone())
            .collect()
    };
    let rules = |kind: Fault, place: &str| -> Vec<String> {
        let rules: BTreeSet<&String> = faults
            .iter()
            .filter(|(fault, path, ..)| *fault == kind && path == place)
            .map(|(.., rule)| rule)
            .collect();
        rules.into_iter().cloned().collect()
    };
    let entries = |rules: &[String]| {
        let entries: Vec<String> = rules.iter().map(entry_for).collect();
        listed(&entries, "and")
    };
    let mut evidence = vec![];
    let missing: Vec<String> = paths(Fault::NoCredo).into_iter().collect();
    if !missing.is_empty() {
        let does = if missing.len() == 1 { "does" } else { "do" };
        evidence.push(format!(
            "{} {does} not list credo as a dependency. Add {{:credo, \"~> 1.7\", only: [:dev, :test], runtime: false}} to the dependencies.",
            few(missing)
        ));
    }
    for path in paths(Fault::SwitchedOff) {
        let rules = rules(Fault::SwitchedOff, &path);
        evidence.push(format!(
            "{path} switches off {}. Take out what does that, and add {} to the checks.",
            listed(&rules, "and"),
            entries(&rules)
        ));
    }
    for path in paths(Fault::NotListed) {
        let rules = rules(Fault::NotListed, &path);
        evidence.push(format!(
            "{path} has a list under enabled:, which takes the place of the defaults of Credo, and {} is not on it. Add {} to that list.",
            listed(&rules, "or"),
            entries(&rules)
        ));
    }
    for (kind, name) in [
        (Fault::NoCredo, "missing_dependencies"),
        (Fault::SwitchedOff, "disabled_rules"),
        (Fault::NotListed, "rules_not_set"),
    ] {
        let found: Vec<Value> = faults
            .iter()
            .filter(|(fault, ..)| *fault == kind)
            .map(|(_, path, line, rule)| {
                let place = line.map_or_else(|| path.clone(), |line| format!("{path}:{line}"));
                json!({"name": rule, WHERE: place})
            })
            .collect();
        signals.insert(name.to_owned(), found.into());
    }
    Answered {
        evidence,
        signals,
        locations: faults.into_iter().map(|(_, path, line, _)| Location { path, line }).collect(),
        ..Answered::of(Verdict::NotHeld)
    }
}

/// A line that runs Credo.
struct Gate {
    place: Location,
    strict: bool,
}

/// What comes after `credo` on a line that has Credo check the code. The word
/// has to come right after `mix`, or a program with a name that ends in that, or
/// after `mix do`.
fn arguments<'l>(words: &'l [&'l str]) -> Option<&'l [&'l str]> {
    /// Commands of Credo that check nothing.
    const OTHERS: [&str; 7] = [
        "categories",
        "explain",
        "gen.check",
        "gen.config",
        "help",
        "info",
        "version",
    ];
    words.iter().enumerate().filter(|(_, word)| **word == NAME).find_map(|(at, _)| {
        let before = &words[..at];
        let runs = before.last().is_some_and(|word| word.ends_with("mix"))
            || before.windows(2).any(|pair| pair[0].ends_with("mix") && pair[1] == "do");
        let after = &words[at + 1..];
        (runs && after.first().is_none_or(|word| !OTHERS.contains(word))).then_some(after)
    })
}

/// The lines that run Credo in the files that say what runs on every change.
fn gates(files: &[File]) -> Vec<Gate> {
    commands(files)
        .filter(|(_, line)| {
            // What a step is called is not what it does.
            let line = line.trim_start_matches("- ");
            !["name:", "\"name\":"].iter().any(|key| line.starts_with(key))
        })
        .filter_map(|(place, line)| {
            let words: Vec<&str> = line
                .split(|c: char| c.is_whitespace() || "\"'`,;|&()[]{}".contains(c))
                .filter(|word| !word.is_empty())
                .collect();
            let strict = arguments(&words)?
                .iter()
                .any(|word| ["--strict", "--all-priorities", "-A"].contains(word));
            Some(Gate { place, strict })
        })
        .collect()
}

/// What settings cannot show about where Credo runs. It is never a fault,
/// because the gate can be somewhere that is not looked in.
fn about_gates(always_strict: bool, gates: Vec<Gate>) -> Option<ToJudge> {
    if gates.is_empty() {
        return Some(ToJudge {
            text: "Does something run Credo on every change? No line with mix credo was found in .github/workflows or .hone-gates.json.".into(),
            locations: vec![],
        });
    }
    if always_strict || gates.iter().any(|gate| gate.strict) {
        return None;
    }
    Some(ToJudge {
        text: "Are findings of low priority reported? No line that runs Credo has --strict, and the settings do not have strict: true.".into(),
        locations: gates.into_iter().map(|gate| gate.place).collect(),
    })
}

/// What the settings leave open when nothing is wrong in them.
#[derive(Default)]
struct Open<'a> {
    /// Rules that only the defaults of Credo decide about.
    unnamed: BTreeSet<&'a String>,
    /// Where those can be named.
    to_name_in: Vec<Location>,
    /// Rules that let Credo pass, and where that is said.
    lets_pass: Vec<(&'a String, Location)>,
}

impl Open<'_> {
    fn to_judge(&self) -> (Option<ToJudge>, Option<ToJudge>) {
        let unnamed = (!self.unnamed.is_empty()).then(|| {
            let entries: Vec<String> = self.unnamed.iter().map(|rule| entry_for(rule)).collect();
            ToJudge {
                text: format!(
                    "Do the defaults of Credo switch on {}? To settle it, add {} to the checks in .credo.exs.",
                    listed(&owned(&self.unnamed), "and"),
                    listed(&entries, "and")
                ),
                locations: self.to_name_in.clone(),
            }
        });
        let lets_pass = (!self.lets_pass.is_empty()).then(|| {
            let rules = self.lets_pass.iter().map(|(rule, _)| *rule).collect();
            ToJudge {
                text: format!(
                    "Does a finding of {} stop a change? The settings give exit_status: 0, so Credo passes in spite of it.",
                    listed(&owned(&rules), "or")
                ),
                locations: self.lets_pass.iter().map(|(_, place)| place.clone()).collect(),
            }
        });
        (unnamed, lets_pass)
    }
}

fn owned(rules: &BTreeSet<&String>) -> Vec<String> {
    rules.iter().map(|rule| (*rule).clone()).collect()
}

fn no_fault(
    rules: &BTreeSet<&String>,
    open: &Open,
    about_gates: Option<ToJudge>,
    signals: Map<String, Value>,
) -> Answered {
    let mut evidence = vec![];
    let on = owned(&rules.difference(&open.unnamed).copied().collect());
    if !on.is_empty() {
        evidence.push(format!(
            "The settings of every Mix project switch on {} of Credo.",
            listed(&on, "and")
        ));
    }
    if !open.unnamed.is_empty() {
        evidence.push(format!(
            "The settings do not name {}, so the defaults of Credo decide, and those change with its version.",
            listed(&owned(&open.unnamed), "or")
        ));
    }
    evidence.push(LIMITS.into());
    let (unnamed, lets_pass) = open.to_judge();
    Answered {
        evidence,
        signals,
        to_judge: [unnamed, about_gates, lets_pass].into_iter().flatten().collect(),
        ..Answered::of(Verdict::FoundNoFault)
    }
}

/// Whether the settings of the Mix projects in a folder and below it switch
/// these rules on.
pub fn look(
    rules: &[String],
    project: &Path,
    settings: &[File],
    mixes: &[File],
    gate_files: &[File],
) -> Result<Answered, String> {
    let rules: BTreeSet<&String> = rules.iter().collect();
    // The apps of an umbrella most often have one source, and it is told once.
    let mut sources: Vec<(Source, Settings)> = vec![];
    let mut projects: u64 = 0;
    for mix in mixes.iter().filter(|mix| mix.path.starts_with(project)) {
        projects += 1;
        let place = folder(&mix.path);
        let files = settings_for(place, settings);
        let source = if files.is_empty() {
            dependency(place, mixes)?
        } else {
            Source::Files(files.iter().map(|file| file.path.as_path()).collect())
        };
        if sources.iter().all(|(known, _)| *known != source) {
            sources.push((source, Settings::of(&files)?));
        }
    }
    if projects == 0 {
        return Ok(Answered::of(Verdict::DoesNotApply));
    }

    let mut faults = Faults::new();
    let mut open = Open::default();
    for (source, settings) in &sources {
        let to_name_in = match source {
            Source::Files(files) => files.last().copied().expect("not empty, checked above"),
            Source::Defaults(mix) => mix,
            Source::Missing(mix) => {
                faults.insert((Fault::NoCredo, shown(mix), None, NAME.to_owned()));
                continue;
            }
        };
        for rule in &rules {
            match (settings.entry(rule), &settings.enabled_in) {
                (Some(entry), _) if !entry.on => {
                    let Location { path, line } = entry.place.clone();
                    faults.insert((Fault::SwitchedOff, path, line, (*rule).clone()));
                }
                (Some(entry), _) => {
                    let said = (*rule, entry.place.clone());
                    if entry.lets_pass && !open.lets_pass.contains(&said) {
                        open.lets_pass.push(said);
                    }
                }
                (None, Some(path)) => {
                    faults.insert((Fault::NotListed, path.clone(), None, (*rule).clone()));
                }
                (None, None) => {
                    open.unnamed.insert(rule);
                    let place = Location {
                        path: shown(to_name_in),
                        line: None,
                    };
                    if !open.to_name_in.contains(&place) {
                        open.to_name_in.push(place);
                    }
                }
            }
        }
    }

    let signals = Map::from_iter([
        ("mix_projects".to_owned(), projects.into()),
        ("rules".to_owned(), rules.len().into()),
        ("unnamed_rules".to_owned(), owned(&open.unnamed).into()),
    ]);
    if !faults.is_empty() {
        return Ok(not_held(faults, signals));
    }
    let always_strict = sources.iter().all(|(_, settings)| settings.strict);
    Ok(no_fault(&rules, &open, about_gates(always_strict, gates(gate_files)), signals))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: &str = "Credo.Check.Readability.PredicateFunctionNames";
    const INSPECT: &str = "Credo.Check.Warning.IoInspect";
    const MIX: &str = "defmodule App.MixProject do\n  defp deps do\n    [\n      # What checks the code.\n      {:credo, \"~> 1.7\", only: [:dev, :test], runtime: false}\n    ]\n  end\nend\n";
    const NO_CREDO: &str = "defmodule App.MixProject do\n  # {:credo, \"~> 1.7\"}\n  def cli, do: [preferred_envs: [credo: :test]]\n  defp deps, do: [{:jason, \"~> 1.4\"}]\nend\n";
    const STRICT: &str = "run: mix credo --strict\n";

    fn files(texts: &[(&str, &str)]) -> Vec<File> {
        texts
            .iter()
            .map(|(path, text)| File {
                path: path.into(),
                text: Ok((*text).to_owned()),
            })
            .collect()
    }

    /// Settings with this in the configuration that counts, after its name.
    fn config(fields: &str) -> String {
        format!("%{{\n  configs: [\n    %{{name: \"default\", {fields}}}\n  ]\n}}\n")
    }

    /// What is said of two rules in a codebase with these files, whose gate runs
    /// Credo with `--strict`.
    fn both(texts: &[(&str, &str)]) -> Result<Answered, String> {
        let (mixes, settings): (Vec<_>, Vec<_>) =
            texts.iter().partition(|(path, _)| path.ends_with(PROJECT));
        look(
            &[NAMES.to_owned(), INSPECT.to_owned()],
            Path::new(""),
            &files(&settings),
            &files(&mixes),
            &files(&[(".github/workflows/ci.yml", STRICT)]),
        )
    }

    /// The same for a codebase with one project and these settings.
    fn one(settings: &str) -> Result<Answered, String> {
        both(&[("mix.exs", MIX), (".credo.exs", settings)])
    }

    /// The places of an answer, as "path" or "path:line".
    fn places(locations: &[Location]) -> Vec<String> {
        locations
            .iter()
            .map(|place| match place.line {
                Some(line) => format!("{}:{line}", place.path),
                None => place.path.clone(),
            })
            .collect()
    }

    /// Which of the two rules are on, off, not on a list that needs them, and left
    /// to the defaults, as the first letter of each.
    fn told(answered: &Answered) -> String {
        let named = |signal: &str, rule: &str| {
            answered
                .signals
                .get(signal)
                .and_then(Value::as_array)
                .is_some_and(|items| items.iter().any(|item| item["name"] == rule))
        };
        let unnamed = answered.signals["unnamed_rules"].as_array().unwrap();
        [NAMES, INSPECT]
            .into_iter()
            .map(|rule| match () {
                () if named("disabled_rules", rule) => 'o',
                () if named("rules_not_set", rule) => 'n',
                () if unnamed.iter().any(|name| name == rule) => 'd',
                () => 'y',
            })
            .collect()
    }

    #[test]
    fn rules_that_are_named_and_on_leave_nothing_to_find() {
        let answered =
            one(&config(&format!("checks: %{{enabled: [{{{NAMES}, []}}, {{{INSPECT}}}]}}")))
                .unwrap();
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(
            answered.evidence,
            [
                "The settings of every Mix project switch on Credo.Check.Readability.PredicateFunctionNames and Credo.Check.Warning.IoInspect of Credo.",
                "Only settings were read, so this cannot tell whether the code passes, or where the code switches a rule off."
            ]
        );
        assert_eq!(answered.to_judge, []);
        assert_eq!(
            Value::from(answered.signals),
            json!({"mix_projects": 1, "rules": 2, "unnamed_rules": []})
        );
    }

    #[test]
    fn checks_can_be_written_in_every_way_that_credo_takes() {
        // y: on, o: off, n: not on the list under enabled, d: left to defaults.
        // The first letter is for NAMES and the second for INSPECT.
        for (checks, expected) in [
            // A list adds to what was there.
            ("[{NAMES, []}, {INSPECT, false}]", "yo"),
            ("[{NAMES}, {INSPECT, priority: :high}]", "yy"),
            ("[{NAMES, [priority: :low]},]", "yd"),
            ("[]", "dd"),
            ("nil", "dd"),
            // So does extra in a map.
            ("%{extra: [{NAMES, []}]}", "yd"),
            ("%{extra: [{NAMES, []}], disabled: [{INSPECT, []}]}", "yo"),
            ("%{:extra => [{NAMES, []}], \"extra\" => [{INSPECT, []}]}", "yd"),
            ("%{\"extra\": [{NAMES, []}]}", "yd"),
            ("%{disabled: [{NAMES}]}", "od"),
            ("%{}", "dd"),
            ("%{enabled: nil, extra: nil, disabled: nil}", "dd"),
            // A list under enabled is the whole list, and extra beside it is
            // not looked at.
            ("%{enabled: [{NAMES, []}]}", "yn"),
            ("%{enabled: []}", "nn"),
            ("%{enabled: [{NAMES, []}], extra: [{INSPECT, []}]}", "yn"),
            ("%{enabled: [{NAMES, []}, {INSPECT, []}], disabled: [{INSPECT, []}]}", "yo"),
            ("%{enabled: [{NAMES, false}, {INSPECT, []}]}", "oy"),
            // Within one list each entry runs, and between two the later counts.
            ("[{NAMES, false}, {NAMES, []}, {INSPECT, []}, {INSPECT, false}]", "yy"),
            ("%{extra: [{NAMES, []}], disabled: [{NAMES, false}]}", "od"),
            // Other ways to write the same names.
            ("[{Elixir.NAMES, []}, {:\"Elixir.INSPECT\", []}]", "yy"),
            // A name that only looks like it.
            ("%{enabled: [{NAMES.Strict, []}, {PredicateFunctionNames, []}]}", "nn"),
            // Comments and commas at the end.
            (
                "%{enabled: [\n# {INSPECT, []},\n{NAMES, # why\n []}, # so\n], # the end\n}",
                "yn",
            ),
        ] {
            let checks = checks.replace("NAMES", NAMES).replace("INSPECT", INSPECT);
            let answered = one(&config(&format!("checks: {checks}"))).unwrap();
            assert_eq!(told(&answered), expected, "{checks}");
            let fault = expected.contains(['o', 'n']);
            assert_eq!(answered.verdict == Verdict::NotHeld, fault, "{checks}");
        }
    }

    #[test]
    fn what_is_wrong_is_told_with_the_file_and_the_entry_to_add() {
        let answered =
            one(&config(&format!("checks: %{{\n  enabled: [\n    {{{NAMES}, false}}\n  ]}}")))
                .unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                ".credo.exs switches off Credo.Check.Readability.PredicateFunctionNames. Take out what does that, and add {Credo.Check.Readability.PredicateFunctionNames, []} to the checks.",
                ".credo.exs has a list under enabled:, which takes the place of the defaults of Credo, and Credo.Check.Warning.IoInspect is not on it. Add {Credo.Check.Warning.IoInspect, []} to that list."
            ]
        );
        assert_eq!(places(&answered.locations), [".credo.exs:5", ".credo.exs"]);
        assert_eq!(
            Value::from(answered.signals),
            json!({
                "mix_projects": 1,
                "rules": 2,
                "unnamed_rules": [],
                "missing_dependencies": [],
                "disabled_rules": [{"name": NAMES, "where": ".credo.exs:5"}],
                "rules_not_set": [{"name": INSPECT, "where": ".credo.exs"}],
            })
        );
    }

    #[test]
    fn a_rule_that_no_file_names_is_left_to_a_person() {
        let named = config(&format!("strict: true, checks: [{{{INSPECT}, []}}]"));
        let answered = one(&named).unwrap();
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(
            answered.evidence[..2],
            [
                "The settings of every Mix project switch on Credo.Check.Warning.IoInspect of Credo.",
                "The settings do not name Credo.Check.Readability.PredicateFunctionNames, so the defaults of Credo decide, and those change with its version."
            ]
        );
        assert_eq!(
            answered.to_judge,
            [ToJudge {
                text: "Do the defaults of Credo switch on Credo.Check.Readability.PredicateFunctionNames? To settle it, add {Credo.Check.Readability.PredicateFunctionNames, []} to the checks in .credo.exs.".into(),
                locations: vec![Location { path: ".credo.exs".into(), line: None }],
            }]
        );
        assert_eq!(answered.signals["unnamed_rules"], json!([NAMES]));
    }

    #[test]
    fn a_file_without_the_configuration_that_counts_changes_nothing() {
        for text in [
            "",
            "# nothing yet\n",
            "%{}",
            "%{configs: nil}",
            "%{configs: []}",
            "%{configs: [%{checks: %{enabled: []}}]}",
            "%{configs: [%{name: \"strict\", checks: %{enabled: []}}]}",
            "%{configs: [%{name: :default, checks: %{enabled: []}}]}",
        ] {
            assert_eq!(told(&one(text).unwrap()), "dd", "{text}");
        }
    }

    #[test]
    fn the_first_configuration_of_the_name_counts() {
        let text = format!(
            "%{{configs: [%{{name: \"ci\"}}, %{{name: \"default\", checks: [{{{NAMES}, []}}]}}, %{{name: \"default\", checks: %{{enabled: []}}}}, other()]}}"
        );
        assert_eq!(told(&one(&text).unwrap()), "yd");
        // One map stands for a list of one.
        assert_eq!(
            told(&one("%{configs: %{name: \"default\", checks: %{enabled: []}}}").unwrap()),
            "nn"
        );
    }

    #[test]
    fn a_later_file_goes_over_an_earlier_one() {
        let on = config(&format!("checks: %{{enabled: [{{{NAMES}, []}}, {{{INSPECT}, []}}]}}"));
        let off = config(&format!("checks: [{{{NAMES}, false}}]"));
        let extra = config(&format!("checks: %{{extra: [{{{NAMES}, []}}]}}"));
        let none = config("checks: %{enabled: []}");
        let other = "%{configs: [%{name: \"ci\", checks: %{enabled: []}}]}";
        for (files, expected, found_in) in [
            (
                &[(".credo.exs", &*on), ("config/.credo.exs", &*off)][..],
                "oy",
                "config/.credo.exs:3",
            ),
            (&[(".credo.exs", &off), ("config/.credo.exs", &on)], "yy", ""),
            // Adding to a list leaves the rest of it as the whole list.
            (&[(".credo.exs", &none), ("config/.credo.exs", &extra)], "yn", ".credo.exs"),
            (&[(".credo.exs", &on), ("config/.credo.exs", other)], "yy", ""),
        ] {
            // The order in which they are found does not matter.
            for reversed in [false, true] {
                let mut files = files.to_vec();
                if reversed {
                    files.reverse();
                }
                files.push(("mix.exs", MIX));
                let answered = both(&files).unwrap();
                assert_eq!(told(&answered), expected);
                assert_eq!(places(&answered.locations).join(" "), found_in);
            }
        }
    }

    #[test]
    fn an_umbrella_is_told_once_and_an_app_with_its_own_file_again() {
        let none = config("checks: %{enabled: []}");
        let on = config(&format!("checks: [{{{NAMES}, []}}, {{{INSPECT}, []}}]"));
        let umbrella = [
            ("mix.exs", MIX),
            ("apps/a/mix.exs", NO_CREDO),
            ("apps/b/mix.exs", NO_CREDO),
        ];
        let answered = both(&[&umbrella[..], &[(".credo.exs", &none)]].concat()).unwrap();
        assert_eq!(places(&answered.locations), [".credo.exs", ".credo.exs"]);
        assert_eq!(answered.evidence.len(), 1);
        assert_eq!(answered.signals["mix_projects"], 3);

        // The file of an app goes over that of the umbrella, for that app.
        let answered = both(
            &[
                &umbrella[..],
                &[(".credo.exs", &on), ("apps/b/.credo.exs", &none)],
            ]
            .concat(),
        )
        .unwrap();
        assert_eq!(places(&answered.locations), ["apps/b/.credo.exs", "apps/b/.credo.exs"]);
        let answered = both(
            &[
                &umbrella[..],
                &[(".credo.exs", &none), ("apps/b/.credo.exs", &on)],
            ]
            .concat(),
        )
        .unwrap();
        // Adding to the list of the umbrella is enough for that app.
        assert_eq!(places(&answered.locations), [".credo.exs", ".credo.exs"]);

        // With no settings, one that lists Credo is enough for the apps in it.
        let answered = both(&umbrella).unwrap();
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(places(&answered.to_judge[0].locations), ["mix.exs"]);
        assert_eq!(answered.to_judge.len(), 1);
    }

    #[test]
    fn projects_that_stand_alone_are_told_apart() {
        let on = config(&format!("checks: [{{{NAMES}, []}}, {{{INSPECT}, []}}]"));
        let answered = both(&[
            ("api/mix.exs", MIX),
            ("api/.credo.exs", &on),
            ("tools/gen/mix.exs", NO_CREDO),
            ("web/mix.exs", NO_CREDO),
            ("web/assets/mix.exs", NO_CREDO),
        ])
        .unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "tools/gen/mix.exs and web/mix.exs do not list credo as a dependency. Add {:credo, \"~> 1.7\", only: [:dev, :test], runtime: false} to the dependencies."
            ]
        );
        assert_eq!(places(&answered.locations), ["tools/gen/mix.exs", "web/mix.exs"]);
        assert_eq!(
            answered.signals["missing_dependencies"],
            json!([
                {"name": "credo", "where": "tools/gen/mix.exs"},
                {"name": "credo", "where": "web/mix.exs"},
            ])
        );
    }

    #[test]
    fn a_project_below_the_root_uses_what_is_around_it_and_nothing_beside_it() {
        let on = config(&format!("checks: [{{{NAMES}, []}}]"));
        let none = config("checks: %{enabled: []}");
        let look = |settings: &[(&str, &str)], mixes: &[(&str, &str)]| {
            super::look(
                &[NAMES.to_owned()],
                Path::new("apps/web"),
                &files(settings),
                &files(mixes),
                &files(&[(".hone-gates.json", "\"command\": \"mix credo -A\"")]),
            )
            .unwrap()
        };
        let mixes = [
            ("apps/webshop/mix.exs", NO_CREDO),
            ("apps/web/mix.exs", NO_CREDO),
        ];
        let answered = look(&[("apps/webshop/.credo.exs", &none), (".credo.exs", &on)], &mixes);
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(answered.signals["mix_projects"], 1);
        assert_eq!(answered.to_judge, []);
        // A project around it can list Credo.
        let around = [&mixes[..], &[("mix.exs", MIX)]].concat();
        assert_eq!(look(&[], &around).verdict, Verdict::FoundNoFault);
        assert_eq!(look(&[], &mixes).verdict, Verdict::NotHeld);
        assert_eq!(look(&[], &[("mix.exs", MIX)]).verdict, Verdict::DoesNotApply);
    }

    #[test]
    fn credo_is_found_among_the_dependencies_in_either_way_to_write_it() {
        for (deps, expected) in [
            ("[{:credo, \"~> 1.7\"}]", true),
            ("[{:credo, path: \"../credo\"}]", true),
            ("[jason: \"~> 1.4\", credo: \"~> 1.7\"]", true),
            ("[{:credo_naming, \"~> 2.0\"}]", false),
            ("[{:other, \"{:credo, 1}\"}]", false),
            ("[]", false),
        ] {
            let mix = format!("defmodule M do\n  def project, do: [deps: {deps}]\nend\n");
            let answered = both(&[("mix.exs", &mix)]).unwrap();
            assert_eq!(answered.verdict == Verdict::FoundNoFault, expected, "{deps}");
        }
    }

    #[test]
    fn code_in_a_part_that_matters_gives_no_verdict() {
        for (text, line) in [
            ("base = %{}\nbase".to_owned(), 2),
            ("Map.merge(a, b)".to_owned(), 1),
            ("%{base |\n configs: []}".to_owned(), 1),
            ("%Config{configs: []}".to_owned(), 1),
            ("%{configs: configs()}".to_owned(), 1),
            ("%{configs: [\n  config()]}".to_owned(), 2),
            ("%{key => 1}".to_owned(), 1),
            ("%{configs: [%{name: name()}]}".to_owned(), 1),
            ("%{configs: [%{name: \"#{name}\"}]}".to_owned(), 1),
            (config("strict: System.get_env(\"CI\") != nil"), 3),
            (config("checks: checks()"), 3),
            (config("checks: [\n{A, []}] ++ more"), 3),
            (config("checks: %{enabled:\n @checks}"), 4),
            (config("checks: %{enabled: [], disabled: off()}"), 3),
            (config("checks: %{extra: [\n{A},\nmore()]}"), 5),
            (config("checks: [{name(), []}]"), 3),
            (config("checks: [{A, ci?()}]"), 3),
        ] {
            assert_eq!(
                one(&text).unwrap_err(),
                format!(
                    ".credo.exs cannot be used: line {line} holds code that cannot be read without running it"
                ),
                "{text}"
            );
        }
        // What an alias stands for would have to be worked out as well.
        for renames in [
            "alias Credo.Check.Warning",
            "require Credo.Check.Warning, as: W",
        ] {
            let text = format!("{renames}\n{}", config("checks: [{Warning.IoInspect, []}]"));
            assert!(one(&text).unwrap_err().contains("line 1 holds code"), "{renames}");
        }
    }

    #[test]
    fn a_shape_that_credo_does_not_know_gives_no_verdict() {
        for text in [
            "[]".to_owned(),
            config("checks: [Foo]"),
            config("checks: [{A, [], 1}]"),
        ] {
            let why = one(&text).unwrap_err();
            assert!(why.ends_with("has something that Credo does not expect there"), "{why}");
        }
    }

    #[test]
    fn code_elsewhere_does_not_matter() {
        let text = format!(
            "IO.puts(\"hello\")\nalias_me = 1\n\n%{{\n  other: thing(),\n  configs: [\n    %{{\n      name: \"default\",\n      requires: Path.wildcard(\"checks/*.ex\"),\n      files: %{{excluded: [~r\"/_build/\"]}},\n      checks: %{{enabled: [{{{NAMES}, [files: files(), max: 2 * 60]}}, {{{INSPECT}, exit_status: status()}}], extra: more()}}\n    }}\n  ]\n}}\n"
        );
        let answered = one(&text).unwrap();
        assert_eq!(told(&answered), "yy");
        assert_eq!(answered.to_judge, []);
    }

    #[test]
    fn a_file_that_cannot_be_read_gives_no_verdict() {
        let broken = ".credo.exs cannot be used: it has a syntax error";
        assert_eq!(one("%{configs: [").unwrap_err(), broken);
        let missing = File {
            path: ".credo.exs".into(),
            text: Err("permission denied".into()),
        };
        let mixes = files(&[("mix.exs", MIX)]);
        assert_eq!(
            look(&[NAMES.to_owned()], Path::new(""), &[missing], &mixes, &[]).unwrap_err(),
            ".credo.exs cannot be used: permission denied"
        );
        // What the project is made of matters only when there are no settings.
        assert!(both(&[("mix.exs", "defmodule M do"), (".credo.exs", "%{}")]).is_ok());
        assert_eq!(
            both(&[("mix.exs", "defmodule M do")]).unwrap_err(),
            "mix.exs cannot be used: it has a syntax error"
        );
        // One that cannot be read does not matter when another lists Credo.
        assert!(both(&[("a/mix.exs", "defmodule M do"), ("mix.exs", MIX)]).is_ok());
    }

    #[test]
    fn a_folder_with_no_mix_project_has_nothing_to_look_at() {
        assert_eq!(both(&[(".credo.exs", "%{}")]).unwrap().verdict, Verdict::DoesNotApply);
    }

    /// What is left to a person about gates, for one rule that is on.
    fn left(more: &str, path: &str, gate: &str) -> Vec<ToJudge> {
        let settings = config(&format!("{more} checks: [{{{NAMES}, []}}]"));
        look(
            &[NAMES.to_owned()],
            Path::new(""),
            &files(&[(".credo.exs", &settings)]),
            &files(&[("mix.exs", MIX)]),
            &files(&[(path, gate)]),
        )
        .unwrap()
        .to_judge
    }

    #[test]
    fn a_line_that_runs_credo_is_told_from_one_that_names_it() {
        for (gate, runs) in [
            ("- run: mix credo --strict", true),
            ("run: ./scripts/check mix credo --strict", true),
            ("run: scripts/recovery-mix credo --strict", true),
            ("\"command\": \"MIX_ENV=test mix credo --strict\",", true),
            ("{ \"name\": \"credo\", \"command\": \"mix credo --all-priorities\" }", true),
            ("mix format --check-formatted && mix credo -A", true),
            ("run: mix do format --check-formatted, credo --strict", true),
            ("run: mix do format + credo suggest --strict", true),
            ("run: |\n  mix credo --strict # all of it", true),
            ("- name: mix credo --strict", false),
            ("name: mix credo --strict", false),
            ("\"name\": \"mix credo --strict\",", false),
            ("# run: mix credo --strict", false),
            ("run: mix test # not mix credo --strict", false),
            ("run: mix credo gen.config --strict", false),
            ("run: mix deps.get", false),
            ("run: mix deps.update credo --strict", false),
            ("needs: [compile, credo]", false),
            ("run: mix credo_other --strict", false),
        ] {
            let left = left("", ".github/workflows/ci.yml", gate);
            let texts: Vec<_> = left.iter().map(|item| item.text.as_str()).collect();
            let none = "Does something run Credo on every change? No line with mix credo was found in .github/workflows or .hone-gates.json.";
            assert_eq!(texts, if runs { vec![] } else { vec![none] }, "{gate}");
        }
    }

    #[test]
    fn without_strict_a_person_is_asked_about_findings_of_low_priority() {
        let gate = "steps:\n  - run: mix credo\n";
        assert_eq!(
            left("", ".github/workflows/ci.yml", gate),
            [ToJudge {
                text: "Are findings of low priority reported? No line that runs Credo has --strict, and the settings do not have strict: true.".into(),
                locations: vec![Location { path: ".github/workflows/ci.yml".into(), line: Some(2) }],
            }]
        );
        assert_eq!(left("strict: true,", "ci.yml", gate), []);
        assert_eq!(left("strict: false,", "ci.yml", gate).len(), 1);
        assert_eq!(left("", "ci.yml", &format!("{gate}  - run: mix credo --strict\n")), []);
    }

    #[test]
    fn strict_is_kept_until_a_later_file_changes_it() {
        for (last, asked) in [("strict: nil", 0), ("strict: false", 1), ("color: true", 0)] {
            let checks = format!("strict: true, checks: [{{{NAMES}, []}}]");
            let answered = look(
                &[NAMES.to_owned()],
                Path::new(""),
                &files(&[
                    (".credo.exs", &config(&checks)),
                    ("config/.credo.exs", &config(last)),
                ]),
                &files(&[("mix.exs", MIX)]),
                &files(&[("ci.yml", "mix credo")]),
            )
            .unwrap();
            assert_eq!(answered.to_judge.len(), asked, "{last}");
        }
    }

    #[test]
    fn a_rule_that_lets_credo_pass_is_left_to_a_person() {
        for params in ["exit_status: 0", "[priority: :high, exit_status: 0]"] {
            let checks = format!("checks: [{{{NAMES}, {params}}},\n{{{INSPECT}, exit_status: 2}}]");
            let answered = one(&config(&checks)).unwrap();
            assert_eq!(answered.verdict, Verdict::FoundNoFault);
            assert_eq!(
                answered.to_judge,
                [ToJudge {
                    text: "Does a finding of Credo.Check.Readability.PredicateFunctionNames stop a change? The settings give exit_status: 0, so Credo passes in spite of it.".into(),
                    locations: vec![Location { path: ".credo.exs".into(), line: Some(3) }],
                }]
            );
        }
    }
}
