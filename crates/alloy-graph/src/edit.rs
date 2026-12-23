//! The edits that are made and not saved yet.
use crate::statement::Statement;

/// Staged adds and removes. [`crate::GraphStore::commit`] writes them to files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    adds: Vec<Statement>,
    removes: Vec<Statement>,
}

impl Draft {
    /// Statements staged to be added.
    ///
    /// ```
    /// use alloy_graph::{Draft, Statement};
    ///
    /// let first = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"first\"",
    /// )?;
    /// let second = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"second\"",
    /// )?;
    ///
    /// let mut draft = Draft::default();
    /// draft.stage_add(first.clone());
    /// draft.stage_add(second.clone());
    /// draft.stage_add(first.clone());
    ///
    /// // They are in the order they were staged in, and each is there once.
    /// assert_eq!(draft.adds(), [first, second]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn adds(&self) -> &[Statement] {
        &self.adds
    }

    /// Statements staged to be removed.
    ///
    /// ```
    /// use alloy_graph::{Draft, Statement};
    ///
    /// let old = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"old words\"",
    /// )?;
    /// let new = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"new words\"",
    /// )?;
    ///
    /// // A change of a value is a remove and an add.
    /// let mut draft = Draft::default();
    /// draft.stage_remove(old.clone());
    /// draft.stage_add(new);
    ///
    /// assert_eq!(draft.removes(), [old]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn removes(&self) -> &[Statement] {
        &self.removes
    }

    /// True when nothing is staged.
    ///
    /// ```
    /// use alloy_graph::{Draft, Statement};
    ///
    /// let statement = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"words\"",
    /// )?;
    ///
    /// let mut draft = Draft::default();
    /// assert!(draft.is_empty());
    ///
    /// // A remove on its own is something to save too.
    /// draft.stage_remove(statement);
    /// assert!(!draft.is_empty());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn is_empty(&self) -> bool {
        self.adds.is_empty() && self.removes.is_empty()
    }

    /// Stage an add. Adding a statement that is staged for removal cancels the
    /// removal instead.
    ///
    /// ```
    /// use alloy_graph::{Draft, Statement};
    ///
    /// let statement = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"words\"",
    /// )?;
    ///
    /// let mut draft = Draft::default();
    /// draft.stage_remove(statement.clone());
    /// draft.stage_add(statement);
    ///
    /// // The statement stays as it was, so there is nothing to save.
    /// assert!(draft.is_empty());
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn stage_add(&mut self, statement: Statement) {
        if let Some(index) = self.removes.iter().position(|staged| *staged == statement) {
            self.removes.remove(index);
        } else if !self.adds.contains(&statement) {
            self.adds.push(statement);
        }
    }

    /// Stage a remove. Removing a statement that is staged to be added cancels
    /// the add instead.
    ///
    /// ```
    /// use alloy_graph::{Draft, Statement};
    ///
    /// let typed = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"typed by mistake\"",
    /// )?;
    /// let saved = Statement::parse(
    ///     "<https://example.com/a>",
    ///     "<https://example.com/says>",
    ///     "\"saved before\"",
    /// )?;
    ///
    /// let mut draft = Draft::default();
    /// draft.stage_add(typed.clone());
    ///
    /// draft.stage_remove(typed);
    /// draft.stage_remove(saved.clone());
    ///
    /// // The first was only staged. The second was not, so it has to be removed.
    /// assert!(draft.adds().is_empty());
    /// assert_eq!(draft.removes(), [saved]);
    /// # Ok::<(), alloy_graph::Error>(())
    /// ```
    pub fn stage_remove(&mut self, statement: Statement) {
        if let Some(index) = self.adds.iter().position(|staged| *staged == statement) {
            self.adds.remove(index);
        } else if !self.removes.contains(&statement) {
            self.removes.push(statement);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statement(object: &str) -> Statement {
        Statement::parse("<http://example.com/s>", "<http://example.com/p>", object).unwrap()
    }

    #[test]
    fn staging_the_same_edit_twice_keeps_one() {
        let mut draft = Draft::default();
        draft.stage_add(statement("\"a\""));
        draft.stage_add(statement("\"a\""));
        draft.stage_remove(statement("\"b\""));
        draft.stage_remove(statement("\"b\""));
        assert_eq!(draft.adds().len(), 1);
        assert_eq!(draft.removes().len(), 1);
    }

    #[test]
    fn removing_a_staged_add_cancels_it() {
        let mut draft = Draft::default();
        draft.stage_add(statement("\"a\""));
        draft.stage_remove(statement("\"a\""));
        assert!(draft.is_empty());
    }

    #[test]
    fn adding_back_a_staged_remove_cancels_it() {
        let mut draft = Draft::default();
        draft.stage_remove(statement("\"a\""));
        draft.stage_add(statement("\"a\""));
        assert!(draft.is_empty());
    }
}
