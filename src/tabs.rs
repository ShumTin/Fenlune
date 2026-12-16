use std::path::{Path, absolute};

use crate::chrome::TabInfo;
use crate::document::Document;
use crate::editor::Editor;
use crate::file::{self, FileError};

pub(crate) struct Tab {
    pub id: u64,
    pub document: Document,
    pub editor: Editor,
    pub revision: u64,
    draft: String,
    pub characters: usize,
    lines: Vec<usize>,
}

impl Tab {
    fn new(id: u64, document: Document, draft: String) -> Self {
        let mut tab = Self {
            id,
            document,
            editor: Editor::default(),
            revision: 0,
            draft,
            characters: 0,
            lines: Vec::new(),
        };
        tab.index_text();
        tab
    }

    pub fn name(&self) -> &str {
        self.document
            .path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or(&self.draft)
    }

    pub fn info(&self) -> TabInfo<'_> {
        TabInfo {
            id: self.id,
            name: self.name(),
            path: self.document.path.as_deref(),
            dirty: self.document.dirty(),
        }
    }

    pub fn edited(&mut self) {
        self.revision += 1;
        self.index_text();
    }

    // 只在正文变化时重建行索引，移动光标时仅需统计当前行。
    fn index_text(&mut self) {
        self.characters = 0;
        self.lines.clear();
        self.lines.push(0);
        for (offset, ch) in self.document.source.char_indices() {
            if ch == '\n' {
                self.lines.push(offset + 1);
            } else if !ch.is_whitespace() {
                self.characters += 1;
            }
        }
    }

    pub fn position(&self, caret: usize) -> (usize, usize) {
        let text = &self.document.source;
        let end = text.floor_char_boundary(caret.min(text.len()));
        let row = self.lines.partition_point(|&start| start <= end);
        (row, 1 + text[self.lines[row - 1]..end].chars().count())
    }
}

pub(crate) struct Tabs {
    pub pages: Vec<Tab>,
    active: u64,
    serial: u64,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            pages: vec![Tab::new(1, Document::default(), "未命名".into())],
            active: 1,
            serial: 1,
        }
    }
}

impl Tabs {
    pub fn current(&self) -> &Tab {
        &self.pages[self.index(self.active)]
    }

    pub fn current_mut(&mut self) -> &mut Tab {
        let index = self.index(self.active);
        &mut self.pages[index]
    }

    fn index(&self, id: u64) -> usize {
        self.pages
            .iter()
            .position(|tab| tab.id == id)
            .expect("标签必须仍处于打开状态")
    }

    pub fn get(&self, id: u64) -> Option<&Tab> {
        self.pages.iter().find(|tab| tab.id == id)
    }

    pub fn activate(&mut self, id: u64) {
        if let Some(tab) = self.pages.iter_mut().find(|tab| tab.id == id) {
            self.active = id;
            tab.editor.activate();
        }
    }

    pub fn cycle(&mut self, step: isize) {
        let index = (self.index(self.active) as isize + step).rem_euclid(self.pages.len() as isize);
        self.activate(self.pages[index as usize].id);
    }

    pub fn reorder(&mut self, from: u64, to: u64) {
        if let (Some(start), Some(end)) = (
            self.pages.iter().position(|tab| tab.id == from),
            self.pages.iter().position(|tab| tab.id == to),
        ) {
            let tab = self.pages.remove(start);
            self.pages.insert(end, tab);
            self.current_mut().editor.activate();
        }
    }

    pub fn remove(&mut self, id: u64) {
        let index = self.index(id);
        self.pages.remove(index);
        if self.pages.is_empty() {
            self.new_draft();
        } else if self.active == id {
            self.activate(self.pages[index.min(self.pages.len() - 1)].id);
        } else {
            self.current_mut().editor.activate();
        }
    }

    pub fn close_all(&mut self) {
        self.pages.clear();
        self.new_draft();
    }

    pub fn new_draft(&mut self) {
        let mut name = String::from("未命名");
        let mut number = 1;
        while self.pages.iter().any(|tab| tab.name() == name) {
            number += 1;
            name = format!("未命名 {number}");
        }
        self.append(Document::default(), name);
    }

    fn append(&mut self, document: Document, draft: String) {
        self.serial += 1;
        self.pages.push(Tab::new(self.serial, document, draft));
        self.activate(self.serial);
    }

    pub(crate) fn owner(&self, path: &Path) -> Option<u64> {
        if let Some(tab) = self
            .pages
            .iter()
            .find(|tab| tab.document.path.as_deref() == Some(path))
        {
            return Some(tab.id);
        }
        // 首次打开文件时没有磁盘基线，直接交给文档读取，避免重复解析路径。
        if self.pages.iter().all(|tab| tab.document.target().is_none()) {
            return None;
        }
        let target = file::resolve(path).ok()?;
        self.pages
            .iter()
            .find(|tab| tab.document.target() == Some(target.as_path()))
            .map(|tab| tab.id)
    }

    // 仅对首次读入的文件返回新标签，重新激活无需重复提示文件格式。
    pub fn open(&mut self, path: &Path) -> Result<Option<&Tab>, FileError> {
        let path = absolute(path)?;
        if let Some(id) = self.owner(&path) {
            self.activate(id);
            return Ok(None);
        }
        let document = Document::open(&path)?;
        // 只有从未编辑过的单个空白页可以复用，撤销到空白的文稿仍可重做。
        if self.pages.len() == 1
            && self.current().revision == 0
            && self.current().document.path.is_none()
        {
            self.pages.clear();
        }
        self.append(document, "未命名".into());
        Ok(Some(self.current()))
    }

    pub fn save(&mut self, id: u64, path: &Path) -> Result<(), FileError> {
        let path = absolute(path)?;
        if self.owner(&path).is_some_and(|other| other != id) {
            return Err(FileError::AlreadyOpen);
        }
        let index = self.index(id);
        let tab = &mut self.pages[index];
        tab.document.save(&path)?;
        tab.editor.saved();
        Ok(())
    }
}
