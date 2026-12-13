//! The Overview page: what the catalogue holds and what needs a look.
use super::{Act, ClaimFilter, IntentFilter, count};
use crate::{
    atoms::{self, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::DomainModel;
use eframe::egui::Ui;

/// One row of a check: a link, and a few muted words after it.
struct Row {
    label: String,
    detail: String,
    act: Act,
}

/// A check that found something: what it found, the first few, and a way to
/// see the rest.
struct Check<'a> {
    heading: String,
    explanation: String,
    tone: Tone,
    rows: Vec<Row>,
    total: usize,
    more: (&'a str, Act),
}

impl Check<'_> {
    fn show(self, ui: &mut Ui, p: Palette) -> Option<Act> {
        let mut act = None;
        molecules::card(ui, p, |ui| {
            layouts::compact_cluster(ui, |ui| {
                ui.label(atoms::emphasis(&self.heading).size(foundations::LEAD_TEXT));
                if matches!(self.tone, Tone::Warning) {
                    atoms::badge(ui, "Check", self.tone, p);
                }
            });
            atoms::muted(ui, &self.explanation, p);
            ui.add_space(foundations::SPACE / 2.0);
            for (index, row) in self.rows.into_iter().enumerate() {
                ui.push_id(index, |ui| {
                    // The words under a link belong to it, so they sit close.
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if atoms::link(ui, &row.label, p).clicked() {
                        act = Some(row.act);
                    }
                    if !row.detail.is_empty() {
                        atoms::muted(ui, &row.detail, p);
                    }
                    ui.add_space(foundations::SPACE / 2.0);
                });
            }
            let (label, target) = self.more;
            if self.total > foundations::OVERVIEW_ROWS
                && atoms::small_action(ui, label, "Open the full list", true, p).clicked()
            {
                act = Some(target);
            }
        });
        ui.add_space(foundations::GAP - foundations::SPACE);
        act
    }
}

pub(crate) fn page(ui: &mut Ui, model: &DomainModel, offered: bool, p: Palette) -> Option<Act> {
    let mut act = None;
    // What to do about a finding is said only where the app offers to do it.
    let advice = |finding: &str, advice: &str| {
        if offered {
            format!("{finding} {advice}")
        } else {
            finding.to_owned()
        }
    };
    let overview = model.overview();
    let limit = foundations::OVERVIEW_ROWS;
    ui.label(atoms::page_title("Overview"));
    atoms::muted(ui, "What the catalogue holds, and what needs a look.", p);
    ui.add_space(foundations::SPACE);
    layouts::cluster(ui, |ui| {
        molecules::stat_tile(ui, overview.intents, "Intents", p);
        molecules::stat_tile(ui, overview.claims, "Claims", p);
        molecules::stat_tile(ui, overview.twin_groups.len(), "Repeated claims", p);
    });

    let mut clear: Vec<&str> = vec![];
    molecules::section(ui, "Needs attention", |ui| {
        if let Some(codebase) = model.codebase() {
            let total = codebase.needs_attention().count();
            if total == 0 {
                clear.push("Nothing in this codebase needs attention.");
            } else {
                let rows = codebase
                    .needs_attention()
                    .take(limit)
                    .map(|standing| Row {
                        label: standing.title.clone(),
                        detail: if standing.needs_recheck() {
                            format!("{} Checked with older check code.", standing.sentence())
                        } else {
                            standing.sentence()
                        },
                        act: Act::OpenIntent(standing.intent.clone()),
                    })
                    .collect();
                let found = Check {
                    heading: format!(
                        "{} attention in {}",
                        count(total, "intent needs", "intents need"),
                        codebase.title
                    ),
                    explanation: "Checked before the intent changed, not held, drifted, not settled by the latest check, held but not recorded as adopted, or checked with older check code.".into(),
                    tone: Tone::Warning,
                    rows,
                    total,
                    more: ("Show them all in This codebase", Act::ShowCodebase),
                }
                .show(ui, p);
                act = act.take().or(found);
            }
        }

        if overview.without_reasons.is_empty() {
            clear.push("Every intent has a recorded reason.");
        } else {
            let rows = overview
                .without_reasons
                .iter()
                .take(limit)
                .map(|intent| Row {
                    label: intent.title.clone(),
                    detail: String::new(),
                    act: Act::OpenIntent(intent.iri.clone()),
                })
                .collect();
            let total = overview.without_reasons.len();
            let found = Check {
                heading: format!(
                    "{} no recorded reasons",
                    count(total, "intent has", "intents have")
                ),
                explanation: advice(
                    "Nothing says why these exist.",
                    "Add a reason to each, or use one that is already recorded.",
                ),
                tone: Tone::Warning,
                rows,
                total,
                more: (
                    "Show them all in Intents",
                    Act::ShowIntents(IntentFilter {
                        no_reasons: true,
                        ..IntentFilter::default()
                    }),
                ),
            }
            .show(ui, p);
            act = act.take().or(found);
        }

        if overview.resting_on_contested.is_empty() {
            clear.push("No intent rests on a contested claim.");
        } else {
            let rows = overview
                .resting_on_contested
                .iter()
                .take(limit)
                .map(|(intent, claims)| Row {
                    label: intent.title.clone(),
                    detail: format!("rests on '{}'", claims[0].text),
                    act: Act::OpenIntent(intent.iri.clone()),
                })
                .collect();
            let total = overview.resting_on_contested.len();
            let found = Check {
                heading: format!(
                    "{} on a contested claim",
                    count(total, "intent rests", "intents rest")
                ),
                explanation: "Something gives a reason to doubt a claim these depend on.".into(),
                tone: Tone::Warning,
                rows,
                total,
                more: (
                    "Show them all in Intents",
                    Act::ShowIntents(IntentFilter {
                        contested: true,
                        ..IntentFilter::default()
                    }),
                ),
            }
            .show(ui, p);
            act = act.take().or(found);
        }

        if overview.replaced_still_specialized.is_empty() {
            clear.push("No intent specializes a replaced intent.");
        } else {
            let rows = overview
                .replaced_still_specialized
                .iter()
                .take(limit)
                .map(|(replaced, still)| Row {
                    label: replaced.title.clone(),
                    detail: format!(
                        "is still specialized by {}",
                        still
                            .iter()
                            .map(|i| format!("'{}'", i.title))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    act: Act::OpenIntent(replaced.iri.clone()),
                })
                .collect();
            let total = overview.replaced_still_specialized.len();
            let found = Check {
                heading: format!(
                    "{} still specialized",
                    count(total, "replaced intent is", "replaced intents are")
                ),
                explanation: advice(
                    "What specializes them was not moved to the replacement.",
                    "Consider moving it.",
                ),
                tone: Tone::Warning,
                rows,
                total,
                more: (
                    "Show them all in Intents",
                    Act::ShowIntents(IntentFilter {
                        replaced: true,
                        ..IntentFilter::default()
                    }),
                ),
            }
            .show(ui, p);
            act = act.take().or(found);
        }

        if overview.unused_claims.is_empty() {
            clear.push("No claim is unused.");
        } else {
            let rows = overview
                .unused_claims
                .iter()
                .take(limit)
                .map(|claim| Row {
                    label: claim.text.clone(),
                    detail: String::new(),
                    act: Act::OpenClaim(claim.iri.clone()),
                })
                .collect();
            let total = overview.unused_claims.len();
            let found = Check {
                heading: format!(
                    "{} not used by any intent",
                    count(total, "claim is", "claims are")
                ),
                explanation: advice(
                    "No intent rests on them or accepts them.",
                    "Use them as a reason somewhere, or merge them into a claim that is used.",
                ),
                tone: Tone::Neutral,
                rows,
                total,
                more: (
                    "Show them all in Knowledge",
                    Act::ShowClaims(ClaimFilter {
                        unused: true,
                        ..ClaimFilter::default()
                    }),
                ),
            }
            .show(ui, p);
            act = act.take().or(found);
        }

        if overview.twin_groups.is_empty() {
            clear.push("No two claims say the same thing.");
        } else {
            let rows = overview
                .twin_groups
                .iter()
                .take(limit)
                .map(|group| Row {
                    label: group.text.clone(),
                    detail: format!(
                        "{} claims, {}",
                        group.claims.len(),
                        if group.exact {
                            "word for word"
                        } else {
                            "almost the same words"
                        }
                    ),
                    act: Act::OpenClaim(group.claims[0].iri.clone()),
                })
                .collect();
            let total = overview.twin_groups.len();
            let found = Check {
                heading: format!(
                    "{} the same thing more than once",
                    count(total, "group of claims says", "groups of claims say")
                ),
                explanation: advice(
                    "Each may be one idea recorded several times.",
                    "Open one to merge them or mark them as the same.",
                ),
                tone: Tone::Neutral,
                rows,
                total,
                more: (
                    "Show them all in Knowledge",
                    Act::ShowClaims(ClaimFilter {
                        twins: true,
                        ..ClaimFilter::default()
                    }),
                ),
            }
            .show(ui, p);
            act = act.take().or(found);
        }

        if !overview.shared_claims.is_empty() {
            let rows = overview
                .shared_claims
                .iter()
                .take(limit)
                .map(|(claim, users)| Row {
                    label: claim.text.clone(),
                    detail: format!("used by {users} intents"),
                    act: Act::OpenClaim(claim.iri.clone()),
                })
                .collect();
            let total = overview.shared_claims.len();
            let found = Check {
                heading: format!(
                    "{} shared by several intents",
                    count(total, "claim is", "claims are")
                ),
                explanation:
                    "Nothing is wrong. Weakening one of these affects every intent that uses it."
                        .into(),
                tone: Tone::Neutral,
                rows,
                total,
                more: (
                    "Show them all in Knowledge",
                    Act::ShowClaims(ClaimFilter {
                        shared: true,
                        ..ClaimFilter::default()
                    }),
                ),
            }
            .show(ui, p);
            act = act.take().or(found);
        }

        if !clear.is_empty() {
            ui.add_space(foundations::SPACE / 2.0);
            ui.label(atoms::emphasis("Nothing to do here"));
            for line in &clear {
                atoms::muted(ui, line, p);
            }
        }
    });
    act
}
