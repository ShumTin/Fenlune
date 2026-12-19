use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cpui::{Appearance, FileDialog, Key, Keymap, Options, Response, Shortcut, Theme, Ui, Window};

use crate::chrome;
use crate::document::images::{Location, Settings};
use crate::editor::EditorSettings;
use crate::file::trash::TrashSettings;
use crate::style::{Families, Icon, Palette};
use crate::tabs::Tabs;
use crate::workflow;

use self::general::General;
use self::keys::{Capture, KeyClick};
use self::store::{Look, MAX_FONT, MIN_FONT};
use super::config::{self, Config};
use super::shortcuts::{self, Binding, Group};
use super::window::initial_bounds;
use super::{Edition, versions};

#[cfg(windows)]
mod association;
#[cfg(windows)]
mod caption;
mod fonts;
mod general;
mod history;
mod keys;
mod store;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod updates;

const SIZE: (f32, f32) = (960., 680.);
const MIN: (f32, f32) = (660., 400.);
const OPTION_SIZE: f32 = 14.;
const HINT_SIZE: f32 = 13.;
const PICKER: &str = "settings-image-directory";
const TRASH_PICKER: &str = "settings-trash-directory";

fn write_warning(ui: &mut Ui<'_>, message: &str, path: &Path, error: impl Display) {
    ui.toast(message)
        .description(format_args!("{}\n{error}", path.display()))
        .warning();
}

pub(super) fn window_id() -> Window {
    Window::named("settings")
}

pub(super) fn open(ui: &mut Ui<'_>) {
    let mut options = Options::new("设置").decorations(false);
    if let Some(screen) = ui.window_monitor() {
        let work = screen.work_area;
        let (x, y) = ui.window_position().unwrap_or((work.x, work.y));
        let (w, h) = ui.window_size();
        let origin = (x + (w - SIZE.0) / 2., y + (h - SIZE.1) / 2.);
        let r = initial_bounds(origin, SIZE, work);
        options = options
            .size(r.w, r.h)
            .min_size(MIN.0.min(r.w), MIN.1.min(r.h))
            .position(r.x, r.y);
    } else {
        options = options.size(SIZE.0, SIZE.1).min_size(MIN.0, MIN.1);
    }
    // 同名窗口已打开时由 CPUI 还原并置前，不重设用户调整过的大小和位置。
    ui.open_window(window_id(), options);
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    General,
    Editor,
    Keys,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Theme,
    InterfaceFont,
    BodyFont,
    MonoFont,
    Size,
    WheelZoom,
    Location,
    Directory,
    RemoteImages,
    DeleteMethod,
    ConfirmDelete,
    TrashDirectory,
    History,
    Interval,
    Lifetime,
    DefaultView,
    BodyWidth,
    LineSpacing,
    AutoPair,
    ContinueLists,
    UseTabs,
    Indent,
    Binding(Binding),
    #[cfg(windows)]
    Association,
    #[cfg(windows)]
    Update,
    About,
}

impl Target {
    fn page(self) -> Page {
        match self {
            Self::Theme
            | Self::InterfaceFont
            | Self::BodyFont
            | Self::MonoFont
            | Self::Size
            | Self::WheelZoom
            | Self::Location
            | Self::Directory
            | Self::RemoteImages
            | Self::DeleteMethod
            | Self::ConfirmDelete
            | Self::TrashDirectory
            | Self::History
            | Self::Interval
            | Self::Lifetime => Page::General,
            Self::DefaultView
            | Self::BodyWidth
            | Self::LineSpacing
            | Self::AutoPair
            | Self::ContinueLists
            | Self::UseTabs
            | Self::Indent => Page::Editor,
            Self::Binding(..) => Page::Keys,
            #[cfg(windows)]
            Self::Association | Self::Update => Page::About,
            Self::About => Page::About,
        }
    }
}

struct Highlight {
    target: Target,
    until: Duration,
    reveal: bool,
}

