//! The lint levels of rustc, in the `Cargo.toml` files of a project.
//!
//! Many lints of rustc are on when nothing sets them, some only from an edition
//! on, and a group can switch one on or off. So this knows the defaults and the
//! groups of one version of rustc, which are in [`known`]. A lint that a manifest
//! names does not depend on them.
use super::{
    File,
    cargo::{self, ByItself, Linter},
};
use crate::checks::Answered;
use std::path::Path;

mod known;

/// The name that intents use for it.
pub const NAME: &str = "rustc";

pub const RUSTC: Linter = Linter {
    name: "rustc",
    table: "rust",
    levels: |lints| &lints.rust,
    // Clippy reports what rustc does.
    commands: &[
        "cargo bench",
        "cargo build",
        "cargo check",
        "cargo clippy",
        "cargo llvm-cov",
        "cargo nextest",
        "cargo run",
        "cargo rustc",
        "cargo test",
    ],
    holds: known::holds,
    all_warnings: Some("warnings"),
    by_itself,
    // Not `missing_unsafe_on_extern`: a plain `extern` block compiles under
    // `forbid` before edition 2024, and never from then on.
    about_unsafe: &["unsafe_attr_outside_unsafe", "unsafe_op_in_unsafe_fn"],
};

/// What these are about does not compile from edition 2024 on, whatever the
/// level. `rustc -W help` does not say so.
const ERRORS_FROM_2024: [&str; 2] = ["missing_unsafe_on_extern", "unsafe_attr_outside_unsafe"];

fn by_itself(lint: &str, edition: u16) -> ByItself {
    if edition >= 2024 && ERRORS_FROM_2024.contains(&lint) {
        return ByItself::Always;
    }
    known::default_level(lint, edition).map_or(ByItself::Off, ByItself::On)
}

