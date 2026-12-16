use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf, absolute};

use cpui::{Key, Theme, Ui};

use crate::chrome::{self, TabInfo};
use crate::reader::Heading;
use crate::style::{Icon, Palette};

use self::recent::Recent;
pub(crate) use self::splitter::Splitter;

mod recent;
mod splitter;
#[cfg(test)]
mod tests;

const FILE_ROW: f32 = 28.;
const OUTLINE_ROW: f32 = 34.;
const GROUP_HEADER: f32 = 36.;
const HEADER: f32 = 45.;
pub(crate) const FOOTER: f32 = 32.;

struct FileGroups {
    recent_open: bool,
    folders_open: bool,
    height: Splitter,
}

impl Default for FileGroups {
    fn default() -> Self {
        Self {
            recent_open: true,
            folders_open: true,
            height: Splitter::new(GROUP_HEADER + 7. * FILE_ROW + 6.),
        }
    }
}

pub(crate) enum SideAction {
    Open(PathBuf),
    Create(PathBuf),
    Jump(usize),
    Error(String),
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Section {
    #[default]
    Files,
    Outline,
}

#[derive(Clone, Copy, PartialEq)]
enum EntryKind {
    Expanded,
    Collapsed,
    File,
}

enum ItemAction {
    Open,
    Create,
}

struct Entry {
    path: PathBuf,
    depth: usize,
    kind: EntryKind,
}

impl Entry {
    fn sort_key(&self) -> (bool, OsString) {
        (
            self.kind == EntryKind::File,
            self.path
                .file_name()
                .unwrap_or_default()
                .to_ascii_lowercase(),
        )
    }

    fn children(&self) -> io::Result<Vec<Self>> {
        let mut entries = Vec::new();
        // 只读取用户展开的一层，不沿符号链接递归访问其他目录。
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let path = entry.path();
            let kind = if ty.is_dir() {
                EntryKind::Collapsed
            } else if ty.is_file() && is_markdown(&path) {
                EntryKind::File
            } else {
                continue;
            };
            entries.push(Self {
                path,
                depth: self.depth + 1,
                kind,
            });
        }
        entries.sort_by_cached_key(Entry::sort_key);
        Ok(entries)
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["md", "markdown", "mdown"]
            .iter()
            .any(|suffix| ext.eq_ignore_ascii_case(suffix))
    })
}

#[derive(Default)]
pub(crate) struct Sidebar {
    section: Section,
    groups: FileGroups,
    recent: Recent,
    entries: Vec<Entry>,
    version: Option<(u64, u64)>,
    headings: Vec<Heading>,
}

impl Sidebar {
    pub fn add_folder(&mut self, path: PathBuf) -> io::Result<()> {
        let path = absolute(path)?;
        if let Some(index) = self.entries.iter().position(|entry| entry.path == path) {
            self.expand(index)?;
        } else {
            let root = Entry {
                path,
                depth: 0,
                kind: EntryKind::Expanded,
            };
            let children = root.children()?;
            self.entries.push(root);
            self.entries.extend(children);
        }
        self.section = Section::Files;
        self.groups.folders_open = true;
        Ok(())
    }

    pub fn restore_recent(&mut self, file: PathBuf) {
        self.recent.restore(file);
    }

    pub fn opened(&mut self, path: &Path) {
        self.recent.opened(path);
    }

    fn parent_index(&self, path: &Path) -> Option<usize> {
        let parent = path.parent()?;
        self.entries.iter().position(|entry| entry.path == parent)
    }

    pub fn saved_as(&mut self, path: &Path) {
        self.opened(path);
        self.show_in_folder(path);
    }

    fn show_in_folder(&mut self, path: &Path) {
        if is_markdown(path)
            && let Some(index) = self.parent_index(path)
            && self.entries[index].kind == EntryKind::Expanded
            && !self.entries.iter().any(|entry| entry.path == path)
        {
            self.insert_file(index, path);
        }
    }

    pub fn created(&mut self, path: &Path) -> io::Result<()> {
        self.saved_as(path);
        if let Some(index) = self.parent_index(path)
            && self.entries[index].kind == EntryKind::Collapsed
        {
            self.expand(index)?;
        }
        Ok(())
    }

    pub fn renamed(&mut self, from: &Path, to: &Path) {
        if from != to {
            self.recent.renamed(from, to);
            self.entries.retain(|entry| entry.path != from);
            self.show_in_folder(to);
        }
    }

