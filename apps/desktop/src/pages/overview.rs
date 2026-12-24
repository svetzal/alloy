//! The Overview page: what the catalogue holds and what needs a look.
use super::{Act, ClaimFilter, IntentFilter, count};
use crate::{
    atoms::{self, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::{
    DomainModel,
    domain::{CodebaseView, Overview},
};
use eframe::egui::Ui;

/// One row of a check: a link, and a few muted words after it.
struct Row {
    label: String,
    detail: String,
    act: Act,
}

/// The rows of a check: one for each of the first few things it found.
fn first_few<T>(found: impl IntoIterator<Item = T>, row: impl Fn(T) -> Row) -> Vec<Row> {
    found.into_iter().take(foundations::OVERVIEW_ROWS).map(row).collect()
}

/// Something to look for: what was found, the first few, and a way to see the
/// rest.
struct Check {
    heading: String,
    explanation: &'static str,
    tone: Tone,
    rows: Vec<Row>,
    total: usize,
    more: (&'static str, Act),
    /// What to say when nothing was found, where that is worth saying.
    clear: Option<&'static str>,
}

impl Check {
    fn show(self, ui: &mut Ui, p: Palette) -> Option<Act> {
        let mut act = None;
        molecules::card(ui, p, |ui| {
            layouts::compact_cluster(ui, |ui| {
                ui.label(atoms::emphasis(&self.heading).size(foundations::LEAD_TEXT));
                if matches!(self.tone, Tone::Warning) {
                    atoms::badge(ui, "Check", self.tone, p);
                }
            });
            atoms::muted(ui, self.explanation, p);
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

fn attention_in(codebase: &CodebaseView) -> Check {
    let total = codebase.needs_attention().count();
    Check {
        heading: format!(
            "{} attention in {}",
            count(total, "intent needs", "intents need"),
            codebase.title
        ),
        explanation: "Checked before the intent changed, not held, drifted, not settled by the latest check, held but not recorded as adopted, or checked with older check code.",
        tone: Tone::Warning,
        rows: first_few(codebase.needs_attention(), |standing| Row {
            label: standing.title.clone(),
            detail: if standing.needs_recheck() {
                format!("{} Checked with older check code.", standing.sentence())
            } else {
                standing.sentence()
            },
            act: Act::OpenIntent(standing.intent.clone()),
        }),
        total,
        more: ("Show them all in This codebase", Act::ShowCodebase),
        clear: Some("Nothing in this codebase needs attention."),
    }
}

fn without_reasons(overview: &Overview) -> Check {
    let total = overview.without_reasons.len();
    Check {
        heading: format!("{} no recorded reasons", count(total, "intent has", "intents have")),
        explanation: "Nothing says why these exist. Say on the page of each what goes wrong otherwise, and what we expect.",
        tone: Tone::Warning,
        rows: first_few(&overview.without_reasons, |intent| Row {
            label: intent.title.clone(),
            detail: String::new(),
            act: Act::OpenIntent(intent.iri.clone()),
        }),
        total,
        more: (
            "Show them all in Intents",
            Act::ShowIntents(IntentFilter {
                no_reasons: true,
                ..IntentFilter::default()
            }),
        ),
        clear: Some("Every intent has a recorded reason."),
    }
}

fn resting_on_contested(overview: &Overview) -> Check {
    let total = overview.resting_on_contested.len();
    Check {
        heading: format!("{} on a contested claim", count(total, "intent rests", "intents rest")),
        explanation: "Something gives a reason to doubt a claim these depend on.",
        tone: Tone::Warning,
        rows: first_few(&overview.resting_on_contested, |(intent, claims)| Row {
            label: intent.title.clone(),
            detail: format!("rests on '{}'", claims[0].text),
            act: Act::OpenIntent(intent.iri.clone()),
        }),
        total,
        more: (
            "Show them all in Intents",
            Act::ShowIntents(IntentFilter {
                contested: true,
                ..IntentFilter::default()
            }),
        ),
        clear: Some("No intent rests on a contested claim."),
    }
}

fn replaced_still_specialized(overview: &Overview) -> Check {
    let total = overview.replaced_still_specialized.len();
    Check {
        heading: format!(
            "{} still specialized",
            count(total, "replaced intent is", "replaced intents are")
        ),
        explanation: "What specializes them was not moved to the replacement. Consider moving it.",
        tone: Tone::Warning,
        rows: first_few(&overview.replaced_still_specialized, |(replaced, still)| Row {
            label: replaced.title.clone(),
            detail: format!(
                "is still specialized by {}",
                still.iter().map(|i| format!("'{}'", i.title)).collect::<Vec<_>>().join(", ")
            ),
            act: Act::OpenIntent(replaced.iri.clone()),
        }),
        total,
        more: (
            "Show them all in Intents",
            Act::ShowIntents(IntentFilter {
                replaced: true,
                ..IntentFilter::default()
            }),
        ),
        clear: Some("No intent specializes a replaced intent."),
    }
}

fn unused_claims(overview: &Overview) -> Check {
    let total = overview.unused_claims.len();
    Check {
        heading: format!("{} not used by any intent", count(total, "claim is", "claims are")),
        explanation: "No intent rests on them or accepts them.",
        tone: Tone::Neutral,
        rows: first_few(&overview.unused_claims, |claim| Row {
            label: claim.text.clone(),
            detail: String::new(),
            act: Act::OpenClaim(claim.iri.clone()),
        }),
        total,
        more: (
            "Show them all in Knowledge",
            Act::ShowClaims(ClaimFilter {
                unused: true,
                ..ClaimFilter::default()
            }),
        ),
        clear: Some("No claim is unused."),
    }
}

fn repeated_claims(overview: &Overview) -> Check {
    let total = overview.twin_groups.len();
    Check {
        heading: format!(
            "{} the same thing more than once",
            count(total, "group of claims says", "groups of claims say")
        ),
        explanation: "Each may be one idea recorded several times.",
        tone: Tone::Neutral,
        rows: first_few(&overview.twin_groups, |group| Row {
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
        }),
        total,
        more: (
            "Show them all in Knowledge",
            Act::ShowClaims(ClaimFilter {
                twins: true,
                ..ClaimFilter::default()
            }),
        ),
        clear: Some("No two claims say the same thing."),
    }
}

fn shared_claims(overview: &Overview) -> Check {
    let total = overview.shared_claims.len();
    Check {
        heading: format!("{} shared by several intents", count(total, "claim is", "claims are")),
        explanation: "Nothing is wrong. Weakening one of these affects every intent that uses it.",
        tone: Tone::Neutral,
        rows: first_few(&overview.shared_claims, |(claim, users)| Row {
            label: claim.text.clone(),
            detail: format!("used by {users} intents"),
            act: Act::OpenClaim(claim.iri.clone()),
        }),
        total,
        more: (
            "Show them all in Knowledge",
            Act::ShowClaims(ClaimFilter {
                shared: true,
                ..ClaimFilter::default()
            }),
        ),
        clear: None,
    }
}

/// Every check, in the order that the page shows them.
fn checks(model: &DomainModel) -> Vec<Check> {
    let overview = model.overview();
    let mut checks: Vec<Check> = model.codebase().map(attention_in).into_iter().collect();
    checks.extend([
        without_reasons(overview),
        resting_on_contested(overview),
        replaced_still_specialized(overview),
        unused_claims(overview),
        repeated_claims(overview),
        shared_claims(overview),
    ]);
    checks
}

fn totals(ui: &mut Ui, overview: &Overview, p: Palette) {
    layouts::cluster(ui, |ui| {
        molecules::stat_tile(ui, overview.intents, "Intents", p);
        molecules::stat_tile(ui, overview.claims, "Claims", p);
        molecules::stat_tile(ui, overview.twin_groups.len(), "Repeated claims", p);
    });
}

fn nothing_to_do(ui: &mut Ui, clear: &[&str], p: Palette) {
    if clear.is_empty() {
        return;
    }
    ui.add_space(foundations::SPACE / 2.0);
    ui.label(atoms::emphasis("Nothing to do here"));
    for line in clear {
        atoms::muted(ui, line, p);
    }
}

pub(crate) fn page(ui: &mut Ui, model: &DomainModel, p: Palette) -> Option<Act> {
    ui.label(atoms::page_title("Overview"));
    atoms::muted(ui, "What the catalogue holds, and what needs a look.", p);
    ui.add_space(foundations::SPACE);
    totals(ui, model.overview(), p);
    molecules::section(ui, "Needs attention", |ui| {
        let (found, clear): (Vec<_>, Vec<_>) =
            checks(model).into_iter().partition(|check| check.total > 0);
        let mut act = None;
        for check in found {
            act = act.or(check.show(ui, p));
        }
        let clear: Vec<_> = clear.iter().filter_map(|check| check.clear).collect();
        nothing_to_do(ui, &clear, p);
        act
    })
}
