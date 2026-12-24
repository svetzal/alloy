//! What `assay check` says about the intents, as text for a person.
//!
//! A run of every check tells in full only what went wrong, counts the rest and
//! then lists the places that a person has to judge. A run of the intents a
//! person named tells everything about each.
use super::entry::{Entry, Group};
use crate::{
    checks::ToJudge,
    words::{self, FINDINGS_SHOWN, count, line},
};
use alloy_graph::{
    domain::{LeftOut, Standing, StandingKind, check::Location},
    model::NamedNode,
};
use alloy_workbench::key;

/// What a run found, after the lines that say what was looked at.
pub fn found(entries: &[Entry], left_out: &[(NamedNode, LeftOut)], named: bool) -> String {
    if named {
        return in_full(entries, |_| true);
    }
    let mut text = in_full(entries, |entry| !is_counted(entry));
    let counted = [
        adopted(entries),
        undecided(entries),
        does_not_apply(entries),
        not_checked(left_out),
    ];
    let counted: String =
        counted.into_iter().flatten().map(|sentence| format!("{sentence}\n")).collect();
    if !counted.is_empty() {
        text.push_str(&format!("\n{counted}"));
    }
    text.push_str(&for_a_person(entries));
    text
}

/// True when a run of every check only counts this intent, because there is
/// nothing wrong to tell.
fn is_counted(entry: &Entry) -> bool {
    match entry.group {
        Group::AdoptedHeld | Group::UndecidedHeld | Group::DoesNotApply => true,
        Group::AdoptedCouldNotTell | Group::UndecidedCouldNotTell => entry.gave_verdict,
        Group::AdoptedBroken
        | Group::AdoptedNotHeld
        | Group::AdoptedNotChecked
        | Group::UndecidedNotHeld
        | Group::SetAside => false,
    }
}

fn heading(entry: &Entry) -> &'static str {
    match (entry.group, entry.gave_verdict) {
        (Group::AdoptedBroken, _) => "Adopted, and broken now",
        (Group::AdoptedNotHeld, _) => "Adopted, not held yet",
        (Group::AdoptedCouldNotTell, false) if entry.held_before => {
            "Adopted and held before, and the check gave no verdict"
        }
        (Group::AdoptedCouldNotTell, false) => "Adopted, and the check gave no verdict",
        (Group::AdoptedCouldNotTell, true) => "Adopted, and nothing was found wrong",
        (Group::AdoptedNotChecked, _) if !entry.looked_at_through.is_empty() => {
            "Adopted, with no check of its own: a part was looked at through others"
        }
        (Group::AdoptedNotChecked, _) => "Adopted, with no check for this codebase: nobody looked",
        (Group::UndecidedNotHeld, _) => "Not decided, and not held",
        (Group::UndecidedCouldNotTell, false) => "Not decided, and the check gave no verdict",
        (Group::UndecidedCouldNotTell, true) => "Not decided, and nothing was found wrong",
        (Group::UndecidedHeld, _) => "Not decided, and held",
        (Group::AdoptedHeld, _) => "Adopted, and held",
        (Group::DoesNotApply, _) => "Does not apply here",
        (Group::SetAside, _) => "Declined or put off, and checked because you named it",
    }
}

/// What the intents under a heading do to a build, and why, or what their heading does not
/// show. It is said of adopted intents, because only those can fail a build.
fn effect(entry: &Entry) -> Option<&'static str> {
    match entry.group {
        Group::AdoptedBroken => Some(
            "Each was held before, or its last recorded check could not tell. This fails the build.",
        ),
        Group::AdoptedCouldNotTell if !entry.gave_verdict && entry.held_before => {
            Some("Nobody knows whether each is still held. This fails the build.")
        }
        Group::AdoptedNotHeld => Some(NOT_HELD_BEFORE),
        Group::AdoptedCouldNotTell if !entry.gave_verdict => Some(NOT_HELD_BEFORE),
        Group::AdoptedNotChecked if !entry.looked_at_through.is_empty() => {
            Some("The others cover only a part. This does not show that any of these is held.")
        }
        _ => None,
    }
}

const NOT_HELD_BEFORE: &str =
    "No record says that any of these was held, as it is asked now. This does not fail the build.";

/// Where an intent that no check looked at comes: those of which nothing was looked at,
/// then those with a fault in what was, and then the others.
fn part(entry: &Entry) -> u8 {
    // The library puts the faults first.
    match entry.looked_at_through.first().map(|specific| specific.kind) {
        None => 0,
        Some(StandingKind::NotHeld { .. }) => 1,
        Some(_) => 2,
    }
}

