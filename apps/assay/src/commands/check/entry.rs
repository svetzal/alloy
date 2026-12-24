//! What a run of the checks comes to: each intent with what was found beside what was
//! decided, their order, and the exit code. Nothing here reads or writes.
use crate::checks::{Found, Selection, ToJudge};
use alloy_graph::{
    DomainModel,
    domain::{Decision, Outcome, Standing, check::Verdict},
    ecosystems::Project,
};
use alloy_workbench::key;

/// What was found, put beside what was decided. The first matters most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Not held, and that is new since the latest record.
    AdoptedBroken,
    /// Not held, and no record says that it ever was.
    AdoptedNotHeld,
    AdoptedCouldNotTell,
    AdoptedNotChecked,
    UndecidedNotHeld,
    UndecidedCouldNotTell,
    UndecidedHeld,
    AdoptedHeld,
    DoesNotApply,
    SetAside,
}

impl Group {
    /// The group of an intent that was checked. `before` is how it stood until then.
    fn of(standing: &Standing, before: Option<&Standing>, found: Outcome) -> Self {
        match (standing.stance, found) {
            (Some(Decision::Declined | Decision::Deferred), _) => Self::SetAside,
            (_, Outcome::DoesNotApply) => Self::DoesNotApply,
            (Some(Decision::Adopted), Outcome::NotBorneOut) if standing.broken_since(before) => {
                Self::AdoptedBroken
            }
            (Some(Decision::Adopted), Outcome::NotBorneOut) => Self::AdoptedNotHeld,
            (Some(Decision::Adopted), Outcome::Undetermined) => Self::AdoptedCouldNotTell,
            (Some(Decision::Adopted), Outcome::BorneOut) => Self::AdoptedHeld,
            (None, Outcome::NotBorneOut) => Self::UndecidedNotHeld,
            (None, Outcome::Undetermined) => Self::UndecidedCouldNotTell,
            (None, Outcome::BorneOut) => Self::UndecidedHeld,
        }
    }

    /// The name of the group in the JSON output. What is broken and what is not held yet
    /// have one name, because other tools rely on it.
    pub fn name(self) -> &'static str {
        match self {
            Self::AdoptedBroken | Self::AdoptedNotHeld => "adopted_not_held",
            Self::AdoptedCouldNotTell => "adopted_could_not_tell",
            Self::AdoptedNotChecked => "adopted_not_checked",
            Self::UndecidedNotHeld => "undecided_not_held",
            Self::UndecidedCouldNotTell => "undecided_could_not_tell",
            Self::UndecidedHeld => "undecided_held",
            Self::AdoptedHeld => "adopted_held",
            Self::DoesNotApply => "does_not_apply",
            Self::SetAside => "set_aside",
        }
    }
}

/// One intent in the report.
pub struct Entry {
    pub group: Group,
    /// False when the check could not do its work, so it says nothing.
    pub gave_verdict: bool,
    /// True when the intent was held before, as it is asked now, and was not found held
    /// by this run.
    pub held_before: bool,
    /// How it stands with what was found recorded.
    pub after: Standing,
    /// What the check leaves for a person to judge. It is of this run only, and
    /// is not recorded: the note says it in prose.
    pub to_judge: Vec<ToJudge>,
    /// The earlier observation, in a sentence.
    pub replaces: Option<String>,
    /// Why no check looked, when none did.
    pub why: Option<String>,
    /// When no check looked: how the intents stand through which a part of this one was
    /// looked at.
    pub looked_at_through: Vec<Standing>,
}

impl Entry {
    /// What this intent makes the exit code. Only a change for the worse fails a build,
    /// so that a project that adopts intents before it holds them does not start with a
    /// red one. A check that found nothing wrong and cannot show that the intent is held
    /// did its work, so it is no reason either.
    pub fn code(&self) -> u8 {
        match self.group {
            Group::AdoptedBroken => 1,
            Group::AdoptedCouldNotTell if !self.gave_verdict && self.held_before => 2,
            _ => 0,
        }
    }
}

/// The exit code of a run. An intent that is broken is known not to be held. It decides
/// before one whose check gave no verdict.
pub fn exit_code(entries: &[Entry]) -> u8 {
    [1, 2]
        .into_iter()
        .find(|code| entries.iter().any(|entry| entry.code() == *code))
        .unwrap_or(0)
}

/// Every intent of a run, the ones that matter most first.
pub fn entries(
    before: &DomainModel,
    after: &DomainModel,
    found: Vec<Found>,
    selection: &Selection,
    projects: &[Project],
) -> Vec<Entry> {
    let mut entries: Vec<Entry> = found
        .into_iter()
        .filter_map(|Found { report, to_judge }| {
            let standing = after.standing(&report.intent)?;
            let earlier = before.standing(&report.intent);
            Some(Entry {
                group: Group::of(&standing, earlier.as_ref(), report.verdict.outcome()),
                gave_verdict: !matches!(report.verdict, Verdict::NoVerdict(_)),
                held_before: standing.held_before(),
                after: standing,
                to_judge,
                replaces: earlier
                    .and_then(|standing| standing.observation)
                    .map(|observation| observation.sentence()),
                why: None,
                looked_at_through: vec![],
            })
        })
        .collect();
    entries.extend(selection.not_checked.iter().filter_map(|(intent, why)| {
        Some(Entry {
            group: Group::AdoptedNotChecked,
            gave_verdict: false,
            held_before: false,
            after: after.standing(intent)?,
            to_judge: vec![],
            replaces: None,
            why: Some(why.clone()),
            looked_at_through: after.looked_at_through(intent, projects),
        })
    }));
    entries.sort_by_key(|entry| (entry.group, key(&entry.after.intent)));
    entries
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use alloy_graph::{domain::StandingKind, model::NamedNode};

    /// An intent of a run, as the tests of its text need it too.
    pub fn entry(group: Group, gave_verdict: bool, name: &str) -> Entry {
        Entry {
            group,
            gave_verdict,
            held_before: false,
            after: Standing {
                intent: NamedNode::new(format!("urn:test:{name}")).unwrap(),
                title: format!("The {name} intent"),
                local: None,
                kind: StandingKind::NoRecord,
                stale: false,
                retired: false,
                stance: None,
                decided_by: None,
                decided_on: None,
                decided: None,
                expectations: vec![],
                threats: vec![],
                paths: vec![],
                costs: vec![],
                strategy: None,
                observation: None,
            },
            to_judge: vec![],
            replaces: None,
            why: None,
            looked_at_through: vec![],
        }
    }

    #[test]
    fn an_intent_that_is_broken_decides_the_exit_code_before_one_with_no_verdict() {
        let broken = || entry(Group::AdoptedBroken, true, "broken");
        let lost = || Entry {
            held_before: true,
            ..entry(Group::AdoptedCouldNotTell, false, "lost")
        };
        assert_eq!(exit_code(&[lost(), broken()]), 1);
        assert_eq!(exit_code(&[lost()]), 2);
        for (group, gave_verdict) in [
            (Group::AdoptedNotHeld, true),
            (Group::AdoptedCouldNotTell, false),
            (Group::UndecidedNotHeld, true),
        ] {
            assert_eq!(exit_code(&[entry(group, gave_verdict, "other")]), 0, "{group:?}");
        }
    }
}
