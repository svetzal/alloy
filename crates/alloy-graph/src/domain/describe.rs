//! Adds and removes told as sentences.
//!
//! Each rule recognises the shape one command leaves behind and uses up the
//! statements it explains. Whatever is left is counted per resource, so every
//! statement is accounted for. A resource is named by its title or text, taken
//! from the change itself first and then from the model. No sentence contains
//! an IRI.
use super::{ClaimKind, Decision, DomainModel, Outcome, T, is_naming};
use crate::statement::Statement;
use oxigraph::model::{NamedNode, Term};

/// The longest name quoted inside a sentence, in characters.
const NAME_CHARS: usize = 70;

/// One thing that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    /// The sentence.
    pub text: String,
    /// The resources it is about, for the history of each.
    pub about: Vec<NamedNode>,
}

fn shorten(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= NAME_CHARS {
        line
    } else {
        let cut: String = line.chars().take(NAME_CHARS - 3).collect();
        format!("{}...", cut.trim_end())
    }
}

fn literal(statement: &Statement) -> Option<&str> {
    match &statement.object {
        Term::Literal(literal) => Some(literal.value()),
        _ => None,
    }
}

fn node(statement: &Statement) -> Option<&NamedNode> {
    match &statement.object {
        Term::NamedNode(node) => Some(node),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Add,
    Remove,
}

struct Change<'a> {
    adds: &'a [Statement],
    removes: &'a [Statement],
    used_adds: Vec<bool>,
    used_removes: Vec<bool>,
    model: &'a DomainModel,
    out: Vec<Sentence>,
}

