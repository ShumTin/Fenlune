use std::fs::File;
use std::io;
use std::path::{Path, PathBuf, absolute};

use crate::chrome::TabInfo;
use crate::document::images::Settings;
use crate::document::{Document, SavePath};
use crate::editor::{Editor, EditorSettings, TextUpdate, View};
use crate::file::trash::{SelectedFile, TrashSettings};
use crate::file::{self, FileError};

pub(crate) const NEW_TAB: &str = "新标签页";
const UNTITLED: &str = "未命名";

fn untitled(number: usize) -> String {
    match number {
        1 => UNTITLED.into(),
        _ => format!("{UNTITLED} {number}"),
    }
}

fn valid_stem(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with('.')
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        return false;
    }
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !matches!(
            base.as_bytes(),
            [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
        )
}

fn new_stem<'a>(text: &'a str, extension: Option<&str>) -> Result<&'a str, FileError> {
    let text = text.trim();
    // 粘贴带原后缀的文件名时，避免再追加一次后缀。
    let name = match text.rsplit_once('.') {
        Some((stem, ext)) if extension.is_some_and(|suffix| suffix.eq_ignore_ascii_case(ext)) => {
            stem.trim_end()
        }
        _ => text,
    };
    valid_stem(name)
        .then_some(name)
        .ok_or(FileError::InvalidName)
}

pub(crate) struct Tab {
    pub id: u64,
    pub document: Document,
    pub editor: Editor,
    pub revision: u64,
    // 只用于界面标记，关闭、保存和恢复保护仍以文稿实际内容为准。
    pub dirty_indicator: bool,
    draft: Option<String>,
    pub characters: usize,
    lines: Vec<usize>,
}

impl Tab {
    fn new(id: u64, document: Document) -> Self {
        let mut tab = Self {
            id,
            dirty_indicator: document.dirty(),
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
                .unwrap_or(UNTITLED),
            None => self.draft.as_deref().unwrap_or(NEW_TAB),
        }
    }

    pub fn title(&self) -> &str {
        self.document
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .and_then(|name| name.to_str())
            .unwrap_or_else(|| self.name())
    }

