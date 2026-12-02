//! A rewind journal shared by the checker's rollback scopes.
//!
//! A scope logs one inverse entry per mutation; rolling back to a mark
//! replays that scope's entries newest first, so the state at the mark
//! returns without cloning the tables. Marks nest: a scope's mark is only
//! ever restored before any enclosing mark, the lexical snapshot/restore
//! pairing. Each consumer keeps its own entry type and restore action —
//! the log carries what a mutation displaced, never how a table stores it.

/// One scope region's inverse entries, newest last.
pub(crate) struct Journal<E> {
    entries: Vec<E>,
}

impl<E> Default for Journal<E> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<E> Journal<E> {
    /// Logs one mutation's inverse entry.
    pub(crate) fn push(&mut self, entry: E) {
        self.entries.push(entry);
    }

    /// The rollback point: the log's current length.
    pub(crate) fn mark(&self) -> usize {
        self.entries.len()
    }

    /// Replays every entry since `mark`, newest first, handing each to
    /// `restore`.
    pub(crate) fn rollback_to(&mut self, mark: usize, mut restore: impl FnMut(E)) {
        for entry in self.entries.drain(mark..).rev() {
            restore(entry);
        }
    }

    /// The entries logged since `mark`, oldest first: a region's delta
    /// window, read before its rollback.
    pub(crate) fn since(&self, mark: usize) -> &[E] {
        &self.entries[mark..]
    }

    /// Drops the log without replaying it: a walk region that leaves its
    /// scope with the state standing.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rollback_replays_newest_first_to_its_mark() {
        let mut journal: Journal<(u32, &'static str)> = Journal::default();
        journal.push((1, "outer"));
        let mark = journal.mark();
        journal.push((2, "inner"));
        journal.push((3, "inner"));
        let mut replayed = Vec::new();
        journal.rollback_to(mark, |entry| replayed.push(entry));
        assert_eq!(replayed, [(3, "inner"), (2, "inner")]);
        // The enclosing scope's entries stay logged for its own rollback.
        assert_eq!(journal.since(mark), []);
        assert_eq!(journal.mark(), mark);
        journal.rollback_to(0, |entry| replayed.push(entry));
        assert_eq!(replayed[2], (1, "outer"));
        assert!(journal.is_empty());
    }

    #[test]
    fn since_windows_a_region_oldest_first() {
        let mut journal: Journal<u32> = Journal::default();
        journal.push(1);
        let mark = journal.mark();
        journal.push(2);
        journal.push(3);
        assert_eq!(journal.since(mark), [2, 3]);
        journal.clear();
        assert!(journal.is_empty());
        assert_eq!(journal.mark(), 0);
    }
}