/// The chosen intents under their headings, with everything about each.
fn in_full(entries: &[Entry], chosen: impl Fn(&Entry) -> bool) -> String {
    let all = entries;
    let mut entries: Vec<&Entry> = all.iter().filter(|entry| chosen(entry)).collect();
    // One with no verdict needs a person sooner than one with no fault, and one that
    // fails the build sooner than one that does not.
    entries.sort_by_key(|entry| (entry.group, is_counted(entry), entry.code() == 0, part(entry)));
    let mut text = String::new();
    for section in entries.chunk_by(|a, b| heading(a) == heading(b)) {
        text.push_str(&format!("\n{} ({})\n", heading(section[0]), section.len()));
        if let Some(effect) = effect(section[0]) {
            text.push_str(&format!("{effect}\n"));
        }
        for entry in section {
            text.push_str(&one(entry, all));
        }
    }
    text
}

/// How an intent stands after a run that found all this. "Could not tell" has two meanings
/// in the records, and the run knows which it is.
fn state(standing: &Standing, all: &[Entry]) -> &'static str {
    let checked = all
        .iter()
        .find(|entry| entry.why.is_none() && entry.after.intent == standing.intent);
    match checked {
        Some(entry) if standing.kind == StandingKind::Undetermined => {
            if entry.gave_verdict {
                "nothing found wrong"
            } else {
                "no verdict"
            }
        }
        _ => words::state(standing),
    }
}

/// One intent of a run that found all this.
fn one(entry: &Entry, all: &[Entry]) -> String {
    let standing = &entry.after;
    let observation = standing.observation.as_ref();
    let mut text = if entry.looked_at_through.is_empty() {
        words::heading(standing)
    } else {
        let through = words::through(&entry.looked_at_through, |standing| state(standing, all));
        format!("  {}: {through}\n", key(&standing.intent))
    };
    if let Some(why) = &entry.why {
        if entry.looked_at_through.is_empty() {
            text.push_str(&line(why));
        }
        // A person may have looked, or a tool that no longer does.
        if let Some(observation) = observation {
            text.push_str(&line(&format!("Earlier: {}", observation.sentence())));
        }
        return text;
    }
    let settled = matches!(entry.group, Group::AdoptedHeld | Group::UndecidedHeld);
    if let Some(observation) = observation {
        if let Some(note) = observation.note.as_ref().filter(|_| !settled) {
            text.push_str(&line(&if entry.gave_verdict {
                note.clone()
            } else {
                format!("No verdict. {note}")
            }));
        }
        if let Some(measures) = observation.measures_brief().filter(|_| !settled) {
            text.push_str(&line(&format!("Counted {measures}.")));
        }
        for finding in words::findings(observation, false) {
            text.push_str(&line(&format!("  {finding}")));
        }
    }
    if !entry.to_judge.is_empty() {
        text.push_str(&line("For a person to judge:"));
        for item in &entry.to_judge {
            text.push_str(&places(item, None));
        }
    }
    if let Some(replaces) = &entry.replaces {
        text.push_str(&line(&format!("Replaces: {replaces}")));
    }
    text
}

/// How many intents were found held, and how many have no fault that the check
/// could see.
fn tally(entries: &[Entry], held: Group, could_not_tell: Group) -> (usize, usize) {
    let of =
        |group| entries.iter().filter(|entry| entry.group == group && is_counted(entry)).count();
    (of(held), of(could_not_tell))
}

/// A count of intents, as "2 other adopted intents" when the report has told
/// about some of the same kind above.
fn intents(number: usize, kind: &str, others: bool) -> String {
    let other = if others { "other " } else { "" };
    let one = format!("{other}{kind} intent");
    count(number, &one, &format!("{one}s"))
}

fn are(number: usize) -> &'static str {
    if number == 1 { "is" } else { "are" }
}

/// The adopted intents with nothing found wrong. That is not the same as held,
/// and the sentences say so.
fn adopted(entries: &[Entry]) -> Option<String> {
    let (held, no_fault) = tally(entries, Group::AdoptedHeld, Group::AdoptedCouldNotTell);
    let others = entries.iter().any(|entry| {
        !is_counted(entry)
            && matches!(
                entry.group,
                Group::AdoptedBroken
                    | Group::AdoptedNotHeld
                    | Group::AdoptedCouldNotTell
                    | Group::AdoptedNotChecked
            )
    });
    let all = intents(held + no_fault, "adopted", others);
    let (them, they) = if no_fault == 1 {
        ("it", "it is")
    } else {
        ("them", "they are")
    };
    match (held, no_fault) {
        (0, 0) => None,
        (held, 0) => Some(format!("{all} {} held.", are(held))),
        (0, _) => Some(format!(
            "Nothing was found wrong in {all}. A check can look for faults in {them} but cannot show that {they} held."
        )),
        (held, no_fault) => {
            let rest = if no_fault == 1 {
                "one".into()
            } else {
                no_fault.to_string()
            };
            Some(format!(
                "Nothing was found wrong in {all}. {held} {} held. For the other {rest}, a check can look for faults but cannot show that {they} held.",
                are(held)
            ))
        }
    }
}

