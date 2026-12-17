use std::io;

use super::{EntryKind, Sidebar};

impl Sidebar {
    pub(super) fn expand(&mut self, index: usize) -> io::Result<()> {
        let children = self.entries[index].children()?;
        self.collapse(index);
        self.entries[index].kind = EntryKind::Expanded;
        self.entries.splice(index + 1..index + 1, children);
        Ok(())
    }

    pub(super) fn collapse(&mut self, index: usize) {
        let depth = self.entries[index].depth;
        let start = index + 1;
        let count = self.entries[start..]
            .iter()
            .take_while(|e| e.depth > depth)
            .count();
        self.entries.drain(start..start + count);
        self.entries[index].kind = EntryKind::Collapsed;
    }
}
