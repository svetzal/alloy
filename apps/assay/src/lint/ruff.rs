//! The settings of Ruff, in the `pyproject.toml` and `ruff.toml` files of a project.
//!
//! Which rules the start of a code takes in, and which are on by themselves, change
//! with the version of Ruff. So this knows the rules of one version, which are in
//! [`known`], and [`settings`] works out what settings do with one. A rule that is on
//! by itself is no fault, and a person is asked to name it.
//!
//! Everything here works on texts.
use super::{
    File, LIMITS, cannot_be_used, commands, few, folder, listed, on_line, program, runs, shown,
    steps,
};
use crate::checks::{Answered, ToJudge};
use alloy_graph::domain::check::{Location, Verdict, WHERE};
use known::{Rule, State, VERSION};
use serde_json::{Map, Value, json};
use settings::{Files, PYPROJECT, Place, Settings, Standing, Why};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

mod known;
mod settings;

pub use settings::{SETTINGS, extended};

/// The name that intents use for it.
pub const NAME: &str = "ruff";
/// Files beside `pyproject.toml` that list what a project depends on.
pub const REQUIREMENTS: [&str; 3] = [
    "requirements.txt",
    "requirements-dev.txt",
    "dev-requirements.txt",
];
/// The file at the root of a codebase with the hooks of pre-commit.
pub const HOOKS: &str = ".pre-commit-config.yaml";

/// What the hooks of Ruff that check code are called. The first is the older one.
const HOOK_NAMES: [&str; 2] = ["ruff", "ruff-check"];

/// The files that can matter to the settings of Ruff and to where it runs.
pub struct Codebase<'a> {
    /// Those with a name in [`SETTINGS`].
    pub settings: &'a [File],
    /// Those that the settings extend, directly or through others.
    pub extended: &'a [File],
    /// Those with a name in [`REQUIREMENTS`].
    pub requirements: &'a [File],
    pub hooks: &'a File,
    pub gates: &'a [File],
}

/// The rule that the catalogue names, by its code or its name.
fn rule(named: &str) -> Result<Rule, String> {
    let rule = known::rule(named).ok_or_else(|| {
        format!(
            "The catalogue names a rule of {NAME} as '{named}', and Ruff {VERSION} has no such rule. It has to be the full code of a rule, such as B006"
        )
    })?;
    if rule.state == State::Removed {
        return Err(format!(
            "The catalogue names the rule {rule} of {NAME}, which Ruff {VERSION} does not have any more"
        ));
    }
    Ok(rule)
}

/// What is wrong, in the order it is told.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Fault {
    NoRuff,
    Off(Why),
}

/// The rules with a fault, by the fault and the file to change. No file is named
/// when there is none.
type Faults = BTreeMap<(Fault, Option<String>), BTreeSet<&'static str>>;

/// What the settings leave open when nothing is wrong in them.
#[derive(Default)]
struct Open {
    /// Rules that Ruff has on without a setting, and the files to name them in.
    by_itself: BTreeSet<&'static str>,
    to_name_in: BTreeSet<Option<String>>,
    /// Rules that are off where no settings are, while there are settings further in.
    outside: BTreeSet<&'static str>,
    /// Rules that are left out for the files with some patterns.
    left_out: Vec<LeftOut>,
}

/// Rules that some files are left out for, in the words of one file.
struct LeftOut {
    path: String,
    patterns: Vec<String>,
    rules: BTreeSet<&'static str>,
    lines: BTreeSet<u64>,
}

fn names(rules: &BTreeSet<&'static str>) -> Vec<String> {
    rules.iter().map(|rule| (*rule).to_owned()).collect()
}

/// Rules as they are written in settings.
fn quoted(rules: &BTreeSet<&'static str>) -> String {
    let quoted: Vec<String> = rules.iter().map(|rule| format!("\"{rule}\"")).collect();
    listed(&quoted, "and")
}

/// The table that is about rules in this file.
fn table(path: &str) -> &'static str {
    if path.ends_with(PYPROJECT) {
        "[tool.ruff.lint]"
    } else {
        "[lint]"
    }
}

/// Where to name rules, as the end of a sentence.
fn to_name(rules: &BTreeSet<&'static str>, path: &str) -> String {
    format!("add {} to extend-select under {} in {path}", quoted(rules), table(path))
}