/// The intents with no decision and nothing found wrong.
fn undecided(entries: &[Entry]) -> Option<String> {
    let (held, no_fault) = tally(entries, Group::UndecidedHeld, Group::UndecidedCouldNotTell);
    let others = entries.iter().any(|entry| {
        !is_counted(entry)
            && matches!(entry.group, Group::UndecidedNotHeld | Group::UndecidedCouldNotTell)
    });
    let all = intents(held + no_fault, "undecided", others);
    let what = match (held, no_fault) {
        (0, 0) => return None,
        (held, 0) => format!("{all} {} held", are(held)),
        (0, no_fault) => format!(
            "Nothing was found wrong in {all}, which does not show that {} held",
            if no_fault == 1 { "it is" } else { "they are" }
        ),
        (held, _) => {
            format!("Nothing was found wrong in {all}, and {held} of them {} held", are(held))
        }
    };
    Some(format!("{what}. To see which, run `assay check --json`."))
}

fn does_not_apply(entries: &[Entry]) -> Option<String> {
    match entries.iter().filter(|entry| entry.group == Group::DoesNotApply).count() {
        0 => None,
        1 => Some("1 intent does not apply here.".into()),
        more => Some(format!("{more} intents do not apply here.")),
    }
}

/// How many intents a decision, a person's finding or their own status left out.
/// Each was settled by somebody, so they are only counted.
fn not_checked(left_out: &[(NamedNode, LeftOut)]) -> Option<String> {
    let of = |why| left_out.iter().filter(|(_, other)| *other == why).count();
    let parts: Vec<String> = [
        (of(LeftOut::Declined), "declined"),
        (of(LeftOut::Deferred), "put off"),
        (of(LeftOut::DoesNotApply), "found by a person not to apply"),
        (of(LeftOut::Retired), "retired"),
    ]
    .into_iter()
    .filter(|(number, _)| *number > 0)
    .map(|(number, why)| format!("{number} {why}"))
    .collect();
    (!parts.is_empty()).then(|| format!("Not checked: {}.", parts.join(", ")))
}

/// The intents with places that only a person can settle, adopted ones first.
fn for_a_person(entries: &[Entry]) -> String {
    let judged: Vec<&Entry> = entries.iter().filter(|entry| !entry.to_judge.is_empty()).collect();
    if judged.is_empty() {
        return String::new();
    }
    let mut text = format!("\nFor a person to judge ({})\n", judged.len());
    for entry in judged {
        text.push_str(&words::heading(&entry.after));
        for item in &entry.to_judge {
            text.push_str(&places(item, Some(&key(&entry.after.intent))));
        }
    }
    text
}

/// What a person has to judge, and where, with each place on a line of its own.
/// With the key of an intent, only the first places are shown, and the key says
/// how to see the others.
fn places(item: &ToJudge, shortened_for: Option<&str>) -> String {
    let mut text = line(item.text.trim());
    let shown = shortened_for.map_or(item.locations.len(), |_| FINDINGS_SHOWN);
    for location in item.locations.iter().take(shown) {
        text.push_str(&line(&format!("  {}", place(location))));
    }
    let more = item.locations.len().saturating_sub(shown);
    if let Some(key) = shortened_for.filter(|_| more > 0) {
        text.push_str(&line(&format!(
            "  and {more} more. To see all of them, run `assay check {key}`."
        )));
    }
    text
}

