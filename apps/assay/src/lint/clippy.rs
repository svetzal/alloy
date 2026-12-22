//! The settings of Clippy, in the `Cargo.toml` files of a project.
//!
//! A rule is on when a manifest sets it by its name to `warn`, `deny` or
//! `forbid`. Groups of rules are not read, because which rules a group holds
//! changes with the version of Clippy. Nor are attributes in the source, flags on
//! a command line and `clippy.toml`. The catalogue can write a name with `-` or
//! with `_`, and so can a manifest.
//!
//! Everything here works on texts.
use super::{File, listed, shown};
use crate::checks::{Answered, ToJudge};
use alloy_graph::domain::check::{Location, Verdict, WHERE};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use toml::Spanned;

/// The name that intents use for it.
pub const NAME: &str = "clippy";
/// The file that holds its settings.
pub const MANIFEST: &str = "Cargo.toml";

/// How many manifests a sentence names. The places name them all.
const NAMED: usize = 5;

/// The levels that a manifest gives rules, by the names it writes.
type Levels = BTreeMap<String, Spanned<Setting>>;

#[derive(Deserialize)]
struct Manifest {
    package: Option<IgnoredAny>,
    #[serde(default)]
    lints: Lints,
    workspace: Option<Workspace>,
}

#[derive(Default, Deserialize)]
struct Lints {
    #[serde(default)]
    workspace: bool,
    #[serde(default)]
    clippy: Levels,
}

#[derive(Deserialize)]
struct Workspace {
    #[serde(default)]
    lints: WorkspaceLints,
}

#[derive(Default, Deserialize)]
struct WorkspaceLints {
    #[serde(default)]
    clippy: Levels,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Setting {
    Level(String),
    Table { level: String },
}

/// What a manifest says about one rule.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    NotSet,
    /// On this line.
    Allowed(u64),
    Warns,
    /// To `deny` or `forbid`, so that it fails a build by itself.
    Fails,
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
    heading: &'static str,
    /// The manifest of the workspace, for a package that says nothing of its own
    /// while the workspace switches every rule on.
    could_inherit: Option<&'a Path>,
}

fn same_name(rule: &str) -> String {
    rule.replace('-', "_")
}

fn cannot_be_used(path: &Path, why: &str) -> String {
    format!("{} cannot be used: {}", shown(path), why.trim().replace('\n', ", "))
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

    /// What some levels of this manifest say about a rule.
    fn rule(&self, levels: &Levels, rule: &str) -> Result<Rule, String> {
        let Some((_, setting)) = levels.iter().find(|(name, _)| same_name(name) == rule) else {
            return Ok(Rule::NotSet);
        };
        let (Setting::Level(level) | Setting::Table { level }) = setting.get_ref();
        match level.as_str() {
            "allow" => {
                let before = self.text.get(..setting.span().start).unwrap_or_default();
                Ok(Rule::Allowed(before.matches('\n').count() as u64 + 1))
            }
            "warn" => Ok(Rule::Warns),
            "deny" | "forbid" => Ok(Rule::Fails),
            other => Err(cannot_be_used(
                self.path,
                &format!("it sets {rule} to '{other}', which is not a level"),
            )),
        }
    }
}

