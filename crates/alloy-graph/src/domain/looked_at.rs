//! The more specific intents through which a part of an intent was looked at.
//!
//! A general intent often has no check, and an intent for one language that specializes
//! it has one. What that one covers is only a part of the general intent. So this names
//! the specific intents and how each stands, and says nothing of how the general one
//! stands. It is worked out each time, and never stored.
use super::{DomainModel, Standing, StandingKind};
use crate::ecosystems::{self, Project};
use oxigraph::model::NamedNode;

/// Where a standing comes in the list, the faults first. `None` when nobody looked, or
/// when the intent has no bearing on the codebase.
fn rank(kind: StandingKind) -> Option<u8> {
    match kind {
        StandingKind::NotHeld { drifted: true } => Some(0),
        StandingKind::NotHeld { drifted: false } => Some(1),
        StandingKind::IntentChanged { .. } => Some(2),
        StandingKind::Undetermined => Some(3),
        StandingKind::HeldUnrecorded => Some(4),
        StandingKind::Held => Some(5),
        StandingKind::NotObserved
        | StandingKind::NoRecord
        | StandingKind::Deferred
        | StandingKind::Declined
        | StandingKind::DoesNotApply => None,
    }
}

impl DomainModel {
    /// How the intents stand that specialize this one, directly or through others, and
    /// that somebody or something looked at in this codebase. The faults come first.
    ///
    /// Each covers only a part of the general intent, so nothing here says how that one
    /// stands: it is not held because these are.
    ///
    /// It is empty when the catalogue has a check of the intent itself for one of the
    /// ecosystems of these projects, because that check says how it stands. It leaves out
    /// an intent for other ecosystems, one that [`Self::left_out`] names, and one that was
    /// found not to apply here.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, ecosystems::Project, model::NamedNode};
    ///
    /// fn told(model: &DomainModel, intent: &NamedNode, projects: &[Project]) -> String {
    ///     let mut text = String::new();
    ///     for specific in model.looked_at_through(intent, projects) {
    ///         text.push_str(&format!("{}: {}\n", specific.title, specific.sentence()));
    ///     }
    ///     text
    /// }
    ///
    /// let intent = NamedNode::new("https://vetzal.com/id/intent/team.isolate")?;
    /// let projects = [Project::at_root(["rust".to_owned()].into())];
    /// // With no codebase open, nobody looked at anything.
    /// assert_eq!(told(&DomainModel::default(), &intent, &projects), "");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn looked_at_through(&self, intent: &NamedNode, projects: &[Project]) -> Vec<Standing> {
        let intent = self.standing_subject(intent);
        let ecosystems = ecosystems::of_all(projects);
        if self.has_check(&intent, &ecosystems) {
            return vec![];
        }
        // A damaged catalogue can hold a circle. Nothing in one is a part of the others.
        let above = self.generalizations(&intent);
        let mut found: Vec<(u8, &Standing)> = self
            .codebase()
            .into_iter()
            .flat_map(|codebase| &codebase.standings)
            .filter_map(|standing| Some((rank(standing.kind)?, standing)))
            .filter(|(_, standing)| {
                let specific = &standing.intent;
                standing.left_out().is_none()
                    && !above.contains(specific)
                    && self.generalizations(specific).contains(&intent)
                    && (self.has_check(specific, &ecosystems)
                        || projects.iter().any(|project| self.is_for(specific, project)))
            })
            .collect();
        found.sort_by_key(|(rank, standing)| (*rank, standing.intent.as_str()));
        found.into_iter().map(|(_, standing)| standing.clone()).collect()
    }
}
