//! The Knowledge list and the page of one claim.
use super::{
    Act, ClaimFilter, EditTarget, Editor, Field, TextStyle, count, editable, intent_links,
    outside_the_catalogue,
};
use crate::{
    atoms::{self, Tone},
    foundations::{self, Palette},
    layouts, molecules,
};
use alloy_graph::{
    DomainModel,
    domain::{
        Backing, CaseView, ClaimIssue, ClaimKind, ClaimRef, ClaimRow, ClaimView, Sameness,
        StandingCounts, ThreatView,
    },
    model::NamedNode,
};
use eframe::egui::{self, RichText, Ui};

/// The few words a list row shows for the most pressing thing about a claim.
fn marker(row: &ClaimRow) -> Option<(String, Tone)> {
    if row.contested {
        Some(("Contested".into(), Tone::Warning))
    } else if row.broad() {
        Some((count(row.cases, "case", "cases"), Tone::Neutral))
    } else if row.twins > 0 {
        Some((format!("{} the same", row.twins + 1), Tone::Neutral))
    } else if row.shared() {
        Some((format!("Shared by {}", row.used_by), Tone::Neutral))
    } else if row.unused() {
        Some(("Unused".into(), Tone::Neutral))
    } else {
        None
    }
}

fn secondary(row: &ClaimRow) -> String {
    let mut parts = vec![row.kind.name().to_owned()];
    // Intents mostly guard against a broad threat through its cases, which
    // its page counts. "Used by 0 intents" would say the opposite.
    if row.used_by > 0 || !row.broad() {
        parts.push(format!("used by {}", count(row.used_by, "intent", "intents")));
    }
    if row.edited {
        parts.push("edited".into());
    }
    parts.join(" · ")
}

/// The search, the filters and the claims that pass them. The caller owns
/// the filter and recomputes `shown` when it changes.
pub(crate) fn list(
    ui: &mut Ui,
    model: &DomainModel,
    shown: &[usize],
    filter: &mut ClaimFilter,
    selected: Option<&NamedNode>,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    let rows = model.claim_rows();
    ui.label(atoms::section_title("Knowledge"));
    let search = ui.label(RichText::new("Search").size(foundations::SMALL_TEXT));
    atoms::input(ui, &mut filter.text, "Search what claims say").labelled_by(search.id);
    layouts::cluster(ui, |ui| {
        let label = ui.label(RichText::new("Kind").size(foundations::SMALL_TEXT));
        egui::ComboBox::from_id_salt("claim-kind")
            .width(foundations::FILTER_WIDTH)
            .selected_text(filter.kind.map_or("Any kind", ClaimKind::name))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut filter.kind, None, "Any kind");
                for kind in ClaimKind::ALL {
                    ui.selectable_value(&mut filter.kind, Some(kind), kind.name());
                }
            })
            .response
            .labelled_by(label.id);
    });
    layouts::compact_cluster(ui, |ui| {
        atoms::toggle_chip(ui, "Shared", &mut filter.shared, p)
            .on_hover_text("Claims several intents use");
        atoms::toggle_chip(ui, "Unused", &mut filter.unused, p)
            .on_hover_text("Claims no intent uses");
        atoms::toggle_chip(ui, "Contested", &mut filter.contested, p);
        atoms::toggle_chip(ui, "Has identical twins", &mut filter.twins, p)
            .on_hover_text("Claims that say the same thing as another claim");
        atoms::toggle_chip(ui, "Broad", &mut filter.broad, p)
            .on_hover_text("Threats that other threats are a case of");
    });
    atoms::muted(ui, &format!("{} of {}", shown.len(), rows.len()), p);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("claim-list")
            .auto_shrink([false, false])
            .show_rows(ui, foundations::ROW_HEIGHT, shown.len(), |ui, visible| {
                for index in visible {
                    let row = &rows[shown[index]];
                    let marker = marker(row);
                    let chosen = ui
                        .push_id(index, |ui| {
                            molecules::list_row(
                                ui,
                                &row.text,
                                &secondary(row),
                                marker.as_ref().map(|(words, tone)| (words.as_str(), *tone)),
                                selected == Some(&row.iri),
                                p,
                            )
                        })
                        .inner;
                    if chosen {
                        act = Some(Act::OpenClaim(row.iri.clone()));
                    }
                }
            });
    });
    act
}