/// Where a package gets its levels. The manifests are those that can matter to
/// it, with the workspaces around it.
fn source<'a>(
    package: &'a Read<'a>,
    manifests: &'a [Read<'a>],
    rules: &BTreeSet<String>,
) -> Result<Source<'a>, String> {
    let around = manifests
        .iter()
        .filter(|other| package.folder().starts_with(other.folder()))
        .filter_map(|other| Some((other, &other.says.workspace.as_ref()?.lints.clippy)))
        .max_by_key(|(other, _)| other.folder().components().count());
    if package.says.lints.workspace {
        let (manifest, levels) = around.ok_or_else(|| {
            cannot_be_used(
                package.path,
                "it takes its lints from a workspace, and no Cargo.toml around it has one",
            )
        })?;
        return Ok(Source {
            manifest,
            levels,
            heading: "[workspace.lints.clippy]",
            could_inherit: None,
        });
    }
    let is_on = |manifest: &Read, levels, rule| {
        matches!(manifest.rule(levels, rule), Ok(Rule::Warns | Rule::Fails))
    };
    Ok(Source {
        manifest: package,
        levels: &package.says.lints.clippy,
        heading: "[lints.clippy]",
        could_inherit: around
            .filter(|_| package.says.lints.clippy.is_empty())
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
    fn of(sources: &[Source], rules: &BTreeSet<String>) -> Result<Self, String> {
        let mut faults = Self::default();
        // Manifests that lack the same rules and need the same change are told
        // together.
        let mut lacking: BTreeMap<(Vec<String>, String), Vec<String>> = BTreeMap::new();
        for source in sources {
            let path = shown(source.manifest.path);
            let (mut not_set, mut allowed) = (vec![], vec![]);
            for rule in rules {
                let line = match source.manifest.rule(source.levels, rule)? {
                    Rule::NotSet => {
                        not_set.push(rule.clone());
                        faults.not_set.push(json!({"name": rule, WHERE: path}));
                        None
                    }
                    Rule::Allowed(line) => {
                        allowed.push(rule.clone());
                        let place = format!("{path}:{line}");
                        faults.allowed.push(json!({"name": rule, WHERE: place}));
                        Some(line)
                    }
                    Rule::Warns | Rule::Fails => continue,
                };
                faults.locations.push(Location {
                    path: path.clone(),
                    line,
                });
            }
            if !allowed.is_empty() {
                faults.sentences.push(format!(
                    "{path} switches off {} with \"allow\". Change that to \"warn\" or \"deny\".",
                    listed(&allowed, "and")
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
        for ((rules, fix), mut paths) in lacking {
            let does = if paths.len() == 1 { "does" } else { "do" };
            if paths.len() > NAMED {
                let more = paths.len() - NAMED;
                paths.truncate(NAMED);
                paths.push(format!("{more} more"));
            }
            faults.sentences.push(format!(
                "{} {does} not set {}. {fix}",
                listed(&paths, "and"),
                listed(&rules, "or")
            ));
        }
        Ok(faults)
    }
}

/// A line that runs Clippy.
struct Gate {
    place: Location,
    fails_on_warnings: bool,
}

/// The lines that run Clippy in the files that say what runs on every change. A
/// file that is not there, or cannot be read, has none.
fn gates(files: &[File]) -> Vec<Gate> {
    let mut gates = vec![];
    for (file, text) in files.iter().filter_map(|file| Some((file, file.text.as_ref().ok()?))) {
        for (index, line) in text.lines().enumerate() {
            let line = line.trim_start();
            let line = line.split(" #").next().unwrap_or(line);
            if line.starts_with('#') || !line.contains("cargo clippy") {
                continue;
            }
            gates.push(Gate {
                place: Location {
                    path: shown(&file.path),
                    line: Some(index as u64 + 1),
                },
                fails_on_warnings: ["-D warnings", "-Dwarnings", "--deny warnings"]
                    .iter()
                    .any(|flag| line.contains(flag)),
            });
        }
    }
    gates
}

/// What settings cannot show about where Clippy runs. It is never a fault,
/// because the gate can be somewhere that is not looked in.
fn to_judge(only_warn: &[String], gates: Vec<Gate>) -> Option<ToJudge> {
    if gates.is_empty() {
        return Some(ToJudge {
            text: "Does something run Clippy on every change? No line with cargo clippy was found in .github/workflows or .hone-gates.json.".into(),
            locations: vec![],
        });
    }
    if only_warn.is_empty() || gates.iter().any(|gate| gate.fails_on_warnings) {
        return None;
    }
    Some(ToJudge {
        text: format!(
            "Does a warning from Clippy stop a change? No line that runs it has -D warnings, and the settings only warn for {}.",
            listed(only_warn, "and")
        ),
        locations: gates.into_iter().map(|gate| gate.place).collect(),
    })
}

/// Whether the manifests in a folder and below it switch these rules on.
pub fn look(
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
        let source = source(package, &manifests, &rules)?;
        // Packages that take their levels from one workspace have one source.
        let known = |other: &Source| {
            other.manifest.path == source.manifest.path && other.heading == source.heading
        };
        if !sources.iter().any(known) {
            sources.push(source);
        }
    }
    if packages == 0 {
        return Ok(Answered::of(Verdict::DoesNotApply));
    }
    let faults = Faults::of(&sources, &rules)?;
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
    let mut only_warn = vec![];
    for rule in &rules {
        for source in &sources {
            if source.manifest.rule(source.levels, rule)? == Rule::Warns
                && !only_warn.contains(rule)
            {
                only_warn.push(rule.clone());
            }
        }
    }
    let names: Vec<String> = rules.into_iter().collect();
    Ok(Answered {
        evidence: vec![
            format!("The settings of every package switch on {} of Clippy.", listed(&names, "and")),
            "Only settings were read, so this cannot tell whether the code passes, or where the code switches a rule off.".into(),
        ],
        signals,
        to_judge: to_judge(&only_warn, gates(gate_files)).into_iter().collect(),
        ..Answered::of(Verdict::FoundNoFault)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DENIES: &str = "run: cargo clippy -- -D warnings\n";

    fn files(texts: &[(&str, &str)]) -> Vec<File> {
        texts
            .iter()
            .map(|(path, text)| File {
                path: path.into(),
                text: Ok((*text).to_owned()),
            })
            .collect()
    }

    fn names(rules: &[&str]) -> Vec<String> {
        rules.iter().map(|rule| (*rule).to_owned()).collect()
    }

    /// What is said of `panic` and `unwrap_used` in a codebase with these
    /// manifests, whose gate stops at a warning.
    fn both(manifests: &[(&str, &str)]) -> Result<Answered, String> {
        look(
            &names(&["unwrap_used", "panic"]),
            Path::new(""),
            &files(manifests),
            &files(&[(".github/workflows/ci.yml", DENIES)]),
        )
    }

    /// The places of an answer, as "path" or "path:line".
    fn places(answered: &Answered) -> Vec<String> {
        answered
            .locations
            .iter()
            .map(|place| match place.line {
                Some(line) => format!("{}:{line}", place.path),
                None => place.path.clone(),
            })
            .collect()
    }

    #[test]
    fn a_package_switches_rules_on_in_its_own_table() {
        for levels in [
            "unwrap_used = \"deny\"\npanic = \"warn\"",
            "unwrap_used = \"forbid\"\npanic = \"deny\"",
            "unwrap_used = { level = \"deny\", priority = 1 }\npanic = { level = \"warn\" }",
            // Either way of writing a name is the same rule.
            "unwrap-used = \"deny\"\npanic = \"deny\"",
        ] {
            let manifest = format!("[package]\nname = \"a\"\n[lints.clippy]\n{levels}\n");
            let answered = both(&[("Cargo.toml", &manifest)]).unwrap();
            assert_eq!(answered.verdict, Verdict::FoundNoFault, "{levels}");
            assert_eq!(
                answered.evidence,
                [
                    "The settings of every package switch on panic and unwrap_used of Clippy.",
                    "Only settings were read, so this cannot tell whether the code passes, or where the code switches a rule off."
                ]
            );
            assert_eq!(answered.to_judge, []);
        }
    }

    #[test]
    fn the_catalogue_can_write_a_name_either_way_too() {
        let answered = look(
            &names(&["unwrap-used", "unwrap_used"]),
            Path::new(""),
            &files(&[("Cargo.toml", "[package]\n[lints.clippy]\nunwrap_used = \"deny\"\n")]),
            &[],
        )
        .unwrap();
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(answered.signals["rules"], 1);
    }

    const WORKSPACE: &str = "[workspace]\nmembers = [\"crates/*\"]\n[workspace.lints.clippy]\nunwrap_used = \"deny\"\npanic = \"deny\"\n";

    #[test]
    fn members_take_their_levels_from_the_nearest_workspace_around_them() {
        let member = "[package]\n[lints]\nworkspace = true\n";
        let answered = both(&[
            ("Cargo.toml", WORKSPACE),
            ("crates/a/Cargo.toml", member),
            ("crates/b/Cargo.toml", member),
        ])
        .unwrap();
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(answered.signals["packages"], 2);

        // A nearer workspace that lacks a rule decides, and is told once.
        let answered = both(&[
            ("Cargo.toml", WORKSPACE),
            ("crates/Cargo.toml", "[workspace.lints.clippy]\npanic = \"deny\"\n"),
            ("crates/a/Cargo.toml", member),
            ("crates/b/Cargo.toml", member),
        ])
        .unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "crates/Cargo.toml does not set unwrap_used. Add unwrap_used = \"warn\" under [workspace.lints.clippy]."
            ]
        );
        assert_eq!(places(&answered), ["crates/Cargo.toml"]);
    }

    #[test]
    fn a_member_that_does_not_inherit_is_told_how_to() {
        let answered = both(&[
            ("Cargo.toml", WORKSPACE),
            ("crates/a/Cargo.toml", "[package]\n"),
            ("crates/b/Cargo.toml", "[package]\n[lints.clippy]\npanic = \"deny\"\n"),
        ])
        .unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "crates/a/Cargo.toml does not set panic or unwrap_used. Cargo.toml does, for a package that takes its lints from the workspace: add workspace = true under [lints].",
                // It has levels of its own, which it cannot keep if it inherits.
                "crates/b/Cargo.toml does not set unwrap_used. Add unwrap_used = \"warn\" under [lints.clippy]."
            ]
        );
    }

    #[test]
    fn a_rule_that_is_switched_off_is_told_with_its_line() {
        let answered = both(&[(
            "Cargo.toml",
            "[package]\nname = \"a\"\n\n[lints.clippy]\nunwrap_used = \"allow\"\n",
        )])
        .unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "Cargo.toml switches off unwrap_used with \"allow\". Change that to \"warn\" or \"deny\".",
                "Cargo.toml does not set panic. Add panic = \"warn\" under [lints.clippy]."
            ]
        );
        assert_eq!(places(&answered), ["Cargo.toml", "Cargo.toml:5"]);
        assert_eq!(
            Value::Object(answered.signals),
            json!({
                "packages": 1,
                "rules": 2,
                "rules_not_set": [{"name": "panic", "where": "Cargo.toml"}],
                "allowed_rules": [{"name": "unwrap_used", "where": "Cargo.toml:5"}],
            })
        );
    }

    #[test]
    fn a_group_of_rules_does_not_switch_one_on() {
        let answered = both(&[(
            "Cargo.toml",
            "[package]\n[lints.clippy]\nrestriction = \"deny\"\nall = { level = \"deny\", priority = -1 }\n",
        )])
        .unwrap();
        assert_eq!(answered.verdict, Verdict::NotHeld);
    }

    #[test]
    fn many_packages_with_the_same_fault_are_one_sentence_and_each_a_place() {
        let paths: Vec<String> = (1..=7).map(|n| format!("crates/{n}/Cargo.toml")).collect();
        let manifests: Vec<(&str, &str)> =
            paths.iter().map(|path| (path.as_str(), "[package]\n")).collect();
        let answered = look(&names(&["panic"]), Path::new(""), &files(&manifests), &[]).unwrap();
        assert_eq!(
            answered.evidence,
            [
                "crates/1/Cargo.toml, crates/2/Cargo.toml, crates/3/Cargo.toml, crates/4/Cargo.toml, crates/5/Cargo.toml and 2 more do not set panic. Add panic = \"warn\" under [lints.clippy]."
            ]
        );
        assert_eq!(answered.locations.len(), 7);
    }

    #[test]
    fn with_no_package_there_is_nothing_to_say() {
        for manifests in [&[][..], &[("Cargo.toml", WORKSPACE)]] {
            assert_eq!(both(manifests).unwrap(), Answered::of(Verdict::DoesNotApply));
        }
    }

    #[test]
    fn a_manifest_that_cannot_be_used_gives_no_verdict_and_is_named() {
        let sound = ("Cargo.toml", "[package]\n[lints.clippy]\npanic = \"deny\"\n");
        for (text, why) in [
            ("[package\n", ""),
            ("[package]\n[lints.clippy]\npanic = 3\n", ""),
            (
                "[package]\n[lints.clippy]\npanic = \"loud\"\n",
                "it sets panic to 'loud', which is not a level",
            ),
            (
                "[package]\n[lints]\nworkspace = true\n",
                "it takes its lints from a workspace, and no Cargo.toml around it has one",
            ),
        ] {
            let reason = both(&[sound, ("crates/a/Cargo.toml", text)]).unwrap_err();
            let said = format!("crates/a/Cargo.toml cannot be used: {why}");
            assert!(reason.starts_with(&said) && reason.len() > 40, "{reason}");
            assert!(!reason.contains('\n'), "{reason}");
        }
        let unreadable = [File {
            path: "Cargo.toml".into(),
            text: Err("Permission denied".into()),
        }];
        assert_eq!(
            look(&names(&["panic"]), Path::new(""), &unreadable, &[]).unwrap_err(),
            "Cargo.toml cannot be used: Permission denied"
        );
    }

    #[test]
    fn a_project_below_the_root_is_looked_at_alone_with_the_workspace_around_it() {
        let manifests = files(&[
            ("Cargo.toml", WORKSPACE),
            ("other/Cargo.toml", "not toml"),
            ("tools/a/Cargo.toml", "[package]\n[lints]\nworkspace = true\n"),
            ("tools-old/Cargo.toml", "[package]\n"),
        ]);
        let answered =
            look(&names(&["panic"]), Path::new("tools"), &manifests, &files(&[("ci", DENIES)]));
        let answered = answered.unwrap();
        assert_eq!(answered.verdict, Verdict::FoundNoFault);
        assert_eq!(answered.signals["packages"], 1);
    }

    /// What is left to judge of a rule at a level, with gates of this text.
    fn left(level: &str, gate: &str) -> Vec<ToJudge> {
        let manifest = format!("[package]\n[lints.clippy]\npanic = \"{level}\"\n");
        look(
            &names(&["panic"]),
            Path::new(""),
            &files(&[("Cargo.toml", &manifest)]),
            &files(&[(".hone-gates.json", gate)]),
        )
        .unwrap()
        .to_judge
    }

    #[test]
    fn a_person_judges_whether_clippy_runs_when_no_gate_is_seen() {
        for gate in [
            "",
            "run: cargo test",
            "  # run: cargo clippy",
            "run: x # cargo clippy",
        ] {
            let left = left("deny", gate);
            assert_eq!(left.len(), 1, "{gate}");
            assert!(left[0].text.starts_with("Does something run Clippy on every change?"));
            assert_eq!(left[0].locations, []);
        }
    }

    #[test]
    fn a_person_judges_whether_a_warning_stops_a_change() {
        let weak = "{\n\"command\": \"cargo clippy --all-targets\"\n}";
        // A rule at deny stops it by itself.
        assert_eq!(left("deny", weak), []);
        for flag in ["-D warnings", "-Dwarnings", "--deny warnings"] {
            assert_eq!(left("warn", &format!("{weak}\ncargo clippy -- {flag}")), [], "{flag}");
        }
        assert_eq!(
            left("warn", weak),
            [ToJudge {
                text: "Does a warning from Clippy stop a change? No line that runs it has -D warnings, and the settings only warn for panic.".into(),
                locations: vec![Location {
                    path: ".hone-gates.json".into(),
                    line: Some(2),
                }],
            }]
        );
    }
}
