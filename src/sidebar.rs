use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf, absolute};

use cpui::{Key, Response, Shortcut, Theme, Ui};

use crate::app::shortcuts::sidebar_pressed;

use crate::chrome::{self, TabInfo};
use crate::file::is_markdown;
use crate::reader::Heading;
use crate::style::{
    Icon, Palette, ease_out, fit_row, footer_height, interface_theme, popup, tooltip,
};

use self::fold::Fold;
pub(crate) use self::menu::FILE_MENU;
use self::outline::Outline;
use self::recent::Recent;
use self::rename::Rename;
pub(crate) use self::rename::RenameFocus;
use self::session::FolderSession;
pub(crate) use self::splitter::Splitter;

mod expansion;
mod fold;
mod menu;
mod outline;
mod recent;
mod rename;
mod session;
mod splitter;
#[cfg(test)]
mod tests;

const FILE_ROW: f32 = 28.;
const ITEM_MARGIN: f32 = 10.;
const LINK_PADDING: usize = 8;
const TREE_ICON: usize = 15;
const TREE_LEVELS: usize = 6;
const OUTLINE_ROW: f32 = 34.;
const GROUP_HEADER: f32 = 36.;
const HEADER: f32 = 45.;

// 列表会随系统字号增高，整行底色和行内按钮也要使用同一高度。
fn file_row_height(theme: Theme) -> f32 {
    FILE_ROW + theme.row_height - theme.with_text_scale(1.).row_height
}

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
    Menu(Entry),
    Rename(Entry, RenameFocus),
    Open(PathBuf),
    File(PathBuf, FileAction),
    Trash,
    OpenFolder,
    Create { folder: PathBuf, depth: usize },
    Jump(usize),
    Error(String),
}

pub(crate) enum FileAction {
    CopyPath,
    Reveal,
    History,
    Forget,
    Delete,
}

#[derive(Default, PartialEq, Clone, Copy)]
pub(crate) enum Section {
    #[default]
    Files,
    Outline,
}

#[derive(Clone, Copy, PartialEq)]
enum EntryKind {
    Expanded,
    Collapsed,
    Loading,
    File,
    Recent,
}

enum ItemAction {
    Menu,
    Rename(RenameFocus),
    Open,
    Create,
    CloseFolder,
    File(FileAction),
}

#[derive(Clone)]
pub(crate) struct Entry {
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
        // 只读取当前展开的一层，不跟随符号链接。
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            let ty = entry.file_type()?;
            let path = entry.path();
            if ty.is_symlink() {
                continue;
            }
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

#[derive(Default)]
pub(crate) struct Sidebar {
    pub(crate) section: Section,
    groups: FileGroups,
    recent: Recent,
    rename: Option<Rename>,
    session: FolderSession,
    entries: Vec<Entry>,
    fold: Option<Fold>,
    outline: Outline,
}

impl Sidebar {
    pub fn add_folder(&mut self, path: PathBuf) -> io::Result<()> {
        let path = absolute(path)?;
        self.load_folder_state();
        if let Some(index) = self.entries.iter().position(|entry| entry.path == path) {
            self.expand(index)?;
        } else {
            let root = Entry {
                path,
                depth: 0,
                kind: EntryKind::Expanded,
            };
            let children = root.children()?;
            self.session.add(&root.path);
            self.entries.push(root);
            self.entries.extend(children);
        }
        self.section = Section::Files;
        self.groups.folders_open = true;
        self.save_folder_state();
        Ok(())
    }

    pub fn restore_recent(&mut self, root: Option<&Path>, paths: Vec<PathBuf>) {
        self.recent.restore(root, paths);
    }

    pub fn opened(&mut self, path: &Path) {
        self.recent.opened(path);
    }

    pub fn saved_as(&mut self, path: &Path) {
        self.opened(path);
        self.show_in_folder(path);
    }

    fn show_in_folder(&mut self, path: &Path) {
        self.session.invalidate(path);
        if !is_markdown(path) {
            return;
        }
        // 子目录也可能单独作为根目录打开。倒序更新所有展开的入口，避免插入后索引错位。
        for index in (0..self.entries.len()).rev() {
            let entry = &self.entries[index];
            if entry.kind == EntryKind::Expanded && Some(entry.path.as_path()) == path.parent() {
                self.insert_file(index, path);
            }
        }
    }

    pub fn created(&mut self, path: &Path, depth: usize) -> io::Result<()> {
        self.saved_as(path);
        if let Some(index) = self.entries.iter().position(|entry| {
            entry.depth == depth
                && entry.kind == EntryKind::Collapsed
                && Some(entry.path.as_path()) == path.parent()
        }) {
            self.expand(index)?;
            self.save_folder_state();
        }
        Ok(())
    }