impl Open {
    fn note_left_out(&mut self, settings: &Settings, rule: &Rule) {
        let mut by_file: BTreeMap<String, (Vec<String>, BTreeSet<u64>)> = BTreeMap::new();
        for (pattern, Place { path, line }) in settings.left_out(rule) {
            let (patterns, lines) = by_file.entry(path).or_default();
            patterns.push(match pattern.strip_prefix('!') {
                Some(others) => format!("all but {others}"),
                None => pattern.to_owned(),
            });
            lines.insert(line);
        }
        for (path, (patterns, lines)) in by_file {
            let same = |one: &&mut LeftOut| one.path == path && one.patterns == patterns;
            if let Some(known) = self.left_out.iter_mut().find(same) {
                known.rules.insert(rule.id());
                known.lines.extend(lines);
            } else {
                self.left_out.push(LeftOut {
                    path,
                    patterns,
                    rules: BTreeSet::from([rule.id()]),
                    lines,
                });
            }
        }
    }

    fn questions(self) -> Vec<ToJudge> {
        let mut questions = vec![];
        if !self.by_itself.is_empty() {
            let paths: Vec<String> = self.to_name_in.into_iter().flatten().collect();
            questions.push(ToJudge {
                text: format!(
                    "Does the Ruff of this project switch on {} by itself? That changes with its version. To settle it, {}.",
                    listed(&names(&self.by_itself), "and"),
                    to_name(&self.by_itself, paths.first().map_or(PYPROJECT, String::as_str))
                ),
                locations: paths.into_iter().map(|path| Location { path, line: None }).collect(),
            });
        }
        if !self.outside.is_empty() {
            questions.push(ToJudge {
                text: format!(
                    "Is there Python code outside the folders with settings of Ruff? No settings are for it, and Ruff {VERSION} does not switch on {} by itself.",
                    listed(&names(&self.outside), "or")
                ),
                locations: vec![],
            });
        }
        questions.extend(self.left_out.into_iter().map(|one| {
            ToJudge {
                text: format!(
                    "Is it right that {} is off for some files? The per-file-ignores in {} switch it off for {}.",
                    listed(&names(&one.rules), "and"),
                    one.path,
                    few(one.patterns)
                ),
                locations: one
                    .lines
                    .into_iter()
                    .map(|line| Location { path: one.path.clone(), line: Some(line) })
                    .collect(),
            }
        }));
        questions
    }
}

/// Whether a line of requirements is about Ruff, with or without a version.
fn requires_ruff(requirement: &str) -> bool {
    requirement.trim().strip_prefix(NAME).is_some_and(|rest| {
        !rest.starts_with(|next: char| next.is_alphanumeric() || "-_.".contains(next))
    })
}

/// Whether a `pyproject.toml` lists Ruff among dependencies. Each tool has a place of
/// its own for those, with that word in its name.
fn depends_on_ruff(value: &toml::Value, among_dependencies: bool) -> bool {
    match value {
        toml::Value::String(requirement) => among_dependencies && requires_ruff(requirement),
        toml::Value::Array(all) => {
            all.iter().any(|value| depends_on_ruff(value, among_dependencies))
        }
        toml::Value::Table(table) => table.iter().any(|(key, value)| {
            (among_dependencies && key == NAME)
                || depends_on_ruff(value, among_dependencies || key.contains("dependenc"))
        }),
        _ => false,
    }
}

fn lists_ruff(file: &File) -> Result<bool, String> {
    let text = file.text.as_ref().map_err(|why| cannot_be_used(&file.path, why))?;
    if !file.path.ends_with(PYPROJECT) {
        return Ok(text.lines().any(requires_ruff));
    }
    let says: toml::Table =
        toml::from_str(text).map_err(|error| cannot_be_used(&file.path, error.message()))?;
    Ok(depends_on_ruff(&says.into(), false))
}

/// A line that has Ruff check the code.
struct Gate {
    place: Location,
    /// Whether a finding makes it fail.
    stops: bool,
}

