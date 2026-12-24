//! What a record says, as statements: one step for each part of the record.
//!
//! No step stops at a fault, so that everything that is wrong with the names in
//! a record is found.
use super::{
    CLAIM, CatalogueFile, Emitter, Projected, RELATIONS, Reason, Record, SPECIALIZES, TARGET,
    THREAT_CASE_OF, evidence_requirement, intent_iri, own_claim, shared_claim, shared_claims, slot,
};
use crate::{
    catalogue::Fault,
    domain::ClaimKind,
    error::Error,
    vocab::{self, Kind},
};
use oxigraph::model::NamedNode;

/// Project a record that was read. It goes on after a fault, to find them all.
pub(crate) fn project(key: &str, path: &str, record: &Record) -> Projected {
    // A record whose key is refused is read on under a name that is safe, to
    // find what else is wrong with it.
    let (key, refused) = match intent_iri(key) {
        Ok(_) => (key, vec![]),
        Err(error) => ("refused", vec![refusal(None, &error, "Rename the file or its folder.")]),
    };
    let graph = vocab::import_graph(key);
    let mut projecting = Projecting {
        key,
        // The key is safe here, so this name and those of the parts are the
        // ones `vocab::mint` gives.
        intent: vocab::instance(Kind::Intent, &[key]),
        out: Emitter::new(graph.clone()),
        refused,
        skipped: vec![],
    };
    projecting.own_fields(record);
    projecting.category_and_tags(record);
    projecting.scope(record);
    projecting.capability(record);
    projecting.reasons(record);
    projecting.broader_threats(record);
    projecting.relations(record);
    projecting.evidence(record);
    projecting.sources(record);
    projecting.examples(record);

    let Projecting {
        mut out,
        refused,
        skipped,
        ..
    } = projecting;
    out.provenance(&graph, path.to_owned());
    Projected {
        quads: out.quads,
        refused,
        skipped,
    }
}

/// Why a name in a record keeps the whole record from being used.
fn refusal(field: Option<String>, error: &Error, fix: &str) -> Fault {
    Fault {
        field,
        what: format!("{error}."),
        fix: fix.into(),
    }
}

/// A record that is being projected.
struct Projecting<'a> {
    /// The key that the names of its parts are made from.
    key: &'a str,
    intent: NamedNode,
    out: Emitter,
    refused: Vec<Fault>,
    skipped: Vec<Fault>,
}

