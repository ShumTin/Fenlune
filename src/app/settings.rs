use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::Duration;

use cpui::{FileDialog, Key, Keymap, Options, Response, Shortcut, Theme, Ui, Window};

use crate::chrome;
use crate::document::images::{Location, Settings};
use crate::editor::EditorSettings;
use crate::file::trash::TrashSettings;
use crate::style::{Families, Icon, Palette, ease_out, popup};
use crate::tabs::Tabs;
use crate::workflow;

use self::general::Draft;
use self::keys::{Capture, KeyClick};
use self::store::{Look, MAX_FONT, MIN_FONT};
use super::config::{self, Config};
use super::shortcuts::{self, Binding, Group};
use super::window::{Placement, initial_bounds};
use super::{Edition, versions};

mod about;
#[cfg(windows)]
mod association;
#[cfg(windows)]
mod caption;
#[cfg(windows)]
mod default_app;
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
const INLINE_WIDTH: f32 = 450.;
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
    Appearance,
    Editor,
    Keys,
    Files,
    Images,
    History,
    About,
}

impl Page {
    const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Editor,
        Self::Keys,
        Self::Files,
        Self::Images,
        Self::History,
        Self::About,
    ];

    fn title(self) -> &'static str {
        match self {
            Self::Appearance => "外观",
            Self::Editor => "编辑器",
            Self::Keys => "快捷键",
            Self::Files => "文件与链接",
            Self::Images => "图片",
            Self::History => "历史版本",
            Self::About => "关于",
        }
    }

    fn matches_title(self, term: &str) -> bool {
        self.title().contains(term)
            || matches!(
                (self, term),
                (Self::Files, "文件管理") | (Self::Images, "图片与截图")
            )
    }

    fn icon(self) -> Icon {
        match self {
            Self::Appearance => Icon::SETTINGS_2,
            Self::Editor => Icon::PENCIL,
            Self::Keys => Icon::KEYBOARD,
            Self::Files => Icon::FOLDER,
            Self::Images => Icon::IMAGE,
            Self::History => Icon::HISTORY,
            Self::About => Icon::INFO,
        }
    }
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
    ShowFileTitle,
    BodyWidth,
    LineSpacing,
    AutoPair,
    ContinueLists,
    Binding(Binding),
    #[cfg(windows)]
    Association,
    #[cfg(windows)]
    DefaultApp,
    #[cfg(windows)]
    CheckUpdate,
    #[cfg(windows)]
    Update,
    About,
    #[cfg(windows)]
    Project,
    Framework,
    Icons,
    License,
}

impl Target {
    fn page(self) -> Page {
        match self {
            Self::Theme
            | Self::InterfaceFont
            | Self::BodyFont
            | Self::MonoFont
            | Self::Size
            | Self::WheelZoom => Page::Appearance,
            Self::Location | Self::Directory | Self::RemoteImages => Page::Images,
            Self::DeleteMethod | Self::ConfirmDelete | Self::TrashDirectory => Page::Files,
            Self::History | Self::Interval | Self::Lifetime => Page::History,
            Self::DefaultView
            | Self::ShowFileTitle
            | Self::BodyWidth
            | Self::LineSpacing
            | Self::AutoPair
            | Self::ContinueLists => Page::Editor,
            Self::Binding(..) => Page::Keys,
            #[cfg(windows)]
            Self::Association | Self::DefaultApp => Page::Files,
            #[cfg(windows)]
            Self::CheckUpdate | Self::Update | Self::Project => Page::About,
            Self::About | Self::Framework | Self::Icons | Self::License => Page::About,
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
    placement: Placement,
    page: Page,
    group: Group,
    query: String,
    key_query: String,
    highlight: Option<Highlight>,
    capture: Option<Capture>,
    font_picker: Option<fonts::Picker>,
    browse_history: bool,
    history_info: Option<Response>,
    license: Option<about::License>,
    key_error: Option<(Binding, String)>,
    key_click: Option<KeyClick>,
    opening: Option<workflow::Reveal>,
    #[cfg(windows)]
    association: Option<Result<fenlune::integration::Status, String>>,
    #[cfg(windows)]
    default_app: default_app::DefaultApp,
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
    applied_fonts: Option<(Families, u64)>,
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
            applied_fonts: None,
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
            self.panel.default_app.muted = data.hide_default_prompt;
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
            #[cfg(windows)]
            default_app: {
                self.panel.default_app.visiting = false;
                std::mem::take(&mut self.panel.default_app)
            },
            ..Panel::default()
        };
    }