impl<'a> Change<'a> {
    fn list(&self, side: Side) -> &'a [Statement] {
        match side {
            Side::Add => self.adds,
            Side::Remove => self.removes,
        }
    }

    fn used(&mut self, side: Side) -> &mut Vec<bool> {
        match side {
            Side::Add => &mut self.used_adds,
            Side::Remove => &mut self.used_removes,
        }
    }

    fn is_used(&self, side: Side, index: usize) -> bool {
        match side {
            Side::Add => self.used_adds[index],
            Side::Remove => self.used_removes[index],
        }
    }

    /// Indexes of the unused statements on one side that pass the test.
    fn open(&self, side: Side, test: impl Fn(&Statement) -> bool) -> Vec<usize> {
        self.list(side)
            .iter()
            .enumerate()
            .filter(|(index, statement)| !self.is_used(side, *index) && test(statement))
            .map(|(index, _)| index)
            .collect()
    }

    /// Use up the unused statements on one side that pass the test. Returns
    /// the first of them.
    fn take(&mut self, side: Side, test: impl Fn(&Statement) -> bool) -> Option<&'a Statement> {
        let found = self.open(side, test);
        for index in &found {
            self.used(side)[*index] = true;
        }
        found.first().map(|index| &self.list(side)[*index])
    }

    fn say(&mut self, text: String, about: &[&NamedNode]) {
        let mut resources: Vec<NamedNode> = vec![];
        for iri in about {
            if !resources.contains(iri) {
                resources.push((*iri).clone());
            }
        }
        self.out.push(Sentence {
            text,
            about: resources,
        });
    }

    /// The recorded name of a resource: from this change, then the model.
    fn label(&self, iri: &NamedNode) -> Option<String> {
        self.adds
            .iter()
            .chain(self.removes)
            .find(|statement| statement.subject == *iri && is_naming(&statement.predicate))
            .and_then(literal)
            .map(str::to_owned)
            .or_else(|| self.model.recorded_name(iri))
            // A claim made and merged away in one edit is named by the text
            // the merge kept.
            .or_else(|| {
                let kept = |s: &&Statement| s.subject == *iri && s.predicate == T.wording_at_merge;
                self.adds.iter().find(kept).and_then(literal).map(str::to_owned)
            })
            .or_else(|| {
                // A codebase's own intent goes by the title of the intent it
                // specializes.
                let local = self.model.is_local(iri)
                    || self.adds.iter().any(|s| s.subject == *iri && s.predicate == T.applies_in);
                local.then_some(())?;
                let parent = self
                    .adds
                    .iter()
                    .chain(self.removes)
                    .find(|s| s.subject == *iri && s.predicate == T.specializes)
                    .and_then(node)
                    .cloned()
                    .or_else(|| self.model.nodes(iri, &T.specializes).next().cloned())?;
                self.model.recorded_name(&parent)
            })
    }

    /// What the open codebase decided and what was found in it.
    fn codebase_changes(&mut self) {
        // What the codebase is called and what it is.
        if let Some(codebase) = self.model.codebase_iri().cloned()
            && self.take(Side::Add, |s| s.subject == codebase).is_some()
        {
            self.take(Side::Remove, |s| s.subject == codebase);
            self.say("Changed how this codebase is described".into(), &[&codebase]);
        }
        // Observations recorded and removed. A codebase keeps one observation
        // of each intent, so a new one changes the one already there or takes
        // the place of one with another name. Either way what it removes is
        // part of recording it and is not told on its own.
        let stated = |s: &Statement| s.predicate == T.rdf_type && node(s) == Some(&T.observation);
        let mut observations: Vec<NamedNode> = vec![];
        for side in [Side::Add, Side::Remove] {
            for index in self.open(side, |s| stated(s) || self.model.is_observation(&s.subject)) {
                let subject = &self.list(side)[index].subject;
                if !observations.contains(subject) {
                    observations.push(subject.clone());
                }
            }
        }
        let mut recorded: Vec<Option<NamedNode>> = vec![];
        let mut removed: Vec<Option<NamedNode>> = vec![];
        for observation in observations {
            // A pointer that settled on its commit is not a new observation.
            // Nor is one that only keeps what an earlier one found, when the
            // earlier one is removed.
            let is_new = self.adds.iter().any(|s| {
                s.subject == observation
                    && s.predicate != T.at_revision
                    && s.predicate != T.at_atlas_revision
                    && s.predicate != T.held_before
            });
            let is_gone = self.removes.iter().any(|s| s.subject == observation && stated(s))
                && !self.adds.iter().any(|s| s.subject == observation);
            if !is_new && !is_gone {
                self.take(Side::Add, |s| s.subject == observation && s.predicate == T.held_before);
                continue;
            }
            let mut parts = vec![observation.clone()];
            for statement in self.adds.iter().chain(self.removes) {
                if statement.subject == observation
                    && (statement.predicate == T.has_measure
                        || statement.predicate == T.has_finding
                        || statement.predicate == T.observed_by)
                    && let Some(part) = node(statement)
                {
                    parts.push(part.clone());
                }
            }
            let about = |predicate: &NamedNode| {
                self.adds
                    .iter()
                    .chain(self.removes)
                    .find(|s| s.subject == observation && s.predicate == *predicate)
                    .and_then(node)
                    .or_else(|| self.model.nodes(&observation, predicate).next())
                    .cloned()
            };
            let of = about(&T.of);
            let found = about(&T.found).as_ref().and_then(Outcome::from_node);
            for side in [Side::Add, Side::Remove] {
                // With it goes what was read from it: an adoption.
                self.take(side, |s| {
                    parts.contains(&s.subject)
                        || (s.predicate == T.derived_from && node(s) == Some(&observation))
                });
            }
            if is_gone {
                removed.push(of);
                continue;
            }
            let subject = of.as_ref().map_or_else(|| "something".into(), |of| self.name(of));
            let text = match found {
                Some(Outcome::BorneOut) => format!("Recorded that {subject} is held here"),
                Some(Outcome::NotBorneOut) => format!("Recorded that {subject} is not held here"),
                Some(Outcome::DoesNotApply) => {
                    format!("Recorded that {subject} does not apply here")
                }
                Some(Outcome::Undetermined) => {
                    format!("Recorded that a check of {subject} could not tell")
                }
                None => format!("Recorded an observation of {subject}"),
            };
            self.say(text, &of.iter().collect::<Vec<_>>());
            recorded.push(of);
        }
        for of in removed {
            if recorded.contains(&of) {
                continue;
            }
            let subject = of.as_ref().map_or_else(|| "something".into(), |of| self.name(of));
            self.say(
                format!("Removed an observation of {subject}"),
                &of.iter().collect::<Vec<_>>(),
            );
        }
        // Decisions.
        for index in self.open(Side::Add, |s| s.predicate == T.stance) {
            let statement = &self.adds[index];
            let local = statement.subject.clone();
            let Some(stance) = node(statement).and_then(Decision::from_node) else {
                continue;
            };
            self.used_adds[index] = true;
            // Who decided, when, and what the decision was read from are part
            // of the decision.
            let record = |s: &Statement| {
                s.subject == local
                    && (s.predicate == T.stance
                        || s.predicate == T.attributed_to
                        || s.predicate == T.decided_on
                        || s.predicate == T.derived_from)
            };
            let deciders: Vec<NamedNode> = self
                .adds
                .iter()
                .filter(|s| s.subject == local && s.predicate == T.attributed_to)
                .filter_map(node)
                .cloned()
                .collect();
            self.take(Side::Remove, record);
            self.take(Side::Add, |s| {
                record(s)
                    || deciders.contains(&s.subject)
                    || (s.subject == local
                        && (s.predicate == T.applies_in
                            || s.predicate == T.specializes
                            || (s.predicate == T.rdf_type && node(s) == Some(&T.intent))))
            });
            let name = self.name(&local);
            let text = match stance {
                Decision::Adopted => format!("Adopted {name} in this codebase"),
                Decision::Deferred => format!("Put off {name} in this codebase"),
                Decision::Declined => format!("Decided against {name} in this codebase"),
            };
            let shared = self
                .adds
                .iter()
                .find(|s| s.subject == local && s.predicate == T.specializes)
                .and_then(node)
                .cloned()
                .or_else(|| self.model.nodes(&local, &T.specializes).next().cloned());
            let mut about = vec![&local];
            about.extend(shared.iter());
            self.say(text, &about);
        }
    }

    fn stated_type(&self, iri: &NamedNode) -> Option<&NamedNode> {
        self.adds
            .iter()
            .chain(self.removes)
            .find(|statement| statement.subject == *iri && statement.predicate == T.rdf_type)
            .and_then(node)
    }

    /// A resource inside a sentence: its name in quotes, or a few words that
    /// say what kind of thing it is.
    fn name(&self, iri: &NamedNode) -> String {
        if let Some(label) = self.label(iri) {
            return format!("'{}'", shorten(&label));
        }
        let is_intent = self.model.is_intent(iri) || self.stated_type(iri) == Some(&T.intent);
        let is_claim = self.model.claim_kind(iri).is_some()
            || self.stated_type(iri).and_then(ClaimKind::from_class).is_some();
        if is_intent {
            "an untitled intent".into()
        } else if is_claim {
            "a claim with no text".into()
        } else {
            "an unnamed item".into()
        }
    }

    /// The intent that points at a part of it, such as its capability or a
    /// piece of evidence.
    fn owner(&self, part: &NamedNode, link: &NamedNode) -> Option<NamedNode> {
        self.adds
            .iter()
            .chain(self.removes)
            .find(|statement| statement.predicate == *link && node(statement) == Some(part))
            .map(|statement| statement.subject.clone())
            .or_else(|| self.model.pointing(part, link).next().cloned())
    }

    fn owner_name(&self, owner: Option<&NamedNode>) -> String {
        owner.map_or_else(|| "an intent".into(), |intent| self.name(intent))
    }

    fn merges(&mut self) {
        let mut targets: Vec<(NamedNode, Vec<NamedNode>)> = vec![];
        for index in self.open(Side::Add, |s| s.predicate == T.replaces) {
            let statement = &self.adds[index];
            let Some(from) = node(statement) else {
                continue;
            };
            // A merge takes the first claim away, and keeps the two texts when
            // it only rewords. Without either it is only a note that one thing
            // replaces another.
            let texts = |s: &Statement| {
                s.subject == *from
                    && (s.predicate == T.wording_at_merge || s.predicate == T.reworded_as)
            };
            let reworded = self.take(Side::Add, texts).is_some();
            if !reworded && self.open(Side::Remove, |s| s.subject == *from).is_empty() {
                continue;
            }
            self.used_adds[index] = true;
            let into = statement.subject.clone();
            for moved in self.open(Side::Remove, |s| node(s) == Some(from)) {
                let gone = &self.removes[moved];
                self.used_removes[moved] = true;
                self.take(Side::Add, |s| {
                    s.subject == gone.subject
                        && s.predicate == gone.predicate
                        && node(s) == Some(&into)
                });
            }
            for moved in self.open(Side::Remove, |s| s.subject == *from) {
                let gone = &self.removes[moved];
                self.used_removes[moved] = true;
                self.take(Side::Add, |s| {
                    s.subject == into && s.predicate == gone.predicate && s.object == gone.object
                });
            }
            match targets.iter_mut().find(|(target, _)| *target == into) {
                Some((_, merged)) => merged.push(from.clone()),
                None => targets.push((into, vec![from.clone()])),
            }
        }
        for (into, merged) in targets {
            let target = self.name(&into);
            let text = match merged.as_slice() {
                [only] if self.label(only) == self.label(&into) => {
                    format!("Merged an identical claim into {target}")
                }
                [only] => format!("Merged {} into {target}", self.name(only)),
                many => format!("Merged {} claims into {target}", many.len()),
            };
            let mut about: Vec<&NamedNode> = vec![&into];
            about.extend(merged.iter());
            self.say(text, &about);
        }
    }

    /// Merges taken back: the merged claim is a claim again.
    fn undone_merges(&mut self) {
        for index in self.open(Side::Remove, |s| s.predicate == T.replaces) {
            let statement = &self.removes[index];
            let Some(from) = node(statement) else {
                continue;
            };
            let is_back = |s: &Statement| {
                s.subject == *from
                    && s.predicate == T.rdf_type
                    && node(s).and_then(ClaimKind::from_class).is_some()
            };
            if self.open(Side::Add, is_back).is_empty() {
                continue;
            }
            self.used_removes[index] = true;
            self.take(Side::Remove, |s| {
                s.subject == *from
                    && (s.predicate == T.wording_at_merge || s.predicate == T.reworded_as)
            });
            let into = &statement.subject;
            let text = format!("Undid the merge of {} into {}", self.name(from), self.name(into));
            self.say(text, &[into, from]);
        }
    }

    fn kind_changes(&mut self) {
        let is_kind = |s: &Statement| {
            s.predicate == T.rdf_type && node(s).and_then(ClaimKind::from_class).is_some()
        };
        for index in self.open(Side::Add, is_kind) {
            let added = &self.adds[index];
            let subject = added.subject.clone();
            if self.open(Side::Remove, |s| s.subject == subject && is_kind(s)).is_empty() {
                continue;
            }
            let Some(kind) = node(added).and_then(ClaimKind::from_class) else {
                continue;
            };
            self.used_adds[index] = true;
            self.take(Side::Remove, |s| s.subject == subject && is_kind(s));
            self.say(format!("Changed {} to {}", self.name(&subject), kind.noun()), &[&subject]);
        }
    }

    fn creations(&mut self) {
        for index in self.open(Side::Add, |s| s.predicate == T.rdf_type) {
            // A part that was told with its new intent.
            if self.is_used(Side::Add, index) {
                continue;
            }
            let Some(class) = node(&self.adds[index]) else {
                continue;
            };
            let subject = self.adds[index].subject.clone();
            let name = self.name(&subject);
            if *class == T.intent {
                self.used_adds[index] = true;
                let parts: Vec<NamedNode> = self
                    .adds
                    .iter()
                    .filter(|s| s.subject == subject)
                    .filter_map(node)
                    .cloned()
                    .collect();
                let links = [&T.specializes, &T.related, &T.supersedes];
                self.take(Side::Add, |s| {
                    parts.contains(&s.subject)
                        || (s.subject == subject && !links.contains(&&s.predicate))
                });
                self.say(format!("Created the intent {name}"), &[&subject]);
            } else if ClaimKind::from_class(class).is_some() {
                self.used_adds[index] = true;
                self.take(Side::Add, |s| s.subject == subject && s.predicate == T.statement);
                let reason = self
                    .open(Side::Add, |s| s.predicate == T.rests_on && node(s) == Some(&subject))
                    .first()
                    .copied();
                let cost = self
                    .open(Side::Add, |s| s.predicate == T.accepts && node(s) == Some(&subject))
                    .first()
                    .copied();
                if let Some(link) = reason {
                    self.used_adds[link] = true;
                    let intent = self.adds[link].subject.clone();
                    let text = format!("Added the reason {name} to {}", self.name(&intent));
                    self.say(text, &[&intent, &subject]);
                } else if let Some(link) = cost {
                    self.used_adds[link] = true;
                    let intent = self.adds[link].subject.clone();
                    let text = format!("Recorded the cost {name} for {}", self.name(&intent));
                    self.say(text, &[&intent, &subject]);
                } else {
                    self.say(format!("Created the claim {name}"), &[&subject]);
                }
            } else if *class == T.evidence || *class == T.capability {
                let link = if *class == T.evidence {
                    &T.requires_evidence
                } else {
                    &T.pursues
                };
                let owner = self.owner(&subject, link);
                self.take(Side::Add, |s| s.subject == subject || node(s) == Some(&subject));
                let intent = self.owner_name(owner.as_ref());
                let text = if *class == T.evidence {
                    format!("Added the evidence {name} to {intent}")
                } else {
                    format!("Set what {intent} gives us")
                };
                let mut about: Vec<&NamedNode> = vec![&subject];
                about.extend(owner.iter());
                self.say(text, &about);
            }
        }
    }

    fn deletions(&mut self) {
        for index in self.open(Side::Remove, |s| s.predicate == T.rdf_type) {
            let Some(class) = node(&self.removes[index]) else {
                continue;
            };
            let subject = self.removes[index].subject.clone();
            let name = self.name(&subject);
            if *class == T.intent {
                self.take(Side::Remove, |s| s.subject == subject);
                self.say(format!("Removed the intent {name}"), &[&subject]);
            } else if ClaimKind::from_class(class).is_some() {
                self.take(Side::Remove, |s| s.subject == subject);
                self.say(format!("Removed the claim {name}"), &[&subject]);
            } else if *class == T.evidence || *class == T.capability {
                let link = if *class == T.evidence {
                    &T.requires_evidence
                } else {
                    &T.pursues
                };
                let owner = self.owner(&subject, link);
                self.take(Side::Remove, |s| s.subject == subject || node(s) == Some(&subject));
                let intent = self.owner_name(owner.as_ref());
                let text = if *class == T.evidence {
                    format!("Removed the evidence {name} from {intent}")
                } else {
                    format!("Cleared what {intent} gives us")
                };
                let mut about: Vec<&NamedNode> = vec![&subject];
                about.extend(owner.iter());
                self.say(text, &about);
            }
        }
    }

    /// Subjects with an unused add or remove of one of the predicates, in the
    /// order they first appear.
    fn subjects_with(&self, predicates: &[&NamedNode]) -> Vec<NamedNode> {
        let mut subjects = vec![];
        for side in [Side::Remove, Side::Add] {
            for index in self.open(side, |s| predicates.contains(&&s.predicate)) {
                let subject = &self.list(side)[index].subject;
                if !subjects.contains(subject) {
                    subjects.push(subject.clone());
                }
            }
        }
        subjects
    }

    /// Use up the changes of some properties of one subject. Returns the old
    /// and new text of the first of those properties.
    fn take_values(
        &mut self,
        subject: &NamedNode,
        predicates: &[&NamedNode],
    ) -> (Option<&'a str>, Option<&'a str>) {
        let test = |s: &Statement| s.subject == *subject && predicates.contains(&&s.predicate);
        let old = self.take(Side::Remove, test).and_then(literal);
        let new = self.take(Side::Add, test).and_then(literal);
        (old, new)
    }

    fn text_changes(&mut self) {
        for subject in self.subjects_with(&[&T.title]) {
            let text = match self.take_values(&subject, &[&T.title]) {
                (Some(old), Some(new)) => {
                    format!("Renamed '{}' to '{}'", shorten(old), shorten(new))
                }
                (None, Some(new)) => format!("Gave an intent the title '{}'", shorten(new)),
                (Some(old), None) => format!("Removed the title of '{}'", shorten(old)),
                (None, None) => continue,
            };
            self.say(text, &[&subject]);
        }
        for subject in self.subjects_with(&[&T.strategy]) {
            let verb = match self.take_values(&subject, &[&T.strategy]) {
                (Some(_), Some(_)) => "Changed",
                (None, Some(_)) => "Set",
                _ => "Cleared",
            };
            self.say(format!("{verb} the strategy of {}", self.name(&subject)), &[&subject]);
        }
        for subject in self.subjects_with(&[&T.scope_path]) {
            let is_path = |s: &Statement| s.subject == subject && s.predicate == T.scope_path;
            self.take(Side::Remove, is_path);
            let verb = if self.take(Side::Add, is_path).is_some() {
                "Changed"
            } else {
                "Cleared"
            };
            self.say(format!("{verb} where {} applies", self.name(&subject)), &[&subject]);
        }
        for subject in self.subjects_with(&[&T.statement]) {
            let text = match self.take_values(&subject, &[&T.statement]) {
                (Some(old), Some(new)) => {
                    format!("Reworded '{}' to '{}'", shorten(old), shorten(new))
                }
                (None, Some(new)) => format!("Set the wording '{}'", shorten(new)),
                (Some(old), None) => format!("Cleared the wording of '{}'", shorten(old)),
                (None, None) => continue,
            };
            self.say(text, &[&subject]);
        }
        for subject in self.subjects_with(&[&T.description]) {
            let owner = self.owner(&subject, &T.pursues);
            self.take_values(&subject, &[&T.description]);
            let text = format!("Changed what {} gives us", self.owner_name(owner.as_ref()));
            let mut about: Vec<&NamedNode> = vec![&subject];
            about.extend(owner.iter());
            self.say(text, &about);
        }
        let standing = [&T.status, &T.confidence];
        for subject in self.subjects_with(&standing) {
            self.take_values(&subject, &standing);
            let text = format!("Changed the status or confidence of {}", self.name(&subject));
            self.say(text, &[&subject]);
        }
        let evidence = [
            &T.evidence_description,
            &T.evidence_required,
            &T.evidence_type,
        ];
        for subject in self.subjects_with(&evidence) {
            let owner = self.owner(&subject, &T.requires_evidence);
            let name = self.name(&subject);
            self.take_values(&subject, &evidence);
            let text =
                format!("Changed the evidence {name} for {}", self.owner_name(owner.as_ref()));
            let mut about: Vec<&NamedNode> = vec![&subject];
            about.extend(owner.iter());
            self.say(text, &about);
        }
    }

    /// One sentence per added or removed link of a kind. The sentence is
    /// built from the names of the subject and the object.
    fn links(
        &mut self,
        predicate: &NamedNode,
        added: impl Fn(&str, &str) -> String,
        removed: impl Fn(&str, &str) -> String,
    ) {
        for (side, wording) in [
            (Side::Add, &added as &dyn Fn(&str, &str) -> String),
            (Side::Remove, &removed),
        ] {
            for index in self.open(side, |s| s.predicate == *predicate) {
                let statement = &self.list(side)[index];
                self.used(side)[index] = true;
                let subject = self.name(&statement.subject);
                match &statement.object {
                    Term::NamedNode(object) => {
                        let text = wording(&subject, &self.name(object));
                        self.say(text, &[&statement.subject, object]);
                    }
                    other => {
                        let value = match other {
                            Term::Literal(literal) => format!("'{}'", shorten(literal.value())),
                            _ => "an unnamed item".into(),
                        };
                        self.say(wording(&subject, &value), &[&statement.subject]);
                    }
                }
            }
        }
    }

    /// Threats marked as cases of a broader one, and the opposite. Sorting
    /// threats marks many at once, so more than one case of the same threat
    /// is one sentence with a count.
    fn case_links(&mut self) {
        for side in [Side::Add, Side::Remove] {
            let mut families: Vec<(NamedNode, Vec<NamedNode>)> = vec![];
            for index in self.open(side, |s| s.predicate == T.case_of && node(s).is_some()) {
                let statement = &self.list(side)[index];
                let Some(broader) = node(statement) else {
                    continue;
                };
                self.used(side)[index] = true;
                let case = statement.subject.clone();
                match families.iter_mut().find(|(known, _)| known == broader) {
                    Some((_, cases)) => cases.push(case),
                    None => families.push((broader.clone(), vec![case])),
                }
            }
            for (broader, cases) in families {
                let whole = self.name(&broader);
                let text = match (side, cases.as_slice()) {
                    (Side::Add, [only]) => {
                        format!("Marked {} as a case of {whole}", self.name(only))
                    }
                    (Side::Add, many) => {
                        format!("Marked {} threats as cases of {whole}", many.len())
                    }
                    (Side::Remove, [only]) => {
                        format!("{} is no longer a case of {whole}", self.name(only))
                    }
                    (Side::Remove, many) => {
                        format!("{} threats are no longer cases of {whole}", many.len())
                    }
                };
                let mut about = vec![&broader];
                about.extend(&cases);
                self.say(text, &about);
            }
        }
    }

    fn link_changes(&mut self) {
        for subject in self.subjects_with(&[&T.specializes]) {
            let is_link = |s: &Statement| s.subject == subject && s.predicate == T.specializes;
            let old = self.open(Side::Remove, is_link);
            let new = self.open(Side::Add, is_link);
            if let ([_], [added]) = (old.as_slice(), new.as_slice())
                && let Some(parent) = node(&self.adds[*added])
            {
                self.take(Side::Remove, is_link);
                self.take(Side::Add, is_link);
                let text = format!(
                    "Changed what {} specializes to {}",
                    self.name(&subject),
                    self.name(parent)
                );
                self.say(text, &[&subject, parent]);
            }
        }
        self.links(
            &T.specializes,
            |s, o| format!("{s} now specializes {o}"),
            |s, o| format!("{s} no longer specializes {o}"),
        );
        self.links(
            &T.rests_on,
            |s, o| format!("Linked {s} to the reason {o}"),
            |s, o| format!("Removed the reason {o} from {s}"),
        );
        self.links(
            &T.accepts,
            |s, o| format!("{s} now accepts the cost {o}"),
            |s, o| format!("{s} no longer accepts the cost {o}"),
        );
        self.links(
            &T.related,
            |s, o| format!("Marked {s} and {o} as related"),
            |s, o| format!("{s} and {o} are no longer marked as related"),
        );
        self.links(
            &T.supersedes,
            |s, o| format!("Replaced {o} with {s}"),
            |s, o| format!("{s} no longer replaces {o}"),
        );
        self.links(
            &T.supported_by,
            |s, o| format!("Recorded that {o} supports {s}"),
            |s, o| format!("Removed {o} as support for {s}"),
        );
        self.links(
            &T.contested_by,
            |s, o| format!("Recorded that {o} contests {s}"),
            |s, o| format!("{o} no longer contests {s}"),
        );
        self.case_links();
        self.links(
            &T.close_match,
            |s, o| format!("Marked {s} and {o} as the same idea"),
            |s, o| format!("{s} and {o} are no longer marked as the same idea"),
        );
    }

    fn leftovers(&mut self) {
        let mut counts: Vec<(NamedNode, usize)> = vec![];
        for side in [Side::Remove, Side::Add] {
            for index in self.open(side, |_| true) {
                let subject = &self.list(side)[index].subject;
                match counts.iter_mut().find(|(counted, _)| counted == subject) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((subject.clone(), 1)),
                }
            }
        }
        for (subject, count) in counts {
            let facts = if count == 1 {
                "1 other fact".to_owned()
            } else {
                format!("{count} other facts")
            };
            self.say(format!("Changed {facts} about {}", self.name(&subject)), &[&subject]);
        }
    }
}

/// Tell a set of adds and removes as sentences. `model` supplies names for
/// resources the change does not name itself.
pub fn describe(adds: &[Statement], removes: &[Statement], model: &DomainModel) -> Vec<Sentence> {
    let mut change = Change {
        adds,
        removes,
        used_adds: vec![false; adds.len()],
        used_removes: vec![false; removes.len()],
        model,
        out: vec![],
    };
    change.codebase_changes();
    change.merges();
    change.undone_merges();
    change.kind_changes();
    change.creations();
    change.deletions();
    change.text_changes();
    change.link_changes();
    change.leftovers();
    change.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_are_cut_to_one_short_line() {
        assert_eq!(shorten("a  b\nc"), "a b c");
        let long = "word ".repeat(40);
        let short = shorten(&long);
        assert!(short.ends_with("...") && short.chars().count() <= NAME_CHARS, "{short}");
    }
}
