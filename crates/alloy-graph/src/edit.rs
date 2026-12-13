//! The pending change set: edits staged but not yet committed.
use crate::statement::Statement;

/// Staged adds and removes. Committing a draft writes one change set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    adds: Vec<Statement>,
    removes: Vec<Statement>,
}

impl Draft {
    /// Statements staged to be added.
    pub fn adds(&self) -> &[Statement] {
        &self.adds
    }

    /// Statements staged to be removed.
    pub fn removes(&self) -> &[Statement] {
        &self.removes
    }

    /// True when nothing is staged.
    pub fn is_empty(&self) -> bool {
        self.adds.is_empty() && self.removes.is_empty()
    }

    /// Stage an add. Adding a statement that is staged for removal cancels the
    /// removal instead.
    pub fn stage_add(&mut self, statement: Statement) {
        if let Some(index) = self.removes.iter().position(|staged| *staged == statement) {
            self.removes.remove(index);
        } else if !self.adds.contains(&statement) {
            self.adds.push(statement);
        }
    }

    /// Stage a remove. Removing a statement that is staged to be added cancels
    /// the add instead.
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