#[derive(Default)]
struct Panel {
    page: Page,
    group: Group,
    query: String,
    highlight: Option<Highlight>,
    capture: Option<Capture>,
    font_picker: Option<fonts::Picker>,
    browse_history: bool,
    history_info: Option<Response>,
    key_error: Option<(Binding, String)>,
    key_click: Option<KeyClick>,
    opening: Option<workflow::Reveal>,
    #[cfg(windows)]
    association: Option<Result<fenlune::integration::Status, String>>,
    #[cfg(windows)]
    updates: updates::Updates,
    #[cfg(windows)]
    picker: Option<(&'static str, FileDialog)>,
    #[cfg(windows)]
    caption_scale: f32,
}

pub(super) struct Preferences {
    root: Option<PathBuf>,
    pub(super) look: Look,
    pub(super) history: versions::Settings,
    pub(super) browse_history: bool,
    pub(super) keymap: Keymap,
    panel: Panel,
    applied_fonts: Families,
    pinch_size: Option<(Duration, f32)>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            root: None,
            look: Look::default(),
            history: versions::Settings::default(),
            browse_history: false,
            keymap: shortcuts::parse([]),
            panel: Panel::default(),
            applied_fonts: Families::default(),
            pinch_size: None,
        }
    }
}

impl Preferences {
    pub(super) fn load(&mut self, dir: &Path, tabs: &mut Tabs, data: &Config) {
        self.root = Some(dir.to_owned());
        self.history = data.history;
        let automatic;
        (self.look, tabs.editing, tabs.trash, automatic) = store::preferences(dir, data);
        #[cfg(windows)]
        {
            self.panel.updates.automatic = automatic;
        }
        #[cfg(not(windows))]
        let _ = automatic;
        self.keymap = shortcuts::parse(
            data.shortcuts
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str())),
        );
        tabs.images = Settings::from_config(dir, data);
    }

    pub(super) fn closed(&mut self) {
        self.panel = Panel {
            #[cfg(windows)]
            updates: std::mem::take(&mut self.panel.updates),
            ..Panel::default()
        };
    }

    #[cfg(windows)]
    pub(super) fn opening_picker(&self) -> bool {
        self.panel.picker.is_some()
    }

    pub(super) fn set_theme(&mut self, ui: &mut Ui<'_>, theme: Appearance) {
        self.apply_look(
            ui,
            Look {
                theme,
                ..self.look.clone()
            },
        );
    }

    pub(super) fn wheel_zoom(&mut self, ui: &mut Ui<'_>, page: &Response) {
        // 让 CPUI 只在正文区域接管滚轮缩放和双指捏合。
        if !self.look.wheel_zoom {
            self.pinch_size = None;
            return;
        }
        let Some(zoom) = ui.pinch_on(page) else {
            return;
        };
        let input = ui.input();
        if input.shift || !zoom.factor.is_finite() || zoom.factor <= 0. || zoom.factor == 1. {
            return;
        }
        let current = self.look.font_size;
        let font_size = if input.scroll_notches {
            self.pinch_size = None;
            let step = if zoom.factor > 1. { 1 } else { -1 };
            (current + step).clamp(MIN_FONT, MAX_FONT)
        } else {
            // 连续手势每帧的增量很小，累积小数，跨过整数像素才更新设置。
            let now = ui.elapsed();
            let size = self
                .pinch_size
                .filter(|(last, size)| {
                    now.saturating_sub(*last) <= Duration::from_millis(350)
                        && size.round() as i32 == current
                })
                .map_or(current as f32, |(_, size)| size);
            let next = (size * zoom.factor).clamp(MIN_FONT as f32, MAX_FONT as f32);
            self.pinch_size = Some((now, next));
            next.round() as i32
        };
        if font_size != self.look.font_size {
            self.apply_look(
                ui,
                Look {
                    font_size,
                    ..self.look.clone()
                },
            );
        }
    }

    fn apply_look(&mut self, ui: &mut Ui<'_>, next: Look) {
        if let Some(root) = &self.root
            && let Err(err) = next.save(root, &self.look)
        {
            write_warning(
                ui,
                "外观设置未保存，已保留原值",
                &root.join(config::NAME),
                err,
            );
            return;
        }
        self.set_look(ui, next);
    }

    fn set_look(&mut self, ui: &mut Ui<'_>, next: Look) {
        if next.theme != self.look.theme {
            ui.set_appearance(next.theme);
        }
        self.look = next;
        ui.request_repaint();
    }

    pub(super) fn apply_trash(
        &self,
        ui: &mut Ui<'_>,
        current: &mut TrashSettings,
        next: TrashSettings,
    ) {
        if let Some(root) = &self.root
            && let Err(err) = store::save_trash(root, &next, current)
        {
            write_warning(
                ui,
                "回收站设置未保存，已保留原值",
                &root.join(config::NAME),
                err,
            );
        } else {
            *current = next;
            ui.request_repaint();
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui<'_>, tabs: &mut Tabs, edition: Edition) {
        if let Some(result) = self.panel.opening.as_ref().and_then(|task| task.poll(ui)) {
            self.panel.opening = None;
            if let Err(message) = result {
                ui.toast(message).warning();
            }
        }
        let mut general = General {
            look: self.look.clone(),
            images: tabs.images.clone(),
            trash: tabs.trash.clone(),
            history: self.history,
        };
        let mut editing = tabs.editing;
        if let Some(dir) = self.panel.receive_directory(ui, PICKER)
            && let Err(message) = general.images.choose_directory(dir)
        {
            ui.toast(message).warning();
        }
        if let Some(dir) = self.panel.receive_directory(ui, TRASH_PICKER)
            && let Err(message) = general.trash.choose_directory(dir)
        {
            ui.toast(message).warning();
        }
        self.panel.record_shortcut(ui);
        let data = self.root.as_deref().map(|root| (root, edition));
        let reset = self.panel.show(ui, &mut general, &mut editing, data);
        self.font_dialog(ui, &mut general.look.fonts);
        self.panel.history_help(ui);
        if std::mem::take(&mut self.panel.browse_history) {
            self.browse_history = true;
            ui.waker().wake();
        }
        match reset {
            Some(Page::General) => {
                self.reset_general(ui, tabs);
                return;
            }
            Some(Page::Editor) => editing = EditorSettings::default(),
            Some(Page::Keys) => self.panel.key_click = Some(KeyClick::Reset),
            _ => {}
        }
        self.finish_shortcut(ui);
        if general.look != self.look {
            self.apply_look(ui, general.look);
        }
        if editing != tabs.editing {
            if let Some(root) = &self.root
                && let Err(err) = store::save_editor(root, editing, tabs.editing)
            {
                write_warning(
                    ui,
                    "编辑器设置未保存，已保留原值",
                    &root.join(config::NAME),
                    err,
                );
            } else {
                tabs.editing = editing;
                ui.request_repaint();
            }
        }
        if general.history != self.history {
            if let Some(root) = &self.root
                && let Err(err) = config::update(root, |data| data.history = general.history)
            {
                write_warning(
                    ui,
                    "历史版本设置未保存，已保留原值",
                    &root.join(config::NAME),
                    err,
                );
            } else {
                self.history = general.history;
                ui.request_repaint();
            }
        }
        if general.trash != tabs.trash {
            self.apply_trash(ui, &mut tabs.trash, general.trash);
        }
        if tabs.images != general.images {
            if let Some(root) = &self.root
                && let Err(err) = store::save_images(root, &general.images, &tabs.images)
            {
                write_warning(
                    ui,
                    "图片设置未保存，已保留原值",
                    &root.join(config::NAME),
                    err,
                );
                return;
            }
            tabs.images = general.images;
            ui.request_repaint();
        }
    }
}