    // 只插入变动的文件，保留同一目录下其他文件夹的展开状态。
    fn insert_file(&mut self, parent: usize, path: &Path) {
        let file = Entry {
            path: path.to_owned(),
            depth: self.entries[parent].depth + 1,
            kind: EntryKind::File,
        };
        let key = file.sort_key();
        let mut pos = parent + 1;
        while let Some(next) = self.entries.get(pos) {
            if next.depth < file.depth || next.depth == file.depth && next.sort_key() > key {
                break;
            }
            pos += 1;
        }
        self.entries.insert(pos, file);
    }

    fn collapse(&mut self, index: usize) {
        let depth = self.entries[index].depth;
        let start = index + 1;
        let count = self.entries[start..]
            .iter()
            .take_while(|e| e.depth > depth)
            .count();
        self.entries.drain(start..start + count);
        self.entries[index].kind = EntryKind::Collapsed;
    }

    fn expand(&mut self, index: usize) -> io::Result<()> {
        let children = self.entries[index].children()?;
        self.collapse(index);
        self.entries[index].kind = EntryKind::Expanded;
        self.entries.splice(index + 1..index + 1, children);
        Ok(())
    }

    fn header(&mut self, ui: &mut Ui<'_>) {
        let colors = Palette::get(ui);
        ui.row()
            .h(HEADER - 1.)
            .w_fill()
            .px(12)
            .items_center()
            .children(|ui| {
                let composing = !ui.input().preedit.is_empty();
                let theme = Theme {
                    foreground: colors.accent,
                    control_height: HEADER - 1.,
                    spacing: 10.0,
                    ..ui.theme()
                };
                ui.with_theme(theme, |ui| {
                    // 整体禁用会让 CPUI 无法测量标签条，只锁住其中的选项。
                    let locked: &[Section] = if composing {
                        &[Section::Files, Section::Outline]
                    } else {
                        &[]
                    };
                    ui.tabs(
                        &mut self.section,
                        &[(Section::Files, "文件"), (Section::Outline, "大纲")],
                    )
                    .disabled_tabs(locked)
                    .line();
                });
            });
        ui.row().w_fill().h(1).bg(colors.line);
    }

    pub fn show(
        &mut self,
        ui: &mut Ui<'_>,
        tabs: &[TabInfo<'_>],
        active: u64,
        outline: impl FnOnce() -> Vec<Heading>,
        revision: u64,
        caret: usize,
    ) -> Option<SideAction> {
        let colors = Palette::get(ui);
        ui.column().fill().bg(colors.chrome).children(|ui| {
            self.header(ui);
            ui.column().fill().children(|ui| match self.section {
                Section::Files => ui.key("files", |ui| self.files(ui, tabs, active)),
                Section::Outline => ui.key(("outline", active), |ui| {
                    if self.version != Some((active, revision)) {
                        self.headings = outline();
                        self.version = Some((active, revision));
                    }
                    ui.column()
                        .fill()
                        .pt(12)
                        .children(|ui| self.outline(ui, caret))
                }),
            })
        })
    }

    fn outline(&self, ui: &mut Ui<'_>, caret: usize) -> Option<SideAction> {
        if self.headings.is_empty() {
            ui.column().px(20).py(6).children(|ui| {
                ui.text("暂无标题").muted();
            });
            return None;
        }
        let current = self
            .headings
            .partition_point(|h| h.offset <= caret)
            .checked_sub(1);
        let mut action = None;
        ui.list(self.headings.len())
            .h_fill()
            .row_height(OUTLINE_ROW)
            .show(|ui, index| {
                let heading = &self.headings[index];
                let title = if heading.title.trim().is_empty() {
                    "无标题"
                } else {
                    &heading.title
                };
                let item = Item {
                    label: title,
                    path: None,
                    indent: 14 * (heading.level - 1),
                    kind: None,
                    selected: Some(index) == current,
                    dirty: false,
                };
                if item.show(ui).is_some() {
                    action = Some(SideAction::Jump(heading.offset));
                }
            });
        action
    }

    fn files(&mut self, ui: &mut Ui<'_>, tabs: &[TabInfo<'_>], active: u64) -> Option<SideAction> {
        let room = ui.window_size().1.floor() - chrome::HEIGHT - HEADER - FOOTER - 1.;
        let min = GROUP_HEADER + FILE_ROW + 6.;
        let limits = min..=(room - GROUP_HEADER - FILE_ROW).max(min);
        group_header(ui, "最近打开", &mut self.groups.recent_open);
        let height = if !self.groups.recent_open {
            GROUP_HEADER
        } else if !self.groups.folders_open {
            room - GROUP_HEADER
        } else {
            self.groups.height.shown(&limits)
        };
        let recent = if self.groups.recent_open {
            // 打开历史中的旧文档后回到新首项，目录树的滚动位置不受影响。
            ui.key(self.recent.paths.first(), |ui| {
                ui.column()
                    .w_fill()
                    .h(height - GROUP_HEADER)
                    .pb(6)
                    .children(|ui| self.recent_files(ui, tabs, active))
            })
        } else {
            None
        };
        let line = Palette::get(ui).line;
        ui.row().w_fill().h(1).bg(line);
        let folder = ui.key("folders", |ui| {
            group_header(ui, "文件夹", &mut self.groups.folders_open);
            if self.groups.folders_open {
                self.folders(ui, tabs, active)
            } else {
                None
            }
        });
        if self.groups.recent_open && self.groups.folders_open {
            let composing = !ui.input().preedit.is_empty();
            ui.row()
                .absolute()
                .inset_x(0)
                .top(height - 3.)
                .h(7)
                .disabled(composing)
                .children(|ui| self.groups.height.vertical(ui, limits));
        }
        recent.or(folder)
    }

