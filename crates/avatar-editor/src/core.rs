//! Bounded, coalescing edit history; independent of desktop and scene ownership.
use std::collections::VecDeque;

struct Edit<T> {
    before: T,
    after: T,
    group: Option<u64>,
}

pub struct EditHistory<T> {
    undo: VecDeque<Edit<T>>,
    redo: Vec<Edit<T>>,
}

impl<T> Default for EditHistory<T> {
    fn default() -> Self {
        Self {
            undo: Default::default(),
            redo: Vec::new(),
        }
    }
}

impl<T: Clone + PartialEq> EditHistory<T> {
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    pub fn record(&mut self, before: T, after: T, group: Option<u64>) {
        if before == after {
            return;
        }
        self.redo.clear();
        if let Some(last) = self.undo.back_mut() {
            if group.is_some() && last.group == group && last.after == before {
                last.after = after;
                if last.before == last.after {
                    self.undo.pop_back();
                }
                return;
            }
        }
        self.undo.push_back(Edit {
            before,
            after,
            group,
        });
        if self.undo.len() > 128 {
            self.undo.pop_front();
        }
    }
    pub fn undo(&mut self, current: &T) -> Option<T> {
        if &self.undo.back()?.after != current {
            self.clear();
            return None;
        }
        let edit = self.undo.pop_back()?;
        let value = edit.before.clone();
        self.redo.push(edit);
        Some(value)
    }
    pub fn redo(&mut self, current: &T) -> Option<T> {
        if &self.redo.last()?.before != current {
            self.clear();
            return None;
        }
        let edit = self.redo.pop()?;
        let value = edit.after.clone();
        self.undo.push_back(edit);
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesces_drag_and_discards_redo_after_new_edit() {
        let mut h = EditHistory::default();
        h.record(0, 1, Some(5));
        h.record(1, 2, Some(5));
        assert_eq!(h.undo(&2), Some(0));
        assert_eq!(h.redo(&0), Some(2));
        assert_eq!(h.undo(&2), Some(0));
        h.record(0, 3, None);
        assert_eq!(h.redo(&3), None);
    }
}
