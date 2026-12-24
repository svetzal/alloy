//! What the settings of Ruff do with a rule, worked out as Ruff 0.17 does.
//!
//! A selector is a code, the start of one, or `ALL`. In preview mode it can also be
//! the name of a rule or a category. The selector that says most about a rule
//! decides, and `ignore` wins when two say as much. A file goes over the one that it
//! extends, and its `select` puts aside all that was selected and ignored there.
//!
//! A selector that this version of Ruff does not know is about no rule here,
//! because another version can know it.
use super::known::{self, Category, Rule, State};
use crate::lint::{File, cannot_be_used, folder, line_at, named_from, shown};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};
use toml::Spanned;

/// The file that can hold much more than the settings of Ruff.
pub const PYPROJECT: &str = "pyproject.toml";
/// The files that hold its settings. The first one that a folder has counts.
pub const SETTINGS: [&str; 3] = [".ruff.toml", "ruff.toml", PYPROJECT];

type Selectors = Vec<Spanned<String>>;
/// Selectors by the pattern of the files that they are about.
type ByPattern = BTreeMap<String, Selectors>;

#[derive(Deserialize)]
struct Pyproject {
    tool: Option<Tool>,
}

#[derive(Deserialize)]
struct Tool {
    ruff: Option<Table>,
}

/// The settings of a file, and those under `lint` in it. Ruff still takes what is
/// about rules in either place.
#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Table {
    extend: Option<String>,
    lint: Option<Box<Table>>,
    preview: Option<bool>,
    explicit_preview_rules: Option<bool>,
    select: Option<Selectors>,
    extend_select: Option<Selectors>,
    ignore: Option<Selectors>,
    extend_ignore: Option<Selectors>,
    per_file_ignores: Option<ByPattern>,
    extend_per_file_ignores: Option<ByPattern>,
    pydocstyle: Option<Pydocstyle>,
}

#[derive(Deserialize)]
struct Pydocstyle {
    convention: Option<String>,
}

/// What a file says. There is nothing for a `pyproject.toml` that is not about Ruff.
fn read(file: &File) -> Result<Option<Table>, String> {
    let text = file.text.as_ref().map_err(|why| cannot_be_used(&file.path, why))?;
    let table = if file.path.ends_with(PYPROJECT) {
        toml::from_str(text).map(|says: Pyproject| says.tool.and_then(|tool| tool.ruff))
    } else {
        toml::from_str(text).map(Some)
    };
    table.map_err(|error| cannot_be_used(&file.path, error.message()))
}

/// The files that these extend, by their paths from the root of the codebase. Some
/// can be missing.
pub fn extended(files: &[File]) -> BTreeSet<PathBuf> {
    files
        .iter()
        // What cannot be used is told when a project needs it.
        .filter_map(|file| extends(&file.path, &read(file).ok()??).ok()?)
        .collect()
}

/// The path of the file that settings extend.
fn extends(path: &Path, says: &Table) -> Result<Option<PathBuf>, String> {
    let Some(name) = &says.extend else {
        return Ok(None);
    };
    // Ruff puts the home folder and what the environment holds in place of these.
    let depends_on_computer = name.starts_with('~') || name.contains('$');
    named_from(path, name)
        .filter(|_| !depends_on_computer)
        .map(Some)
        .ok_or_else(|| {
            cannot_be_used(path, &format!("it extends '{name}', which is outside the codebase"))
        })
}

/// One file among those that make up the settings of a folder.
struct Layer<'a> {
    path: &'a Path,
    text: &'a str,
    lint: Table,
    /// What it says of preview mode for all of Ruff, and not only for the linter.
    preview: Option<bool>,
}

impl<'a> Layer<'a> {
    fn of(path: &'a Path, text: &'a str, says: Table) -> Self {
        let preview = says.preview;
        let own = says.lint.map(|lint| *lint).unwrap_or_default();
        Self {
            path,
            text,
            preview,
            lint: Table {
                extend: None,
                lint: None,
                preview: own.preview,
                explicit_preview_rules: own.explicit_preview_rules.or(says.explicit_preview_rules),
                select: own.select.or(says.select),
                extend_select: own.extend_select.or(says.extend_select),
                ignore: own.ignore.or(says.ignore),
                extend_ignore: own.extend_ignore.or(says.extend_ignore),
                per_file_ignores: own.per_file_ignores.or(says.per_file_ignores),
                extend_per_file_ignores: own
                    .extend_per_file_ignores
                    .or(says.extend_per_file_ignores),
                pydocstyle: own.pydocstyle.or(says.pydocstyle),
            },
        }
    }