impl Panel {
    fn pick_directory(
        &mut self,
        ui: &mut Ui<'_>,
        key: &'static str,
        title: &str,
        dir: Option<&Path>,
    ) {
        let mut picker = FileDialog::open_folder().title(title);
        if let Some(dir) = dir {
            picker = picker.directory(dir);
        }
        #[cfg(windows)]
        if workflow::window_handle(ui).is_some() {
            self.picker = Some((key, picker));
            ui.request_repaint();
            return;
        }
        ui.show_file_dialog(key, picker);
    }

    fn receive_directory(&mut self, ui: &mut Ui<'_>, key: &str) -> Option<PathBuf> {
        let mut outcome = workflow::chosen_path(ui, key);
        #[cfg(windows)]
        if self.picker.as_ref().is_some_and(|(id, _)| *id == key)
            && let Some((_, picker)) = self.picker.take()
        {
            outcome = Some(workflow::show_system_dialog(ui, &picker));
        }
        match outcome {
            Some(Ok(dir)) => dir,
            Some(Err(())) => {
                ui.toast("无法打开系统文件夹选择器，请重试。").warning();
                None
            }
            None => None,
        }
    }

    fn show(
        &mut self,
        ui: &mut Ui<'_>,
        general: &mut General,
        editing: &mut EditorSettings,
        data: Option<(&Path, Edition)>,
    ) -> Option<Page> {
        #[cfg(windows)]
        if self.caption_scale != ui.scale_factor() && caption::install(ui) {
            self.caption_scale = ui.scale_factor();
        }
        let colors = Palette::get(ui);
        let scale = ui.theme().text_scale;
        let width = ui.window_size().0;
        let sidebar = (width * 0.215)
            .clamp(168., 206.)
            .max((144. * scale).min(width * 0.34));
        let theme = settings_theme(ui.theme(), colors);
        if let Some(mark) = &self.highlight {
            if ui.elapsed() >= mark.until {
                self.highlight = None;
            } else {
                ui.request_repaint_after(mark.until - ui.elapsed());
            }
        }
        let reset = ui.column().fill().bg(colors.paper).children(|ui| {
            title_bar(ui);
            ui.with_theme(theme, |ui| {
                ui.row().fill().children(|ui| {
                    ui.column()
                        .w(sidebar)
                        .h_fill()
                        .bg(colors.chrome)
                        .px(12)
                        .pt(15)
                        .children(|ui| {
                            self.navigation(ui, &general.images);
                        });
                    ui.column().w(1).h_fill().bg(colors.line);
                    // 先限定内容区宽度，避免大字模式下控件的初始测量撑开固定标题。
                    ui.column()
                        .w((width - sidebar - 1.).max(0.))
                        .h_fill()
                        .children(|ui| self.page_content(ui, general, editing, data))
                })
            })
        });
        #[cfg(windows)]
        if self.page == Page::About {
            if let Some((_, edition)) = data {
                self.association_prompt(ui, edition);
            }
        } else {
            self.association = None;
        }
        reset
    }

