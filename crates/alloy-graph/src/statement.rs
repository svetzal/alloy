//! One RDF statement.
use crate::error::Error;
use oxigraph::model::{NamedNode, Term};
use std::str::FromStr;

/// A triple with an IRI subject. The object is an IRI or a literal: blank
/// nodes are not used anywhere in this graph.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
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
    ///
    /// ```
    /// use alloy_graph::{Statement, model::Literal, vocab::{self, Kind}};
    ///
    /// let intent = vocab::instance(Kind::Intent, &["team/say-why"]);
    ///
    /// // The object can be a node or a literal, with no conversion.
    /// let class = Statement::new(intent.clone(), vocab::rdf("type"), vocab::i("Intent"))?;
    /// let title = Statement::new(intent, vocab::dcterms("title"), Literal::from("Say why"))?;
    ///
    /// assert!(class.object.is_named_node());
    /// assert_eq!(
    ///     title.to_string(),
    ///     "<https://vetzal.com/id/intent/team.say-why> <http://purl.org/dc/terms/title> \"Say why\" ."
    /// );
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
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
    ///
    /// ```
    /// use alloy_graph::Statement;
    ///
    /// let (subject, predicate) = ("<https://example.com/a>", "<https://example.com/says>");
    /// let statement = Statement::parse(subject, predicate, "\"Say why\"@en")?;
    /// assert_eq!(statement.predicate.as_str(), "https://example.com/says");
    ///
    /// // An IRI needs its angle brackets, and a blank node is refused.
    /// assert!(Statement::parse("https://example.com/a", predicate, "\"Say why\"").is_err());
    /// assert!(Statement::parse(subject, predicate, "_:someone").is_err());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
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