    fn selected(&self) -> impl Iterator<Item = &Spanned<String>> {
        self.lint.select.iter().chain(&self.lint.extend_select).flatten()
    }

    fn ignored(&self) -> impl Iterator<Item = &Spanned<String>> {
        self.lint.ignore.iter().chain(&self.lint.extend_ignore).flatten()
    }

    fn place(&self, selector: &Spanned<String>) -> Place {
        Place {
            path: shown(self.path),
            line: line_at(self.text, selector.span().start),
        }
    }
}

/// The files with settings, and those they extend.
pub struct Files<'a> {
    pub settings: &'a [File],
    pub extended: &'a [File],
}

impl<'a> Files<'a> {
    /// The file that counts in a folder.
    pub fn in_folder(&self, folder: &Path) -> Result<Option<&'a File>, String> {
        for name in SETTINGS {
            let path = folder.join(name);
            if let Some(file) = self.settings.iter().find(|file| file.path == path)
                && read(file)?.is_some()
            {
                return Ok(Some(file));
            }
        }
        Ok(None)
    }

    /// The nearest file for a folder, in it or around it. Ruff does not put it
    /// together with those further out.
    pub fn nearest(&self, folder: &Path) -> Result<Option<&'a File>, String> {
        for folder in folder.ancestors() {
            if let Some(file) = self.in_folder(folder)? {
                return Ok(Some(file));
            }
        }
        Ok(None)
    }

    /// The files that count in the folders below this one.
    pub fn below(&self, project: &Path) -> Result<Vec<&'a File>, String> {
        let folders: BTreeSet<&Path> = self
            .settings
            .iter()
            .map(|file| folder(&file.path))
            .filter(|folder| folder.starts_with(project) && *folder != project)
            .collect();
        folders
            .into_iter()
            .filter_map(|folder| self.in_folder(folder).transpose())
            .collect()
    }

    /// The settings in a file, together with those it extends.
    pub fn from(&self, file: &'a File) -> Result<Settings<'a>, String> {
        let mut layers: Vec<Layer> = vec![];
        let mut next = Some(file);
        while let Some(file) = next {
            if layers.iter().any(|layer| layer.path == file.path) {
                return Err(cannot_be_used(&file.path, "it extends itself, through other files"));
            }
            let says = read(file)?.unwrap_or_default();
            next = match extends(&file.path, &says)? {
                None => None,
                Some(path) => {
                    let found = self
                        .settings
                        .iter()
                        .chain(self.extended)
                        .find(|other| other.path == path && other.text.is_ok());
                    Some(found.ok_or_else(|| {
                        let why = format!("it extends {}, which cannot be read", shown(&path));
                        cannot_be_used(&file.path, &why)
                    })?)
                }
            };
            let text = file.text.as_deref().unwrap_or_default();
            layers.push(Layer::of(&file.path, text, says));
        }
        layers.reverse();
        Settings { layers }.checked()
    }
}

/// How much a selector says about a rule, from little to much.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    All,
    Category,
    /// The start of a code, by its length.
    Prefix(usize),
    /// The rule itself.
    Rule,
}

/// Where something is said.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub path: String,
    pub line: u64,
}

/// How a rule stands in settings.
#[derive(Debug, PartialEq, Eq)]
pub enum Standing {
    On {
        /// No setting switches it on.
        by_itself: bool,
    },
    Off(Why),
}

/// Why a rule is off.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// This selector ignores it.
    Ignored {
        selector: String,
        at: Place,
    },
    /// It needs preview mode.
    NoPreview,
    /// A convention for docstrings leaves it out.
    Convention {
        name: String,
        path: String,
    },
    /// Ruff leaves it out, because this rule is on.
    Rival(&'static str),
    NotSelected,
}

/// What selectors make of a rule, before Ruff looks at docstrings.
struct Selected {
    on: bool,
    by_itself: bool,
    /// A selector is this rule and no other.
    exactly: bool,
    ignored: Option<(String, Place)>,
}

/// The settings of a folder: the files that make them up, each over the one before
/// it. Without a file, they are what Ruff does by itself.
#[derive(Default)]
pub struct Settings<'a> {
    layers: Vec<Layer<'a>>,
}