    fn page_content(
        &mut self,
        ui: &mut Ui<'_>,
        general: &mut General,
        editing: &mut EditorSettings,
        data: Option<(&Path, Edition)>,
    ) -> Option<Page> {
        let root = data.map(|(path, _)| path);
        let searching = !self.query.trim().is_empty();
        let (title, modified) = if searching {
            ("搜索结果", false)
        } else {
            match self.page {
                Page::General => ("常规", *general != General::defaults(root)),
                Page::Editor => ("编辑器", *editing != EditorSettings::default()),
                Page::Keys => ("快捷键", keys::modified(ui)),
                Page::About => ("关于 Fenlune", false),
            }
        };
        let mut reset = None;
        page_heading(ui, title, modified.then_some(|| reset = Some(self.page)));
        ui.key((self.page, searching, self.group), |ui| {
            scroll_content(ui, |ui| {
                if searching {
                    self.results(ui, &general.images);
                    return;
                }
                match self.page {
                    Page::General => self.general(ui, general),
                    Page::Editor => self.editor(ui, editing, root),
                    Page::Keys => self.shortcuts(ui),
                    Page::About => {
                        about(ui);
                        #[cfg(windows)]
                        self.association_row(ui, data.map(|(_, edition)| edition));
                        #[cfg(windows)]
                        self.update_row(ui, data);
                    }
                }
            });
        });
        reset
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, images: &Settings) {
        let colors = Palette::get(ui);
        let composing = !ui.input().preedit.is_empty();
        let navigating = !composing
            && self.capture.is_none()
            && self.font_picker.is_none()
            && !ui.is_dialog_open(history::HELP)
            && !ui.dialog_dismissed(history::HELP);
        #[cfg(windows)]
        let navigating = navigating && !ui.is_dialog_open(association::PROMPT);
        let find = navigating && ui.shortcut_pressed(Shortcut::command('f'));
        let escape = navigating && ui.key_pressed(Key::Escape);
        let search = Icon::SEARCH.bitmap(ui, colors.muted);
        let slot = (!self.query.is_empty()).then(|| Icon::X.bitmap(ui, colors.muted.alpha(0.)));
        let mut clear = false;
        let field = ui.stack().w_fill().children(|ui| {
            let response = ui
                .text_input(&mut self.query)
                .icon(&search)
                .when_some(slot.as_ref(), |input, icon| input.icon_end(icon))
                .aria_label("搜索设置")
                .placeholder("搜索设置")
                .response();
            if slot.is_some() {
                let y = (ui.theme().control_height - ui.theme().control_height_sm) / 2.;
                clear = Icon::X
                    .small_button(ui, "清空搜索")
                    .absolute()
                    .right(3)
                    .top(y)
                    .clicked();
            }
            response
        });
        if find {
            ui.focus(&field);
            ui.select_text(&field, 0..self.query.len());
        }
        if escape && self.query.is_empty() {
            ui.request_close();
        } else if clear || escape {
            ui.replace_text(&field, 0..self.query.len(), "");
            ui.focus(&field);
        }
        if field.submitted()
            && !composing
            && !self.query.trim().is_empty()
            && let Some((_, target)) = self.matches(images, ui.keymap()).first()
        {
            self.navigate(ui, *target);
        }
        ui.column().w_fill().pt(14).gap(3).children(|ui| {
            for (page, name, icon) in [
                (Page::General, "常规", Icon::SETTINGS_2),
                (Page::Editor, "编辑器", Icon::PENCIL),
                (Page::Keys, "快捷键", Icon::KEYBOARD),
                (Page::About, "关于", Icon::INFO),
            ] {
                if page == Page::About {
                    ui.column().w_fill().px(9).py(7).children(divider);
                }
                if self.nav_button(ui, page, name, icon) && !composing {
                    self.page = page;
                    self.query.clear();
                    self.highlight = None;
                    ui.request_repaint();
                }
            }
        });
    }

