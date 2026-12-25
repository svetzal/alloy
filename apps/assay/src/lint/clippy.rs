//! The settings of Clippy, in the `Cargo.toml` files of a project.
//!
//! A rule is on when a manifest sets it by its name to `warn`, `deny` or
//! `forbid`. Groups of rules are not read, because which rules a group holds
//! changes with the version of Clippy. Neither is `clippy.toml`.
use super::{
    File,
    cargo::{self, ByItself, Linter},
};
use crate::checks::Answered;
use std::path::Path;

/// The name that intents use for it.
pub const NAME: &str = "clippy";

const CLIPPY: Linter = Linter {
    name: "Clippy",
    table: "clippy",
    levels: |lints| &lints.clippy,
    commands: &["cargo clippy"],
    holds: |_, _| false,
    all_warnings: None,
    by_itself: |_, _| ByItself::Off,
    about_unsafe: &["undocumented_unsafe_blocks"],
};

/// Whether the manifests in a folder and below it switch these rules on.
pub fn look(
    rules: &[String],
    folder: &Path,
    manifests: &[File],
    gate_files: &[File],
) -> Result<Answered, String> {
    cargo::look(&CLIPPY, rules, folder, manifests, gate_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::ToJudge;
    use alloy_graph::domain::check::{Location, Verdict};
    use serde_json::{Value, json};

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

    const UNDOCUMENTED: &str = "undocumented_unsafe_blocks";

    /// What is said of `undocumented_unsafe_blocks` with a gate of this text.
    fn undocumented(manifests: &[(&str, &str)], gate: &str) -> Answered {
        look(
            &names(&[UNDOCUMENTED]),
            Path::new(""),
            &files(manifests),
            &files(&[("ci.yml", gate)]),
        )
        .unwrap()
    }

    #[test]
    fn a_package_that_forbids_unsafe_code_leaves_a_rule_about_it_nothing_to_judge() {
        for levels in [
            "[lints.rust]\nunsafe_code = \"forbid\"",
            "[lints.rust]\nunsafe-code = \"forbid\"",
            "[lints.rust]\nunsafe_code = { level = \"forbid\", priority = -1 }",
            "[lints.rust]\nunsafe_code = \"forbid\"\n[lints.clippy]\nundocumented_unsafe_blocks = \"allow\"",
        ] {
            let answered =
                undocumented(&[("Cargo.toml", &format!("[package]\n{levels}\n"))], DENIES);
            assert_eq!(answered.verdict, Verdict::FoundNoFault, "{levels}");
            assert_eq!(
                answered.evidence,
                [
                    "Every package sets unsafe_code = \"forbid\", so there is no unsafe code for undocumented_unsafe_blocks of Clippy to judge.",
                    super::super::LIMITS,
                ]
            );
        }
    }

    #[test]
    fn a_weaker_level_for_unsafe_code_settles_nothing() {
        for level in ["allow", "warn", "deny"] {
            let manifest = format!("[package]\n[lints.rust]\nunsafe_code = \"{level}\"\n");
            let answered = undocumented(&[("Cargo.toml", &manifest)], DENIES);
            assert_eq!(answered.verdict, Verdict::NotHeld, "{level}");
            // The package chose to let some code be unsafe, so forbid is not offered.
            assert_eq!(
                answered.evidence,
                [
                    "Cargo.toml does not set undocumented_unsafe_blocks. Add undocumented_unsafe_blocks = \"warn\" under [lints.clippy]."
                ]
            );
        }
    }

    #[test]
    fn forbidding_unsafe_code_settles_no_other_rule() {
        let manifest = "[package]\n[lints.rust]\nunsafe_code = \"forbid\"\n";
        assert_eq!(both(&[("Cargo.toml", manifest)]).unwrap().verdict, Verdict::NotHeld);
    }

    #[test]
    fn forbidding_unsafe_code_is_offered_only_where_it_would_settle_all_that_is_missing() {
        let bare = [("Cargo.toml", "[package]\n")];
        assert_eq!(
            undocumented(&bare, DENIES).evidence,
            [
                "Cargo.toml does not set undocumented_unsafe_blocks. Add undocumented_unsafe_blocks = \"warn\" under [lints.clippy], or unsafe_code = \"forbid\" under [lints.rust] if no code is unsafe."
            ]
        );
        let more = look(&names(&[UNDOCUMENTED, "panic"]), Path::new(""), &files(&bare), &[]);
        assert_eq!(
            more.unwrap().evidence,
            [
                "Cargo.toml does not set panic or undocumented_unsafe_blocks. Add panic = \"warn\" and undocumented_unsafe_blocks = \"warn\" under [lints.clippy]."
            ]
        );
    }

    const FORBIDS: &str = "[workspace.lints.rust]\nunsafe_code = \"forbid\"\n";
    const INHERITS: &str = "[package]\n[lints]\nworkspace = true\n";

    #[test]
    fn a_member_that_does_not_inherit_forbid_is_a_fault() {
        let answered = undocumented(
            &[
                ("Cargo.toml", FORBIDS),
                ("a/Cargo.toml", INHERITS),
                ("b/Cargo.toml", "[package]\n"),
                ("c/Cargo.toml", "[package]\n[lints.clippy]\npanic = \"deny\"\n"),
            ],
            DENIES,
        );
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "c/Cargo.toml does not set undocumented_unsafe_blocks. Add undocumented_unsafe_blocks = \"warn\" under [lints.clippy], or unsafe_code = \"forbid\" under [lints.rust] if no code is unsafe.",
                "b/Cargo.toml does not set undocumented_unsafe_blocks. Cargo.toml forbids unsafe code, for a package that takes its lints from the workspace: add workspace = true under [lints]."
            ]
        );
        assert_eq!(places(&answered), ["b/Cargo.toml", "c/Cargo.toml"]);
    }

    #[test]
    fn packages_can_differ_in_how_they_settle_a_rule() {
        let answered = undocumented(
            &[
                ("Cargo.toml", FORBIDS),
                ("a/Cargo.toml", INHERITS),
                (
                    "b/Cargo.toml",
                    "[package]\n[lints.clippy]\nundocumented_unsafe_blocks = \"warn\"\n",
                ),
            ],
            "run: cargo test",
        );
        assert_eq!(
            answered.evidence,
            [
                "Where a package sets unsafe_code = \"forbid\", there is no unsafe code for undocumented_unsafe_blocks of Clippy to judge.",
                "The settings of every other package switch on undocumented_unsafe_blocks of Clippy.",
                super::super::LIMITS,
            ]
        );
        // One package still needs Clippy.
        assert!(answered.to_judge[0].text.starts_with("Does something run Clippy"));
    }

    #[test]
    fn what_forbid_settles_needs_a_compiler_and_not_clippy() {
        let manifest = [("Cargo.toml", "[package]\n[lints.rust]\nunsafe_code = \"forbid\"\n")];
        for gate in ["run: cargo test", "run: cargo clippy"] {
            assert_eq!(undocumented(&manifest, gate).to_judge, [], "{gate}");
        }
        let left = undocumented(&manifest, "run: cargo fmt --check").to_judge;
        assert_eq!(left.len(), 1);
        assert!(left[0].text.starts_with("Does something run rustc on every change?"));
    }
}
