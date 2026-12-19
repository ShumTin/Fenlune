use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::vec::Drain;

use super::{Entry, EntryKind, Sidebar};

impl Entry {
    fn root(&self) -> &Path {
        self.path.ancestors().nth(self.depth).unwrap_or(&self.path)
    }

    pub(super) fn branch(&self, expanded: &BTreeSet<PathBuf>) -> io::Result<Vec<Self>> {
        let mut pending = self.children()?;
        if expanded.len() == usize::from(expanded.contains(&self.path)) {
            return Ok(pending);
        }
        // 只跟进上次展开、且仍是直接子目录的条目，不遍历折叠分支。
        pending.reverse();
        let mut visible = Vec::with_capacity(pending.len());
        while let Some(mut child) = pending.pop() {
            if child.kind == EntryKind::Collapsed
                && expanded.contains(&child.path)
                && let Ok(children) = child.children()
            {
                child.kind = EntryKind::Expanded;
                pending.extend(children.into_iter().rev());
            }
            visible.push(child);
        }
        Ok(visible)
    }
}

impl Sidebar {
    pub(super) fn expand(&mut self, index: usize) -> io::Result<()> {
        let entry = &self.entries[index];
        let root = entry.root();
        let folder = self
            .session
            .roots
            .iter_mut()
            .find(|item| item.path == root)
            .ok_or(io::ErrorKind::NotFound)?;
        let children = entry.branch(&folder.expanded)?;
        folder.expanded.insert(entry.path.clone());
        self.hide_children(index);
        self.entries[index].kind = EntryKind::Expanded;
        self.entries.splice(index + 1..index + 1, children);
        Ok(())
    }

    pub(super) fn collapse(&mut self, index: usize) -> Drain<'_, Entry> {
        let entry = &self.entries[index];
        let root = entry.root();
        if let Some(folder) = self.session.roots.iter_mut().find(|item| item.path == root) {
            // 收起父级只改变父级自己，隐藏的子目录仍保留各自的状态。
            folder.expanded.remove(&entry.path);
        }
        self.entries[index].kind = EntryKind::Collapsed;
        self.hide_children(index)
    }

    pub(super) fn close_folder(&mut self, index: usize) {
        let root = &self.entries[index];
        if root.depth != 0 {
            return;
        }
        self.session.roots.retain(|item| item.path != root.path);
        self.hide_children(index);
        self.entries.remove(index);
        self.save_folder_state();
    }

    fn hide_children(&mut self, index: usize) -> Drain<'_, Entry> {
        let depth = self.entries[index].depth;
        let start = index + 1;
        let count = self.entries[start..]
            .iter()
            .take_while(|e| e.depth > depth)
            .count();
        self.entries.drain(start..start + count)
    }
}