    #[cfg(windows)]
    pub(super) fn opening_picker(&self) -> bool {
        self.panel.picker.is_some()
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
        self.set_font_size(ui, font_size);
    }

    pub(super) fn zoom_shortcut(&self, ui: &Ui<'_>) -> Option<i32> {
        let current = self.look.font_size;
        if Binding::ZoomIn.pressed(ui) {
            Some((current + 1).min(MAX_FONT))
        } else if Binding::ZoomOut.pressed(ui) {
            Some((current - 1).max(MIN_FONT))
        } else if Binding::ZoomReset.pressed(ui) {
            Some(Look::default().font_size)
        } else {
            None
        }
    }

    pub(super) fn set_font_size(&mut self, ui: &mut Ui<'_>, font_size: i32) {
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
            #[cfg(windows)]
            if self.panel.page == Page::Files {
                self.panel.association = None;
            }
            if let Err(message) = result {
                ui.toast(message).warning();
            }
        }
        let mut draft = Draft {
            look: self.look.clone(),
            editing: tabs.editing,
            images: tabs.images.clone(),
            trash: tabs.trash.clone(),
            history: self.history,
        };
        if let Some(dir) = self.panel.receive_directory(ui, PICKER)
            && let Err(message) = draft.images.choose_directory(dir)
        {
            ui.toast(message).warning();
        }
        if let Some(dir) = self.panel.receive_directory(ui, TRASH_PICKER)
            && let Err(message) = draft.trash.choose_directory(dir)
        {
            ui.toast(message).warning();
        }
        self.panel.record_shortcut(ui);
        let data = self.root.as_deref().map(|root| (root, edition));
        let reset = self.panel.show(ui, &mut draft, data);
        self.font_dialog(ui, &mut draft.look.fonts);
        self.panel.history_help(ui);
        self.panel.license_dialog(ui);
        if std::mem::take(&mut self.panel.browse_history) {
            self.browse_history = true;
            ui.waker().wake();
        }
        match reset {
            Some(Page::Appearance) => draft.look = Look::default(),
            Some(Page::Editor) => draft.editing = EditorSettings::default(),
            Some(Page::Keys) => self.panel.key_click = Some(KeyClick::Reset),
            Some(Page::Files) => {
                draft.reset_trash(ui, self.root.as_deref());
                #[cfg(windows)]
                self.save_default_reminder(ui, false);
            }
            Some(Page::Images) => {
                draft.images = self
                    .root
                    .as_deref()
                    .map(Settings::defaults)
                    .unwrap_or_default();
            }
            Some(Page::History) => draft.history = versions::Settings::default(),
            Some(Page::About) | None => {}
        }
        self.finish_shortcut(ui);
        if draft.look != self.look {
            self.apply_look(ui, draft.look);
        }
        if draft.editing != tabs.editing {
            if let Some(root) = &self.root
                && let Err(err) = store::save_editor(root, draft.editing, tabs.editing)
            {
                write_warning(
                    ui,
                    "编辑器设置未保存，已保留原值",
                    &root.join(config::NAME),
                    err,
                );
            } else {
                tabs.editing = draft.editing;
                ui.request_repaint();
            }
        }
        if draft.history != self.history {
            if let Some(root) = &self.root
                && let Err(err) = config::update(root, |data| data.history = draft.history)
            {
                write_warning(
                    ui,
                    "历史版本设置未保存，已保留原值",
                    &root.join(config::NAME),
                    err,
                );
            } else {
                self.history = draft.history;
                ui.request_repaint();
            }
        }
        if draft.trash != tabs.trash {
            self.apply_trash(ui, &mut tabs.trash, draft.trash);
        }
        if tabs.images != draft.images {
            if let Some(root) = &self.root
                && let Err(err) = store::save_images(root, &draft.images, &tabs.images)
            {
                write_warning(
                    ui,
                    "图片设置未保存，已保留原值",
                    &root.join(config::NAME),
                    err,
                );
                return;
            }
            tabs.images = draft.images;
            ui.request_repaint();
        }
    }
}

