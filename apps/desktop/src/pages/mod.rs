//! The pages: Overview, This codebase, Intents and Knowledge, with their dialogs
//! and the unsaved changes bar.
//!
//! They read only the domain model and return an [`Act`]. Nothing here shows an
//! address, a prefixed name or a word for how things are stored.
//!
//! A page offers only the changes that a file has a place for. The library
//! refuses any other, so the two have to agree.
pub(crate) mod claims;
pub(crate) mod codebase;
pub(crate) mod dialogs;
pub(crate) mod intents;
pub(crate) mod knowledge;
pub(crate) mod overview;
pub(crate) mod pending;

use crate::{
    atoms::{self, Tone},
    foundations::{self, Palette},
    layouts,
};
use alloy_graph::{
    domain::{
        ClaimKind, ClaimRow, Decision, IntentRef, IntentRow, Measure, Origin, Outcome, Status,
        Text,
        commands::{Command, FindingInput, IntentField},
        new_intent::EvidenceInput,
    },
    model::NamedNode,
};
use eframe::egui::{self, RichText, Ui};

/// What the person asked for. The app decides what happens.
pub(crate) enum Act {
    OpenIntent(NamedNode),
    OpenClaim(NamedNode),
    /// Go to the Intents list with a filter set.
    ShowIntents(IntentFilter),
    /// Go to the Knowledge list with a filter set.
    ShowClaims(ClaimFilter),
    ShowCodebase,
    /// Add a decision to the unsaved changes.
    Run(Command),
    /// Record what the open codebase decided about an intent. The app adds
    /// who and when.
    Decide {
        intent: NamedNode,
        stance: Decision,
        reason: Option<String>,
    },
    /// Record what a person found in the open codebase. The app adds who and
    /// when.
    Found {
        intent: NamedNode,
        outcome: Outcome,
        note: String,
        measures: Vec<Measure>,
        findings: Vec<FindingInput>,
    },
    Ask(Dialog),
    CloseDialog,
    BeginEdit(InlineEdit),
    CancelEdit,
    /// Drop every unsaved change.
    Discard,
    /// Write the unsaved changes.
    Save,
    /// Answer the question that closing the window asks.
    KeepOpen,
    CloseWithoutSaving,
    SaveAndClose,
    /// Read the catalogue and the codebase again.
    ReadAgain,
}

/// The text field being edited in place.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum EditTarget {
    Intent(NamedNode, IntentField),
    Claim(NamedNode),
}

impl EditTarget {
    fn command(&self, text: &str) -> Command {
        match self {
            Self::Intent(intent, field) => Command::SetIntentText {
                intent: intent.clone(),
                field: *field,
                text: text.to_owned(),
            },
            Self::Claim(claim) => Command::SetClaimText {
                claim: claim.clone(),
                text: text.to_owned(),
            },
        }
    }
}

pub(crate) struct InlineEdit {
    pub(crate) target: EditTarget,
    pub(crate) text: String,
}

/// The text being edited where it is shown, when there is one.
pub(crate) type Editor = Option<InlineEdit>;

/// What a chosen intent is for.
#[derive(Clone)]
pub(crate) enum IntentPurpose {
    /// Replace the given intent with the chosen one.
    Replace(NamedNode),
    Specializes(NamedNode),
    Related(NamedNode),
}

/// What a chosen claim is for.
#[derive(Clone)]
pub(crate) enum ClaimPurpose {
    /// The given threat becomes a case of the chosen one.
    Broader(NamedNode),
    /// The chosen threat becomes a case of the given one.
    Case(NamedNode),
    /// The intent uses the chosen claim of this kind in place of its own words.
    Use(NamedNode, ClaimKind),
}

/// Where the file of a new claim goes. Each part is `None` while it follows
/// what is proposed.
#[derive(Default)]
pub(crate) struct ClaimFile {
    pub(crate) folder: Option<String>,
    pub(crate) name: Option<String>,
}

/// What has been typed about a new claim.
pub(crate) struct NewClaimForm {
    pub(crate) kind: ClaimKind,
    pub(crate) text: String,
    pub(crate) file: ClaimFile,
    /// The threat that the new one is a broader threat for, when it is made
    /// for one.
    pub(crate) case: Option<NamedNode>,
}