impl Settings<'_> {
    /// Refuse what this version of Ruff refuses, when that has to do with rules
    /// that it knows.
    fn checked(self) -> Result<Self, String> {
        for layer in &self.layers {
            if let Some(name) =
                layer.lint.pydocstyle.as_ref().and_then(|style| style.convention.as_ref())
                && known::is_against(name, "").is_none()
            {
                let why = format!("it names the convention '{name}', which Ruff does not have");
                return Err(cannot_be_used(layer.path, &why));
            }
            let by_name = layer.selected().chain(layer.ignored()).find(|selector| {
                let selector = selector.get_ref().as_str();
                Category::named(selector).is_some()
                    || known::rule(selector).is_some_and(|rule| {
                        // A code is never called by its name here.
                        !selector.starts_with(|first: char| first.is_ascii_uppercase())
                            && rule.state != State::Removed
                    })
            });
            if let Some(selector) = by_name
                && !self.preview()
            {
                let why = format!(
                    "it selects '{}' by name, which Ruff refuses without preview = true",
                    selector.get_ref()
                );
                return Err(cannot_be_used(layer.path, &why));
            }
        }
        Ok(self)
    }

    /// The last file that says something, over the others.
    fn last<T>(&self, says: impl Fn(&Layer) -> Option<T>) -> Option<T> {
        self.layers.iter().rev().find_map(says)
    }

    fn preview(&self) -> bool {
        self.last(|layer| layer.lint.preview)
            .or_else(|| self.last(|layer| layer.preview))
            .unwrap_or_default()
    }

    /// How much a selector says about a rule. There is nothing when it is not about
    /// it, or does not take in a rule in preview.
    fn reach(&self, selector: &str, rule: &Rule) -> Option<Reach> {
        let selector = known::current(selector);
        let reach = if selector == rule.id() || selector == rule.name {
            Reach::Rule
        } else if selector == "ALL" {
            Reach::All
        } else if let Some(category) = Category::named(selector) {
            (category == rule.category).then_some(Reach::Category)?
        } else {
            let code = rule.code?;
            (code.starts_with(selector) && is_whole_linter(selector, code))
                .then_some(Reach::Prefix(selector.len()))?
        };
        let takes_in_preview = || {
            let only_exact = self.last(|layer| layer.lint.explicit_preview_rules);
            self.preview() && (reach == Reach::Rule || !only_exact.unwrap_or_default())
        };
        (rule.state != State::Preview || takes_in_preview()).then_some(reach)
    }

    fn is_on_by_itself(&self, rule: &Rule) -> bool {
        if !self.preview() {
            return rule.state == State::On;
        }
        let only_exact = self.last(|layer| layer.lint.explicit_preview_rules).unwrap_or_default();
        rule.category.is_on_in_preview()
            && match rule.state {
                State::On | State::Off => true,
                State::Preview => !only_exact,
                State::Removed => false,
            }
    }

    /// The selector that says most about a rule, the first of those that say as much.
    fn most<'s>(
        &self,
        selectors: impl Iterator<Item = (&'s Layer<'s>, &'s Spanned<String>)>,
        rule: &Rule,
    ) -> Option<(Reach, &'s Layer<'s>, &'s Spanned<String>)> {
        let mut most: Option<(Reach, _, _)> = None;
        for (layer, selector) in selectors {
            if let Some(reach) = self.reach(selector.get_ref(), rule)
                && most.is_none_or(|(most, ..)| reach > most)
            {
                most = Some((reach, layer, selector));
            }
        }
        most
    }

    fn selected(&self, rule: &Rule) -> Selected {
        let on = self.is_on_by_itself(rule);
        let mut now = Selected {
            on,
            by_itself: on,
            exactly: false,
            ignored: None,
        };
        // What a file ignores counts for the next one too, when it selects nothing.
        let mut carried: Option<&Layer> = None;
        for layer in &self.layers {
            let on = self.most(layer.selected().map(|selector| (layer, selector)), rule);
            let ignoring = [Some(layer), carried.take()].into_iter().flatten();
            let off = self.most(
                ignoring.flat_map(|layer| layer.ignored().map(move |selector| (layer, selector))),
                rule,
            );
            if let Some(select) = &layer.lint.select {
                now = Selected {
                    on: false,
                    by_itself: false,
                    exactly: false,
                    ignored: None,
                };
                if select.is_empty() && layer.selected().next().is_none() {
                    carried = Some(layer);
                }
            }
            now.exactly |= on.is_some_and(|(reach, ..)| reach == Reach::Rule);
            let on = on.map(|(reach, ..)| reach);
            match off {
                Some((reach, layer, selector)) if Some(reach) >= on => {
                    now.on = false;
                    now.ignored = Some((selector.get_ref().clone(), layer.place(selector)));
                }
                _ if on.is_some() => {
                    (now.on, now.by_itself, now.ignored) = (true, false, None);
                }
                _ => {}
            }
        }
        now
    }

    /// The convention for docstrings that leaves a rule out, and the file with it.
    fn against(&self, rule: &Rule) -> Option<(String, String)> {
        let (name, path) = self.last(|layer| {
            let name = layer.lint.pydocstyle.as_ref()?.convention.clone()?;
            Some((name, shown(layer.path)))
        })?;
        known::is_against(&name, rule.code?)?.then_some((name, path))
    }

    /// Whether a rule is on, and why when it is off.
    pub fn standing(&self, rule: &Rule) -> Standing {
        let now = self.selected(rule);
        if !now.on {
            return Standing::Off(match now.ignored {
                Some((selector, at)) => Why::Ignored { selector, at },
                None if rule.state == State::Preview && !self.preview() => Why::NoPreview,
                None => Why::NotSelected,
            });
        }
        if let Some((name, path)) = self.against(rule).filter(|_| !now.exactly) {
            return Standing::Off(Why::Convention { name, path });
        }
        if let Some(rival) = rule.code.and_then(known::rival)
            && matches!(self.standing(&rival), Standing::On { .. })
        {
            return Standing::Off(Why::Rival(rival.id()));
        }
        Standing::On {
            by_itself: now.by_itself,
        }
    }

    /// The patterns of the files for which a rule is left out, each with its place.
    pub fn left_out(&self, rule: &Rule) -> Vec<(&str, Place)> {
        let own = self.layers.iter().rev().find(|layer| layer.lint.per_file_ignores.is_some());
        let own = own.map(|layer| (layer, &layer.lint.per_file_ignores));
        let more = self.layers.iter().map(|layer| (layer, &layer.lint.extend_per_file_ignores));
        own.into_iter()
            .chain(more)
            .flat_map(|(layer, says)| says.iter().flatten().map(move |says| (layer, says)))
            .filter_map(|(layer, (pattern, selectors))| {
                let about =
                    selectors.iter().find(|one| self.reach(one.get_ref(), rule).is_some())?;
                Some((pattern.as_str(), layer.place(about)))
            })
            .collect()
    }
}