    fn nav_button(&self, ui: &mut Ui<'_>, page: Page, name: &str, icon: Icon) -> bool {
        let colors = Palette::get(ui);
        let height = ui.theme().control_height;
        let selected = self.query.trim().is_empty() && self.page == page;
        let fill = colors.chrome.mix(colors.brand, 0.14);
        ui.stack()
            .w_fill()
            .h(height)
            .rounded(7)
            .when(selected, |row| row.bg(fill))
            .children(|ui| {
                let clicked = ui.button("").w_fill().ghost().aria_label(name).clicked();
                ui.row().fill().items_center().px(10).gap(9).children(|ui| {
                    icon.show(ui, if selected { colors.brand } else { colors.muted });
                    ui.text(name)
                        .text_size(OPTION_SIZE)
                        .when(selected, |label| {
                            label.font_semibold().text_color(colors.brand)
                        });
                });
                clicked
            })
    }

    fn matches(&self, images: &Settings, map: &Keymap) -> Vec<(&'static str, Target)> {
        let term = self.query.trim().to_lowercase();
        let mut matches = Vec::new();
        for (label, words, target) in [
            (
                "界面主题",
                "常规 外观 浅色 深色 明暗 夜间 颜色 跟随系统 theme dark light",
                Target::Theme,
            ),
            (
                "界面字体",
                "常规 外观 字体 菜单 界面 UI font",
                Target::InterfaceFont,
            ),
            (
                "正文字体",
                "常规 外观 字体 笔记 编辑 阅读 body font",
                Target::BodyFont,
            ),
            (
                "等宽字体",
                "常规 外观 字体 代码 源码 monospace font",
                Target::MonoFont,
            ),
            (
                "正文字号",
                "常规 外观 字体 文字 大小 字体大小 阅读 编辑 缩放 font size",
                Target::Size,
            ),
            (
                "快速调节字号",
                "常规 外观 字体 大小 快速调整字体大小 鼠标 滚轮 Ctrl 触摸板 触控板 捏合 手势 缩放 zoom",
                Target::WheelZoom,
            ),
            (
                "截图保存位置",
                "常规 图片与截图 随文稿存放 assets 粘贴 绝对路径 相对路径",
                Target::Location,
            ),
            (
                "统一目录",
                "常规 图片与截图 保存位置 路径 选择文件夹",
                Target::Directory,
            ),
            (
                "网络图片",
                "常规 图片与截图 联网 隐私 远程 可见时自动加载 点击后加载 手动下载",
                Target::RemoteImages,
            ),
            (
                "删除方式",
                "常规 文件与回收站 默认删除方式 系统回收站 fenlune 永久删除 delete trash",
                Target::DeleteMethod,
            ),
            (
                "删除前确认",
                "常规 文件与回收站 确认删除文件 不再询问 删除提示 confirm delete",
                Target::ConfirmDelete,
            ),
            (
                "Fenlune 回收站目录",
                "常规 文件与回收站 更改目录 选择文件夹 删除路径 trash",
                Target::TrashDirectory,
            ),
            (
                "历史版本 · 保留方式",
                "常规 快照 间隔 保留时间 分级保留 按固定时间保留 不保留 恢复 history",
                Target::History,
            ),
            (
                "默认打开视图",
                "编辑器 即时模式 源码视图 阅读视图 分栏模式 view",
                Target::DefaultView,
            ),
            (
                "正文宽度",
                "编辑器 排版 列宽 较窄 标准 较宽 随窗口 width",
                Target::BodyWidth,
            ),
            (
                "正文行距",
                "编辑器 排版 行高 紧凑 标准 宽松 spacing",
                Target::LineSpacing,
            ),
            ("使用制表符", "编辑器 空格 tab 缩进 indent", Target::UseTabs),
            (
                "制表符宽度",
                "编辑器 缩进宽度 空格 tab indent",
                Target::Indent,
            ),
            (
                "自动配对 Markdown 符号",
                "编辑器 符号自动配对 格式 标记 反引号 代码块 pair",
                Target::AutoPair,
            ),
            (
                "回车延续列表和引用",
                "编辑器 自动续写 任务列表 有序列表 无序列表 enter",
                Target::ContinueLists,
            ),
            #[cfg(windows)]
            (
                "Markdown 文件关联",
                "关于 .md markdown 文档图标 打开方式 默认应用 重新登记 取消登记",
                Target::Association,
            ),
            #[cfg(windows)]
            (
                "自动更新",
                "关于 检查更新 下载 版本 稳定版 github update",
                Target::Update,
            ),
            ("关于 Fenlune", "版本 平台 框架 界面图标", Target::About),
        ] {
            if !label.to_lowercase().contains(&term) && !words.contains(&term) {
                continue;
            }
            // 随文稿存放时目录行不可见，跳转到可以切回统一目录的控件。
            let item = match (target, images.location) {
                (Target::Directory, Location::Assets) => ("截图保存位置", Target::Location),
                _ => (label, target),
            };
            if !matches.contains(&item) {
                matches.push(item);
            }
        }
        // 完整组合键精确比较，避免 Ctrl+T 同时匹配 Ctrl+Tab。
        let chord = if term.contains('+') {
            Shortcut::parse(&term.replace(' ', "").replace('+', "-"))
        } else {
            None
        };
        for group in Group::ALL {
            for binding in group.bindings() {
                let name = binding.label();
                let shortcut = binding.resolve(map);
                let found = match chord {
                    Some(key) => shortcut == Some(key),
                    None => {
                        name.contains(&term)
                            || format!("快捷键 {}", group.label()).contains(&term)
                            || shortcut
                                .is_some_and(|key| key.to_string().to_lowercase().contains(&term))
                    }
                };
                if found {
                    matches.push((name, Target::Binding(binding)));
                }
            }
        }
        matches
    }

