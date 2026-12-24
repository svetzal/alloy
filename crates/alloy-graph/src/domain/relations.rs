//! The links between intents: which one specializes another, which are related
//! and which replaces another.
use super::{
    T,
    commands::{Stager, refuse},
};
use crate::error::Error;
use oxigraph::model::NamedNode;

impl Stager<'_> {
    pub(super) fn set_specializes(
        &mut self,
        intent: &NamedNode,
        parent: Option<&NamedNode>,
    ) -> Result<(), Error> {
        let title = self.intent(intent)?;
        if let Some(parent) = parent {
            let parent_title = self.intent(parent)?;
            if parent == intent {
                return refuse("An intent cannot specialize itself.");
            }
            if self.linked(intent, &T.specializes, parent)
                && self.model.nodes(intent, &T.specializes).count() == 1
            {
                return refuse(format!("'{title}' already specializes '{parent_title}'."));
            }
            // Walk up from the parent. Meeting the intent would close a loop.
            let mut seen = vec![parent.clone()];
            let mut next = 0;
            while next < seen.len() {
                let above: Vec<NamedNode> =
                    self.model.nodes(&seen[next], &T.specializes).cloned().collect();
                for node in above {
                    if node == *intent {
                        return refuse(format!(
                            "'{parent_title}' already specializes '{title}', so this would go in a circle."
                        ));
                    }
                    if !seen.contains(&node) {
                        seen.push(node);
                    }
                }
                next += 1;
            }
        }
        self.set(intent, &T.specializes, parent.map(|parent| parent.clone().into()));
        Ok(())
    }

    pub(super) fn mark_related(
        &mut self,
        intent: &NamedNode,
        other: &NamedNode,
    ) -> Result<(), Error> {
        self.intent(intent)?;
        self.intent(other)?;
        if intent == other {
            return refuse("An intent cannot be related to itself.");
        }
        if self.linked(intent, &T.related, other) || self.linked(other, &T.related, intent) {
            return refuse("Those two are already marked as related.");
        }
        self.add(intent, &T.related, other.clone());
        Ok(())
    }

    /// Take the link out, whichever of the two it was stated on.
    pub(super) fn unmark_related(
        &mut self,
        intent: &NamedNode,
        other: &NamedNode,
    ) -> Result<(), Error> {
        self.intent(intent)?;
        self.intent(other)?;
        let ends = [(intent, other), (other, intent)];
        let said: Vec<_> =
            ends.into_iter().filter(|(a, b)| self.linked(a, &T.related, b)).collect();
        if said.is_empty() {
            return refuse("Those two are not marked as related.");
        }
        for (one, related) in said {
            self.remove(one, &T.related, related.clone());
        }
        Ok(())
    }

    pub(super) fn replace_intent(&mut self, old: &NamedNode, new: &NamedNode) -> Result<(), Error> {
        let old_title = self.intent(old)?;
        let new_title = self.intent(new)?;
        if old == new {
            return refuse("An intent cannot replace itself.");
        }
        if self.linked(new, &T.supersedes, old) {
            return refuse(format!("'{new_title}' already replaces '{old_title}'."));
        }
        if self.linked(old, &T.supersedes, new) {
            return refuse(format!(
                "'{old_title}' already replaces '{new_title}', so this would go in a circle."
            ));
        }
        self.add(new, &T.supersedes, old.clone());
        Ok(())
    }

    pub(super) fn undo_replacement(
        &mut self,
        old: &NamedNode,
        new: &NamedNode,
    ) -> Result<(), Error> {
        let old_title = self.intent(old)?;
        let new_title = self.intent(new)?;
        if !self.linked(new, &T.supersedes, old) {
            return refuse(format!("'{new_title}' does not replace '{old_title}'."));
        }
        self.remove(new, &T.supersedes, old.clone());
        Ok(())
    }
}