/// Whether the packages in a folder and below it have these lints on.
pub fn look(
    lints: &[String],
    folder: &Path,
    manifests: &[File],
    gate_files: &[File],
) -> Result<Answered, String> {
    cargo::look(&RUSTC, lints, folder, manifests, gate_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy_graph::domain::check::Verdict;

    const LIMITS: &str = super::super::LIMITS;
    const DENIES: &str = "run: cargo clippy -- -D warnings\n";
    /// Off in edition 2021, and at `warn` from 2024 on.
    const UNSAFE_OP: &str = "unsafe_op_in_unsafe_fn";
    /// At `warn` in every edition, and in the group `unused`.
    const MUST_USE: &str = "unused_must_use";

    fn file(path: &str, text: &str) -> File {
        File {
            path: path.into(),
            text: Ok(text.to_owned()),
        }
    }

    /// What is said of these lints in a codebase with these manifests and a gate
    /// of this text.
    fn with_gate(lints: &[&str], manifests: &[(&str, &str)], gate: &str) -> Answered {
        let lints: Vec<String> = lints.iter().map(|lint| (*lint).to_owned()).collect();
        let manifests: Vec<File> = manifests.iter().map(|(path, text)| file(path, text)).collect();
        look(&lints, Path::new(""), &manifests, &[file("ci.yml", gate)]).unwrap()
    }

    /// The same for one package with this edition and these levels.
    fn package(lint: &str, edition: u16, levels: &str) -> Answered {
        let manifest = format!("[package]\nedition = \"{edition}\"\n[lints.rust]\n{levels}\n");
        with_gate(&[lint], &[("Cargo.toml", &manifest)], DENIES)
    }

    #[test]
    fn a_package_switches_a_lint_on_in_its_own_table() {
        for level in [
            "unsafe_op_in_unsafe_fn = \"warn\"",
            "unsafe-op-in-unsafe-fn = \"forbid\"",
            "unsafe_op_in_unsafe_fn = { level = \"deny\", priority = 1 }",
        ] {
            let answered = package(UNSAFE_OP, 2021, level);
            assert_eq!(answered.verdict, Verdict::FoundNoFault, "{level}");
            assert_eq!(
                answered.evidence,
                [
                    "The settings of every package switch on unsafe_op_in_unsafe_fn of rustc.",
                    LIMITS
                ]
            );
        }
    }

    #[test]
    fn a_lint_that_is_off_by_itself_has_to_be_set() {
        for edition in ["", "edition = \"2021\"\n"] {
            // The table of another linter says nothing about it.
            let manifest =
                format!("[package]\n{edition}[lints.clippy]\nunsafe_op_in_unsafe_fn = \"warn\"\n");
            let answered = with_gate(&[UNSAFE_OP], &[("Cargo.toml", &manifest)], DENIES);
            assert_eq!(answered.verdict, Verdict::NotHeld);
            assert_eq!(
                answered.evidence,
                [
                    "Cargo.toml does not set unsafe_op_in_unsafe_fn. Add unsafe_op_in_unsafe_fn = \"warn\" under [lints.rust], or unsafe_code = \"forbid\" under [lints.rust] if no code is unsafe."
                ]
            );
        }
    }

    #[test]
    fn a_lint_that_is_on_by_itself_needs_no_setting() {
        for (lint, edition) in [
            (MUST_USE, 2015),
            ("overflowing_literals", 2021),
            (UNSAFE_OP, 2024),
            ("missing_unsafe_on_extern", 2024),
        ] {
            let answered = package(lint, edition, "");
            assert_eq!(answered.verdict, Verdict::FoundNoFault, "{lint}");
            assert_eq!(
                answered.evidence,
                [
                    format!("Where no setting switches on {lint}, rustc does so by itself."),
                    LIMITS.to_owned()
                ]
            );
        }
    }

    #[test]
    fn a_setting_switches_off_a_lint_that_is_on_by_itself() {
        let answered = package(UNSAFE_OP, 2024, "unsafe_op_in_unsafe_fn = \"allow\"");
        assert_eq!(answered.verdict, Verdict::NotHeld);
        assert_eq!(
            answered.evidence,
            [
                "Cargo.toml switches off unsafe_op_in_unsafe_fn with \"allow\". Change that to \"warn\" or \"deny\"."
            ]
        );
        assert_eq!(answered.locations[0].line, Some(4));
    }

    #[test]
    fn no_setting_switches_off_what_the_edition_refuses() {
        let allow = "unsafe_attr_outside_unsafe = \"allow\"";
        let verdict = |edition| package("unsafe_attr_outside_unsafe", edition, allow).verdict;
        assert_eq!(verdict(2021), Verdict::NotHeld);
        assert_eq!(verdict(2024), Verdict::FoundNoFault);
    }

    #[test]
    fn a_group_switches_its_lints_on_and_off() {
        let on = package(UNSAFE_OP, 2021, "rust-2024-compatibility = \"warn\"");
        assert_eq!(on.verdict, Verdict::FoundNoFault);
        let other = package(UNSAFE_OP, 2021, "unused = \"warn\"");
        assert_eq!(other.verdict, Verdict::NotHeld);
        let off = package(MUST_USE, 2021, "unused = \"allow\"");
        assert_eq!(off.verdict, Verdict::NotHeld);
        assert_eq!(
            off.evidence,
            [
                "Cargo.toml switches off unused_must_use with unused = \"allow\". Change that to \"warn\" or \"deny\"."
            ]
        );
    }

    /// Each of these was tried with cargo and rustc 1.101.
    #[test]
    fn the_setting_that_cargo_passes_on_last_decides() {
        for (levels, on) in [
            // The higher priority is last.
            (
                "unused = { level = \"allow\", priority = -1 }\nunused_must_use = \"deny\"",
                true,
            ),
            (
                "unused = { level = \"allow\", priority = 1 }\nunused_must_use = \"deny\"",
                false,
            ),
            // With the same priority, the first name is last.
            ("unused = \"allow\"\nunused_must_use = \"deny\"", false),
            ("unused = \"deny\"\nunused_must_use = \"allow\"", true),
            // Nothing undoes forbid.
            (
                "unused = { level = \"forbid\", priority = -1 }\nunused_must_use = \"allow\"",
                true,
            ),
            // `warnings` is about what ends at warn, whatever its priority.
            ("warnings = \"allow\"", false),
            (
                "warnings = { level = \"allow\", priority = -1 }\nunused_must_use = \"warn\"",
                false,
            ),
            ("warnings = \"allow\"\nunused_must_use = \"deny\"", true),
        ] {
            let expected = if on {
                Verdict::FoundNoFault
            } else {
                Verdict::NotHeld
            };
            assert_eq!(package(MUST_USE, 2021, levels).verdict, expected, "{levels}");
        }
    }

    const MEMBER: &str = "[package]\nedition.workspace = true\n[lints]\nworkspace = true\n";

    #[test]
    fn a_member_takes_its_levels_and_its_edition_from_the_workspace() {
        let verdict = |workspace: &str| {
            let manifests = [("Cargo.toml", workspace), ("crates/a/Cargo.toml", MEMBER)];
            with_gate(&[UNSAFE_OP], &manifests, DENIES).verdict
        };
        assert_eq!(verdict("[workspace.package]\nedition = \"2024\"\n"), Verdict::FoundNoFault);
        assert_eq!(verdict("[workspace.package]\nedition = \"2021\"\n"), Verdict::NotHeld);
        assert_eq!(
            verdict("[workspace.lints.rust]\nunsafe_op_in_unsafe_fn = \"warn\"\n"),
            Verdict::FoundNoFault
        );
    }

    #[test]
    fn the_oldest_edition_that_shares_the_levels_of_a_workspace_decides() {
        let old = "[package]\nedition = \"2021\"\n[lints]\nworkspace = true\n";
        let new = "[package]\nedition = \"2024\"\n[lints]\nworkspace = true\n";
        for (a, b) in [(old, new), (new, old)] {
            let answered = with_gate(
                &[UNSAFE_OP],
                &[
                    ("Cargo.toml", "[workspace]\n"),
                    ("a/Cargo.toml", a),
                    ("b/Cargo.toml", b),
                ],
                DENIES,
            );
            assert_eq!(
                answered.evidence,
                [
                    "Cargo.toml does not set unsafe_op_in_unsafe_fn. Add unsafe_op_in_unsafe_fn = \"warn\" under [workspace.lints.rust], or unsafe_code = \"forbid\" under [workspace.lints.rust] if no code is unsafe."
                ]
            );
        }
    }

    #[test]
    fn a_member_with_levels_for_another_linter_is_not_told_to_inherit() {
        let answered = with_gate(
            &[UNSAFE_OP],
            &[
                ("Cargo.toml", "[workspace.lints.rust]\nunsafe_op_in_unsafe_fn = \"warn\"\n"),
                ("a/Cargo.toml", "[package]\n"),
                ("b/Cargo.toml", "[package]\n[lints.clippy]\npanic = \"warn\"\n"),
            ],
            DENIES,
        );
        assert_eq!(
            answered.evidence,
            [
                "b/Cargo.toml does not set unsafe_op_in_unsafe_fn. Add unsafe_op_in_unsafe_fn = \"warn\" under [lints.rust], or unsafe_code = \"forbid\" under [lints.rust] if no code is unsafe.",
                "a/Cargo.toml does not set unsafe_op_in_unsafe_fn. Cargo.toml does, for a package that takes its lints from the workspace: add workspace = true under [lints]."
            ]
        );
    }

    #[test]
    fn a_person_judges_what_the_gates_do_not_show() {
        let left = |levels: &str, gate: &str| -> Vec<String> {
            let manifest = format!("[package]\n[lints.rust]\n{levels}\n");
            with_gate(&[MUST_USE], &[("Cargo.toml", &manifest)], gate)
                .to_judge
                .into_iter()
                .map(|left| left.text)
                .collect()
        };
        assert_eq!(
            left("", "run: cargo fmt --check"),
            [
                "Does something run rustc on every change? No line with cargo bench, cargo build, cargo check, cargo clippy, cargo llvm-cov, cargo nextest, cargo run, cargo rustc or cargo test was found in .github/workflows or .hone-gates.json."
            ]
        );
        assert_eq!(
            left("", "run: cargo test"),
            [
                "Does a warning from rustc stop a change? No line that runs it has -D warnings, and the settings only warn for unused_must_use."
            ]
        );
        for (levels, gate) in [
            ("", "run: RUSTFLAGS='-D warnings' cargo test"),
            ("", DENIES),
            ("unused_must_use = \"deny\"", "run: cargo test"),
            ("warnings = \"deny\"", "run: cargo test"),
        ] {
            assert_eq!(left(levels, gate), [""; 0], "{levels} {gate}");
        }
    }

    const FORBIDS: &str = "unsafe_code = \"forbid\"";

    #[test]
    fn a_package_that_forbids_unsafe_code_leaves_lints_about_it_nothing_to_judge() {
        for lint in [UNSAFE_OP, "unsafe_attr_outside_unsafe"] {
            for edition in [2021, 2024] {
                let answered = package(lint, edition, FORBIDS);
                assert_eq!(answered.verdict, Verdict::FoundNoFault, "{lint} in {edition}");
                assert_eq!(
                    answered.evidence,
                    [
                        format!(
                            "Every package sets unsafe_code = \"forbid\", so there is no unsafe code for {lint} of rustc to judge."
                        ),
                        LIMITS.to_owned()
                    ]
                );
            }
            assert_eq!(
                package(lint, 2021, "unsafe_code = \"deny\"").verdict,
                Verdict::NotHeld,
                "{lint}"
            );
        }
    }

    /// Before edition 2024, `extern "C" { fn f(); }` compiles under forbid.
    #[test]
    fn forbidding_unsafe_code_does_not_settle_a_plain_extern_block() {
        let lint = "missing_unsafe_on_extern";
        assert_eq!(package(lint, 2024, FORBIDS).verdict, Verdict::FoundNoFault);
        assert_eq!(package(lint, 2021, FORBIDS).verdict, Verdict::NotHeld);
        assert_eq!(
            package(lint, 2021, "").evidence,
            [
                "Cargo.toml does not set missing_unsafe_on_extern. Add missing_unsafe_on_extern = \"warn\" under [lints.rust]."
            ]
        );
    }

    #[test]
    fn one_package_can_forbid_unsafe_code_where_another_has_a_lint_on_by_itself() {
        let answered = with_gate(
            &[UNSAFE_OP],
            &[
                (
                    "a/Cargo.toml",
                    "[package]\nedition = \"2021\"\n[lints.rust]\nunsafe_code = \"forbid\"\n",
                ),
                ("b/Cargo.toml", "[package]\nedition = \"2024\"\n"),
            ],
            DENIES,
        );
        assert_eq!(
            answered.evidence,
            [
                "Where a package sets unsafe_code = \"forbid\", there is no unsafe code for unsafe_op_in_unsafe_fn of rustc to judge.",
                "Where no setting of another package switches on unsafe_op_in_unsafe_fn, rustc does so by itself.",
                LIMITS,
            ]
        );
    }

    #[test]
    fn forbid_stops_a_change_by_itself_when_something_compiles_the_code() {
        let manifest = format!("[package]\n[lints.rust]\n{FORBIDS}\n");
        let left = |gate| with_gate(&[UNSAFE_OP], &[("Cargo.toml", &manifest)], gate).to_judge;
        assert_eq!(left("run: cargo test"), []);
        assert!(left("")[0].text.starts_with("Does something run rustc on every change?"));
    }
}
