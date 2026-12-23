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
    shared::stands_alone,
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
    ///
    /// ```
    /// use alloy_graph::domain::{StandingCounts, StandingGroup};
    ///
    /// let counts = StandingCounts {
    ///     groups: vec![(StandingGroup::NeedsAttention, 1), (StandingGroup::Held, 40)],
    ///     no_record: 12,
    /// };
    /// assert_eq!(
    ///     counts.words(),
    ///     "1 needs attention, 40 adopted and held, 12 with nothing recorded"
    /// );
    /// ```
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

    /// The threats that a threat can be marked as a case of: every threat that
    /// stands on its own but itself, the ones it is marked with already, and
    /// its own cases. The ones with the most cases come first.
    ///
    /// ```
    /// use alloy_graph::{DomainModel, Draft, Statement, model::Literal, vocab};
    ///
    /// let broad = vocab::shared_claim("change/breakage")?;
    /// let narrow = vocab::shared_claim("change/untested")?;
    /// let mut draft = Draft::default();
    /// for (threat, text) in [
    ///     (&broad, "A change breaks something."),
    ///     (&narrow, "Nothing tests a change."),
    /// ] {
    ///     draft.stage_add(Statement::new(threat.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    ///     let text = Literal::from(text);
    ///     draft.stage_add(Statement::new(threat.clone(), vocab::k("statement"), text)?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    /// let offered = model.possible_broader(&narrow);
    /// assert_eq!(offered.len(), 1);
    /// assert_eq!(offered[0].iri, broad);
    ///
    /// // Once that is said, it is not offered again, and nor is the link back, which
    /// // would make a circle.
    /// draft.stage_add(Statement::new(narrow.clone(), vocab::k("caseOf"), broad.clone())?);
    /// let model = DomainModel::default().with_draft(&draft);
    /// assert!(model.possible_broader(&narrow).is_empty());
    /// assert!(model.possible_broader(&broad).is_empty());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn possible_broader(&self, threat: &NamedNode) -> Vec<&ClaimRow> {
        let mut left_out = self.all_cases(threat);
        left_out.extend(self.broader_than(threat));
        let mut broader: Vec<&ClaimRow> =
            self.other_threats(threat, &left_out).filter(|row| row.stands_alone).collect();
        broader.sort_by_key(|row| std::cmp::Reverse(row.cases));
        broader
    }

    /// The threats that can be marked as a case of a threat. There are none
    /// for a threat in the words of one intent.
    ///
    /// ```
    /// use alloy_graph::{
    ///     DomainModel, Draft, Statement,
    ///     vocab::{self, Kind},
    /// };
    ///
    /// let shared = vocab::shared_claim("change/breakage")?;
    /// // This one is in the words of the intent team/test-changes.
    /// let own = vocab::instance(Kind::Claim, &["team/test-changes/threat"]);
    /// let mut draft = Draft::default();
    /// for threat in [&shared, &own] {
    ///     draft.stage_add(Statement::new(threat.clone(), vocab::rdf("type"), vocab::k("Threat"))?);
    /// }
    /// let model = DomainModel::default().with_draft(&draft);
    ///
    /// let offered = model.possible_cases(&shared);
    /// assert_eq!(offered.len(), 1);
    /// assert_eq!(offered[0].iri, own);
    /// // Only a threat that stands on its own can have cases.
    /// assert!(model.possible_cases(&own).is_empty());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn possible_cases(&self, threat: &NamedNode) -> Vec<&ClaimRow> {
        if !stands_alone(threat) {
            return vec![];
        }
        let mut left_out = self.all_broader(threat);
        left_out.extend(self.cases_of(threat));
        self.other_threats(threat, &left_out).collect()
    }

    fn other_threats(
        &self,
        threat: &NamedNode,
        left_out: &HashSet<&NamedNode>,
    ) -> impl Iterator<Item = &ClaimRow> {
        self.claim_rows().iter().filter(move |row| {
            row.kind == ClaimKind::Threat && row.iri != *threat && !left_out.contains(&row.iri)
        })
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