    pub fn renamed(&mut self, from: &Path, to: &Path) {
        if from != to {
            self.session.invalidate(from);
            self.recent.renamed(from, to);
            self.entries.retain(|entry| entry.path != from);
            self.show_in_folder(to);
        }
    }

    pub fn forget(&mut self, path: &Path) {
        self.recent.forget(path);
    }

    pub fn deleted(&mut self, path: &Path, moved: Option<&Path>) {
        self.session.invalidate(path);
        self.forget(path);
        self.entries.retain(|entry| entry.path != path);
        if let Some(target) = moved {
            self.show_in_folder(target);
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
            if next.depth == file.depth && next.path == path {
                return;
            }
            if next.depth < file.depth || next.depth == file.depth && next.sort_key() > key {
                break;
            }
            pos += 1;
        }
        self.entries.insert(pos, file);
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
                    // 放大文字时收紧标签间距，窄侧栏也能完整显示两个标题。
                    spacing: 10. / ui.theme().text_scale.max(1.),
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
                Section::Files => {
                    let mut rename = self.rename.take();
                    let action =
                        ui.key("files", |ui| self.files(ui, tabs, active, rename.as_mut()));
                    self.rename = rename;
                    action
                }
                Section::Outline => ui.key(("outline", active), |ui| {
                    self.outline
                        .show(ui, tabs, (active, revision), caret, outline)
                }),
            })
        })
    }

    fn files(
        &mut self,
        ui: &mut Ui<'_>,
        tabs: &[TabInfo<'_>],
        active: u64,
        mut rename: Option<&mut Rename>,
    ) -> Option<SideAction> {
        self.prepare_folder_state(ui);
        let room = ui.window_size().1.floor() - chrome::HEIGHT - HEADER - footer_height(ui) - 1.;
        let row = file_row_height(ui.theme());
        let min = GROUP_HEADER + row + 6.;
        let limits = min..=(room - GROUP_HEADER - row).max(min);
        let recent_share =
            ui.animate_with("recent", f32::from(self.groups.recent_open), ease_out(0.16));
        let folder_share = ui.animate_with(
            "folders",
            f32::from(self.groups.folders_open),
            ease_out(0.16),
        );
        // 两组共用除标题外的空间。折叠一组时，另一组接过它让出的高度。
        let available = (room - 2. * GROUP_HEADER).max(0.);
        let split = (self.groups.height.shown(&limits) - GROUP_HEADER).min(available);
        let recent_height =
            (recent_share * (available - (available - split) * folder_share)).round();
        let folder_height = (folder_share * (available - split * recent_share)).round();
        group_header(ui, "最近打开", &mut self.groups.recent_open, recent_share);
        let recent = if recent_height > 0. {
            // 打开历史中的旧文档后回到新首项，目录树的滚动位置不受影响。
            ui.key(self.recent.paths.first(), |ui| {
                ui.column()
                    .w_fill()
                    .h(recent_height)
                    .overflow_hidden()
                    .disabled(!self.groups.recent_open)
                    .pb(6. * recent_share)
                    .children(|ui| self.recent_files(ui, tabs, active, rename.as_deref_mut()))
            })
        } else {
            None
        };
        let line = Palette::get(ui).line;
        ui.row().w_fill().h(1).bg(line);
        let folder = ui.key("folders", |ui| {
            let was_open = self.groups.folders_open;
            let composing = !ui.input().preedit.is_empty();
            let open = ui
                .row()
                .w_fill()
                .h(GROUP_HEADER)
                .gap(0)
                .pr(8)
                .items_center()
                .children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        group_header(ui, "文件夹", &mut self.groups.folders_open, folder_share);
                    });
                    Icon::FOLDER_OPEN
                        .small_button(ui, "打开文件夹")
                        .with(|button| button.sidebar_size())
                        .disabled(composing)
                        .clicked()
                });
            if was_open != self.groups.folders_open {
                self.save_folder_state();
            }
            if self.groups.folders_open {
                self.restore_visible_folders(ui);
            }
            let tree = if folder_height > 0. {
                ui.column()
                    .w_fill()
                    .h(folder_height)
                    .overflow_hidden()
                    .disabled(!self.groups.folders_open)
                    .children(|ui| self.folders(ui, tabs, active, rename))
            } else {
                None
            };
            open.then_some(SideAction::OpenFolder).or(tree)
        });
        if recent_share == 1.
            && folder_share == 1.
            && self.groups.recent_open
            && self.groups.folders_open
        {
            let composing = !ui.input().preedit.is_empty();
            ui.row()
                .absolute()
                .inset_x(0)
                .top(GROUP_HEADER + recent_height - 3.)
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
        mut rename: Option<&mut Rename>,
    ) -> Option<SideAction> {
        let mut action = None;
        ui.list(self.recent.paths.len())
            .h_fill()
            .row_height(FILE_ROW)
            .show(|ui, row| {
                let path = &self.recent.paths[row];
                let entry = || Entry {
                    path: path.clone(),
                    kind: EntryKind::Recent,
                    depth: 0,
                };
                let edit = rename
                    .as_deref_mut()
                    .filter(|edit| edit.matches(path, EntryKind::Recent, 0));
                let label = &self.recent.labels[row];
                match show_path(ui, (path, label), 0, EntryKind::Recent, tabs, active, edit) {
                    Some(ItemAction::Menu) => action = Some(SideAction::Menu(entry())),
                    Some(ItemAction::Rename(focus)) => {
                        action = Some(SideAction::Rename(entry(), focus))
                    }
                    Some(ItemAction::Open) => action = Some(SideAction::Open(path.clone())),
                    Some(ItemAction::File(command)) => {
                        action = Some(SideAction::File(path.clone(), command))
                    }
                    _ => {}
                }
            });
        action
    }

    fn folders(
        &mut self,
        ui: &mut Ui<'_>,
        tabs: &[TabInfo<'_>],
        active: u64,
        mut rename: Option<&mut Rename>,
    ) -> Option<SideAction> {
        // 默认每层缩进 16，窄栏或大字时为深层文件名留出空间。
        let name_width = 4. * ui.theme().font_size;
        let room = ui.available_width() - 2. * ITEM_MARGIN - TREE_ICON as f32 - 24. - name_width;
        let step = (room / TREE_LEVELS as f32).clamp(6., 16.) as usize;
        let (index, clicked) = self.tree_rows(ui, |ui, entry| {
            let indent = step * entry.depth.min(TREE_LEVELS);
            ui.key(entry.depth, |ui| {
                let edit = rename
                    .as_deref_mut()
                    .filter(|edit| edit.matches(&entry.path, entry.kind, entry.depth));
                let path = &entry.path;
                let label = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy();
                show_path(ui, (path, &label), indent, entry.kind, tabs, active, edit)
            })
        })?;
        let entry = &self.entries[index];
        match clicked {
            ItemAction::Menu => Some(SideAction::Menu(entry.clone())),
            ItemAction::Rename(focus) => Some(SideAction::Rename(entry.clone(), focus)),
            ItemAction::CloseFolder => {
                self.close_folder(index);
                ui.request_repaint();
                None
            }
            ItemAction::File(command) => Some(SideAction::File(entry.path.clone(), command)),
            ItemAction::Create => Some(entry.create_action()),
            ItemAction::Open if entry.kind == EntryKind::File => {
                Some(SideAction::Open(entry.path.clone()))
            }
            ItemAction::Open => self
                .toggle_folder(ui, index)
                .err()
                .map(|error| SideAction::Error(format!("无法读取文件夹。\n{error}"))),
        }
    }
}