impl Panel {
    fn track_opening(&mut self, ui: &mut Ui<'_>, task: Result<workflow::Reveal, String>) {
        match task {
            Ok(task) => self.opening = Some(task),
            Err(message) => {
                ui.toast(message).warning();
            }
        }
    }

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
        draft: &mut Draft,
        data: Option<(&Path, Edition)>,
    ) -> Option<Page> {
        self.placement.observe(ui);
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
                            self.navigation(ui, draft);
                        });
                    ui.column().w(1).h_fill().bg(colors.line);
                    let page = self.query.trim().is_empty().then_some(self.page);
                    let opacity = page_opacity(ui, page);
                    // 先限定内容区宽度，避免大字模式下控件的初始测量撑开固定标题。
                    ui.column()
                        .w((width - sidebar - 1.).max(0.))
                        .h_fill()
                        .opacity(opacity)
                        .children(|ui| self.page_content(ui, draft, data))
                })
            })
        });
        #[cfg(windows)]
        if self.page == Page::Files {
            if let Some((_, edition)) = data {
                self.association_prompt(ui, edition);
            }
        } else {
            self.association = None;
            self.default_app.visiting = false;
        }
        reset
    }

    fn page_content(
        &mut self,
        ui: &mut Ui<'_>,
        draft: &mut Draft,
        data: Option<(&Path, Edition)>,
    ) -> Option<Page> {
        let root = data.map(|(path, _)| path);
        let searching = !self.query.trim().is_empty();
        let title = if searching {
            "搜索结果"
        } else {
            self.page.title()
        };
        let modified = !searching
            && match self.page {
                Page::Appearance => draft.look != Look::default(),
                Page::Editor => draft.editing != EditorSettings::default(),
                Page::Keys => keys::modified(ui),
                Page::Files => {
                    let changed =
                        draft.trash != root.map(TrashSettings::defaults).unwrap_or_default();
                    #[cfg(windows)]
                    let changed = changed || self.default_app.muted;
                    changed
                }
                Page::Images => draft.images != root.map(Settings::defaults).unwrap_or_default(),
                Page::History => draft.history != versions::Settings::default(),
                Page::About => false,
            };
        let mut reset = None;
        if searching || self.page != Page::About {
            page_heading(ui, title, modified.then_some(|| reset = Some(self.page)));
        }
        let filter = (self.page == Page::Keys && !searching).then(|| {
            self.shortcut_filters(ui);
            (self.group, self.key_query.clone())
        });
        ui.key((self.page, searching, filter), |ui| {
            scroll_content(ui, |ui| {
                if searching {
                    self.results(ui, draft);
                    return;
                }
                match self.page {
                    Page::Appearance => self.appearance(ui, &mut draft.look),
                    Page::Editor => self.editor(ui, &mut draft.editing),
                    Page::Keys => self.shortcuts(ui),
                    Page::Files => {
                        #[cfg(windows)]
                        {
                            self.association_row(ui, data.map(|(_, edition)| edition));
                            ui.row().h(21);
                        }
                        self.trash_settings(ui, &mut draft.trash);
                    }
                    Page::Images => self.image_settings(ui, &mut draft.images),
                    Page::History => self.history_settings(ui, &mut draft.history),
                    Page::About => self.about(ui, data),
                }
                if root.is_none() && self.page != Page::About {
                    let muted = Palette::get(ui).muted;
                    ui.text("本机数据目录不可用，偏好仅在本次运行中生效。")
                        .text_size(HINT_SIZE)
                        .text_color(muted)
                        .w_fill();
                }
            });
        });
        reset
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, draft: &Draft) {
        let composing = !ui.input().preedit.is_empty();
        let navigating = !composing
            && self.capture.is_none()
            && self.font_picker.is_none()
            && self.license.is_none()
            && !ui.is_dialog_open(history::HELP)
            && !ui.dialog_dismissed(history::HELP);
        #[cfg(windows)]
        let navigating = navigating && !ui.is_dialog_open(association::PROMPT);
        let find = navigating && ui.shortcut_pressed(Shortcut::command('f'));
        let escape = navigating && ui.key_pressed(Key::Escape);
        let (field, clear) = search_input(ui, &mut self.query, "搜索设置", "搜索设置", "清空搜索");
        if find {
            ui.focus(&field);
            ui.select_text(&field, 0..self.query.len());
        }
        if escape && self.query.is_empty() {
            if self.page == Page::Keys && !self.key_query.is_empty() {
                self.key_query.clear();
            } else {
                ui.request_close();
            }
        } else if clear || escape {
            ui.replace_text(&field, 0..self.query.len(), "");
            ui.focus(&field);
        }
        if field.submitted()
            && !composing
            && !self.query.trim().is_empty()
            && let Some((_, target)) = self.matches(draft, ui.keymap()).first()
        {
            self.navigate(ui, *target);
        }
        self.page_links(ui);
    }

    fn page_links(&mut self, ui: &mut Ui<'_>) {
        let theme = ui.theme();
        let colors = Palette::get(ui);
        let compact = ui.window_size().1 < 128. + 12. * theme.control_height;
        // 高缩放下工作区可能比最小窗口还矮，先省去分隔线和留白，保留分类的点击高度。
        let show_dividers = ui.window_size().1 >= MIN.1;
        let height = if compact {
            // 最小窗口配合 225% 文字时也要完整显示最后一项。
            (theme.control_height - 4.).clamp(30., 38.)
        } else {
            theme.control_height + 6.
        };
        let gap = if compact { 1. } else { 3. };
        let pad = if compact { 3. } else { 9. };
        let start = if compact { 8. } else { 14. };
        let composing = !ui.input().preedit.is_empty();
        let nav_theme = Theme {
            control_height: height,
            ..theme
        };
        ui.scroll().fill().children(|ui| {
            ui.column().w_fill().pt(start).gap(gap).children(|ui| {
                let mut top = start;
                let mut selected = start;
                let pages = Page::ALL.map(|page| {
                    if !compact && matches!(page, Page::Appearance | Page::Files) {
                        let (label, header) = if page == Page::Appearance {
                            ("写作偏好", height - 8.)
                        } else {
                            ("文件与数据", height + 8.)
                        };
                        ui.row().h(header).px(10).pb(4).items_end().children(|ui| {
                            ui.text(label).text_color(colors.muted);
                        });
                        top += header + gap;
                    } else if show_dividers && matches!(page, Page::About | Page::Files) {
                        ui.column().w_fill().px(9).py(pad).children(divider);
                        top += 2. * pad + 1. + gap;
                    }
                    let current = self.query.trim().is_empty() && self.page == page;
                    let clicked = ui.with_theme(nav_theme, |ui| {
                        ui.button("")
                            .w_fill()
                            .ghost()
                            .aria_label(page.title())
                            .when(current, |button| button.aria_description("当前分类"))
                            .clicked()
                    });
                    if clicked && !composing {
                        self.page = page;
                        self.query.clear();
                        self.key_query.clear();
                        self.highlight = None;
                        ui.request_repaint();
                    }
                    if self.page == page {
                        selected = top;
                    }
                    let y = top;
                    top += height + gap;
                    (page, y)
                });
                // 按钮先接收点击，再画移动底色和文字，避免选中底色覆盖字形。
                if self.query.trim().is_empty() {
                    let y = ui.key((compact, show_dividers, height.to_bits()), |ui| {
                        chrome::selection_position(ui, selected, top)
                    });
                    ui.row()
                        .absolute()
                        .inset_x(0)
                        .top(y)
                        .h(height)
                        .rounded(7)
                        .bg(colors.brand.alpha(0.14));
                }
                for (page, y) in pages {
                    self.nav_label(ui, page, y, height);
                }
            });
        });
    }

    fn nav_label(&self, ui: &mut Ui<'_>, page: Page, y: f32, height: f32) {
        let colors = Palette::get(ui);
        let selected = self.query.trim().is_empty() && self.page == page;
        ui.row()
            .absolute()
            .inset_x(0)
            .top(y)
            .h(height)
            .items_center()
            .pl(10)
            .pr(3)
            .gap(10)
            .children(|ui| {
                let color = if selected { colors.brand } else { colors.muted };
                page.icon()
                    .show_sized(ui, color, (ui.theme().font_size + 4.).min(22.));
                ui.text(page.title())
                    .text_size(OPTION_SIZE)
                    .truncate()
                    .when(selected, |label| label.text_color(colors.brand));
            });
    }

    fn matches(&self, draft: &Draft, map: &Keymap) -> Vec<(&'static str, Target)> {
        let term = self.query.trim().to_lowercase();
        let mut matches = Vec::new();
        let lifetime = match draft.history.policy {
            versions::Policy::Tiered => "最长保留时间",
            versions::Policy::Fixed => "保留时间",
        };
        for (label, words, target) in [
            (
                "界面主题",
                "浅色 深色 明暗 夜间 颜色 跟随系统 theme dark light",
                Target::Theme,
            ),
            ("界面字体", "菜单 界面 ui font", Target::InterfaceFont),
            ("正文字体", "笔记 编辑 阅读 body font", Target::BodyFont),
            ("等宽字体", "代码 源码 monospace font", Target::MonoFont),
            (
                "正文字号",
                "字体 文字 大小 字体大小 阅读 编辑 字号与缩放 正文预览 字体预览 font size",
                Target::Size,
            ),
            (
                "快速调节字号",
                "字体 大小 快速调整字体大小 鼠标 滚轮 ctrl 触摸板 触控板 捏合 手势 字号与缩放 zoom",
                Target::WheelZoom,
            ),
            (
                "默认打开视图",
                "打开与输入 即时模式 源码视图 阅读视图 分栏模式 view",
                Target::DefaultView,
            ),
            (
                "自动配对 Markdown 符号",
                "打开与输入 符号自动配对 格式 标记 反引号 代码块 pair",
                Target::AutoPair,
            ),
            (
                "回车延续列表和引用",
                "打开与输入 自动续写 任务列表 有序列表 无序列表 enter",
                Target::ContinueLists,
            ),
            (
                "显示文件名",
                "正文排版 文稿标题 内联标题 双击 重命名 文件名 title",
                Target::ShowFileTitle,
            ),
            (
                "正文宽度",
                "正文排版 列宽 较窄 标准 较宽 随窗口 width",
                Target::BodyWidth,
            ),
            (
                "正文行距",
                "正文排版 行高 紧凑 标准 宽松 spacing",
                Target::LineSpacing,
            ),
            #[cfg(windows)]
            (
                "Markdown 文件关联",
                ".md markdown 文档图标 刷新图标 白纸图标 打开方式 右键菜单 重新登记 取消登记 windows",
                Target::Association,
            ),
            #[cfg(windows)]
            (
                "默认应用",
                ".md 默认程序 默认编辑器 设为默认 启动提醒 不再询问 windows",
                Target::DefaultApp,
            ),
            (
                "删除方式",
                "删除与回收站 默认删除方式 系统回收站 fenlune 永久删除 delete trash",
                Target::DeleteMethod,
            ),
            (
                "删除前确认",
                "删除与回收站 确认删除文件 不再询问 删除提示 confirm delete",
                Target::ConfirmDelete,
            ),
            (
                "Fenlune 回收站目录",
                "删除与回收站 更改目录 选择文件夹 删除路径 trash",
                Target::TrashDirectory,
            ),
            (
                "图片保存位置",
                "随文稿存放 assets 粘贴图片 粘贴截图 截图保存位置 绝对路径 相对路径",
                Target::Location,
            ),
            (
                "统一目录",
                "粘贴图片 粘贴截图 保存位置 路径 选择文件夹",
                Target::Directory,
            ),
            (
                "网络图片",
                "联网 加载与隐私 远程 可见时自动加载 点击后加载 手动下载",
                Target::RemoteImages,
            ),
            (
                "历史版本 · 保留方式",
                "快照与保留策略 分级保留 按固定时间保留 不保留 恢复 history",
                Target::History,
            ),
            ("快照间隔", "分钟 频率 interval", Target::Interval),
            (lifetime, "最长保留时间 快照期限 天数", Target::Lifetime),
            (
                "关于 Fenlune",
                "当前版本 复制版本号 运行平台 windows version",
                Target::About,
            ),
            #[cfg(windows)]
            (
                "检查更新",
                "版本更新 下载 稳定版 重试 update",
                Target::CheckUpdate,
            ),
            #[cfg(windows)]
            (
                "自动更新",
                "后台下载 退出后安装 自动检查 update",
                Target::Update,
            ),
            #[cfg(windows)]
            ("项目主页", "项目与致谢 github 仓库", Target::Project),
            ("界面框架", "项目与致谢 cpui", Target::Framework),
            ("界面图标", "项目与致谢 lucide", Target::Icons),
            (
                "开源许可",
                "项目与致谢 许可证 开源协议 品牌声明 名称与应用图标 修改版 署名 第三方声明 apache-2.0 apache license 2.0 notice",
                Target::License,
            ),
        ] {
            if !target.page().matches_title(&term)
                && !label.to_lowercase().contains(&term)
                && !words.contains(&term)
            {
                continue;
            }
            // 选项隐藏时，跳到能重新启用它的控件。
            let item = match target {
                Target::Directory if draft.images.location == Location::Assets => {
                    ("图片保存位置", Target::Location)
                }
                Target::Interval | Target::Lifetime if !draft.history.enabled => {
                    ("历史版本 · 保留方式", Target::History)
                }
                _ => (label, target),
            };
            if !matches.contains(&item) {
                matches.push(item);
            }
        }
        for binding in keys::matches(Group::All, &term, map) {
            matches.push((binding.label(), Target::Binding(binding)));
        }
        // 回车优先打开同名项，例如「复制」命令排在「复制版本号」的关联结果前。
        matches.sort_by_key(|(name, _)| !name.eq_ignore_ascii_case(&term));
        matches
    }

    fn results(&mut self, ui: &mut Ui<'_>, draft: &Draft) {
        let matches = self.matches(draft, ui.keymap());
        if matches.is_empty() {
            let muted = Palette::get(ui).muted;
            ui.text("没有找到匹配的设置或快捷键").text_color(muted);
        }
        for (name, target) in matches {
            let hint = match target {
                Target::Binding(binding) => binding
                    .key(ui)
                    .map_or_else(|| "未设置".to_owned(), |key| key.to_string()),
                _ => target.page().title().to_owned(),
            };
            if result_button(ui, target.page(), name, &hint) {
                self.navigate(ui, target);
            }
        }
    }

    fn navigate(&mut self, ui: &mut Ui<'_>, target: Target) {
        self.query.clear();
        self.key_query.clear();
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

// 只在换页和进出搜索结果时淡入。标题和内容保持原位，第一帧即可操作新页面。
fn page_opacity(ui: &mut Ui<'_>, page: Option<Page>) -> f32 {
    let previous = ui.local_mut("page", || page, |last| std::mem::replace(last, page));
    if previous != page {
        ui.animate_with("page", 0., ease_out(0.));
    }
    0.25 + 0.75 * ui.animate_with("page", 1., ease_out(0.12))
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

fn search_input(
    ui: &mut Ui<'_>,
    query: &mut String,
    label: &str,
    placeholder: &str,
    clear_label: &str,
) -> (Response, bool) {
    let colors = Palette::get(ui);
    let search = Icon::SEARCH.bitmap(ui, colors.muted);
    let slot = (!query.is_empty()).then(|| Icon::X.bitmap(ui, colors.muted.alpha(0.)));
    let mut clear = false;
    let field = ui.stack().w_fill().children(|ui| {
        let response = ui
            .text_input(query)
            .icon(&search)
            .when_some(slot.as_ref(), |input, icon| input.icon_end(icon))
            .aria_label(label)
            .placeholder(placeholder)
            .response();
        if slot.is_some() {
            let y = (ui.theme().control_height - ui.theme().control_height_sm) / 2.;
            clear = Icon::X
                .small_button(ui, clear_label)
                .absolute()
                .right(3)
                .top(y)
                .clicked();
        }
        response
    });
    (field, clear)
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

fn result_button(ui: &mut Ui<'_>, page: Page, name: &str, hint: &str) -> bool {
    let colors = Palette::get(ui);
    let stacked = ui.available_width() < 285. * ui.theme().text_scale;
    let height = ui.theme().control_height * if stacked { 2. } else { 1. } + 8.;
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
                    page.icon().show_sized(ui, colors.muted, 16.);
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
        ui.text(text).text_size(15).font_semibold();
    });
}

fn page_heading(ui: &mut Ui<'_>, title: &str, reset: Option<impl FnOnce()>) {
    let padding = content_padding(ui);
    let compact = ui.window_size().1 < 500.;
    ui.column()
        .w_fill()
        .px(padding)
        .pt(if compact { 16 } else { 21 })
        .pb(if compact { 13 } else { 18 })
        .items_center()
        .children(|ui| {
            let height = ui.theme().control_height_sm;
            ui.row()
                .w_fill()
                .max_w(810)
                .min_h(height)
                .items_center()
                .children(|ui| {
                    ui.text(title).text_size(20).font_semibold();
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

// 两个只读说明共用同一个弹窗，避免为每份正文重复生成整套弹窗布局代码。
fn information_dialog(
    ui: &mut Ui<'_>,
    key: &'static str,
    title: &str,
    button: &str,
    content: &mut dyn FnMut(&mut Ui<'_>),
) -> bool {
    let close = popup::dialog(ui, key, title).children(|ui| {
        content(ui);
        ui.row()
            .w_fill()
            .justify_end()
            .children(|ui| ui.button(button).primary().clicked())
    });
    if close == Some(true) || ui.dialog_dismissed(key) {
        ui.close_dialog(key);
        return true;
    }
    false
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