    fn results(&mut self, ui: &mut Ui<'_>, images: &Settings) {
        let matches = self.matches(images, ui.keymap());
        if matches.is_empty() {
            let muted = Palette::get(ui).muted;
            ui.text("没有找到匹配的设置或快捷键").text_color(muted);
        }
        for (name, target) in matches {
            let hint = match target {
                _ if target.page() == Page::About => "关于".to_owned(),
                Target::Binding(binding) => binding
                    .key(ui)
                    .map_or_else(|| "未设置".to_owned(), |key| key.to_string()),
                _ if target.page() == Page::Editor => "编辑器".to_owned(),
                _ => "常规".to_owned(),
            };
            if result_button(ui, name, &hint) {
                self.navigate(ui, target);
            }
        }
    }

    fn navigate(&mut self, ui: &mut Ui<'_>, target: Target) {
        self.query.clear();
        self.page = target.page();
        if let Target::Binding(binding) = target {
            self.group = binding.group();
        }
        let duration = Duration::from_millis(1600);
        self.highlight = Some(Highlight {
            target,
            until: ui.elapsed() + duration,
            reveal: true,
        });
        ui.clear_focus();
        ui.request_repaint();
    }

    fn highlighted(&self, target: Target) -> bool {
        self.highlight.as_ref().is_some_and(|h| h.target == target)
    }