fn group_header(ui: &mut Ui<'_>, label: &str, open: &mut bool, turn: f32) {
    let colors = Palette::get(ui);
    let theme = Theme {
        muted: colors.chrome,
        secondary: colors.chrome,
        control_height: GROUP_HEADER - 4.,
        ..fit_row(ui, GROUP_HEADER - 4.)
    };
    let state = if *open { "已展开" } else { "已收起" };
    let composing = !ui.input().preedit.is_empty();
    ui.column()
        .w_fill()
        .h(GROUP_HEADER)
        .px(8)
        .py(2)
        .disabled(composing)
        .children(|ui| {
            // CPUI 0.4 能处理 Windows 的切换操作。列表高度和箭头共用外层的展开进度。
            let changed = ui.with_theme(theme, |ui| {
                ui.toggle(open, "")
                    .self_stretch()
                    .aria_label(label)
                    .aria_description(state)
                    .changed()
            });
            if changed {
                ui.request_repaint();
            }
            ui.row()
                .absolute()
                .left(13)
                .right(6)
                .inset_y(0)
                .items_center()
                .gap(4)
                .children(|ui| {
                    ui.with_theme(theme, |ui| {
                        Icon::disclosure(ui, colors.muted, ui.theme().font_size + 2., turn);
                        ui.text(label).text_color(colors.muted).truncate();
                    })
                });
        });
}

