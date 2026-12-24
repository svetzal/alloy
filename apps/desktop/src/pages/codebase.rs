//! The open repository: the page that shows how every intent stands in its
//! codebase, and the section an intent page shows about it.
use super::{Act, Dialog, FoundForm, LocalText, count};
use crate::{
    atoms::{self, ActionStyle, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::{
    domain::{
        ClaimKind, CodebaseView, Decision, ObservationView, Outcome, Standing, StandingGroup,
        StandingKind, close, commands::Command,
    },
    model::NamedNode,
};
use eframe::egui::{self, RichText, Ui};

/// How many findings an observation shows before the rest are folded away.
const FINDINGS_SHOWN: usize = 40;
/// An observation shows its findings unfolded when it has this many or fewer.
const FINDINGS_OPEN: usize = 12;

fn tone(standing: &Standing) -> Tone {
    match standing.group() {
        StandingGroup::NeedsAttention => Tone::Warning,
        StandingGroup::Held => Tone::Success,
        _ => Tone::Neutral,
    }
}

fn capitalised(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// The few words that name a standing on a badge.
fn badge_words(standing: &Standing) -> &'static str {
    match standing.kind {
        StandingKind::Deferred => "Put off",
        StandingKind::Declined => "Declined",
        StandingKind::DoesNotApply => "Does not apply",
        _ if standing.retired => "Retired",
        StandingKind::IntentChanged { .. } => "Intent changed",
        StandingKind::NotHeld { drifted: true } => "Drifted",
        StandingKind::NotHeld { drifted: false } => "Not held",
        StandingKind::HeldUnrecorded => "Held, not recorded",
        StandingKind::Undetermined => "Could not tell",
        StandingKind::Held => "Held",
        StandingKind::NotObserved => "Not checked yet",
        StandingKind::NoRecord => "No record",
    }
}

/// The badge on a standing whose check was made with check code that is not
/// the catalogue's now.
const OLDER_CHECK_CODE: &str = "Older check code";
const RECHECK: &str = "The check code in the catalogue has changed since the latest check, or cannot be compared with it. Check again.";

fn adopt(intent: &NamedNode) -> Act {
    Act::Decide {
        intent: intent.clone(),
        stance: Decision::Adopted,
        reason: None,
    }
}

fn ask_why(intent: &NamedNode, stance: Decision) -> Act {
    Act::Ask(Dialog::Decide {
        intent: intent.clone(),
        stance,
        reason: String::new(),
    })
}

fn ask_found(intent: &NamedNode) -> Act {
    Act::Ask(Dialog::Found(FoundForm {
        intent: intent.clone(),
        outcome: Outcome::BorneOut,
        note: String::new(),
        counts: vec![],
        findings: vec![],
    }))
}

/// The badges that qualify one observation.
fn observation_badges(ui: &mut Ui, observation: &ObservationView, p: Palette) {
    match observation.required {
        Some(true) => {
            atoms::badge(ui, "Required check", Tone::Neutral, p);
        }
        Some(false) => {
            atoms::badge(ui, "Optional check", Tone::Neutral, p);
        }
        None => {}
    }
    if observation.intent_changed {
        atoms::badge(ui, "Checked before the intent changed", Tone::Warning, p).on_hover_text(
            "This is what was found of the intent as it was then. Nobody has checked the intent as it is now.",
        );
    }
    if observation.stale {
        atoms::badge(ui, OLDER_CHECK_CODE, Tone::Warning, p).on_hover_text(match &observation
            .atlas_revision
        {
            Some(revision) => format!(
                "The check was read from the catalogue {}. The check code in the catalogue has changed since, or cannot be compared with it.",
                revision.words()
            ),
            None => RECHECK.into(),
        });
    }
    if let Some(revision) = observation.atlas_revision.as_ref().filter(|r| !r.is_clean()) {
        atoms::badge(ui, "Catalogue not yet committed", Tone::Warning, p).on_hover_text(format!(
            "The check was read from the catalogue {}, so it may not be the check in that revision.",
            revision.words()
        ));
    }
}

/// One observation: what was found, by whom and when, what was counted, then
/// the places it points at.
fn observation(ui: &mut Ui, observation: &ObservationView, p: Palette) -> Option<Act> {
    let mut act = None;
    ui.push_id("observation", |ui| {
        molecules::card(ui, p, |ui| {
            atoms::body(ui, &observation.sentence());
            if let Some(answers) = &observation.answers {
                atoms::muted(ui, &format!("Answers the evidence asked for: {}", close(answers)), p);
            }
            if let Some(note) = &observation.note {
                atoms::body(ui, note);
            }
            // What is known about a check made before its commit existed.
            for note in &observation.pointer_notes {
                atoms::muted(ui, note, p);
            }
            if !observation.measures.is_empty() {
                ui.label(
                    RichText::new("What was counted").size(foundations::SMALL_TEXT).color(p.muted),
                );
                for measure in &observation.measures {
                    layouts::compact_cluster(ui, |ui| {
                        ui.label(atoms::emphasis(&measure.value_words()));
                        ui.label(&measure.name);
                    });
                }
            }
            layouts::compact_cluster(ui, |ui| {
                observation_badges(ui, observation, p);
                if atoms::small_action(ui, "Remove", "Remove this observation", true, p).clicked() {
                    act = Some(Act::Run(Command::RemoveObservation {
                        observation: observation.iri.clone(),
                    }));
                }
            });
            if !observation.findings.is_empty() {
                let title =
                    format!("Show {}", count(observation.findings.len(), "finding", "findings"));
                egui::CollapsingHeader::new(
                    RichText::new(title).size(foundations::SMALL_TEXT).color(p.muted),
                )
                .id_salt("findings")
                .default_open(observation.findings.len() <= FINDINGS_OPEN)
                .show(ui, |ui| {
                    for finding in observation.findings.iter().take(FINDINGS_SHOWN) {
                        layouts::compact_cluster(ui, |ui| {
                            ui.label(atoms::emphasis(&finding.kind));
                            if let Some(value) = &finding.value {
                                ui.label(value);
                            }
                            if let Some(place) = finding.place() {
                                atoms::mono(ui, &place, p.muted);
                            }
                            if let Some(detail) = &finding.detail {
                                ui.label(RichText::new(detail).color(p.muted));
                            }
                        });
                    }
                    let hidden = observation.findings.len().saturating_sub(FINDINGS_SHOWN);
                    if hidden > 0 {
                        atoms::muted(ui, &format!("And {hidden} more."), p);
                    }
                });
            }
        });
        ui.add_space(foundations::GAP - foundations::SPACE);
    });
    act
}

/// The actions that fit a standing, most likely first.
fn actions(ui: &mut Ui, standing: &Standing, p: Palette) -> Option<Act> {
    let mut act = None;
    let intent = &standing.intent;
    layouts::cluster(ui, |ui| {
        let adopted = standing.stance == Some(Decision::Adopted);
        if !adopted {
            // Nobody is asked to adopt an intent that is retired, and a person still can.
            let (label, style) = match standing.kind {
                _ if standing.retired => ("Adopt here", ActionStyle::Secondary),
                StandingKind::HeldUnrecorded => ("Record as adopted", ActionStyle::Primary),
                _ => ("Adopt here", ActionStyle::Primary),
            };
            if atoms::action(ui, label, style, true, p).clicked() {
                act = Some(adopt(intent));
            }
        }
        if atoms::action(ui, "Record what you found", ActionStyle::Secondary, true, p).clicked() {
            act = Some(ask_found(intent));
        }
        if standing.stance != Some(Decision::Declined)
            && atoms::action(ui, "Not for this codebase", ActionStyle::Secondary, true, p).clicked()
        {
            act = Some(ask_why(intent, Decision::Declined));
        }
        if standing.stance != Some(Decision::Deferred)
            && atoms::action(ui, "Later", ActionStyle::Secondary, true, p).clicked()
        {
            act = Some(ask_why(intent, Decision::Deferred));
        }
    });
    if standing.local.is_some() {
        layouts::compact_cluster(ui, |ui| {
            for (label, hint, what) in [
                (
                    "Say how we do it here",
                    "Record a strategy of this codebase's own",
                    LocalText::Strategy,
                ),
                (
                    "Say what we expect here",
                    "Record what this codebase expects, or what goes wrong here otherwise",
                    LocalText::Reason(ClaimKind::Expectation),
                ),
                (
                    "Say where it applies here",
                    "Record the paths in this codebase it applies to",
                    LocalText::Paths,
                ),
                (
                    "Record a cost of our own",
                    "Record what it costs this codebase",
                    LocalText::Cost,
                ),
            ] {
                if atoms::small_action(ui, label, hint, true, p).clicked() {
                    let text = match what {
                        LocalText::Strategy => {
                            standing.strategy.as_ref().map(|t| t.value.clone()).unwrap_or_default()
                        }
                        LocalText::Paths => standing.paths.join("\n"),
                        _ => String::new(),
                    };
                    act = Some(Act::Ask(Dialog::Local {
                        intent: intent.clone(),
                        what,
                        text,
                    }));
                }
            }
        });
    }
    act
}

/// The badge on a standing that rests on older check code.
fn older_check_code(ui: &mut Ui, p: Palette) {
    atoms::badge(ui, "Checked with older check code", Tone::Warning, p).on_hover_text(RECHECK);
}

/// The intents through which a part of another was looked at, each with how it stands.
/// Nothing when there are none.
pub(crate) fn looked_at_through(ui: &mut Ui, specific: &[Standing], p: Palette) -> Option<Act> {
    if specific.is_empty() {
        return None;
    }
    let mut act = None;
    ui.label(atoms::emphasis("A part was looked at through others"));
    atoms::muted(
        ui,
        "These intents cover only a part of this one. How they stand does not show that it is held.",
        p,
    );
    for standing in specific {
        ui.push_id(("looked at through", standing.intent.as_str()), |ui| {
            layouts::compact_cluster(ui, |ui| {
                if atoms::link(ui, &standing.title, p).clicked() {
                    act = Some(Act::OpenIntent(standing.intent.clone()));
                }
                atoms::badge(ui, badge_words(standing), tone(standing), p);
                if standing.needs_recheck() {
                    older_check_code(ui, p);
                }
            });
        });
    }
    act
}

/// The "In this codebase" section of an intent page. `parts` draws what was found of
/// parts of the intent.
pub(crate) fn section(
    ui: &mut Ui,
    standing: &Standing,
    p: Palette,
    parts: impl FnOnce(&mut Ui) -> Option<Act>,
) -> Option<Act> {
    let mut act = None;
    molecules::section(ui, "In this codebase", |ui| {
        atoms::lead(ui, &standing.sentence());
        layouts::compact_cluster(ui, |ui| {
            atoms::badge(ui, badge_words(standing), tone(standing), p);
            if standing.needs_recheck() {
                older_check_code(ui, p);
            }
            if let Some(decided) = &standing.decided {
                atoms::muted(ui, decided, p);
            }
        });
        for (label, claims) in [
            ("What we expect here", &standing.expectations),
            ("What goes wrong here otherwise", &standing.threats),
        ] {
            for claim in claims {
                ui.label(RichText::new(label).size(foundations::SMALL_TEXT).color(p.muted));
                atoms::body(ui, &claim.text);
            }
        }
        if !standing.paths.is_empty() {
            ui.label(
                RichText::new("Where it applies here")
                    .size(foundations::SMALL_TEXT)
                    .color(p.muted),
            );
            for path in &standing.paths {
                atoms::mono(ui, path, p.ink);
            }
        }
        if let Some(strategy) = &standing.strategy {
            ui.label(
                RichText::new("How we do it here").size(foundations::SMALL_TEXT).color(p.muted),
            );
            atoms::body(ui, &strategy.value);
        }
        for cost in &standing.costs {
            ui.label(
                RichText::new("What it costs us here")
                    .size(foundations::SMALL_TEXT)
                    .color(p.muted),
            );
            atoms::body(ui, &cost.text);
        }
        ui.add_space(foundations::SPACE / 2.0);
        act = actions(ui, standing, p);
        ui.add_space(foundations::SPACE);
        match &standing.observation {
            None => atoms::muted(ui, "Nobody has recorded a check of this here yet.", p),
            Some(view) => {
                ui.label(atoms::emphasis("What was found"));
                act = act.take().or(observation(ui, view, p));
            }
        }
        act = act.take().or(parts(ui));
    });
    act
}

/// One row of the codebase page.
fn row(ui: &mut Ui, standing: &Standing, p: Palette) -> Option<Act> {
    let mut act = None;
    ui.push_id(standing.intent.as_str(), |ui| {
        molecules::card(ui, p, |ui| {
            layouts::compact_cluster(ui, |ui| {
                if atoms::link(ui, &standing.title, p).clicked() {
                    act = Some(Act::OpenIntent(standing.intent.clone()));
                }
                atoms::badge(ui, badge_words(standing), tone(standing), p);
                if standing.needs_recheck() {
                    atoms::badge(ui, OLDER_CHECK_CODE, Tone::Warning, p).on_hover_text(RECHECK);
                }
            });
            // What the latest check found is of the earlier intent, or of one that is
            // retired, so the row says that first.
            if standing.observation.is_some()
                && (standing.retired || matches!(standing.kind, StandingKind::IntentChanged { .. }))
            {
                atoms::body(ui, &standing.sentence());
            }
            match &standing.observation {
                Some(latest) => {
                    atoms::body(ui, &latest.sentence());
                    // Why a check could not tell, or what is wrong.
                    let explained = latest.note.as_ref().filter(|_| latest.explains());
                    if let Some(note) = explained {
                        atoms::muted(ui, note, p);
                    }
                    // The first place it points at, or else what it counted.
                    if let Some(finding) = latest.findings.first() {
                        let more = latest.findings.len() - 1;
                        let tail = if more == 0 {
                            String::new()
                        } else {
                            format!(" And {more} more.")
                        };
                        atoms::muted(ui, &format!("{}.{tail}", capitalised(&finding.words())), p);
                    } else if let Some(measures) = latest.measures_brief() {
                        atoms::muted(ui, &format!("Counted {measures}."), p);
                    } else if let Some(note) = latest.note.as_ref().filter(|_| explained.is_none())
                    {
                        atoms::muted(ui, note, p);
                    }
                }
                None => atoms::muted(ui, &standing.sentence(), p),
            }
            for expectation in &standing.expectations {
                atoms::muted(ui, &format!("What we expect here: {}", close(&expectation.text)), p);
            }
            if !standing.paths.is_empty() {
                atoms::muted(ui, &format!("Applies to {}.", standing.paths.join(", ")), p);
            }
            if standing.kind == StandingKind::HeldUnrecorded && !standing.retired {
                layouts::compact_cluster(ui, |ui| {
                    atoms::muted(ui, "Held here. Not yet recorded as adopted.", p);
                    if atoms::small_action(
                        ui,
                        "Record as adopted",
                        "Record that this codebase adopts it",
                        true,
                        p,
                    )
                    .clicked()
                    {
                        act = Some(adopt(&standing.intent));
                    }
                });
            }
        });
        ui.add_space(foundations::GAP - foundations::SPACE);
    });
    act
}

fn header(ui: &mut Ui, codebase: &CodebaseView, p: Palette) -> Option<Act> {
    ui.label(atoms::page_title(&codebase.title));
    if let Some(description) = &codebase.description {
        atoms::muted(ui, description, p);
    }
    let records = if codebase.declared {
        "Its records are the files in its .intent folder."
    } else {
        "It has no records yet. The first change you save starts them, in its .intent folder."
    };
    match &codebase.revision {
        Some(revision) => {
            atoms::muted(ui, &format!("{}. {records}", capitalised(&revision.words())), p)
        }
        None => atoms::muted(ui, records, p),
    }
    let (label, hint) = if codebase.declared {
        ("Change the description", "Change what this codebase is called and what it is")
    } else {
        ("Describe this codebase", "Say what this codebase is called and what it is")
    };
    atoms::small_action(ui, label, hint, true, p).clicked().then(|| {
        Act::Ask(Dialog::Describe {
            title: codebase.title.clone(),
            description: codebase.description.clone().unwrap_or_default(),
        })
    })
}

/// The codebase page: every intent with a record here, by how it stands.
pub(crate) fn page(ui: &mut Ui, codebase: &CodebaseView, p: Palette) -> Option<Act> {
    let mut act = header(ui, codebase, p);
    ui.add_space(foundations::SPACE);
    layouts::cluster(ui, |ui| {
        let in_group = |group| codebase.standings.iter().filter(|s| s.group() == group).count();
        molecules::stat_tile(ui, in_group(StandingGroup::NeedsAttention), "Need attention", p);
        molecules::stat_tile(ui, in_group(StandingGroup::Held), "Adopted and held", p);
        molecules::stat_tile(ui, in_group(StandingGroup::Planned), "Not yet checked", p);
        molecules::stat_tile(
            ui,
            in_group(StandingGroup::SetAside),
            "Declined, put off or retired",
            p,
        );
    });
    if codebase.standings.is_empty() {
        ui.add_space(foundations::SECTION);
        atoms::muted(
            ui,
            "Nothing is recorded about any intent here yet. Open an intent and choose Adopt here, or record what a check found.",
            p,
        );
    }
    let mut group = None;
    for standing in &codebase.standings {
        if group != Some(standing.group()) {
            group = Some(standing.group());
            ui.add_space(foundations::SECTION);
            ui.label(atoms::section_title(standing.group().heading()));
            ui.add_space(foundations::SPACE / 2.0);
        }
        act = act.take().or(row(ui, standing, p));
    }
    act
}