impl NewClaimForm {
    pub(crate) fn new(case: Option<NamedNode>) -> Self {
        Self {
            kind: ClaimKind::Threat,
            text: String::new(),
            file: ClaimFile::default(),
            case,
        }
    }
}

/// An intent whose claim says the same thing as the one that is shared.
pub(crate) struct Joining {
    pub(crate) claim: NamedNode,
    pub(crate) words: String,
    pub(crate) title: String,
    pub(crate) chosen: bool,
}

/// What has been typed about a new intent.
pub(crate) struct NewIntentForm {
    pub(crate) title: String,
    /// Asked for only when the catalogue does not have exactly one.
    pub(crate) collection: String,
    /// Named as `DomainModel::ecosystems` does. Empty for a general intent.
    pub(crate) ecosystem: String,
    /// The name of the file. `None` while it follows the title.
    pub(crate) name: Option<String>,
    pub(crate) category: String,
    /// True when the category is typed and not chosen.
    pub(crate) new_category: bool,
    pub(crate) status: Status,
    pub(crate) strategy: String,
    pub(crate) capability: String,
    pub(crate) threat: String,
    pub(crate) expectation: String,
    pub(crate) cost: String,
    pub(crate) evidence: EvidenceInput,
}

impl Default for NewIntentForm {
    fn default() -> Self {
        Self {
            title: String::new(),
            collection: String::new(),
            ecosystem: String::new(),
            name: None,
            category: String::new(),
            new_category: false,
            status: Status::Proposed,
            strategy: String::new(),
            capability: String::new(),
            threat: String::new(),
            expectation: String::new(),
            cost: String::new(),
            evidence: new_evidence(),
        }
    }
}

/// What a new piece of evidence starts as.
pub(crate) fn new_evidence() -> EvidenceInput {
    EvidenceInput {
        kind: "review".into(),
        description: String::new(),
        required: Some(true),
    }
}

/// What has been said about the status and the confidence of an intent.
pub(crate) struct StatusForm {
    pub(crate) intent: NamedNode,
    pub(crate) status: Option<Status>,
    /// The confidence that is recorded.
    pub(crate) recorded: Option<f64>,
    pub(crate) confidence: f64,
    pub(crate) has_confidence: bool,
}

/// What a person says they found when they looked at the open codebase.
pub(crate) struct FoundForm {
    pub(crate) intent: NamedNode,
    pub(crate) outcome: Outcome,
    pub(crate) note: String,
    /// What the person counted: a few words and how many.
    pub(crate) counts: Vec<(String, u64)>,
    pub(crate) findings: Vec<FindingInput>,
}

/// An open dialog with what has been typed into it.
pub(crate) enum Dialog {
    NewIntent(Box<NewIntentForm>),
    /// The threat, the expectation or the cost that an intent does not have
    /// yet.
    Claim {
        intent: NamedNode,
        kind: ClaimKind,
        text: String,
    },
    Evidence {
        intent: NamedNode,
        editing: Option<NamedNode>,
        input: EvidenceInput,
    },
    Status(StatusForm),
    PickIntent {
        purpose: IntentPurpose,
        search: String,
    },
    PickClaim {
        purpose: ClaimPurpose,
        search: String,
    },
    NewClaim(Box<NewClaimForm>),
    /// Make a claim that stands on its own of the words of one intent.
    Share {
        claim: NamedNode,
        file: ClaimFile,
        others: Vec<Joining>,
    },
    /// The words that an intent gets in place of a shared claim.
    OwnWords {
        intent: NamedNode,
        kind: ClaimKind,
        text: String,
        /// The words it had before it used the claim.
        earlier: Option<String>,
    },
    /// What is about to be saved.
    Save,
    /// The name of the open codebase, and what it is.
    Describe {
        title: String,
        description: String,
    },
    /// Why the open codebase decides against an intent or puts it off.
    Decide {
        intent: NamedNode,
        stance: Decision,
        reason: String,
    },
    Found(FoundForm),
    /// Something the open codebase says of its own about an intent.
    Local {
        intent: NamedNode,
        what: LocalText,
        text: String,
    },
}

