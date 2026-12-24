//! What a codebase decided about its intents, for whoever changes its code.
//!
//! This is worked out from the decisions and from the intents themselves. What
//! a check found is no part of it, because that changes with every run, and the
//! types here have nowhere to put it. Intents that were put off, or that nobody
//! decided about, ask nothing of the codebase yet, so they are left out.
use super::{
    ClaimKind, ClaimRef, Decision, DomainModel, EvidenceView, ExampleView, IntentView, NamedCheck,
    Standing, T,
};
use crate::ecosystems::{self, Project};
use oxigraph::model::NamedNode;
use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
};

/// Rules of a linter that look for what an intent asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintRules {
    /// The name of the linter.
    pub tool: String,
    /// The names of its rules, sorted.
    pub rules: Vec<String>,
}

/// What a codebase decided about one intent, and what there is to say about it.
/// Where the codebase has terms of its own, they are here with the shared ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guide {
    /// Identifies the intent. Never shown.
    pub intent: NamedNode,
    /// Its title.
    pub title: String,
    /// Its category, as the catalogue spells it.
    pub category: Option<String>,
    /// What to do: the codebase's own strategy, or else the shared one.
    pub strategy: Option<String>,
    /// True when that strategy is the codebase's own.
    pub own_strategy: bool,
    /// What goes wrong otherwise.
    pub threats: Vec<String>,
    /// What it gives.
    pub capability: Option<String>,
    /// What it costs.
    pub costs: Vec<String>,
    /// What this codebase expects. The reason for the decision is one of them.
    pub expectations: Vec<String>,
    /// The paths it applies to. Empty when it applies to all of the codebase.
    pub paths: Vec<String>,
    /// What shows that it is held, in a codebase of these ecosystems.
    pub evidence: Vec<String>,
    /// The rules of linters that carry it, in a codebase of these ecosystems.
    pub lints: Vec<LintRules>,
    /// Examples in the languages of the codebase.
    pub examples: Vec<ExampleView>,
    /// The titles of the adopted intents that this one stands for, sorted.
    pub stands_for: Vec<String>,
}

/// What a codebase decided, each list by category and then by title.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guidance {
    /// The intents it adopted, without those that a more specific adopted
    /// intent stands for.
    pub adopted: Vec<Guide>,
    /// The intents it decided against.
    pub declined: Vec<Guide>,
    /// The intents it adopted or decided against that are not in the catalogue,
    /// so that nothing says what they ask.
    pub unknown: Vec<NamedNode>,
}

impl EvidenceView {
    /// True when this says something about a codebase of these ecosystems.
    fn is_for(&self, ecosystems: &BTreeSet<String>) -> bool {
        self.language.as_ref().is_none_or(|language| ecosystems.contains(language))
    }
}

/// True when everything that `narrow` applies to is something that `wide`
/// applies to. No paths means all of the codebase.
fn covers(wide: &[String], narrow: &[String]) -> bool {
    wide.is_empty()
        || (!narrow.is_empty()
            && narrow
                .iter()
                .all(|path| wide.iter().any(|wide| Path::new(path).starts_with(wide))))
}

/// Add the texts that are not there yet.
fn add(texts: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for text in more {
        if !texts.contains(&text) {
            texts.push(text);
        }
    }
}

fn texts(claims: &[ClaimRef]) -> impl Iterator<Item = String> {
    claims.iter().map(|claim| claim.text.clone())
}

impl Guide {
    fn of(standing: &Standing, view: IntentView, ecosystems: &BTreeSet<String>) -> Self {
        let mut threats = vec![];
        let shared = view.reasons.into_iter().filter(|card| card.kind == ClaimKind::Threat);
        add(&mut threats, shared.map(|card| card.text.value));
        add(&mut threats, texts(&standing.threats));
        let mut costs = vec![];
        add(&mut costs, view.costs.into_iter().map(|card| card.text.value));
        add(&mut costs, texts(&standing.costs));
        let evidence: Vec<EvidenceView> = view
            .evidence
            .into_iter()
            .filter(|evidence| evidence.is_for(ecosystems))
            .collect();
        Self {
            intent: standing.intent.clone(),
            title: standing.title.clone(),
            category: view.category,
            own_strategy: standing.strategy.is_some(),
            strategy: standing.strategy.clone().or(view.strategy).map(|text| text.value),
            threats,
            capability: view.capability.map(|text| text.value),
            costs,
            expectations: texts(&standing.expectations).collect(),
            paths: standing.paths.clone(),
            lints: evidence
                .iter()
                .filter_map(|evidence| match evidence.check()? {
                    NamedCheck::Lint { tool, rules } => Some(LintRules {
                        tool: tool.to_owned(),
                        rules: rules.to_vec(),
                    }),
                    NamedCheck::Program(_) => None,
                })
                .collect(),
            evidence: evidence
                .into_iter()
                .filter_map(|evidence| Some(evidence.description?.value))
                .collect(),
            examples: view
                .examples
                .into_iter()
                .filter(|example| ecosystems.contains(&example.language))
                .collect(),
            stands_for: vec![],
        }
    }

    /// Take in an adopted intent that this one stands for. What the catalogue
    /// says of it is said once, by this one. What the codebase itself said of
    /// it is kept.
    fn stand_for(&mut self, general: &Standing, view: &Self) {
        self.stands_for.push(general.title.clone());
        add(&mut self.expectations, texts(&general.expectations));
        add(&mut self.threats, texts(&general.threats));
        add(&mut self.costs, texts(&general.costs));
        if self.examples.is_empty() {
            self.examples.clone_from(&view.examples);
        }
    }
}