/// Whether a command has Ruff check the code by the settings, and then whether a
/// finding makes it fail.
fn checks(words: &[&str]) -> Option<bool> {
    /// With these it does something else, or goes by other rules.
    const OTHERWISE: [&str; 4] = ["--isolated", "--select", "--show-files", "--show-settings"];
    const PASSES: [&str; 4] = ["--exit-zero", "-e", "--fix-only", "--diff"];
    let has = |options: &[&str]| {
        words
            .iter()
            .any(|word| options.contains(&word.split('=').next().unwrap_or(word)))
    };
    (runs(words, NAME, &["check"]) && !has(&OTHERWISE)).then(|| !has(&PASSES))
}

/// Whether a line of the configuration of pre-commit has Ruff check the code.
fn is_hook(line: &str) -> bool {
    on_line(line).iter().any(|words| {
        checks(words).is_some()
            || words.windows(2).any(|pair| pair[0] == "id:" && HOOK_NAMES.contains(&pair[1]))
    })
}

/// Whether a command runs the hooks of pre-commit, with that of Ruff among them.
fn runs_hooks(words: &[&str]) -> bool {
    words.iter().any(|word| word.starts_with("pre-commit/action"))
        || words.windows(2).enumerate().any(|(at, pair)| {
            ["pre-commit", "prek"].contains(&program(pair[0]))
                && pair[1] == "run"
                // The name of one hook can come next.
                && words
                    .get(at + 2)
                    .is_none_or(|next| next.starts_with('-') || HOOK_NAMES.contains(next))
        })
}

/// The lines that have Ruff check the code, in the files that say what runs on every
/// change.
fn gates(files: &[File], has_hook: bool) -> Vec<Gate> {
    steps(files)
        .filter_map(|(place, line)| {
            let stops = on_line(line)
                .iter()
                .filter_map(|words| {
                    checks(words).or_else(|| (has_hook && runs_hooks(words)).then_some(true))
                })
                .max()?;
            Some(Gate { place, stops })
        })
        .collect()
}

/// What settings cannot show about where Ruff runs. It is never a fault, because the
/// gate can be somewhere that is not looked in.
fn about_gates(gates: Vec<Gate>) -> Option<ToJudge> {
    if gates.is_empty() {
        return Some(ToJudge {
            text: "Does something run Ruff on every change? No line that runs ruff check was found in .github/workflows or .hone-gates.json, by itself or through the hooks of pre-commit.".into(),
            locations: vec![],
        });
    }
    (!gates.iter().any(|gate| gate.stops)).then(|| ToJudge {
        text: "Does a finding of Ruff stop a change? Every line that runs it has an option with which it passes in spite of one, such as --exit-zero.".into(),
        locations: gates.into_iter().map(|gate| gate.place).collect(),
    })
}

/// What is wrong, and what to do about it.
fn sentence(fault: &Fault, path: Option<&str>, rules: &BTreeSet<&'static str>) -> String {
    let file = path.unwrap_or(PYPROJECT);
    let all = listed(&names(rules), "and");
    let fix = to_name(rules, file);
    match fault {
        Fault::NoRuff => {
            let start = match path {
                Some(path) => format!("{path} does not list {NAME} as a dependency"),
                None => format!("No {PYPROJECT} lists {NAME} as a dependency"),
            };
            format!(
                "{start}, and there are no settings of Ruff. Add {NAME} to the dependencies for development, and {fix}."
            )
        }
        Fault::Off(Why::Ignored { selector, at }) => {
            format!("{} ignores {all} with \"{selector}\". Take that out, and {fix}.", at.path)
        }
        Fault::Off(Why::NoPreview) => format!(
            "Ruff {VERSION} has {all} in preview only, and the settings in {file} do not have preview = true. Add that under {}, and {fix}.",
            table(file)
        ),
        Fault::Off(Why::Convention { name, path }) => format!(
            "{path} sets the convention \"{name}\" for docstrings, which switches off {all}. To have it all the same, {fix}."
        ),
        Fault::Off(Why::Rival(rival)) => format!(
            "The settings in {file} switch on {rival}, and then Ruff leaves out {all}. Add \"{rival}\" to ignore under {}.",
            table(file)
        ),
        Fault::Off(Why::NotSelected) => format!(
            "The settings in {file} do not switch on {}. To do so, {fix}.",
            listed(&names(rules), "or")
        ),
    }
}