/// Whether a selector and a code that starts with it are of one linter: `D` is not
/// about `DTZ001`. Only those of Pylint have a letter of their own after its name.
fn is_whole_linter(selector: &str, code: &str) -> bool {
    let letters = |text: &str| text.trim_end_matches(|last: char| last.is_ascii_digit()).len();
    selector == "PL" || letters(selector) == letters(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(texts: &[(&str, &str)]) -> Vec<File> {
        texts
            .iter()
            .map(|(path, text)| File {
                path: path.into(),
                text: Ok((*text).to_owned()),
            })
            .collect()
    }

    /// How a rule stands with this in `ruff.toml`.
    fn with(text: &str, rule: &str) -> Standing {
        over(&[("ruff.toml", text)], rule)
    }

    /// The same for the first of these files, which can extend the others.
    fn over(texts: &[(&str, &str)], rule: &str) -> Standing {
        let settings = files(texts);
        let files = Files {
            settings: &settings,
            extended: &[],
        };
        files.from(&settings[0]).unwrap().standing(&known::rule(rule).unwrap())
    }

    const ON: Standing = Standing::On { by_itself: false };
    const BY_ITSELF: Standing = Standing::On { by_itself: true };
    const NOT_SELECTED: Standing = Standing::Off(Why::NotSelected);

    fn ignored(selector: &str, path: &str, line: u64) -> Standing {
        Standing::Off(Why::Ignored {
            selector: selector.to_owned(),
            at: Place {
                path: path.to_owned(),
                line,
            },
        })
    }

    #[test]
    fn a_rule_is_selected_by_its_code_or_by_the_start_of_it() {
        for selector in ["ANN401", "ANN4", "ANN", "ALL"] {
            for key in ["select", "extend-select"] {
                let text = format!("[lint]\n{key} = [\"{selector}\"]");
                assert_eq!(with(&text, "ANN401"), ON, "{text}");
            }
        }
        for selector in ["A", "AN", "ANN2", "ann401", "ANN4010", "NEW123", ""] {
            let text = format!("lint.select = [\"{selector}\"]");
            assert_eq!(with(&text, "ANN401"), NOT_SELECTED, "{selector}");
        }
    }

    #[test]
    fn one_letter_can_stand_for_more_than_one_linter_but_not_for_every_name_with_it() {
        for (selector, rule, stands) in [
            ("C", "C901", ON),
            ("C", "C416", ON),
            ("C", "COM812", NOT_SELECTED),
            ("T", "T201", ON),
            ("T", "TRY003", NOT_SELECTED),
            ("D", "DTZ001", NOT_SELECTED),
            ("PL", "PLR0913", ON),
            ("PLR", "PLR0913", ON),
            ("PLR09", "PLR0913", ON),
            ("PLW", "PLR0913", NOT_SELECTED),
            ("P", "PLR0913", NOT_SELECTED),
        ] {
            let text = format!("lint.select = [\"{selector}\"]");
            assert_eq!(with(&text, rule), stands, "{selector} for {rule}");
        }
    }

    #[test]
    fn the_longer_start_of_a_code_decides_and_ignore_wins_a_tie() {
        for (select, ignore, off) in [
            ("B", "B006", true),
            ("B006", "B", false),
            ("B0", "B", false),
            ("B", "B0", true),
            ("B", "B", true),
            ("ALL", "B", true),
            ("B", "ALL", false),
            ("B006", "B006", true),
        ] {
            let text = format!("[lint]\nselect = [\"{select}\"]\nignore = [\"{ignore}\"]");
            let expected = if off {
                ignored(ignore, "ruff.toml", 3)
            } else {
                ON
            };
            assert_eq!(with(&text, "B006"), expected, "{text}");
        }
        let both = "[lint]\nselect = [\"B\"]\nignore = [\"B006\"]\nextend-select = [\"B006\"]\n";
        assert_eq!(with(both, "B006"), ignored("B006", "ruff.toml", 3));
        let extended = "[lint]\nselect = [\"B\"]\nextend-ignore = [\n  \"B006\",\n]";
        assert_eq!(with(extended, "B006"), ignored("B006", "ruff.toml", 4));
    }

    #[test]
    fn a_code_that_ruff_has_renamed_still_counts() {
        for selector in ["TCH", "TCH001", "TC"] {
            let text = format!("lint.select = [\"{selector}\"]");
            assert_eq!(with(&text, "TC001"), ON, "{selector}");
        }
    }

    #[test]
    fn without_select_ruff_has_rules_of_its_own() {
        for text in ["", "line-length = 100", "lint.extend-select = [\"I\"]"] {
            assert_eq!(with(text, "B006"), BY_ITSELF, "{text}");
            assert_eq!(with(text, "ANN401"), NOT_SELECTED, "{text}");
        }
        assert_eq!(with("lint.select = [\"I\"]", "B006"), NOT_SELECTED);
        assert_eq!(with("lint.select = []", "B006"), NOT_SELECTED);
        assert_eq!(with("lint.ignore = [\"B\"]", "B006"), ignored("B", "ruff.toml", 1));
        assert_eq!(with("lint.extend-select = [\"B006\"]", "B006"), ON);
    }

    #[test]
    fn a_rule_in_preview_needs_preview_mode() {
        let preview = "B901";
        for text in ["lint.select = [\"B901\"]", "lint.select = [\"B\"]", ""] {
            assert_eq!(with(text, preview), Standing::Off(Why::NoPreview), "{text}");
        }
        for text in [
            "preview = true\nlint.select = [\"B\"]",
            "lint.preview = true\nlint.select = [\"B\"]",
            "preview = false\nlint.preview = true\nlint.select = [\"B901\"]",
        ] {
            assert_eq!(with(text, preview), ON, "{text}");
        }
        let off = "preview = true\nlint.preview = false\nlint.select = [\"B\"]";
        assert_eq!(with(off, preview), Standing::Off(Why::NoPreview));
        let explicit = "preview = true\n[lint]\nexplicit-preview-rules = true\n";
        assert_eq!(with(&format!("{explicit}select = [\"B\"]"), preview), NOT_SELECTED);
        assert_eq!(with(&format!("{explicit}select = [\"B901\"]"), preview), ON);
    }

    #[test]
    fn in_preview_mode_rules_have_names_and_categories() {
        let with = |selector: &str, rule: &str| {
            with(&format!("preview = true\nlint.select = [\"{selector}\"]"), rule)
        };
        for name in [
            "mutable-parameter-default",
            "mutable-argument-default",
            "suspicious",
        ] {
            assert_eq!(with(name, "B006"), ON, "{name}");
        }
        assert_eq!(with("pedantic", "B006"), NOT_SELECTED);
        // This one has no code.
        assert_eq!(with("pytest-fixture-autouse", "pytest-fixture-autouse"), ON);
        assert_eq!(with("PT", "pytest-fixture-autouse"), NOT_SELECTED);
        // A category says less than the start of a code.
        let both = "preview = true\nlint.select = [\"suspicious\"]\nlint.ignore = [\"B\"]";
        assert_eq!(super::tests::with(both, "B006"), ignored("B", "ruff.toml", 3));
        // Other rules are on by themselves.
        assert_eq!(super::tests::with("preview = true", "S501"), BY_ITSELF);
        assert_eq!(super::tests::with("", "S501"), NOT_SELECTED);
    }

    #[test]
    fn the_older_places_of_settings_count_where_the_newer_say_nothing() {
        assert_eq!(with("select = [\"ANN\"]", "ANN401"), ON);
        assert_eq!(with("select = [\"ANN\"]\n[lint]\nselect = [\"B\"]", "ANN401"), NOT_SELECTED);
        assert_eq!(
            with("ignore = [\"ANN401\"]\n[lint]\nselect = [\"ANN401\"]", "ANN401"),
            ignored("ANN401", "ruff.toml", 1)
        );
    }

    #[test]
    fn a_file_goes_over_the_one_that_it_extends() {
        let base = "[lint]\nselect = [\"ANN\"]\nignore = [\"ANN401\", \"B\"]\n";
        for (own, rule, stands) in [
            ("", "ANN401", ignored("ANN401", "base.toml", 3)),
            ("", "ANN001", ON),
            // It can take back what the other ignores.
            ("lint.extend-select = [\"ANN\"]", "ANN401", ON),
            ("lint.select = [\"ANN\"]", "ANN401", ON),
            ("lint.select = [\"B\"]", "ANN001", NOT_SELECTED),
            ("lint.ignore = [\"ANN\"]", "ANN001", ignored("ANN", "ruff.toml", 2)),
        ] {
            let own = format!("extend = \"./base.toml\"\n{own}");
            assert_eq!(
                over(&[("ruff.toml", &own), ("base.toml", base)], rule),
                stands,
                "{own} for {rule}"
            );
        }
    }

    #[test]
    fn what_is_ignored_beside_an_empty_select_counts_for_the_next_file() {
        let base = "[lint]\nselect = []\nignore = [\"ANN401\"]\n";
        let own = "extend = \"base.toml\"\nlint.select = [\"ANN\"]";
        let texts = [("ruff.toml", own), ("base.toml", base)];
        assert_eq!(over(&texts, "ANN401"), ignored("ANN401", "base.toml", 3));
        assert_eq!(over(&texts, "ANN001"), ON);
    }

    #[test]
    fn files_can_extend_one_after_another() {
        let texts = [
            ("apps/web/pyproject.toml", "[tool.ruff]\nextend = \"../../pyproject.toml\""),
            ("pyproject.toml", "[tool.ruff]\nextend = \".config/ours.toml\"\npreview = true"),
            (".config/ours.toml", "lint.extend-select = [\"B901\", \"ANN\"]"),
        ];
        assert_eq!(over(&texts, "ANN401"), ON);
        assert_eq!(over(&texts, "B901"), ON);
    }

    #[test]
    fn a_convention_for_docstrings_leaves_out_what_is_not_named() {
        let with = |select: &str| {
            let text = format!(
                "[lint]\nselect = [\"{select}\"]\n[lint.pydocstyle]\nconvention = \"google\""
            );
            with(&text, "D401")
        };
        let left_out = Standing::Off(Why::Convention {
            name: "google".into(),
            path: "ruff.toml".into(),
        });
        assert_eq!(with("D"), left_out);
        assert_eq!(with("D4"), left_out);
        assert_eq!(with("D401"), ON);
        assert_eq!(super::tests::with("lint.select = [\"D\"]", "D401"), ON);
    }

    #[test]
    fn of_two_rules_that_cannot_go_together_ruff_leaves_one_out() {
        assert_eq!(with("lint.select = [\"D\"]", "D203"), Standing::Off(Why::Rival("D211")));
        assert_eq!(with("lint.select = [\"D\"]", "D211"), ON);
        assert_eq!(with("lint.select = [\"D\"]\nlint.ignore = [\"D211\"]", "D203"), ON);
    }

    #[test]
    fn a_rule_can_be_left_out_for_some_files() {
        let own = "extend = \"base.toml\"\n[lint.per-file-ignores]\n\"tests/**\" = [\n  \"S101\",\n  \"B\",\n]\n\"docs/*\" = [\"D\"]\n[lint.extend-per-file-ignores]\n\"!src/**\" = [\"ALL\"]\n";
        let base = "[lint.per-file-ignores]\n\"old/*\" = [\"B006\"]\n[lint.extend-per-file-ignores]\n\"new/*\" = [\"B006\"]\n";
        let settings = files(&[("ruff.toml", own), ("base.toml", base)]);
        let files = Files {
            settings: &settings,
            extended: &[],
        };
        let left_out = |file: &File, rule: &str| -> Vec<String> {
            let settings = files
                .from(settings.iter().find(|known| known.path == file.path).unwrap())
                .unwrap();
            let rule = known::rule(rule).unwrap();
            let left_out = settings.left_out(&rule);
            left_out
                .into_iter()
                .map(|(pattern, at)| format!("{pattern} {}:{}", at.path, at.line))
                .collect()
        };
        assert_eq!(
            left_out(&settings[0], "B006"),
            [
                "tests/** ruff.toml:5",
                "new/* base.toml:4",
                "!src/** ruff.toml:9"
            ]
        );
        assert_eq!(left_out(&settings[1], "B006"), ["old/* base.toml:2", "new/* base.toml:4"]);
        assert_eq!(left_out(&settings[1], "ANN401"), [""; 0]);
    }

    #[test]
    fn one_file_counts_in_a_folder_and_the_nearest_folder_counts() {
        let settings = files(&[
            (".ruff.toml", ""),
            ("ruff.toml", ""),
            ("a/ruff.toml", ""),
            ("a/pyproject.toml", "[tool.ruff]"),
            ("a/b/pyproject.toml", "[project]\nname = \"b\""),
            ("a/c/pyproject.toml", "[tool.ruff]"),
        ]);
        let files = Files {
            settings: &settings,
            extended: &[],
        };
        for (folder, path) in [
            ("", ".ruff.toml"),
            ("d", ".ruff.toml"),
            ("a", "a/ruff.toml"),
            ("a/b", "a/ruff.toml"),
            ("a/c", "a/c/pyproject.toml"),
        ] {
            let nearest = files.nearest(Path::new(folder)).unwrap().unwrap();
            assert_eq!(nearest.path, Path::new(path), "{folder}");
        }
        let below: Vec<_> = files
            .below(Path::new(""))
            .unwrap()
            .iter()
            .map(|file| shown(&file.path))
            .collect();
        assert_eq!(below, ["a/ruff.toml", "a/c/pyproject.toml"]);
    }

    #[test]
    fn settings_that_cannot_be_used_say_why() {
        for (text, why) in [
            ("lint.select = \"B\"", "invalid type: string \"B\", expected a sequence"),
            ("extend = \"ruff.toml\"", "it extends itself, through other files"),
            ("extend = \"base.toml\"", "it extends base.toml, which cannot be read"),
            (
                "extend = \"../base.toml\"",
                "it extends '../base.toml', which is outside the codebase",
            ),
            (
                "extend = \"~/base.toml\"",
                "it extends '~/base.toml', which is outside the codebase",
            ),
            (
                "extend = \"$X/base.toml\"",
                "it extends '$X/base.toml', which is outside the codebase",
            ),
            (
                "lint.select = [\"mutable-parameter-default\"]",
                "it selects 'mutable-parameter-default' by name, which Ruff refuses without preview = true",
            ),
            (
                "lint.ignore = [\"style\"]",
                "it selects 'style' by name, which Ruff refuses without preview = true",
            ),
            (
                "lint.pydocstyle.convention = \"ours\"",
                "it names the convention 'ours', which Ruff does not have",
            ),
        ] {
            let settings = files(&[("ruff.toml", text)]);
            let files = Files {
                settings: &settings,
                extended: &[],
            };
            let said = files.from(&settings[0]).err().unwrap();
            assert_eq!(said, format!("ruff.toml cannot be used: {why}"), "{text}");
        }
    }

    #[test]
    fn the_files_that_settings_extend_are_known_before_they_are_read() {
        let settings = files(&[
            ("ruff.toml", "extend = \".config/ours.toml\""),
            ("a/pyproject.toml", "[tool.ruff]\nextend = \"../shared.toml\""),
            ("b/ruff.toml", "extend = ["),
            ("c/ruff.toml", "extend = \"../../out.toml\""),
        ]);
        let expected = [".config/ours.toml", "shared.toml"].map(PathBuf::from);
        assert_eq!(extended(&settings), BTreeSet::from(expected));
    }

    /// The names of the rules that are on, with one of these texts in `ruff.toml` and
    /// one in `base.toml`.
    fn on_here(own: &str, base: &str) -> BTreeSet<String> {
        let settings = files(&[("ruff.toml", own), ("base.toml", base)]);
        let files = Files {
            settings: &settings,
            extended: &[],
        };
        let settings = files.from(&settings[0]).unwrap();
        known::all()
            .filter(|rule| rule.state != State::Removed)
            .filter(|rule| matches!(settings.standing(rule), Standing::On { .. }))
            .map(|rule| rule.name.to_owned())
            .collect()
    }

    /// The names of the rules that Ruff says it has on.
    fn on_in_ruff(told: &str) -> BTreeSet<String> {
        let (_, rules) = told.split_once("linter.rules.enabled = [").expect("Ruff takes them");
        let (rules, _) = rules.split_once(']').unwrap();
        // Each is "name (CODE),", or "name," without a code.
        rules
            .lines()
            .filter_map(|line| line.trim().split([' ', ',']).next())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    #[ignore = "integration: needs uvx and the network"]
    fn this_is_what_ruff_does_with_the_same_settings() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.py"), "").unwrap();
        let assert_same_as_ruff = |own: &str, base: &str| {
            for (path, text) in [("ruff.toml", own), ("base.toml", base)] {
                std::fs::write(folder.path().join(path), text).unwrap();
            }
            let told = std::process::Command::new("uvx")
                .args([
                    "ruff@0.17.8",
                    "check",
                    "--no-cache",
                    "--show-settings",
                    "a.py",
                ])
                .current_dir(folder.path())
                .output()
                .unwrap();
            let told = on_in_ruff(&String::from_utf8(told.stdout).unwrap());
            let on = on_here(own, base);
            let differ: Vec<_> = on.symmetric_difference(&told).collect();
            assert!(differ.is_empty(), "{own}: {differ:?}");
        };
        let base = "[lint]\nselect = [\"ANN\", \"D\"]\nignore = [\"ANN401\", \"B\"]\n";
        let carried = "[lint]\nselect = []\nignore = [\"E501\", \"B0\"]\n";
        for (own, base) in [
            ("", ""),
            ("preview = true", ""),
            ("preview = true\nlint.explicit-preview-rules = true", ""),
            ("lint.select = [\"ALL\"]", ""),
            ("preview = true\nlint.select = [\"ALL\"]", ""),
            (
                "lint.select = [\"C\", \"T\", \"PL\", \"D\", \"E\"]\nlint.ignore = [\"C9\", \"PLR\", \"T20\"]",
                "",
            ),
            (
                "lint.select = [\"C9\", \"T10\", \"PLR09\"]\nlint.ignore = [\"C90\", \"T1\", \"PL\"]",
                "",
            ),
            (
                "lint.select = [\"B\", \"B006\"]\nlint.ignore = [\"B0\"]\nlint.extend-select = [\"B00\"]",
                "",
            ),
            ("lint.select = [\"D\"]\nlint.pydocstyle.convention = \"google\"", ""),
            ("lint.select = [\"D\"]\nlint.pydocstyle.convention = \"numpy\"", ""),
            ("lint.select = [\"D\", \"D203\"]\nlint.pydocstyle.convention = \"pep257\"", ""),
            ("lint.select = [\"D\"]\nlint.ignore = [\"D211\", \"D212\"]", ""),
            (
                "select = [\"E\", \"F\"]\nextend-ignore = [\"E501\"]\n[lint]\nextend-select = [\"B\"]",
                "",
            ),
            ("select = [\"E\"]\nignore = [\"B006\"]\n[lint]\nselect = [\"B\"]", ""),
            (
                "preview = true\nlint.select = [\"suspicious\", \"ruff\", \"line-too-long\"]\nlint.ignore = [\"UP\"]",
                "",
            ),
            ("preview = true\nlint.preview = false\nlint.select = [\"RUF\"]", ""),
            ("extend = \"base.toml\"", base),
            ("extend = \"base.toml\"\nlint.extend-select = [\"B0\", \"ANN\"]", base),
            ("extend = \"base.toml\"\nlint.select = [\"B0\", \"ANN\"]", base),
            ("extend = \"base.toml\"\nlint.ignore = [\"ANN0\"]", base),
            ("extend = \"base.toml\"\nlint.select = [\"E\", \"B\"]", carried),
            ("extend = \"base.toml\"\nlint.extend-select = [\"E\", \"B\"]", carried),
        ] {
            assert_same_as_ruff(own, base);
        }
        for (before, now) in known::RENAMED {
            let gone = known::rule(now).is_some_and(|rule| rule.state == State::Removed);
            if !gone {
                assert_same_as_ruff(&format!("preview = true\nlint.select = [\"{before}\"]"), "");
            }
        }
    }
}