    pub fn info(&self) -> TabInfo<'_> {
        TabInfo {
            id: self.id,
            name: self.name(),
            path: self.document.path.as_deref(),
            dirty: self.dirty_indicator,
            start: self.is_start(),
        }
    }

    fn record_edit(&mut self) {
        self.revision += 1;
        self.dirty_indicator = self.document.dirty();
    }

    pub fn edited(&mut self) {
        self.record_edit();
        self.index_text();
    }

    pub fn apply_edit(&mut self, change: TextUpdate) {
        let TextUpdate::Line {
            inserted,
            removed_bytes,
            removed_chars,
        } = change
        else {
            self.edited();
            return;
        };
        self.record_edit();
        // 行内修改没有增删换行符，行首处插入时本行的起点也不动。
        if inserted.len() != removed_bytes {
            let first = self.lines.partition_point(|&start| start <= inserted.start);
            for offset in &mut self.lines[first..] {
                *offset = *offset - removed_bytes + inserted.len();
            }
        }
        self.characters -= removed_chars;
        self.characters += self.document.source[inserted]
            .chars()
            .filter(|c| !c.is_whitespace())
            .count();
    }

    // 初次读取、跨行编辑或更换整篇内容时重建索引。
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
    pub images: Settings,
    pub trash: TrashSettings,
    pub editing: EditorSettings,
    active: u64,
    pub previous: Option<u64>,
    serial: u64,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            pages: vec![Tab::new(1, Document::default())],
            images: Settings::default(),
            trash: TrashSettings::default(),
            editing: EditorSettings::default(),
            active: 1,
            previous: None,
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
            tab.editor.activate();
            self.select(id);
        }
    }

    fn select(&mut self, id: u64) {
        if self.active != id {
            self.previous = Some(self.active);
            self.active = id;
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
        self.select(self.serial);
    }

    pub fn new_draft(&mut self) {
        self.add_draft(UNTITLED).editor.activate();
    }

    fn add_draft(&mut self, title: &str) -> &mut Tab {
        let mut name = title.to_owned();
        let mut number = 1;
        while self
            .pages
            .iter()
            .any(|tab| tab.name().eq_ignore_ascii_case(&name))
        {
            number += 1;
            name = format!("{title} {number}");
        }
        if !self.current().is_start() {
            self.new_tab();
        }
        let tab = self.current_mut();
        tab.draft = Some(name);
        tab
    }

    pub fn recover(&mut self, title: &str, document: Document, caret: usize) -> u64 {
        let title = if valid_stem(title) { title } else { UNTITLED };
        let tab = self.add_draft(title);
        tab.document = document;
        // 保护名为「未命名」的恢复稿，打开文件时不能把它当作从未编辑的空页。
        tab.edited();
        tab.editor.jump(caret);
        tab.id
    }

    pub fn create_in(&mut self, folder: &Path) -> Result<PathBuf, FileError> {
        let mut number = 1;
        loop {
            let path = folder.join(format!("{}.md", untitled(number)));
            number += 1;
            // 即使文件已被移走，也要避开其他标签仍在使用的路径。
            if self.owner(&path).is_some() {
                continue;
            }
            match File::create_new(&path) {
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err.into()),
                Ok(_) => {
                    self.open(&path, View::Live)?;
                    return Ok(path);
                }
            }
        }
    }

    pub fn rename_current(&mut self, text: &str) -> Result<(), FileError> {
        let tab = self.current();
        let text = text.trim();
        if tab.is_start() || text == tab.title() {
            return Ok(());
        }
        if let Some(path) = &tab.document.path {
            let to = self.rename_target(path, text, Some(tab.id))?;
            if &to != path {
                self.current_mut().document.rename(to)?;
            }
            return Ok(());
        }
        let name = new_stem(text, Some("md"))?;
        if self.pages.iter().any(|other| {
            other.id != tab.id
                && other.draft.is_some()
                && other.document.path.is_none()
                && other.name().eq_ignore_ascii_case(name)
        }) {
            return Err(FileError::NameTaken);
        }
        self.current_mut().draft = Some(name.to_owned());
        Ok(())
    }

    fn rename_target(
        &self,
        path: &Path,
        text: &str,
        owner: Option<u64>,
    ) -> Result<PathBuf, FileError> {
        if path.file_stem().and_then(|stem| stem.to_str()) == Some(text.trim()) {
            return Ok(path.to_owned());
        }
        let extension = path.extension().and_then(|suffix| suffix.to_str());
        let name = new_stem(text, extension)?;
        let file = match extension {
            Some(ext) => format!("{name}.{ext}"),
            None => name.to_owned(),
        };
        let to = path.with_file_name(file);
        if self.owner(&to).is_some_and(|id| Some(id) != owner) {
            return Err(FileError::AlreadyOpen);
        }
        Ok(to)
    }

    pub fn selected_tab(&self, file: &SelectedFile) -> Result<Option<&Tab>, FileError> {
        let Some(id) = self.owner(&file.path) else {
            return Ok(None);
        };
        let tab = &self.pages[self.index(id)];
        if tab.document.path.as_ref() != Some(&file.path)
            || !tab.document.matches_disk(&file.snapshot)
        {
            return Err(FileError::Conflict);
        }
        Ok(Some(tab))
    }

    pub fn rename_file(
        &mut self,
        file: &mut SelectedFile,
        text: &str,
    ) -> Result<PathBuf, FileError> {
        let owner = self.selected_tab(file)?.map(|tab| tab.id);
        let to = self.rename_target(&file.path, text, owner)?;
        if to != file.path {
            if let Some(id) = owner {
                let index = self.index(id);
                self.pages[index].document.rename(to.clone())?;
            } else {
                file.snapshot.rename(&file.path, &to)?;
            }
        }
        Ok(to)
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
    pub fn open(&mut self, path: &Path, view: View) -> Result<Option<&Tab>, FileError> {
        let path = absolute(path)?;
        if let Some(id) = self.owner(&path) {
            self.activate(id);
            return Ok(None);
        }
        let document = Document::open(&path)?;
        // 只复用起始页或从未编辑的默认草稿，保留已经命名的空白文稿。
        let empty_draft = self.pages.len() == 1
            && self.current().revision == 0
            && self.current().draft.as_deref() == Some(UNTITLED)
            && self.current().document.path.is_none();
        self.serial += 1;
        let mut tab = Tab::new(self.serial, document);
        tab.editor.view = view;
        if self.current().is_start() || empty_draft {
            *self.current_mut() = tab;
        } else {
            self.pages.push(tab);
        }
        self.activate(self.serial);
        Ok(Some(self.current()))
    }

    pub fn prepare_save(&self, id: u64, path: &Path) -> Result<SavePath, FileError> {
        let path = absolute(path)?;
        if self.owner(&path).is_some_and(|other| other != id) {
            return Err(FileError::AlreadyOpen);
        }
        self.pages[self.index(id)].document.prepare_save(&path)
    }

    #[cfg(test)]
    pub fn save(&mut self, id: u64, path: &Path) -> Result<Option<PathBuf>, FileError> {
        self.save_to(id, &self.prepare_save(id, path)?)
    }

    // 只在首次保存或另存到新路径时更新最近打开的顺序。
    pub fn save_to(&mut self, id: u64, save: &SavePath) -> Result<Option<PathBuf>, FileError> {
        let path = &save.path;
        let index = self.index(id);
        let tab = &mut self.pages[index];
        let changed = tab.document.path.as_ref() != Some(path);
        let updated = if changed {
            self.images
                .for_new_path(&tab.document.source, tab.document.image_base(), path)?
        } else {
            None
        };
        if let Some(source) = updated {
            let old = std::mem::replace(&mut tab.document.source, source.into());
            if let Err(err) = tab.document.save_to(save) {
                tab.document.source = old;
                return Err(err);
            }
            tab.editor.relinked(old.into_string(), &tab.document.source);
            tab.edited();
        } else {
            tab.document.save_to(save)?;
            tab.dirty_indicator = false;
        }
        tab.editor.saved();
        Ok(changed.then(|| path.clone()))
    }
}