fn not_held(faults: &Faults, mut signals: Map<String, Value>) -> Answered {
    let mut evidence = vec![];
    let mut locations = vec![];
    let mut found: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for ((fault, path), rules) in faults {
        evidence.push(sentence(fault, path.as_deref(), rules));
        let (kind, place) = match fault {
            Fault::NoRuff => ("missing_dependencies", None),
            Fault::Off(Why::Ignored { at, .. }) => ("disabled_rules", Some(at.clone())),
            Fault::Off(_) => ("rules_not_set", None),
        };
        let place = match place {
            Some(Place { path, line }) => Some(Location {
                path,
                line: Some(line),
            }),
            None => path.clone().map(|path| Location { path, line: None }),
        };
        let told = if *fault == Fault::NoRuff {
            BTreeSet::from([NAME])
        } else {
            rules.clone()
        };
        for name in told {
            found.entry(kind).or_default().push(match &place {
                Some(Location {
                    path,
                    line: Some(line),
                }) => {
                    json!({"name": name, WHERE: format!("{path}:{line}")})
                }
                Some(Location { path, line: None }) => json!({"name": name, WHERE: path}),
                None => json!({"name": name}),
            });
            locations.extend(place.clone());
        }
    }
    signals.extend(found.into_iter().map(|(kind, found)| (kind.to_owned(), found.into())));
    Answered {
        evidence,
        signals,
        locations,
        ..Answered::of(Verdict::NotHeld)
    }
}

fn no_fault(
    rules: &[Rule],
    open: Open,
    about_gates: Option<ToJudge>,
    signals: Map<String, Value>,
) -> Answered {
    let set: BTreeSet<&'static str> = rules
        .iter()
        .map(Rule::id)
        .filter(|rule| !open.by_itself.contains(rule) && !open.outside.contains(rule))
        .collect();
    let mut evidence = vec![];
    if !set.is_empty() {
        evidence.push(format!("The settings switch on {} of Ruff.", listed(&names(&set), "and")));
    }
    if !open.outside.is_empty() {
        evidence.push(format!(
            "The settings switch on {} of Ruff in some folders only.",
            listed(&names(&open.outside), "and")
        ));
    }
    if !open.by_itself.is_empty() {
        evidence.push(format!(
            "Where no setting switches on {}, Ruff {VERSION} does so by itself.",
            listed(&names(&open.by_itself), "or")
        ));
    }
    evidence.push(LIMITS.into());
    Answered {
        evidence,
        signals,
        to_judge: about_gates.into_iter().chain(open.questions()).collect(),
        ..Answered::of(Verdict::FoundNoFault)
    }
}

/// The `pyproject.toml` to name for a project with no settings, and whether anything
/// in the codebase has Ruff for it.
fn without_settings(
    project: &Path,
    codebase: &Codebase,
    runs_anyway: bool,
) -> Result<(Option<String>, bool), String> {
    let about =
        |file: &&File| project.starts_with(folder(&file.path)) || file.path.starts_with(project);
    let pyprojects = || codebase.settings.iter().filter(|file| file.path.ends_with(PYPROJECT));
    let (mut has_ruff, mut unread) = (runs_anyway, None);
    for file in pyprojects().chain(codebase.requirements).filter(about) {
        match lists_ruff(file) {
            Ok(lists) => has_ruff |= lists,
            Err(why) => unread = Some(why),
        }
    }
    if let Some(why) = unread.filter(|_| !has_ruff) {
        return Err(why);
    }
    let nearest = pyprojects()
        .filter(|file| project.starts_with(folder(&file.path)))
        .max_by_key(|file| file.path.components().count())
        .map(|file| shown(&file.path));
    Ok((nearest, has_ruff))
}

