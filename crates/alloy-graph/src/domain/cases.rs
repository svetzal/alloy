//! Threats that are cases of broader threats.
//!
//! The narrower threat says which broader threats it is a case of, and that
//! is all that is stated. Everything else here is worked out from it: the
//! cases of a threat, the intents that guard against it through them, and how
//! those intents stand in the open codebase. Only a link between two threats
//! counts. The links of a model never go in a circle when they are made with
//! [`super::commands`], but a file edited by hand can hold anything, so every
//! walk here visits a threat once.
use super::{
    ClaimKind, ClaimRef, ClaimRow, DomainModel, IntentRef, StandingGroup, StandingKind, T,
};
use oxigraph::model::NamedNode;
use std::collections::{BTreeSet, HashMap, HashSet};

/// How a set of intents stands in the open codebase, counted. Each intent is
/// in one count.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StandingCounts {
    /// How many intents stand in each group that has any, in the order the
    /// codebase page shows the groups.
    pub groups: Vec<(StandingGroup, usize)>,
    /// Intents with no decision and no observation in the codebase.
    pub no_record: usize,
}

impl StandingCounts {
    /// The counts as a list in words: "3 need attention, 40 adopted and held,
    /// 12 with nothing recorded". Empty when there are no intents.
    pub fn words(&self) -> String {
        let mut parts: Vec<String> = self
            .groups
            .iter()
            .map(|(group, count)| {
                let words = match group {
                    StandingGroup::NeedsAttention if *count == 1 => "needs attention",
                    StandingGroup::NeedsAttention => "need attention",
                    StandingGroup::Held => "adopted and held",
                    StandingGroup::Planned => "adopted but not yet checked",
                    StandingGroup::SetAside => "declined or put off",
                    StandingGroup::DoesNotApply if *count == 1 => "does not apply",
                    StandingGroup::DoesNotApply => "do not apply",
                };
                format!("{count} {words}")
            })
            .collect();
        if self.no_record > 0 {
            parts.push(format!("{} with nothing recorded", self.no_record));
        }
        parts.join(", ")
    }
}

/// One case of a broader threat, as the page of the broader threat shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseView {
    /// The narrower threat.
    pub claim: ClaimRef,
    /// How many cases of its own it has.
    pub cases: usize,
    /// How many intents guard against it, directly or through a case of its
    /// own. Each intent counts once.
    pub intents: usize,
    /// How those intents stand in the open codebase. `None` when no
    /// repository is open.
    pub here: Option<StandingCounts>,
}

/// What a threat's page shows about the threats around it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreatView {
    /// The broader threats it is a case of, as stated on it.
    pub broader: Vec<ClaimRef>,
    /// The threats that are a case of it, the ones most intents guard
    /// against first.
    pub cases: Vec<CaseView>,
    /// The intents that guard against it directly or through a case, at any
    /// depth. Each is here once. A codebase's own intent is here as the
    /// shared intent it specializes.
    pub guarded_by: Vec<IntentRef>,
    /// How those intents stand in the open codebase. `None` when no
    /// repository is open.
    pub here: Option<StandingCounts>,
}