fn issue_notice(ui: &mut Ui, issue: &ClaimIssue, p: Palette) {
    let (title, tone) = match issue {
        ClaimIssue::Unused => ("Unused", Tone::Neutral),
        ClaimIssue::Shared { .. } => ("Shared", Tone::Neutral),
        ClaimIssue::Contested => ("Contested", Tone::Warning),
        ClaimIssue::Twins { .. } => ("Possibly a duplicate", Tone::Neutral),
    };
    molecules::notice(ui, title, &issue.sentence(), tone, p);
    ui.add_space(foundations::SPACE / 2.0);
}

/// What supports or contests the claim: other claims as links, notes as text.
fn backings(ui: &mut Ui, backings: &[Backing], p: Palette) -> Option<Act> {
    let mut act = None;
    for backing in backings {
        match backing {
            Backing::Claim(claim) => layouts::cluster(ui, |ui| {
                atoms::badge(ui, "Claim", Tone::Neutral, p);
                if atoms::link(ui, &claim.text, p).clicked() {
                    act = Some(Act::OpenClaim(claim.iri.clone()));
                }
            }),
            Backing::Note(note) => layouts::compact_cluster(ui, |ui| {
                atoms::badge(ui, "Note", Tone::Neutral, p);
                atoms::body(ui, note);
            }),
        }
    }
    act
}

/// The claims that say the same thing as this one.
fn same_idea(ui: &mut Ui, view: &ClaimView, p: Palette) -> Option<Act> {
    let mut act = None;
    for (index, (other, sameness)) in view.same_idea.iter().enumerate() {
        ui.push_id(index, |ui| {
            molecules::card(ui, p, |ui| {
                if atoms::link(ui, &other.text, p).clicked() {
                    act = Some(Act::OpenClaim(other.iri.clone()));
                }
                let words = match sameness {
                    Sameness::Identical => "Word for word",
                    Sameness::NearlyIdentical => "Almost the same words",
                    Sameness::Marked => "Marked as the same idea",
                };
                atoms::badge(ui, words, Tone::Neutral, p);
            });
            ui.add_space(foundations::GAP - foundations::SPACE);
        });
    }
    act
}

/// The broader threats this one is a case of.
fn broader(ui: &mut Ui, broader: &[ClaimRef], p: Palette) -> Option<Act> {
    let mut act = None;
    for (index, whole) in broader.iter().enumerate() {
        ui.push_id(index, |ui| {
            if atoms::link(ui, &whole.text, p).clicked() {
                act = Some(Act::OpenClaim(whole.iri.clone()));
            }
        });
    }
    act
}

/// How a set of intents stands in the open codebase, on one line.
fn standing_line(ui: &mut Ui, here: &StandingCounts, p: Palette) {
    let words = here.words();
    if !words.is_empty() {
        atoms::muted(ui, &format!("In this codebase: {words}."), p);
    }
}

/// One way a threat comes about, with how many intents guard against it. A
/// case with cases of its own also says how those intents stand in the
/// codebase, when anything is recorded there about any of them.
fn case_row(ui: &mut Ui, case: &CaseView, p: Palette) -> Option<Act> {
    let mut act = None;
    ui.scope(|ui| {
        // The words under a link belong to it, so they sit close.
        ui.spacing_mut().item_spacing.y = 0.0;
        if atoms::link(ui, &case.claim.text, p).clicked() {
            act = Some(Act::OpenClaim(case.claim.iri.clone()));
        }
        let mut words = match case.intents {
            0 => "No intent guards against it".to_owned(),
            1 => "1 intent guards against it".to_owned(),
            n => format!("{n} intents guard against it"),
        };
        if case.cases > 0 {
            words.push_str(&format!(" · {} of its own", count(case.cases, "case", "cases")));
        }
        atoms::muted(ui, &words, p);
        let recorded = |here: &&StandingCounts| case.cases > 0 && !here.groups.is_empty();
        if let Some(here) = case.here.as_ref().filter(recorded) {
            standing_line(ui, here, p);
        }
    });
    ui.add_space(foundations::SPACE / 2.0);
    act
}