    fn reveal(&mut self, ui: &mut Ui<'_>, target: Target, row: &Response) {
        if let Some(mark) = &mut self.highlight
            && mark.target == target
            && mark.reveal
        {
            // 首帧还没有内容区实测宽度，窄窗改为上下排列后再定位整行。
            if row.rect().h == 0. {
                ui.request_repaint();
                return;
            }
            ui.scroll_into_view(row);
            mark.reveal = false;
        }
    }
}

fn settings_theme(base: Theme, colors: Palette) -> Theme {
    let theme = base.with_font_size(12).with_accent(colors.brand);
    Theme {
        control_height: theme.control_height - 2.,
        row_height: theme.row_height - 2.,
        border: colors.edge,
        border_strong: colors.edge,
        selection: colors.paper.mix(colors.brand, 0.16),
        ..theme
    }
}

fn segment_theme(ui: &Ui<'_>) -> Theme {
    let colors = Palette::get(ui);
    Theme {
        muted: colors.mist,
        surface: colors.paper.mix(colors.brand, 0.19),
        foreground: colors.ink.mix(colors.brand, 0.72),
        ..ui.theme()
    }
}

fn content_padding(ui: &Ui<'_>) -> f32 {
    if ui.window_size().0 < 840. { 19. } else { 32. }
}

fn scroll_content(ui: &mut Ui<'_>, draw: impl FnOnce(&mut Ui<'_>)) {
    let content = ui.theme();
    // CPUI 滚动条使用容器的前景色，内部文字仍使用原来的明暗配色。
    let scroll = Theme {
        foreground: content.accent,
        ..content
    };
    let padding = content_padding(ui);
    ui.with_theme(scroll, |ui| {
        ui.scroll()
            .fill()
            .items_center()
            .px(padding)
            .pb(23)
            .children(|ui| {
                ui.with_theme(content, |ui| {
                    ui.column().w_fill().max_w(810).children(draw);
                });
            });
    });
}

fn title_bar(ui: &mut Ui<'_>) {
    let colors = Palette::get(ui);
    ui.row()
        .w_fill()
        .h(chrome::CAPTION)
        .items_center()
        .bg(colors.chrome)
        .drag_window()
        .children(|ui| {
            ui.row().w(chrome::WINDOW_CONTROLS_WIDTH);
            ui.spacer();
            ui.text("设置").text_size(12).font_semibold();
            ui.spacer();
            chrome::window_controls(ui);
        });
    divider(ui);
}