fn place(location: &Location) -> String {
    match location.line {
        Some(line) => format!("{}:{line}", location.path),
        None => location.path.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{super::entry::tests::entry, *};

    fn intent(name: &str) -> NamedNode {
        NamedNode::new(format!("urn:test:{name}")).unwrap()
    }

    fn several(number: usize, group: Group) -> Vec<Entry> {
        (0..number)
            .map(|at| entry(group, true, &format!("{}-{at}", group.name())))
            .collect()
    }

    fn item(text: &str, lines: std::ops::RangeInclusive<u64>) -> ToJudge {
        ToJudge {
            text: text.into(),
            locations: lines
                .map(|line| Location {
                    path: "src/a.rs".into(),
                    line: Some(line),
                })
                .collect(),
        }
    }

    fn all(entries: &[Entry]) -> String {
        found(entries, &[], false)
    }

    #[test]
    fn adopted_intents_with_nothing_wrong_are_counted_and_not_called_held() {
        for (held, no_fault, expected) in [
            (0, 0, ""),
            (1, 0, "\n1 adopted intent is held.\n"),
            (3, 0, "\n3 adopted intents are held.\n"),
            (
                0,
                1,
                "\nNothing was found wrong in 1 adopted intent. A check can look for faults in it but cannot show that it is held.\n",
            ),
            (
                0,
                8,
                "\nNothing was found wrong in 8 adopted intents. A check can look for faults in them but cannot show that they are held.\n",
            ),
            (
                1,
                1,
                "\nNothing was found wrong in 2 adopted intents. 1 is held. For the other one, a check can look for faults but cannot show that it is held.\n",
            ),
            (
                3,
                5,
                "\nNothing was found wrong in 8 adopted intents. 3 are held. For the other 5, a check can look for faults but cannot show that they are held.\n",
            ),
        ] {
            let mut entries = several(held, Group::AdoptedHeld);
            entries.extend(several(no_fault, Group::AdoptedCouldNotTell));
            assert_eq!(all(&entries), expected, "{held} held, {no_fault} with no fault");
        }
    }

    #[test]
    fn undecided_intents_with_nothing_wrong_are_told_in_one_line() {
        for (held, no_fault, expected) in [
            (1, 0, "1 undecided intent is held."),
            (2, 0, "2 undecided intents are held."),
            (
                0,
                1,
                "Nothing was found wrong in 1 undecided intent, which does not show that it is held.",
            ),
            (
                0,
                4,
                "Nothing was found wrong in 4 undecided intents, which does not show that they are held.",
            ),
            (1, 4, "Nothing was found wrong in 5 undecided intents, and 1 of them is held."),
            (2, 1, "Nothing was found wrong in 3 undecided intents, and 2 of them are held."),
        ] {
            let mut entries = several(held, Group::UndecidedHeld);
            entries.extend(several(no_fault, Group::UndecidedCouldNotTell));
            assert_eq!(
                all(&entries),
                format!("\n{expected} To see which, run `assay check --json`.\n")
            );
        }
    }

    #[test]
    fn a_problem_comes_first_and_the_count_is_of_the_others() {
        const NOT_YET: &str = "No record says that any of these was held, as it is asked now. This does not fail the build.\n";
        for (group, gave_verdict, counted, heading, effect, sentence) in [
            (
                Group::AdoptedNotHeld,
                true,
                Group::AdoptedHeld,
                "Adopted, not held yet",
                NOT_YET,
                "1 other adopted intent is held.",
            ),
            (
                Group::AdoptedNotChecked,
                false,
                Group::AdoptedHeld,
                "Adopted, with no check for this codebase: nobody looked",
                "",
                "1 other adopted intent is held.",
            ),
            (
                Group::AdoptedCouldNotTell,
                false,
                Group::AdoptedCouldNotTell,
                "Adopted, and the check gave no verdict",
                NOT_YET,
                "Nothing was found wrong in 1 other adopted intent. A check can look for faults in it but cannot show that it is held.",
            ),
            (
                Group::UndecidedNotHeld,
                true,
                Group::UndecidedHeld,
                "Not decided, and not held",
                "",
                "1 other undecided intent is held. To see which, run `assay check --json`.",
            ),
            (
                Group::UndecidedCouldNotTell,
                false,
                Group::UndecidedCouldNotTell,
                "Not decided, and the check gave no verdict",
                "",
                "Nothing was found wrong in 1 other undecided intent, which does not show that it is held. To see which, run `assay check --json`.",
            ),
            // What is wrong with an undecided intent says nothing about the
            // adopted ones.
            (
                Group::UndecidedNotHeld,
                true,
                Group::AdoptedHeld,
                "Not decided, and not held",
                "",
                "1 adopted intent is held.",
            ),
        ] {
            let entries = [
                entry(group, gave_verdict, "bad"),
                entry(counted, true, "good"),
            ];
            let bad = format!("{}    {}\n", "  The bad intent\n", key(&intent("bad")));
            assert_eq!(all(&entries), format!("\n{heading} (1)\n{effect}{bad}\n{sentence}\n"));
        }
    }

    #[test]
    fn what_fails_the_build_is_told_before_what_does_not() {
        let no_verdict = |name| entry(Group::AdoptedCouldNotTell, false, name);
        let text = all(&[
            no_verdict("a"),
            Entry {
                held_before: true,
                ..no_verdict("b")
            },
            entry(Group::AdoptedNotHeld, true, "c"),
            entry(Group::AdoptedBroken, true, "d"),
        ]);
        let told: Vec<&str> =
            text.lines().filter(|line| !line.is_empty() && !line.starts_with(' ')).collect();
        const NOT_YET: &str = "No record says that any of these was held, as it is asked now. This does not fail the build.";
        assert_eq!(
            told,
            [
                "Adopted, and broken now (1)",
                "Each was held before, or its last recorded check could not tell. This fails the build.",
                "Adopted, not held yet (1)",
                NOT_YET,
                "Adopted and held before, and the check gave no verdict (1)",
                "Nobody knows whether each is still held. This fails the build.",
                "Adopted, and the check gave no verdict (1)",
                NOT_YET,
            ]
        );
    }

    #[test]
    fn what_does_not_apply_and_what_was_left_out_is_counted() {
        let left_out = [
            (intent("a"), LeftOut::Deferred),
            (intent("b"), LeftOut::Declined),
            (intent("c"), LeftOut::DoesNotApply),
            (intent("d"), LeftOut::Declined),
            (intent("e"), LeftOut::Retired),
            (intent("f"), LeftOut::Retired),
        ];
        assert_eq!(
            found(&several(1, Group::DoesNotApply), &left_out, false),
            "\n1 intent does not apply here.\nNot checked: 2 declined, 1 put off, 1 found by a person not to apply, 2 retired.\n"
        );
        assert_eq!(
            found(&several(2, Group::DoesNotApply), &left_out[..1], false),
            "\n2 intents do not apply here.\nNot checked: 1 put off.\n"
        );
    }

    #[test]
    fn places_to_judge_are_listed_up_to_a_limit_and_adopted_intents_come_first() {
        let mut adopted = entry(Group::AdoptedCouldNotTell, true, "adopted");
        adopted.to_judge = vec![item("Is it bounded?", 1..=7), item("Is it safe?", 1..=5)];
        let mut undecided = entry(Group::UndecidedCouldNotTell, true, "undecided");
        undecided.to_judge = vec![ToJudge {
            text: "Is it read?".into(),
            locations: vec![Location {
                path: "README.md".into(),
                line: None,
            }],
        }];
        let silent = entry(Group::AdoptedCouldNotTell, true, "silent");
        let text = all(&[adopted, silent, undecided]);
        let (_, judged) = text.split_once("\n\n").unwrap();
        let (one, two) = (key(&intent("adopted")), key(&intent("undecided")));
        assert_eq!(
            judged,
            format!(
                "For a person to judge (2)
  The adopted intent
    {one}
    Is it bounded?
      src/a.rs:1
      src/a.rs:2
      src/a.rs:3
      src/a.rs:4
      src/a.rs:5
      and 2 more. To see all of them, run `assay check {one}`.
    Is it safe?
      src/a.rs:1
      src/a.rs:2
      src/a.rs:3
      src/a.rs:4
      src/a.rs:5
  The undecided intent
    {two}
    Is it read?
      README.md
"
            )
        );
    }

    #[test]
    fn a_named_intent_is_told_in_full_with_every_place() {
        let mut judged = entry(Group::AdoptedCouldNotTell, true, "judged");
        judged.to_judge = vec![item("Is it bounded?", 1..=7)];
        let text = found(&[judged], &[], true);
        assert!(text.starts_with("\nAdopted, and nothing was found wrong (1)\n"), "{text}");
        assert!(
            text.contains("\n    For a person to judge:\n    Is it bounded?\n      src/a.rs:1\n"),
            "{text}"
        );
        assert!(text.ends_with("      src/a.rs:7\n"), "{text}");
    }

    #[test]
    fn named_intents_with_no_verdict_are_kept_apart_from_those_with_no_fault() {
        let text = found(
            &[
                entry(Group::AdoptedCouldNotTell, true, "a"),
                entry(Group::AdoptedCouldNotTell, false, "b"),
                entry(Group::SetAside, true, "c"),
                entry(Group::SetAside, false, "d"),
            ],
            &[],
            true,
        );
        let headings: Vec<&str> = text
            .lines()
            .filter(|line| !line.starts_with(' ') && line.ends_with(')'))
            .collect();
        assert_eq!(
            headings,
            [
                "Adopted, and the check gave no verdict (1)",
                "Adopted, and nothing was found wrong (1)",
                "Declined or put off, and checked because you named it (2)",
            ]
        );
    }
}