impl Dialog {
    /// True when closing the dialog would lose what was typed into it.
    pub(crate) fn holds_input(&self) -> bool {
        !matches!(self, Self::Save | Self::PickIntent { .. } | Self::PickClaim { .. })
    }
}

/// What a codebase says of its own about an intent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalText {
    Strategy,
    Reason(ClaimKind),
    Cost,
    /// The paths it applies to, one to a line.
    Paths,
}

/// True when every word of `needle` is somewhere in `haystack`, without
/// regard to case. An empty needle matches.
pub(crate) fn matches(haystack: &str, needle: &str) -> bool {
    let haystack = haystack.to_lowercase();
    needle.to_lowercase().split_whitespace().all(|word| haystack.contains(word))
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct IntentFilter {
    pub(crate) text: String,
    pub(crate) ecosystem: Option<String>,
    pub(crate) category: Option<String>,
    pub(crate) tag: Option<String>,
    pub(crate) no_reasons: bool,
    pub(crate) contested: bool,
    pub(crate) replaced: bool,
}

impl IntentFilter {
    fn passes(&self, row: &IntentRow) -> bool {
        self.ecosystem.as_ref().is_none_or(|wanted| row.is_in(wanted))
            && self
                .category
                .as_ref()
                .is_none_or(|wanted| row.category.as_ref() == Some(wanted))
            && self.tag.as_ref().is_none_or(|wanted| row.tags.contains(wanted))
            && (!self.no_reasons || row.flags.no_reasons)
            && (!self.contested || row.flags.contested)
            && (!self.replaced || row.flags.replaced || row.flags.specializes_replaced)
            && matches(&row.title, &self.text)
    }

    /// Indexes of the rows that pass.
    pub(crate) fn apply(&self, rows: &[IntentRow]) -> Vec<usize> {
        rows.iter()
            .enumerate()
            .filter(|(_, row)| self.passes(row))
            .map(|(index, _)| index)
            .collect()
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct ClaimFilter {
    pub(crate) text: String,
    pub(crate) kind: Option<ClaimKind>,
    pub(crate) shared: bool,
    pub(crate) unused: bool,
    pub(crate) contested: bool,
    pub(crate) twins: bool,
    /// Threats that have cases.
    pub(crate) broad: bool,
    /// Claims with a file of their own.
    pub(crate) stands_alone: bool,
}

impl ClaimFilter {
    fn passes(&self, row: &ClaimRow) -> bool {
        self.kind.is_none_or(|wanted| wanted == row.kind)
            && (!self.shared || row.shared())
            && (!self.unused || row.unused())
            && (!self.contested || row.contested)
            && (!self.twins || row.twins > 0)
            && (!self.broad || row.broad())
            && (!self.stands_alone || row.stands_alone)
            && matches(&row.text, &self.text)
    }

    /// Indexes of the rows that pass.
    pub(crate) fn apply(&self, rows: &[ClaimRow]) -> Vec<usize> {
        rows.iter()
            .enumerate()
            .filter(|(_, row)| self.passes(row))
            .map(|(index, _)| index)
            .collect()
    }
}

/// An ecosystem as a person reads it: a nested one after those around it.
pub(crate) fn ecosystem_words(ecosystem: &str) -> String {
    ecosystem.replace('/', " / ")
}

/// "1 intent" or "3 intents".
pub(crate) fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// A small mark on a value that was changed and not saved yet.
pub(crate) fn origin_mark(ui: &mut Ui, origin: &Origin, p: Palette) {
    if *origin == Origin::Pending {
        atoms::badge(ui, "Not saved yet", Tone::Neutral, p)
            .on_hover_text("This change is waiting in your unsaved changes.");
    }
}

/// Where something came from that is in no file of the catalogue.
pub(crate) fn outside_the_catalogue(origin: &Origin) -> &'static str {
    if *origin == Origin::Pending {
        "Added in this window. Not saved yet."
    } else {
        "From this codebase's own records."
    }
}

/// How a piece of editable text is set.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextStyle {
    Title,
    Lead,
}

/// A text that can be edited where it is shown.
pub(crate) struct Field<'a> {
    /// What the text is, for the label of its editor.
    pub(crate) name: &'a str,
    pub(crate) target: EditTarget,
    pub(crate) style: TextStyle,
    /// What to know before changing it.
    pub(crate) note: Option<String>,
}