fn result_button(ui: &mut Ui<'_>, name: &str, hint: &str) -> bool {
    let colors = Palette::get(ui);
    let stacked = ui.available_width() < 285. * ui.theme().text_scale;
    let height = ui.theme().control_height * if stacked { 2. } else { 1. };
    ui.stack().w_fill().h(height).children(|ui| {
        let theme = Theme {
            control_height: height,
            ..ui.theme()
        };
        let clicked = ui.with_theme(theme, |ui| {
            ui.button("")
                .w_fill()
                .ghost()
                .aria_label(name)
                .aria_description(hint)
                .clicked()
        });
        ui.row()
            .fill()
            .items_center()
            .px(10)
            .gap(10)
            .children(|ui| {
                if stacked {
                    ui.column().w_fill().children(|ui| {
                        ui.text(name).text_size(OPTION_SIZE);
                        ui.text(hint).text_size(HINT_SIZE).text_color(colors.muted);
                    });
                } else {
                    ui.text(name).text_size(OPTION_SIZE);
                    ui.spacer();
                    ui.text(hint).text_size(HINT_SIZE).text_color(colors.muted);
                }
                Icon::CHEVRON_RIGHT.show(ui, colors.muted);
            });
        clicked
    })
}

fn heading(ui: &mut Ui<'_>, text: &str) {
    ui.row().w_fill().pb(9).children(|ui| {
        ui.text(text).text_size(14).font_semibold();
    });
}

fn page_heading(ui: &mut Ui<'_>, title: &str, reset: Option<impl FnOnce()>) {
    let padding = content_padding(ui);
    ui.column()
        .w_fill()
        .px(padding)
        .pt(18)
        .pb(12)
        .items_center()
        .children(|ui| {
            let height = ui.theme().control_height_sm;
            ui.row()
                .w_fill()
                .max_w(810)
                .min_h(height)
                .items_center()
                .children(|ui| {
                    ui.text(title).text_size(16).font_semibold();
                    let Some(reset) = reset else { return };
                    ui.spacer();
                    let label = format!("恢复{title}默认值");
                    let clicked = if ui.available_width() < 230. * ui.theme().text_scale {
                        Icon::ROTATE_CCW.small_button(ui, &label).clicked()
                    } else {
                        let icon = Icon::ROTATE_CCW.bitmap(ui, Palette::get(ui).muted);
                        ui.button("恢复默认值")
                            .small()
                            .ghost()
                            .icon(&icon)
                            .aria_label(label)
                            .clicked()
                    };
                    if clicked {
                        reset();
                    }
                });
        });
}

fn divider(ui: &mut Ui<'_>) {
    let line = Palette::get(ui).line;
    ui.row().w_fill().h(1).bg(line);
}

fn group(ui: &mut Ui<'_>, draw: impl FnOnce(&mut Ui<'_>)) {
    let colors = Palette::get(ui);
    let background = if ui.theme().is_dark() {
        colors.chrome
    } else {
        colors.paper.mix(colors.chrome, 0.7)
    };
    ui.column()
        .w_fill()
        .px(17)
        .rounded(10)
        .bg(background)
        .children(draw);
}

fn about(ui: &mut Ui<'_>) {
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "Windows x64".to_owned(),
        ("windows", "aarch64") => "Windows ARM64".to_owned(),
        (system, arch) => format!("{system} · {arch}"),
    };
    let colors = Palette::get(ui);
    group(ui, |ui| {
        for (name, value) in [
            ("当前版本", env!("CARGO_PKG_VERSION")),
            ("运行平台", &platform),
            ("界面框架", "CPUI"),
            ("界面图标", "Lucide"),
        ] {
            if name != "当前版本" {
                divider(ui);
            }
            ui.row().w_fill().min_h(55).items_center().children(|ui| {
                ui.text(name).text_size(OPTION_SIZE);
                ui.spacer();
                ui.text(value).text_size(HINT_SIZE).text_color(colors.muted);
            });
        }
    });
}