impl Projecting<'_> {
    /// The name of a part of the record that is known by its place in a list.
    fn numbered(&self, kind: Kind, index: usize) -> NamedNode {
        vocab::instance(kind, &[self.key, &(index + 1).to_string()])
    }

    /// What the intent says of itself in one value each.
    fn own_fields(&mut self, record: &Record) {
        let Self { intent, out, .. } = self;
        out.add(intent, vocab::rdf("type"), vocab::i("Intent"));
        out.text(intent, vocab::dcterms("title"), record.title.as_ref());
        out.text(intent, vocab::dcterms("identifier"), record.id.as_ref());
        out.text(intent, vocab::i("strategy"), record.strategy.as_ref());
        out.text(intent, vocab::i("status"), record.status.as_ref());
        if let Some(confidence) = &record.confidence {
            out.add(intent, vocab::i("confidence"), confidence.literal());
        }
    }

    fn category_and_tags(&mut self, record: &Record) {
        let Self {
            intent,
            out,
            refused,
            ..
        } = self;
        if let Some(category) = &record.category {
            match out.concept("category", category) {
                Ok(concept) => out.add(intent, vocab::i("category"), concept),
                Err(error) => {
                    refused.push(refusal(Some("category".into()), &error, "Rename the category."));
                }
            }
        }
        for (index, tag) in record.tags.iter().enumerate() {
            match out.concept("tag", tag) {
                Ok(concept) => out.add(intent, vocab::i("tag"), concept),
                Err(error) => {
                    let field = format!("tags[{}]", index + 1);
                    refused.push(refusal(Some(field), &error, "Rename the tag."));
                }
            }
        }
    }

    fn scope(&mut self, record: &Record) {
        let Self { intent, out, .. } = self;
        if let Some(scope) = &record.scope {
            out.text(intent, vocab::i("scopeProject"), scope.project.as_ref());
            for path in &scope.paths {
                out.text(intent, vocab::i("scopePath"), Some(path));
            }
        }
    }

    fn capability(&mut self, record: &Record) {
        let Self { intent, out, .. } = self;
        if let Some(capability) = &record.capability {
            let node = vocab::instance(Kind::Capability, &[self.key]);
            out.add(&node, vocab::rdf("type"), vocab::i("Capability"));
            out.text(&node, vocab::dcterms("description"), Some(capability));
            out.add(intent, vocab::i("pursues"), node);
        }
    }

    /// The threat, the expectation and the tradeoff, each in the record's own
    /// words or in a claim file.
    fn reasons(&mut self, record: &Record) {
        let Self {
            intent,
            out,
            skipped,
            ..
        } = self;
        for kind in ClaimKind::ALL {
            let link = match kind {
                ClaimKind::Threat | ClaimKind::Expectation => vocab::i("restsOn"),
                ClaimKind::Cost => vocab::i("accepts"),
            };
            match record.reason(kind) {
                Some(Reason::Own(text)) => {
                    let claim = own_claim(self.key, kind);
                    out.add(&claim, vocab::rdf("type"), kind.class());
                    out.text(&claim, vocab::k("statement"), Some(text));
                    out.add(intent, link, claim);
                }
                Some(Reason::Shared(claim)) => {
                    match shared_claim(format!("{}.{CLAIM}", slot(kind)), claim) {
                        Ok(claim) => out.add(intent, link, claim),
                        Err(fault) => skipped.push(fault),
                    }
                }
                None => {}
            }
        }
    }

    /// The claim files that the record's own threat is a case of.
    fn broader_threats(&mut self, record: &Record) {
        if record.threat_case_of.is_empty() {
            return;
        }
        let (what, fix) = match &record.threat {
            Some(Reason::Own(_)) => {
                let (broader, faults) = shared_claims(THREAT_CASE_OF, &record.threat_case_of);
                self.skipped.extend(faults);
                for threat in broader {
                    let own = own_claim(self.key, ClaimKind::Threat);
                    self.out.add(&own, vocab::k("caseOf"), threat);
                }
                return;
            }
            Some(Reason::Shared(claim)) => (
                "It is for a threat in the record's own words, and this record uses a claim that has a file of its own.",
                format!(
                    "Take it out, and say it with case_of in {}.",
                    CatalogueFile::Claim(claim.clone()).path()
                ),
            ),
            None => (
                "There is no threat for it to be about.",
                "Add threat = \"TEXT\", or take it out.".into(),
            ),
        };
        self.skipped.push(Fault::in_field(THREAT_CASE_OF, what, fix));
    }

    fn relations(&mut self, record: &Record) {
        for (index, relation) in record.relations.iter().enumerate() {
            let field = |name: &str| Some(format!("relations[{}].{name}", index + 1));
            let predicate = match relation.kind.as_str() {
                SPECIALIZES => vocab::i("specializes"),
                "supersedes" => vocab::i("supersedes"),
                "serves" => vocab::i("serves"),
                "related-to" => vocab::skos("related"),
                other => {
                    self.skipped.push(Fault {
                        field: field("type"),
                        what: format!("'{other}' is not a type of relation."),
                        fix: format!("Use one of these: {}.", RELATIONS.join(", ")),
                    });
                    continue;
                }
            };
            match intent_iri(&relation.target) {
                Ok(target) => self.out.add(&self.intent, predicate, target),
                Err(_) => self.skipped.push(Fault {
                    field: field("target"),
                    what: format!("'{}' is not the key of a record.", relation.target),
                    fix: TARGET.into(),
                }),
            }
        }
    }

    fn evidence(&mut self, record: &Record) {
        for (index, evidence) in record.evidence.iter().enumerate() {
            let node = self.numbered(Kind::Evidence, index);
            evidence_requirement(&mut self.out, &node, evidence);
            self.out.add(&self.intent, vocab::i("requiresEvidence"), node);
        }
    }

    fn sources(&mut self, record: &Record) {
        for (index, source) in record.sources.iter().enumerate() {
            let node = self.numbered(Kind::Source, index);
            let out = &mut self.out;
            out.add(&node, vocab::rdf("type"), vocab::i("Source"));
            out.text(&node, vocab::i("sourceType"), source.kind.as_ref());
            out.text(&node, vocab::i("sourceRef"), source.reference.as_ref());
            out.text(&node, vocab::i("sourceSummary"), source.summary.as_ref());
            if let Some(confidence) = &source.confidence {
                out.add(&node, vocab::i("sourceConfidence"), confidence.literal());
            }
            out.add(&self.intent, vocab::prov("wasDerivedFrom"), node);
        }
    }

    fn examples(&mut self, record: &Record) {
        let Self {
            intent,
            out,
            refused,
            ..
        } = self;
        for (language, example) in &record.examples {
            // A language is free text, so unlike the numbered parts it can be
            // refused.
            let node = match vocab::mint(Kind::Example, &[self.key, language]) {
                Ok(node) => node,
                Err(error) => {
                    let field = format!("examples.{language}");
                    refused.push(refusal(Some(field), &error, "Rename the table."));
                    continue;
                }
            };
            out.add(&node, vocab::rdf("type"), vocab::i("Example"));
            out.text(&node, vocab::i("exampleLanguage"), Some(language));
            out.text(&node, vocab::i("exampleGood"), example.good.as_ref());
            out.text(&node, vocab::i("exampleBad"), example.bad.as_ref());
            out.add(intent, vocab::i("hasExample"), node);
        }
    }
}