impl DomainModel {
    /// The threats one link broader than a threat.
    pub(crate) fn broader_than<'a>(
        &'a self,
        threat: &NamedNode,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.threat_links(threat, self.nodes(threat, &T.case_of))
    }

    /// The threats stated to be a case of a threat.
    pub(crate) fn cases_of<'a>(
        &'a self,
        threat: &NamedNode,
    ) -> impl Iterator<Item = &'a NamedNode> {
        self.threat_links(threat, self.pointing(threat, &T.case_of))
    }

    /// The other ends of links that join two different threats.
    fn threat_links<'a>(
        &'a self,
        threat: &NamedNode,
        others: impl Iterator<Item = &'a NamedNode>,
    ) -> impl Iterator<Item = &'a NamedNode> {
        let from = self.is_threat(threat).then(|| threat.clone());
        others.filter(move |other| {
            from.as_ref().is_some_and(|from| from != *other) && self.is_threat(other)
        })
    }

    fn is_threat(&self, claim: &NamedNode) -> bool {
        self.claim_kind(claim) == Some(ClaimKind::Threat)
    }

    /// Every threat reached from a set of threats by following links one way,
    /// with the threats it starts from.
    fn reach<'a, I: Iterator<Item = &'a NamedNode>>(
        starts: impl Iterator<Item = &'a NamedNode>,
        next: impl Fn(&'a NamedNode) -> I,
    ) -> HashSet<&'a NamedNode> {
        let mut open: Vec<&NamedNode> = starts.collect();
        let mut seen = HashSet::new();
        while let Some(threat) = open.pop() {
            if seen.insert(threat) {
                open.extend(next(threat));
            }
        }
        seen
    }

    /// Every threat a threat is a case of, at any depth. It holds the threat
    /// itself only when the links go in a circle.
    pub(crate) fn all_broader(&self, threat: &NamedNode) -> HashSet<&NamedNode> {
        Self::reach(self.broader_than(threat), |next| self.broader_than(next))
    }

    /// Every case of a threat, at any depth. It holds the threat itself only
    /// when the links go in a circle.
    pub(crate) fn all_cases(&self, threat: &NamedNode) -> HashSet<&NamedNode> {
        Self::reach(self.cases_of(threat), |next| self.cases_of(next))
    }

    /// True when joining two threats into one would leave links that go in a
    /// circle. A link straight from one to the other disappears with the
    /// merge. A way from one to the other through a third threat does not.
    pub(crate) fn merging_makes_a_circle(&self, one: &NamedNode, other: &NamedNode) -> bool {
        let joined = [one, other];
        let outward = joined
            .into_iter()
            .flat_map(|end| self.broader_than(end))
            .filter(|t| !joined.contains(t));
        let reached = Self::reach(outward, |next| self.broader_than(next));
        joined.iter().any(|end| reached.contains(end))
    }

    /// The threats that a threat can be marked as a case of: every threat but
    /// itself, the ones it is marked with already, and its own cases.
    pub fn possible_broader(&self, threat: &NamedNode) -> Vec<&ClaimRow> {
        let below = self.all_cases(threat);
        let linked: HashSet<&NamedNode> = self.broader_than(threat).collect();
        self.other_threats(threat, &below, &linked)
    }

    /// The threats that can be marked as a case of a threat.
    pub fn possible_cases(&self, threat: &NamedNode) -> Vec<&ClaimRow> {
        let above = self.all_broader(threat);
        let linked: HashSet<&NamedNode> = self.cases_of(threat).collect();
        self.other_threats(threat, &above, &linked)
    }

    fn other_threats(
        &self,
        threat: &NamedNode,
        circular: &HashSet<&NamedNode>,
        linked: &HashSet<&NamedNode>,
    ) -> Vec<&ClaimRow> {
        self.claim_rows()
            .iter()
            .filter(|row| {
                row.kind == ClaimKind::Threat
                    && row.iri != *threat
                    && !circular.contains(&row.iri)
                    && !linked.contains(&row.iri)
            })
            .collect()
    }

    /// The intents that guard against a threat directly or through a case at
    /// any depth: the ones that rest on it. A codebase's own intent and the
    /// shared intent it specializes are one intent here.
    fn guards(&self, threat: &NamedNode) -> BTreeSet<NamedNode> {
        let mut family = self.all_cases(threat);
        family.insert(threat);
        family
            .into_iter()
            .flat_map(|threat| self.pointing(threat, &T.rests_on))
            .filter(|intent| self.is_intent(intent))
            .map(|intent| self.standing_subject(intent))
            .collect()
    }

    /// How the intents stand in the open codebase. An intent the codebase
    /// page does not list has nothing recorded.
    fn count_standings(
        &self,
        intents: &BTreeSet<NamedNode>,
        standing: &HashMap<&NamedNode, Option<StandingGroup>>,
    ) -> Option<StandingCounts> {
        self.codebase()?;
        let mut groups: std::collections::BTreeMap<StandingGroup, usize> = Default::default();
        let mut no_record = 0;
        for intent in intents {
            match standing.get(intent).copied().flatten() {
                Some(group) => *groups.entry(group).or_default() += 1,
                None => no_record += 1,
            }
        }
        Some(StandingCounts {
            groups: groups.into_iter().collect(),
            no_record,
        })
    }

    /// The threats around a threat and the intents that guard against it.
    pub(super) fn threat_view(&self, threat: &NamedNode) -> ThreatView {
        let standing: HashMap<&NamedNode, Option<StandingGroup>> = self
            .codebase()
            .into_iter()
            .flat_map(|codebase| &codebase.standings)
            .map(|standing| {
                let recorded = standing.kind != StandingKind::NoRecord;
                (&standing.intent, recorded.then(|| standing.group()))
            })
            .collect();
        let mut broader: Vec<ClaimRef> =
            self.broader_than(threat).map(|broader| self.claim_ref(broader)).collect();
        broader.sort_by(|a, b| (&a.text, a.iri.as_str()).cmp(&(&b.text, b.iri.as_str())));
        let mut cases: Vec<CaseView> = self
            .cases_of(threat)
            .map(|case| {
                let guards = self.guards(case);
                CaseView {
                    claim: self.claim_ref(case),
                    cases: self.cases_of(case).count(),
                    intents: guards.len(),
                    here: self.count_standings(&guards, &standing),
                }
            })
            .collect();
        cases.sort_by(|a, b| {
            (b.intents, &a.claim.text, a.claim.iri.as_str()).cmp(&(
                a.intents,
                &b.claim.text,
                b.claim.iri.as_str(),
            ))
        });
        let guards = self.guards(threat);
        ThreatView {
            broader,
            cases,
            guarded_by: self.intent_refs(guards.iter()),
            here: self.count_standings(&guards, &standing),
        }
    }
}
