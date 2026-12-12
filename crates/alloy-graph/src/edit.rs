//! The pending change set: edits staged but not yet committed.
use crate::{journal::ChangeSet, statement::Statement};

/// Staged adds and removes. Committing a draft writes one change set.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    adds: Vec<Statement>,
    removes: Vec<Statement>,
    /// An optional note stored with the change set.
    pub note: String,
}

impl Draft {
    /// The draft that undoes a committed change set: it removes what the change
    /// set added and adds back what it removed.
    pub fn inverse_of(change_set: &ChangeSet) -> Self {
        Self {
            adds: change_set.removes.clone(),
            removes: change_set.adds.clone(),
            note: "Undo an earlier edit".into(),
        }
    }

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

    /// Stage a changed value: remove the old statement and add the new one.
    pub fn stage_change(&mut self, old: Statement, new: Statement) {
        if old != new {
            self.stage_remove(old);
            self.stage_add(new);
        }
    }

    /// True when the statement is staged for removal.
    pub fn removes_statement(&self, statement: &Statement) -> bool {
        self.removes.contains(statement)
    }

    /// Drop everything staged, and the note.
    pub fn clear(&mut self) {
        *self = Self::default();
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
        assert!(draft.removes_statement(&statement("\"a\"")));
        draft.stage_add(statement("\"a\""));
        assert!(draft.is_empty());
    }

    #[test]
    fn a_change_is_a_remove_and_an_add_and_changing_back_undoes_it() {
        let mut draft = Draft::default();
        draft.stage_change(statement("\"old\""), statement("\"new\""));
        assert_eq!(draft.removes(), [statement("\"old\"")]);
        assert_eq!(draft.adds(), [statement("\"new\"")]);
        draft.stage_change(statement("\"new\""), statement("\"old\""));
        assert!(draft.is_empty());
    }

    #[test]
    fn a_change_to_the_same_value_stages_nothing() {
        let mut draft = Draft::default();
        draft.stage_change(statement("\"same\""), statement("\"same\""));
        assert!(draft.is_empty());
    }

    #[test]
    fn clearing_drops_the_note_too() {
        let mut draft = Draft::default();
        draft.stage_add(statement("\"a\""));
        draft.note = "why".into();
        draft.clear();
        assert_eq!(draft, Draft::default());
    }
}