/// Whether the settings for a project, and those in the folders below it, switch
/// these rules on.
pub fn look(rules: &[String], project: &Path, codebase: &Codebase) -> Result<Answered, String> {
    let mut rules: Vec<Rule> = rules.iter().map(|named| rule(named)).collect::<Result<_, _>>()?;
    rules.sort_by_key(Rule::id);
    rules.dedup_by_key(|rule| rule.id());

    let files = Files {
        settings: codebase.settings,
        extended: codebase.extended,
    };
    let nearest = files.nearest(project)?;
    let below = files.below(project)?;
    let hook = commands(std::slice::from_ref(codebase.hooks)).any(|(_, line)| is_hook(line));
    let gates = gates(codebase.gates, hook);

    let mut faults = Faults::new();
    let mut open = Open::default();
    let mut look_at = |settings: &Settings, path: Option<String>, all_code: bool| {
        for rule in &rules {
            match settings.standing(rule) {
                Standing::On { by_itself } => {
                    if by_itself {
                        open.by_itself.insert(rule.id());
                        open.to_name_in.insert(path.clone());
                    }
                    open.note_left_out(settings, rule);
                }
                Standing::Off(_) if !all_code => {
                    open.outside.insert(rule.id());
                }
                Standing::Off(why) => {
                    faults.entry((Fault::Off(why), path.clone())).or_default().insert(rule.id());
                }
            }
        }
    };
    for file in nearest.iter().chain(&below) {
        look_at(&files.from(file)?, Some(shown(&file.path)), true);
    }
    if nearest.is_none() {
        let (path, has_ruff) = without_settings(project, codebase, hook || !gates.is_empty())?;
        if has_ruff || !below.is_empty() {
            look_at(&Settings::default(), path, below.is_empty());
        } else {
            faults.insert((Fault::NoRuff, path), rules.iter().map(Rule::id).collect());
        }
    }

    let signals = Map::from_iter([
        (
            "ruff_settings".to_owned(),
            (below.len() + usize::from(nearest.is_some())).into(),
        ),
        ("rules".to_owned(), rules.len().into()),
    ]);
    if !faults.is_empty() {
        return Ok(not_held(&faults, signals));
    }
    Ok(no_fault(&rules, open, about_gates(gates), signals))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATE: &str = "run: uv run ruff check .\n";

    /// The answer about rules, for a project in this folder of a codebase with these
    /// files, and with this in a workflow.
    fn ask(
        rules: &[&str],
        project: &str,
        texts: &[(&str, &str)],
        gate: &str,
    ) -> Result<Answered, String> {
        let file = |path: &str, text: &str| File {
            path: path.into(),
            text: Ok(text.to_owned()),
        };
        let named = |names: &[&str]| -> Vec<File> {
            texts
                .iter()
                .filter(|(path, _)| names.contains(&path.rsplit('/').next().unwrap()))
                .map(|(path, text)| file(path, text))
                .collect()
        };
        let rules: Vec<String> = rules.iter().map(|rule| (*rule).to_owned()).collect();
        let hooks = texts.iter().find(|(path, _)| *path == HOOKS).map_or("", |(_, text)| text);
        look(
            &rules,
            Path::new(project),
            &Codebase {
                settings: &named(&SETTINGS),
                extended: &named(&["shared.toml"]),
                requirements: &named(&REQUIREMENTS),
                hooks: &file(HOOKS, hooks),
                gates: &[file(".github/workflows/ci.yml", gate)],
            },
        )
    }

    /// The answer about `B006`, which is on by itself, and `ANN401`, which is not.
    fn both(texts: &[(&str, &str)]) -> Answered {
        ask(&["B006", "ANN401"], "", texts, GATE).unwrap()
    }

    /// What is wrong, all in one text, with the places.
    fn wrong(answered: &Answered) -> (String, Vec<String>) {
        assert_eq!(answered.verdict, Verdict::NotHeld, "{:?}", answered.evidence);
        let places = answered.locations.iter().map(|place| match place.line {
            Some(line) => format!("{}:{line}", place.path),
            None => place.path.clone(),
        });
        (answered.evidence.join(" "), places.collect())
    }

    fn asked(answered: &Answered) -> Vec<&str> {
        assert_eq!(answered.verdict, Verdict::FoundNoFault, "{:?}", answered.evidence);
        answered.to_judge.iter().map(|one| one.text.as_str()).collect()
    }

    #[test]
    fn rules_that_settings_switch_on_leave_nothing_to_find() {
        for (path, text) in [
            ("pyproject.toml", "[tool.ruff.lint]\nselect = [\"ANN\", \"B006\"]"),
            ("ruff.toml", "[lint]\nextend-select = [\"ANN401\", \"B\"]"),
            (".ruff.toml", "select = [\"ALL\"]"),
        ] {
            let answered = both(&[(path, text)]);
            assert_eq!(asked(&answered), [""; 0], "{path}");
            assert_eq!(
                answered.evidence,
                ["The settings switch on ANN401 and B006 of Ruff.", LIMITS]
            );
        }
    }

    #[test]
    fn a_rule_that_is_not_selected_is_told_with_what_to_add() {
        let answered = both(&[("pyproject.toml", "[tool.ruff.lint]\nselect = [\"E\"]")]);
        assert_eq!(
            wrong(&answered),
            (
                "The settings in pyproject.toml do not switch on ANN401 or B006. To do so, add \"ANN401\" and \"B006\" to extend-select under [tool.ruff.lint] in pyproject.toml.".into(),
                vec!["pyproject.toml".into(), "pyproject.toml".into()]
            )
        );
        assert_eq!(
            answered.signals["rules_not_set"],
            json!([
                {"name": "ANN401", WHERE: "pyproject.toml"},
                {"name": "B006", WHERE: "pyproject.toml"}
            ])
        );
    }

    #[test]
    fn a_rule_that_is_ignored_is_told_with_the_line_that_does_it() {
        let answered = both(&[
            (
                "ruff.toml",
                "extend = \"shared.toml\"\n[lint]\nselect = [\"ANN\", \"B\"]\nignore = [\n  \"B0\",\n]",
            ),
            ("shared.toml", ""),
        ]);
        assert_eq!(
            wrong(&answered),
            (
                "ruff.toml ignores B006 with \"B0\". Take that out, and add \"B006\" to extend-select under [lint] in ruff.toml.".into(),
                vec!["ruff.toml:5".into()]
            )
        );
        assert_eq!(
            answered.signals["disabled_rules"],
            json!([{"name": "B006", WHERE: "ruff.toml:5"}])
        );
    }

    #[test]
    fn a_rule_can_be_off_for_other_reasons_that_are_told_too() {
        let told = |rule: &str, text: &str| {
            wrong(&ask(&[rule], "", &[("ruff.toml", text)], GATE).unwrap()).0
        };
        assert_eq!(
            told("B901", "lint.select = [\"B\"]"),
            "Ruff 0.17 has B901 in preview only, and the settings in ruff.toml do not have preview = true. Add that under [lint], and add \"B901\" to extend-select under [lint] in ruff.toml."
        );
        assert_eq!(
            told("D401", "lint.select = [\"D\"]\nlint.pydocstyle.convention = \"google\""),
            "ruff.toml sets the convention \"google\" for docstrings, which switches off D401. To have it all the same, add \"D401\" to extend-select under [lint] in ruff.toml."
        );
        assert_eq!(
            told("D203", "lint.select = [\"D\"]"),
            "The settings in ruff.toml switch on D211, and then Ruff leaves out D203. Add \"D211\" to ignore under [lint]."
        );
    }

    #[test]
    fn a_rule_that_is_on_by_itself_is_no_fault_and_a_person_is_asked_to_name_it() {
        let answered = both(&[("ruff.toml", "lint.extend-select = [\"ANN\"]")]);
        assert_eq!(
            asked(&answered),
            [
                "Does the Ruff of this project switch on B006 by itself? That changes with its version. To settle it, add \"B006\" to extend-select under [lint] in ruff.toml."
            ]
        );
        assert_eq!(
            answered.evidence,
            [
                "The settings switch on ANN401 of Ruff.",
                "Where no setting switches on B006, Ruff 0.17 does so by itself.",
                LIMITS
            ]
        );
    }

    #[test]
    fn a_rule_that_is_left_out_for_some_files_is_for_a_person_to_judge() {
        let answered = both(&[(
            "pyproject.toml",
            "[tool.ruff.lint]\nselect = [\"ANN\", \"B\"]\n[tool.ruff.lint.per-file-ignores]\n\"tests/**\" = [\"ANN\", \"B006\"]\n\"!src/**\" = [\"B\"]\n\"docs/*\" = [\"D\"]",
        )]);
        assert_eq!(
            asked(&answered),
            [
                "Is it right that ANN401 is off for some files? The per-file-ignores in pyproject.toml switch it off for tests/**.",
                "Is it right that B006 is off for some files? The per-file-ignores in pyproject.toml switch it off for all but src/** and tests/**."
            ]
        );
        assert_eq!(answered.to_judge[0].locations[0].line, Some(4));
    }

    #[test]
    fn a_project_without_ruff_is_told_to_add_it() {
        let project = "[project]\nname = \"rates\"\ndependencies = [\"httpx\", \"ruff-api\"]";
        assert_eq!(
            wrong(&ask(&["B006"], "", &[("pyproject.toml", project)], "").unwrap()),
            (
                "pyproject.toml does not list ruff as a dependency, and there are no settings of Ruff. Add ruff to the dependencies for development, and add \"B006\" to extend-select under [tool.ruff.lint] in pyproject.toml.".into(),
                vec!["pyproject.toml".into()]
            )
        );
        let (told, places) = wrong(&ask(&["B006"], "", &[], "").unwrap());
        assert!(told.starts_with("No pyproject.toml lists ruff as a dependency, "), "{told}");
        assert_eq!(places, [""; 0]);
    }

    #[test]
    fn without_settings_what_ruff_does_by_itself_counts() {
        for (path, text) in [
            ("pyproject.toml", "[dependency-groups]\ndev = [\"pytest\", \"ruff>=0.17\"]"),
            ("pyproject.toml", "[project.optional-dependencies]\ndev = [\"ruff ==0.17.8\"]"),
            ("pyproject.toml", "[tool.uv]\ndev-dependencies = [\"ruff\"]"),
            ("pyproject.toml", "[tool.poetry.group.dev.dependencies]\nruff = \"^0.17\""),
            ("requirements-dev.txt", "pytest\nruff==0.17.8\n"),
            (HOOKS, "repos:\n  - hooks:\n      - id: ruff-check\n"),
        ] {
            let on = ask(&["B006"], "", &[(path, text)], "").unwrap();
            assert_eq!(on.verdict, Verdict::FoundNoFault, "{text}");
            let (told, _) = wrong(&ask(&["ANN401"], "", &[(path, text)], "").unwrap());
            assert!(
                told.starts_with("The settings in pyproject.toml do not switch on ANN401."),
                "{told}"
            );
        }
        // A line that runs it is enough.
        assert_eq!(ask(&["B006"], "", &[], GATE).unwrap().verdict, Verdict::FoundNoFault);
    }

    #[test]
    fn each_folder_with_settings_is_looked_at_and_the_nearest_counts_for_a_project() {
        let all = "lint.select = [\"ALL\"]";
        let texts = [
            ("ruff.toml", all),
            ("web/pyproject.toml", "[tool.ruff]\nline-length = 100"),
            ("jobs/pyproject.toml", "[project]\nname = \"jobs\""),
        ];
        let (told, places) = wrong(&both(&texts));
        assert!(told.starts_with("The settings in web/pyproject.toml do not switch on ANN401."));
        assert_eq!(places, ["web/pyproject.toml"]);
        let jobs = ask(&["ANN401"], "jobs", &texts, GATE).unwrap();
        assert_eq!(asked(&jobs), [""; 0]);
    }

    #[test]
    fn code_that_no_settings_are_for_is_left_to_a_person() {
        let texts = [
            ("pyproject.toml", "[project]\nname = \"all\""),
            ("web/ruff.toml", "lint.select = [\"ANN\", \"B\"]"),
        ];
        let answered = both(&texts);
        assert_eq!(
            asked(&answered),
            [
                "Does the Ruff of this project switch on B006 by itself? That changes with its version. To settle it, add \"B006\" to extend-select under [tool.ruff.lint] in pyproject.toml.",
                "Is there Python code outside the folders with settings of Ruff? No settings are for it, and Ruff 0.17 does not switch on ANN401 by itself."
            ]
        );
    }

    #[test]
    fn the_catalogue_names_a_rule_by_its_code_or_by_its_name() {
        let texts = [("ruff.toml", "lint.select = [\"B006\"]")];
        let answered = ask(
            &[
                "mutable-parameter-default",
                "B006",
                "mutable-argument-default",
            ],
            "",
            &texts,
            GATE,
        )
        .unwrap();
        assert_eq!(answered.signals["rules"], 1);
        assert_eq!(answered.evidence[0], "The settings switch on B006 of Ruff.");
        for (rule, why) in [
            (
                "B",
                "The catalogue names a rule of ruff as 'B', and Ruff 0.17 has no such rule. It has to be the full code of a rule, such as B006",
            ),
            (
                "ANN101",
                "The catalogue names the rule ANN101 of ruff, which Ruff 0.17 does not have any more",
            ),
        ] {
            assert_eq!(ask(&[rule], "", &texts, GATE).err().unwrap(), why);
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_gives_no_verdict() {
        for texts in [
            [("pyproject.toml", "[tool.ruff\n")],
            [("ruff.toml", "extend = \"gone.toml\"")],
            [("web/ruff.toml", "select = 1")],
        ] {
            let why = ask(&["B006"], "", &texts, GATE).err().unwrap();
            assert!(why.starts_with(&format!("{} cannot be used: ", texts[0].0)), "{why}");
        }
        // Ruff does not look at a file beside the one that counts.
        let beside = [
            ("ruff.toml", "lint.select = [\"B\"]"),
            ("pyproject.toml", "[tool.ruff\n"),
        ];
        assert_eq!(ask(&["B006"], "", &beside, GATE).unwrap().verdict, Verdict::FoundNoFault);
    }

    /// What is asked about where Ruff runs, by its first words.
    fn about(gate: &str, hooks: &str) -> Option<&'static str> {
        let texts = [("ruff.toml", "lint.select = [\"B\"]"), (HOOKS, hooks)];
        let answered = ask(&["B006"], "", &texts, gate).unwrap();
        let told = asked(&answered);
        assert!(told.len() < 2);
        let kinds = ["Does something run Ruff", "Does a finding of Ruff"];
        told.first()
            .map(|text| *kinds.iter().find(|kind| text.starts_with(**kind)).unwrap())
    }

    #[test]
    fn a_line_that_runs_ruff_check_is_told_from_one_that_does_something_else() {
        for gate in [
            "run: ruff check",
            "- run: uv run --group dev ruff check --output-format=github .",
            "run: uvx ruff@0.17.8 check src",
            "run: uv sync && uv run ruff format --check . && uv run ruff check .",
            "run: python -m ruff check .",
            "\"command\": \"poetry run ruff check .\",",
            "run: .venv/bin/ruff --quiet check",
        ] {
            assert_eq!(about(gate, ""), None, "{gate}");
        }
        for gate in [
            "",
            "run: ruff format --check .",
            "# run: ruff check",
            "- name: ruff check",
            "run: ruff check --select I .",
            "run: ruff check --isolated",
            "run: uv add ruff",
            "run: pre-commit run --all-files",
        ] {
            assert_eq!(about(gate, ""), Some("Does something run Ruff"), "{gate}");
        }
    }

    #[test]
    fn a_line_that_passes_in_spite_of_a_finding_is_for_a_person_to_judge() {
        for option in ["--exit-zero", "-e", "--fix-only", "--diff"] {
            let gate = format!("run: ruff check {option} .\n");
            assert_eq!(about(&gate, ""), Some("Does a finding of Ruff"), "{option}");
            // Another line that fails is enough.
            assert_eq!(about(&format!("{gate}run: ruff check .\n"), ""), None);
        }
    }

    #[test]
    fn a_line_can_run_ruff_through_the_hooks_of_pre_commit() {
        let hooks = "repos:\n  - repo: https://example.com/ruff-pre-commit\n    hooks:\n      - id: ruff-check\n        args: [--fix]\n      - id: ruff-format\n";
        for gate in [
            "run: pre-commit run --all-files",
            "run: uv run pre-commit run ruff-check --all-files",
            "run: uvx prek run",
            "- uses: pre-commit/action@v3.0.1",
        ] {
            assert_eq!(about(gate, hooks), None, "{gate}");
            assert_eq!(
                about(gate, "- id: ruff-format\n# - id: ruff\n"),
                Some("Does something run Ruff"),
                "{gate}"
            );
        }
        for hooks in [
            "- id: \"ruff\"",
            "  entry: uv run ruff check --force-exclude",
        ] {
            assert_eq!(about("run: pre-commit run -a", hooks), None, "{hooks}");
        }
        for gate in ["run: pre-commit run mypy", "run: pre-commit install"] {
            assert_eq!(about(gate, hooks), Some("Does something run Ruff"), "{gate}");
        }
    }
}
