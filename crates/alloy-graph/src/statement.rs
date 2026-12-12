//! One RDF statement, written in the journal as three N-Triples terms.
use crate::error::Error;
use oxigraph::model::{NamedNode, Term};
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// A triple with an IRI subject. The object is an IRI or a literal: blank
/// nodes are not used anywhere in this graph.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawStatement", into = "RawStatement")]
pub struct Statement {
    /// The resource the statement is about.
    pub subject: NamedNode,
    /// The property.
    pub predicate: NamedNode,
    /// The value: an IRI or a literal.
    pub object: Term,
}

impl Statement {
    /// Build a statement. Fails when the object is not an IRI or a literal.
    pub fn new(
        subject: NamedNode,
        predicate: NamedNode,
        object: impl Into<Term>,
    ) -> Result<Self, Error> {
        let object = object.into();
        if !(object.is_named_node() || object.is_literal()) {
            return Err(Error::InvalidTerm(format!(
                "the object {object} must be an IRI or a literal"
            )));
        }
        Ok(Self {
            subject,
            predicate,
            object,
        })
    }

    /// Parse the three N-Triples terms of a statement.
    pub fn parse(subject: &str, predicate: &str, object: &str) -> Result<Self, Error> {
        let node = |text: &str| {
            NamedNode::from_str(text)
                .map_err(|e| Error::InvalidTerm(format!("'{text}' is not an IRI term: {e}")))
        };
        let object = Term::from_str(object)
            .map_err(|e| Error::InvalidTerm(format!("'{object}' is not an RDF term: {e}")))?;
        Self::new(node(subject)?, node(predicate)?, object)
    }
}

impl std::fmt::Display for Statement {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} {} .", self.subject, self.predicate, self.object)
    }
}

#[derive(Serialize, Deserialize)]
struct RawStatement {
    s: String,
    p: String,
    o: String,
}

impl TryFrom<RawStatement> for Statement {
    type Error = Error;

    fn try_from(raw: RawStatement) -> Result<Self, Error> {
        Self::parse(&raw.s, &raw.p, &raw.o)
    }
}

impl From<Statement> for RawStatement {
    fn from(statement: Statement) -> Self {
        Self {
            s: statement.subject.to_string(),
            p: statement.predicate.to_string(),
            o: statement.object.to_string(),
        }
    }
}