fn show_path(
    ui: &mut Ui<'_>,
    (path, label): (&Path, &str),
    indent: usize,
    kind: EntryKind,
    tabs: &[TabInfo<'_>],
    active: u64,
    rename: Option<&mut Rename>,
) -> Option<ItemAction> {
    let tab = tabs.iter().find(|tab| tab.path == Some(path));
    let item = Item {
        label,
        path: Some(path),
        indent,
        kind: Some(kind),
        selected: tab.is_some_and(|tab| tab.id == active),
        dirty: tab.is_some_and(|tab| tab.dirty),
    };
    // 列表滚动或重排后，相同行号上的另一个文件不能接管已打开的菜单。
    ui.key(path, |ui| item.show(ui, rename))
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
    fn show(&self, ui: &mut Ui<'_>, mut rename: Option<&mut Rename>) -> Option<ItemAction> {
        let colors = Palette::get(ui);
        let height = match self.kind {
            Some(_) => file_row_height(ui.theme()),
            None => OUTLINE_ROW,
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
            radius_sm: 6.0,
            ..ui.theme()
        };
        let composing = !ui.input().preedit.is_empty();
        let folder = matches!(
            self.kind,
            Some(EntryKind::Expanded | EntryKind::Collapsed | EntryKind::Loading)
        );
        // 大字模式下收紧箭头与文件夹图标的间距，文件首字仍对齐同级文件夹图标。
        let gap = (LINK_PADDING as f32 / ui.theme().text_scale.max(1.)).round() as usize;
        let padding = if self.kind == Some(EntryKind::File) {
            self.indent + TREE_ICON + gap - LINK_PADDING
        } else {
            self.indent
        };
        if let Some(edit) = rename.as_deref_mut()
            && !edit.returning()
        {
            edit.input(ui, theme, padding);
            return None;
        }
        let (link, row) = ui
            .row()
            .disabled(composing)
            .w_fill()
            .mx(ITEM_MARGIN)
            .my(1)
            .h(theme.row_height)
            .rounded(6)
            .when(self.selected, |row| row.bg(colors.select))
            .when(!self.selected, |row| row.hover(|s| s.bg(colors.mist)))
            .pl(padding)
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
                    let expanded = self.kind != Some(EntryKind::Collapsed);
                    let turn = ui.animate_with("folder", f32::from(expanded), ease_out(0.16));
                    let icon = if expanded {
                        Icon::FOLDER_OPEN
                    } else {
                        Icon::FOLDER
                    };
                    ui.row().items_center().gap(gap).children(|ui| {
                        Icon::disclosure(ui, colors.muted, TREE_ICON as f32, turn);
                        icon.show_sized(ui, colors.muted, TREE_ICON as f32);
                    });
                }
                ui.with_theme(theme, |ui| self.link(ui))
            });
        if rename.is_some() {
            ui.focus(&link);
        }
        if !composing && let Some(kind) = self.kind {
            if link.focused() {
                if sidebar_pressed(ui, Shortcut::new(Key::F10).shift()) {
                    return Some(ItemAction::Menu);
                }
                if !folder && sidebar_pressed(ui, Shortcut::new(Key::F2)) {
                    return Some(ItemAction::Rename(RenameFocus::Row));
                }
            }
            if let Some(menu) = ui.with_theme(interface_theme(ui.theme()), |ui| {
                popup::context_menu(ui, &link, |ui| kind.actions(ui, self.indent).1)
                    .or_else(|| popup::context_menu(ui, &row, |ui| kind.actions(ui, self.indent).1))
            }) {
                return menu;
            }
        }
        if folder
            && !composing
            && ui.pointer().is_some_and(|(x, y)| row.rect().contains(x, y))
            && self.create_button(ui, height)
        {
            return Some(ItemAction::Create);
        }
        (link.clicked() || link.changed() || ui.key_pressed_on(&link, Key::Enter) || row.clicked())
            .then_some(ItemAction::Open)
    }

    fn create_button(&self, ui: &mut Ui<'_>, height: f32) -> bool {
        let colors = Palette::get(ui);
        let theme = Theme {
            foreground: colors.muted,
            muted: colors.select,
            control_height_sm: 24.,
            ..ui.theme()
        };
        ui.with_theme(theme, |ui| {
            Icon::FILE_PLUS
                .small_button(ui, "新建文件")
                .aria_label(format_args!("在{}中新建文件", self.label))
                .absolute()
                .right(14)
                .top((height - theme.control_height_sm) / 2.)
                .clicked()
        })
    }

    fn link(&self, ui: &mut Ui<'_>) -> Response {
        let colors = Palette::get(ui);
        let mut selected = self.selected;
        let item = ui.sidebar_item(&mut selected, true, self.label);
        let item = if self.dirty {
            item.badge(" ").aria_description("未保存")
        } else {
            item
        };
        let response = item.response();
        match self.path {
            Some(path) => tooltip(ui, &response, path.display()),
            None => tooltip(ui, &response, self.label),
        }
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
        response
    }
}
