use std::path::{Path, absolute};

use crate::chrome::TabInfo;
use crate::document::Document;
use crate::editor::Editor;
use crate::file::{self, FileError};

pub(crate) const NEW_TAB: &str = "新标签页";

pub(crate) struct Tab {
    pub id: u64,
    pub document: Document,
    pub editor: Editor,
    pub revision: u64,
    draft: Option<String>,
    pub characters: usize,
    lines: Vec<usize>,
}

impl Tab {
    fn new(id: u64, document: Document) -> Self {
        let mut tab = Self {
            id,
            document,
            editor: Editor::default(),
            revision: 0,
            draft: None,
            characters: 0,
            lines: Vec::new(),
        };
        tab.index_text();
        tab
    }

    // 空文稿也有草稿名，清空正文或撤销不会使它退回起始页。
    pub fn is_start(&self) -> bool {
        self.draft.is_none() && self.document.path.is_none()
    }

    pub fn name(&self) -> &str {
        match &self.document.path {
            Some(path) => path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("未命名"),
            None => self.draft.as_deref().unwrap_or(NEW_TAB),
        }
    }

    pub fn info(&self) -> TabInfo<'_> {
        TabInfo {
            id: self.id,
            name: self.name(),
            path: self.document.path.as_deref(),
            dirty: self.document.dirty(),
            start: self.is_start(),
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
            pages: vec![Tab::new(1, Document::default())],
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
            self.new_tab();
        } else if self.active == id {
            self.activate(self.pages[index.min(self.pages.len() - 1)].id);
        } else {
            self.current_mut().editor.activate();
        }
    }

    pub fn close_all(&mut self) {
        self.pages.clear();
        self.new_tab();
    }

    pub fn new_tab(&mut self) {
        self.serial += 1;
        self.pages.push(Tab::new(self.serial, Document::default()));
        self.active = self.serial;
    }

    pub fn new_draft(&mut self) {
        let mut name = String::from("未命名");
        let mut number = 1;
        while self.pages.iter().any(|tab| tab.name() == name) {
            number += 1;
            name = format!("未命名 {number}");
        }
        if !self.current().is_start() {
            self.new_tab();
        }
        let tab = self.current_mut();
        tab.draft = Some(name);
        tab.editor.activate();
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
        // 读取成功后才替换起始页或唯一的全新草稿。换用新标识，避免沿用旧选区和大纲。
        let empty_draft = self.pages.len() == 1
            && self.current().revision == 0
            && self.current().document.path.is_none();
        self.serial += 1;
        let tab = Tab::new(self.serial, document);
        if self.current().is_start() || empty_draft {
            *self.current_mut() = tab;
        } else {
            self.pages.push(tab);
        }
        self.activate(self.serial);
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