/// What to know before changing the words of a claim that this many intents
/// use.
pub(crate) fn note_on_sharing(used_by: usize) -> Option<String> {
    (used_by > 1).then(|| {
        format!(
            "{used_by} intents use this claim. A change is a change for all of them, and a codebase that checked one of them has to check it again."
        )
    })
}

/// A piece of text with an Edit action, or its editor while it is being edited.
/// `beside` draws what comes after the Edit action.
pub(crate) fn editable(
    ui: &mut Ui,
    field: &Field,
    current: &Text,
    editor: &mut Editor,
    beside: impl FnOnce(&mut Ui) -> Option<Act>,
    p: Palette,
) -> Option<Act> {
    let mut act = None;
    let Field {
        name,
        target,
        style,
        note,
    } = field;
    if let Some(edit) = editor.as_mut().filter(|edit| edit.target == *target) {
        let label = ui.label(RichText::new(*name).size(foundations::SMALL_TEXT).color(p.muted));
        ui.add(
            egui::TextEdit::multiline(&mut edit.text)
                .desired_rows(if *style == TextStyle::Title {
                    1
                } else {
                    foundations::TEXT_ROWS
                })
                .desired_width(foundations::MEASURE),
        )
        .labelled_by(label.id);
        if let Some(note) = note {
            atoms::muted(ui, note, p);
        }
        layouts::cluster(ui, |ui| {
            if atoms::action(ui, "Done", atoms::ActionStyle::Primary, true, p).clicked() {
                act = Some(Act::Run(target.command(&edit.text)));
            }
            if atoms::action(ui, "Cancel", atoms::ActionStyle::Secondary, true, p).clicked() {
                act = Some(Act::CancelEdit);
            }
        });
        return act;
    }
    match style {
        TextStyle::Title => {
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width().min(foundations::PAGE_WIDTH));
                ui.add(egui::Label::new(atoms::page_title(&current.value)).wrap());
            });
        }
        TextStyle::Lead => {
            atoms::lead(ui, &current.value);
        }
    }
    layouts::compact_cluster(ui, |ui| {
        origin_mark(ui, &current.origin, p);
        let hint = format!("Change {}", name.to_lowercase());
        if atoms::small_action(ui, "Edit", &hint, true, p).clicked() {
            act = Some(Act::BeginEdit(InlineEdit {
                target: target.clone(),
                text: current.value.clone(),
            }));
        }
        act = act.take().or(beside(ui));
    });
    act
}

/// Intents as a row of links.
pub(crate) fn intent_links(ui: &mut Ui, intents: &[IntentRef], p: Palette) -> Option<Act> {
    let mut act = None;
    layouts::cluster(ui, |ui| {
        for intent in intents {
            if atoms::link(ui, &intent.title, p).clicked() {
                act = Some(Act::OpenIntent(intent.iri.clone()));
            }
            if intent.replaced {
                atoms::badge(ui, "Replaced", Tone::Warning, p);
            }
        }
    });
    act
}

/// A page column: scrolls, and never grows wider than a page should be.
pub(crate) fn column<R>(ui: &mut Ui, id: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    layouts::scroll(ui, id, |ui| {
        ui.set_max_width(ui.available_width().min(foundations::PAGE_WIDTH));
        let inner = contents(ui);
        ui.add_space(foundations::SECTION);
        inner
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_matches_every_word_in_any_order_without_regard_to_case() {
        assert!(matches("Isolate the functional core", "CORE isolate"));
        assert!(matches("anything", "  "));
        assert!(!matches("Isolate the functional core", "core rust"));
    }

    #[test]
    fn counts_read_as_words() {
        assert_eq!(count(1, "intent", "intents"), "1 intent");
        assert_eq!(count(0, "intent", "intents"), "0 intents");
    }
}
