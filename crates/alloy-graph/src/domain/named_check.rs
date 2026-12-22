//! What makes a piece of evidence a check.
//!
//! This is the one place that says so. What counts is what the entry names, and
//! never its type, because a type can be any word.
use super::EvidenceView;

/// The check that a piece of evidence names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedCheck<'a> {
    /// A program, by its path in the catalogue.
    Program(&'a str),
    /// Rules of a linter, which the settings of a codebase switch on.
    Lint {
        /// The name of the linter, such as `clippy`.
        tool: &'a str,
        /// The names of its rules.
        rules: &'a [String],
    },
}

impl<'a> NamedCheck<'a> {
    /// The check of an entry with these fields. An entry with a program and a
    /// linter is at fault, as `catalogue::examine` reports. Its check is then the
    /// program.
    pub(crate) fn of(
        run: Option<&'a str>,
        tool: Option<&'a str>,
        rules: &'a [String],
    ) -> Option<Self> {
        match (run, tool) {
            (Some(run), _) => Some(Self::Program(run)),
            (None, Some(tool)) if !rules.is_empty() => Some(Self::Lint { tool, rules }),
            _ => None,
        }
    }
}

impl EvidenceView {
    /// The check that this names. `None` when only a person can look.
    pub fn check(&self) -> Option<NamedCheck<'_>> {
        NamedCheck::of(self.run.as_deref(), self.tool.as_deref(), &self.rules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_a_program_or_a_linter_with_rules() {
        let rules = ["panic".to_owned()];
        let lint = NamedCheck::Lint {
            tool: "clippy",
            rules: &rules,
        };
        for (run, tool, rules, check) in [
            (Some("checks/a"), None, &[][..], Some(NamedCheck::Program("checks/a"))),
            (None, Some("clippy"), &rules, Some(lint)),
            (Some("checks/a"), Some("clippy"), &rules, Some(NamedCheck::Program("checks/a"))),
            (None, Some("clippy"), &[], None),
            (None, None, &rules, None),
            (None, None, &[], None),
        ] {
            assert_eq!(NamedCheck::of(run, tool, rules), check, "{run:?} {tool:?} {rules:?}");
        }
    }
}