    fn recent_files(
        &self,
        ui: &mut Ui<'_>,
        tabs: &[TabInfo<'_>],
        active: u64,
    ) -> Option<SideAction> {
        let mut action = None;
        ui.list(self.recent.paths.len())
            .h_fill()
            .row_height(FILE_ROW)
            .show(|ui, row| {
                let path = &self.recent.paths[row];
                if show_path(ui, path, 0, EntryKind::File, tabs, active).is_some() {
                    action = Some(SideAction::Open(path.clone()));
                }
            });
        action
    }

    fn folders(
        &mut self,
        ui: &mut Ui<'_>,
        tabs: &[TabInfo<'_>],
        active: u64,
    ) -> Option<SideAction> {
        let mut action = None;
        let mut toggle = None;
        ui.list(self.entries.len())
            .h_fill()
            .row_height(FILE_ROW)
            .show(|ui, index| {
                let entry = &self.entries[index];
                match show_path(ui, &entry.path, entry.depth, entry.kind, tabs, active) {
                    Some(ItemAction::Create) => {
                        action = Some(SideAction::Create(entry.path.clone()))
                    }
                    Some(ItemAction::Open) if entry.kind == EntryKind::File => {
                        action = Some(SideAction::Open(entry.path.clone()))
                    }
                    Some(ItemAction::Open) => toggle = Some(index),
                    None => {}
                }
            });
        if let Some(index) = toggle {
            if self.entries[index].kind == EntryKind::Expanded {
                self.collapse(index);
            } else if let Err(error) = self.expand(index) {
                return Some(SideAction::Error(format!("无法读取文件夹。\n{error}")));
            }
            ui.request_repaint();
        }
        action
    }
}

fn group_header(ui: &mut Ui<'_>, label: &str, open: &mut bool) {
    let colors = Palette::get(ui);
    let theme = Theme {
        foreground: colors.muted,
        muted: colors.mist,
        muted_foreground: colors.muted.alpha(0.),
        row_height: GROUP_HEADER - 4.,
        ..ui.theme()
    };
    let was_open = *open;
    let composing = !ui.input().preedit.is_empty();
    ui.column()
        .w_fill()
        .h(GROUP_HEADER)
        .px(8)
        .py(2)
        .disabled(composing)
        .children(|ui| {
            ui.with_theme(theme, |ui| {
                // 只复用折叠控件的标题，列表单独布局以保留整行宽度和独立滚动。
                ui.collapsible(label).open(open).children(|_| {});
            });
            ui.row()
                .absolute()
                .left(13)
                .inset_y(0)
                .items_center()
                .children(|ui| {
                    let arrow = if *open {
                        Icon::CHEVRON_DOWN
                    } else {
                        Icon::CHEVRON_RIGHT
                    };
                    arrow.show(ui, colors.muted);
                });
        });
    if was_open != *open {
        ui.request_repaint();
    }
}

fn show_path(
    ui: &mut Ui<'_>,
    path: &Path,
    depth: usize,
    kind: EntryKind,
    tabs: &[TabInfo<'_>],
    active: u64,
) -> Option<ItemAction> {
    let tab = tabs.iter().find(|tab| tab.path == Some(path));
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    Item {
        label: &name,
        path: Some(path),
        indent: 16 * depth.min(6),
        kind: Some(kind),
        selected: tab.is_some_and(|tab| tab.id == active),
        dirty: tab.is_some_and(|tab| tab.dirty),
    }
    .show(ui)
}

struct Item<'a> {
    label: &'a str,
    path: Option<&'a Path>,
    indent: usize,
    kind: Option<EntryKind>,
    selected: bool,
    dirty: bool,
}

impl Item<'_> {
    fn show(&self, ui: &mut Ui<'_>) -> Option<ItemAction> {
        let colors = Palette::get(ui);
        let (height, base) = match self.kind {
            Some(_) => (FILE_ROW, ui.theme().with_font_size(12)),
            None => (OUTLINE_ROW, ui.theme()),
        };
        let theme = Theme {
            foreground: if self.selected {
                colors.accent
            } else {
                colors.ink
            },
            muted: if self.selected {
                colors.select
            } else {
                colors.mist
            },
            row_height: height - 2.,
            font_size_sm: ui.theme().font_size_sm,
            radius_sm: 6.0,
            ..base
        };
        let composing = !ui.input().preedit.is_empty();
        let folder = matches!(self.kind, Some(EntryKind::Expanded | EntryKind::Collapsed));
        let (clicked, row) = ui
            .row()
            .disabled(composing)
            .w_fill()
            .mx(10)
            .my(1)
            .h(theme.row_height)
            .rounded(6)
            .when(self.selected, |row| row.bg(colors.select))
            .when(!self.selected, |row| row.hover(|s| s.bg(colors.mist)))
            .pl(self.indent)
            .when(folder, |row| row.pr(28))
            .items_center()
            .children_with_response(|ui| {
                if self.indent > 0 && self.kind.is_some() {
                    ui.column()
                        .absolute()
                        .left(self.indent - 4)
                        .inset_y(0)
                        .w(1)
                        .bg(colors.edge);
                }
                if folder {
                    let (arrow, icon) = if self.kind == Some(EntryKind::Expanded) {
                        (Icon::CHEVRON_DOWN, Icon::FOLDER_OPEN)
                    } else {
                        (Icon::CHEVRON_RIGHT, Icon::FOLDER)
                    };
                    ui.row().items_center().gap(8).children(|ui| {
                        arrow.show(ui, colors.muted);
                        icon.show(ui, colors.muted);
                    });
                }
                ui.with_theme(theme, |ui| self.link(ui))
            });
        if folder
            && !composing
            && ui.pointer().is_some_and(|(x, y)| row.rect().contains(x, y))
            && self.create_button(ui)
        {
            return Some(ItemAction::Create);
        }
        (clicked || row.clicked()).then_some(ItemAction::Open)
    }

    fn create_button(&self, ui: &mut Ui<'_>) -> bool {
        let colors = Palette::get(ui);
        let theme = Theme {
            foreground: colors.muted,
            muted: colors.select,
            control_height_sm: 24.,
            ..ui.theme()
        };
        ui.with_theme(theme, |ui| {
            Icon::FILE_PLUS
                .button(ui, "新建文件")
                .small()
                .aria_label(format_args!("在{}中新建文件", self.label))
                .absolute()
                .right(14)
                .top((FILE_ROW - theme.control_height_sm) / 2.)
                .clicked()
        })
    }

    fn link(&self, ui: &mut Ui<'_>) -> bool {
        let colors = Palette::get(ui);
        let mut selected = self.selected;
        let item = ui.sidebar_item(&mut selected, true, self.label);
        let item = if self.dirty {
            item.badge(" ").aria_description("未保存")
        } else {
            item
        };
        let item = match self.path {
            Some(path) => item.tooltip(path.display()),
            None => item.tooltip(self.label),
        };
        let response = item.response();
        if self.dirty {
            let top = (ui.theme().row_height - 7.) / 2.;
            ui.column()
                .absolute()
                .right(12)
                .top(top)
                .size(7, 7)
                .rounded_full()
                .bg(colors.dirty);
        }
        response.clicked() || response.changed() || ui.key_pressed_on(&response, Key::Enter)
    }
}