impl DomainModel {
    /// What the open codebase decided about its intents. The projects are those
    /// of the codebase.
    ///
    /// An adopted intent is left out when another adopted intent specializes
    /// it, directly or through others, and applies wherever it applies. That
    /// one stands for it, and says the same thing more exactly. It does so only
    /// in the projects it is for, so an intent is left out only when one stands
    /// for it in each project that it is for. An intent that the codebase gave a
    /// strategy of its own is never left out.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, ecosystems::Project};
    ///
    /// fn section(model: &DomainModel, projects: &[Project]) -> String {
    ///     let guidance = model.guidance(projects);
    ///     let mut text = String::new();
    ///     for guide in &guidance.adopted {
    ///         let strategy = guide.strategy.as_deref().unwrap_or("No strategy recorded.");
    ///         text.push_str(&format!("- {}. {strategy}\n", guide.title));
    ///         // The general intents that this one says more exactly have no line.
    ///         for general in &guide.stands_for {
    ///             text.push_str(&format!("  It covers: {general}\n"));
    ///         }
    ///     }
    ///     for guide in &guidance.declined {
    ///         text.push_str(&format!("- Decided against: {}\n", guide.title));
    ///     }
    ///     text
    /// }
    ///
    /// // The examples and evidence of other languages than these are left out.
    /// let projects = [Project::at_root(["rust".to_owned()].into())];
    /// // With no codebase open there are no decisions, so there is nothing to say.
    /// assert_eq!(section(&DomainModel::default(), &projects), "");
    /// ```
    pub fn guidance(&self, projects: &[Project]) -> Guidance {
        let ecosystems = ecosystems::of_all(projects);
        let mut guidance = Guidance::default();
        let mut adopted: Vec<(&Standing, Guide)> = vec![];
        for standing in self.codebase().into_iter().flat_map(|codebase| &codebase.standings) {
            let Some(decision @ (Decision::Adopted | Decision::Declined)) = standing.stance else {
                continue;
            };
            let Some(view) = self.intent(&standing.intent) else {
                guidance.unknown.push(standing.intent.clone());
                continue;
            };
            let guide = Guide::of(standing, view, &ecosystems);
            if decision == Decision::Adopted {
                adopted.push((standing, guide));
            } else {
                guidance.declined.push(guide);
            }
        }
        let general: Vec<HashSet<&NamedNode>> = adopted
            .iter()
            .map(|(standing, _)| self.generalizations(&standing.intent))
            .collect();
        // A damaged catalogue can hold a circle. Nothing in one stands for
        // anything else in it, or all of it would be left out.
        let says_more = |specific: usize, other: usize| {
            let ((one, _), (another, _)) = (&adopted[specific], &adopted[other]);
            general[specific].contains(&another.intent)
                && !general[other].contains(&one.intent)
                && another.strategy.is_none()
                && covers(&one.paths, &another.paths)
        };
        let left_out: Vec<bool> = adopted
            .iter()
            .enumerate()
            .map(|(index, (general, _))| {
                let more: Vec<&NamedNode> = (0..adopted.len())
                    .filter(|specific| says_more(*specific, index))
                    .map(|specific| &adopted[specific].0.intent)
                    .collect();
                !more.is_empty()
                    && projects
                        .iter()
                        .filter(|project| self.is_for(&general.intent, project))
                        .all(|project| more.iter().any(|intent| self.is_for(intent, project)))
            })
            .collect();
        for (index, (_, guide)) in adopted.iter().enumerate() {
            if left_out[index] {
                continue;
            }
            let mut guide = guide.clone();
            for (other, (standing, view)) in adopted.iter().enumerate() {
                if left_out[other] && says_more(index, other) {
                    guide.stand_for(standing, view);
                }
            }
            guide.stands_for.sort();
            guidance.adopted.push(guide);
        }
        for list in [&mut guidance.adopted, &mut guidance.declined] {
            // Those with no category come last.
            list.sort_by_cached_key(|guide| {
                (
                    guide.category.is_none(),
                    guide.category.clone(),
                    guide.title.to_lowercase(),
                    guide.intent.as_str().to_owned(),
                )
            });
        }
        guidance.unknown.sort();
        guidance
    }

    /// Every intent that this one specializes, directly or through others.
    pub(super) fn generalizations(&self, intent: &NamedNode) -> HashSet<&NamedNode> {
        let mut found = HashSet::new();
        let mut next: Vec<&NamedNode> = self.nodes(intent, &T.specializes).collect();
        while let Some(parent) = next.pop() {
            if found.insert(parent) {
                next.extend(self.nodes(parent, &T.specializes));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_cover_what_is_inside_them_and_no_paths_cover_everything() {
        let paths =
            |paths: &[&str]| paths.iter().map(|path| (*path).to_owned()).collect::<Vec<_>>();
        for (wide, narrow, answer) in [
            (&[][..], &[][..], true),
            (&[], &["src/api"], true),
            (&["src"], &["src/api", "src"], true),
            (&["src/"], &["src/api"], true),
            (&["src/api"], &["src"], false),
            (&["src"], &["src-old"], false),
            (&["src", "lib"], &["lib/a", "src/b"], true),
            (&["src"], &["src/a", "lib"], false),
            // Everything is more than any path.
            (&["src"], &[], false),
        ] {
            assert_eq!(covers(&paths(wide), &paths(narrow)), answer, "{wide:?} {narrow:?}");
        }
    }
}