/// The ways a threat comes about. A broad threat can have over a hundred
/// intents behind its cases, so they are counted by case and the list of
/// them all is closed until it is asked for.
fn cases(ui: &mut Ui, view: &ThreatView, p: Palette) -> Option<Act> {
    let mut act = None;
    atoms::body(
        ui,
        &match view.guarded_by.len() {
            0 => "No intent guards against this or any of its cases.".to_owned(),
            1 => "1 intent guards against this, itself or through a case.".to_owned(),
            n => format!("{n} intents guard against this, itself or through its cases."),
        },
    );
    if let Some(here) = &view.here {
        standing_line(ui, here, p);
    }
    if !view.guarded_by.is_empty() {
        let title = format!("Show {}", count(view.guarded_by.len(), "intent", "intents"));
        egui::CollapsingHeader::new(
            RichText::new(title).size(foundations::SMALL_TEXT).color(p.muted),
        )
        .id_salt("guarding-intents")
        .show(ui, |ui| {
            act = intent_links(ui, &view.guarded_by, p);
        });
    }
    ui.add_space(foundations::SPACE);
    for (index, case) in view.cases.iter().enumerate() {
        ui.push_id(index, |ui| {
            act = act.take().or(case_row(ui, case, p));
        });
    }
    act
}

/// The page of one claim. Its words can be changed. A file has no place for
/// anything else that is said about a claim.
pub(crate) fn page(ui: &mut Ui, view: &ClaimView, editor: &mut Editor, p: Palette) -> Option<Act> {
    ui.label(RichText::new(view.kind.heading()).color(p.muted));
    let wording = Field {
        name: "Wording",
        target: EditTarget::Claim(view.iri.clone()),
        style: TextStyle::Title,
    };
    let mut act = editable(ui, &wording, &view.text, editor, |_| None, p);
    ui.add_space(foundations::SPACE);
    for issue in &view.issues {
        issue_notice(ui, issue, p);
    }

    if let Some(threat) = &view.threat {
        if !threat.broader.is_empty() {
            molecules::section(ui, "Part of a broader threat", |ui| {
                act = act.take().or(broader(ui, &threat.broader, p));
            });
        }
        if !threat.cases.is_empty() {
            molecules::section(ui, "Ways this comes about", |ui| {
                act = act.take().or(cases(ui, threat, p));
            });
        }
    }

    for (title, list) in [
        ("Supported by", &view.supported_by),
        ("Contested by", &view.contested_by),
    ] {
        if !list.is_empty() {
            molecules::section(ui, title, |ui| act = act.take().or(backings(ui, list, p)));
        }
    }

    // Knowledge never points at intent, so these two lists are worked out
    // from what the intents say.
    if view.kind != ClaimKind::Cost || !view.depended_on_by.is_empty() {
        molecules::section(ui, "Intents that depend on this", |ui| {
            if view.depended_on_by.is_empty() {
                let only_through_cases =
                    view.threat.as_ref().is_some_and(|threat| !threat.guarded_by.is_empty());
                atoms::muted(
                    ui,
                    if only_through_cases {
                        "No intent rests on this itself. They rest on its cases."
                    } else {
                        "No intent rests on this."
                    },
                    p,
                );
            } else {
                act = act.take().or(intent_links(ui, &view.depended_on_by, p));
            }
        });
    }
    if view.kind == ClaimKind::Cost || !view.accepted_by.is_empty() {
        molecules::section(ui, "Intents that accept this cost", |ui| {
            if view.accepted_by.is_empty() {
                atoms::muted(ui, "No intent accepts this cost.", p);
            } else {
                act = act.take().or(intent_links(ui, &view.accepted_by, p));
            }
        });
    }

    if !view.same_idea.is_empty() {
        molecules::section(ui, "Possibly the same idea", |ui| {
            act = act.take().or(same_idea(ui, view, p));
        });
    }

    molecules::section(ui, "Where this came from", |ui| {
        let origin = if view.imported {
            "From the catalogue."
        } else {
            outside_the_catalogue(&view.text.origin)
        };
        atoms::muted(ui, origin, p);
        if view.merged_from > 0 {
            let merged = count(view.merged_from, "other claim was", "other claims were");
            atoms::muted(ui, &format!("{merged} merged into this one."), p);
        }
    });
    act
}
