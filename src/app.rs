use std::path::{Path, PathBuf};

use cpui::{App, AppControl, Appearance, Font, Frame, Key, Rect, Ui, Waker, Window};

use crate::chrome::{self, SidebarLayout, TitleAction};
use crate::editor::title::{FileTitle, TitleState};
use crate::editor::{EditCommand, Editor, Gallery, ImageAction, ImageCache, PageMetrics, View};
use crate::sidebar::{FileAction, Section, SideAction, Sidebar, Splitter};
use crate::style::{Icon, Palette, STATUS_SIZE, ease_out, footer_height, popup, text_metrics};
use crate::tabs::{Tab, Tabs};
use crate::workflow::{self, CloseTarget, Flow};

pub(crate) use self::navigation::Directions;
use self::navigation::Navigation;
use self::recovery::Recovery;
use self::settings::Preferences;
use self::shortcuts::Binding;
use self::window::WindowState;
pub(crate) use fenlune::Edition;

pub(crate) mod config;
#[cfg(windows)]
mod icon;
mod navigation;
mod recovery;
mod settings;
pub(crate) mod shortcuts;
#[cfg(windows)]
mod update;
pub(crate) mod versions;
mod welcome;
mod window;

const NARROW: f32 = 700.0;
const STATUS_GAP: f32 = 10.;
const TOOLBAR_HEIGHT: f32 = 44.;
pub(crate) const INITIAL_SIZE: (f32, f32) = (1100., 780.);
pub(crate) const MIN_WINDOW_WIDTH: f32 = 440.;
pub(crate) const MIN_WINDOW_HEIGHT: f32 = 300.;

fn document_stats(ui: &mut Ui<'_>, tab: &Tab, state: &str, room: f32) {
    let font = Font::ui(ui.theme().text_size(STATUS_SIZE));
    let width = |text: &str| ui.font_system().measure(font, text).ceil();
    let count = format!("{} 字", tab.characters);
    let ending = tab.document.line_ending();
    // 保存状态、弹性空白、字数和换行方式之间有三处间距。放不下时优先显示保存警告。
    let free = room - width(state) - width(&count) - width(ending) - 3. * STATUS_GAP;
    if free < 0. {
        return;
    }
    let encoding = tab.document.encoding();
    let location = free - width(encoding) - 2. * STATUS_GAP;
    let position = if location > 0. {
        let (row, col) = tab.position(tab.editor.caret());
        let text = format!("行 {row}，列 {col}");
        (width(&text) <= location).then_some(text)
    } else {
        None
    };
    ui.spacer();
    ui.text(count);
    if let Some(text) = position {
        ui.text(text);
        ui.text(encoding);
    }
    ui.text(ending);
}

enum DocumentAction {
    Edit(EditCommand),
    OpenLink(String),
    OpenDropped(Vec<PathBuf>),
    View(View),
    FontSize(i32),
    ShowSidebar(Section),
    Quit,
    Cycle(isize),
    Title(TitleAction),
    Sidebar(SideAction),
}

fn editing(ui: &Ui<'_>) -> bool {
    let input = ui.input();
    !input.text.is_empty()
        || input.keys.iter().any(|k| {
            matches!(
                k,
                Key::Enter | Key::Cut | Key::Backspace | Key::Delete | Key::Undo | Key::Redo
            )
        })
}

pub(crate) struct Fenlune {
    pub(crate) edition: Edition,
    pub(crate) data_warning: Option<String>,
    config_warning: Option<String>,
    pub(crate) tabs: Tabs,
    pub(crate) flow: Flow,
    pub(crate) reveal: Option<workflow::Reveal>,
    pub(crate) delivery: workflow::Delivery,
    pub(crate) sidebar: Sidebar,
    recovery: Option<Recovery>,
    versions: versions::Versions,
    navigation: Navigation,
    images: ImageCache,
    sidebar_width: Splitter,
    pub(crate) window: WindowState,
    close_waker: Option<Waker>,
    collapsed: bool,
    floating: bool,
    composing: bool,
    pending: Option<DocumentAction>,
    title: FileTitle,
    preferences: Preferences,
    popups: popup::Popups,
}

impl Default for Fenlune {
    fn default() -> Self {
        Self {
            edition: Edition::default(),
            data_warning: None,
            config_warning: None,
            tabs: Tabs::default(),
            flow: Flow::Idle,
            reveal: None,
            delivery: workflow::Delivery::default(),
            sidebar: Sidebar::default(),
            recovery: None,
            versions: versions::Versions::default(),
            navigation: Navigation::default(),
            images: ImageCache::default(),
            sidebar_width: Splitter::new(210.),
            window: WindowState::default(),
            close_waker: None,
            collapsed: false,
            floating: false,
            composing: false,
            pending: None,
            title: FileTitle::default(),
            preferences: Preferences::default(),
            popups: popup::Popups::default(),
        }
    }
}

impl Fenlune {
    pub(crate) fn start(path: Option<PathBuf>) -> Self {
        let mut app = Self::default();
        if let Some(path) = path {
            app.open(path);
        }
        app
    }

    pub(crate) fn restore_local(&mut self, dir: &Path) {
        let loaded = config::load(dir);
        let data = loaded.config;
        self.preferences.load(dir, &mut self.tabs, &data);
        // 读取失败时不让空历史或默认窗口位置覆盖磁盘中的原始数据。
        let root = loaded.warning.is_none().then_some(dir);
        self.versions = versions::Versions::new(dir, root.map(|_| data.history));
        self.config_warning = loaded
            .warning
            .map(|error| format!("{}\n{error}", dir.join(config::NAME).display()));
        self.sidebar.restore_recent(root, data.recent);
        self.sidebar.restore_folders(root, data.folders);
        self.window.restore(root, data.window);
    }

    pub(crate) fn skip_trash_confirmation(&mut self, ui: &mut Ui<'_>) {
        let mut next = self.tabs.trash.clone();
        next.confirm = false;
        self.preferences.apply_trash(ui, &mut self.tabs.trash, next);
    }

    pub(crate) fn show_files(&mut self, ui: &Ui<'_>) {
        self.collapsed = false;
        self.floating = ui.window_size().0 < NARROW;
    }

    pub(crate) fn document_opened(&mut self) {
        self.floating = false;
        if let Some(path) = &self.tabs.current().document.path {
            self.sidebar.opened(path);
        }
    }

    fn blocked(&self) -> bool {
        self.composing || !matches!(self.flow, Flow::Idle)
    }

    fn docked(&self, ui: &Ui<'_>) -> bool {
        !self.collapsed && ui.window_size().0 >= NARROW
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, action: TitleAction) {
        match action {
            TitleAction::File(command) => {
                self.floating = false;
                self.command(ui, command);
            }
            TitleAction::NewTab => self.tabs.new_tab(),
            TitleAction::Activate(id) => self.tabs.activate(id),
            TitleAction::Close(id) => self.close_tab(id),
            TitleAction::CloseAll => self.request_close_all(ui, CloseTarget::Tabs),
            TitleAction::Move(from, to) => self.tabs.reorder(from, to),
            TitleAction::ToggleSidebar => {
                if ui.window_size().0 < NARROW {
                    self.floating = !self.floating;
                } else {
                    self.collapsed = !self.collapsed;
                }
                if !self.floating {
                    self.tabs.current_mut().editor.activate();
                }
            }
        }
    }

    pub(crate) fn sidebar_action(&mut self, ui: &mut Ui<'_>, action: SideAction) {
        if !matches!(action, SideAction::Menu(_) | SideAction::Rename(..)) {
            self.floating = false;
        }
        match action {
            SideAction::Menu(entry) => self.flow = Flow::SidebarMenu(entry),
            SideAction::Rename(entry, focus) => {
                if let Err(err) = self.sidebar.begin_rename(entry, focus) {
                    self.flow = Flow::Notice(format!("无法重命名文件。\n{err}"));
                }
            }
            SideAction::Open(path) => self.open(path),
            SideAction::File(path, command) => {
                self.file_action(ui, path, command, workflow::FileReturn::Editor)
            }
            SideAction::Trash => self.open_trash(ui),
            SideAction::OpenFolder => self.command(ui, workflow::Command::Folder),
            SideAction::Create { folder, depth } => match self.tabs.create_in(&folder) {
                Ok(path) => {
                    if let Err(err) = self.sidebar.created(&path, depth) {
                        self.flow = Flow::Notice(format!("文件已创建，无法刷新文件夹。\n{err}"));
                    }
                }
                Err(err) => self.flow = Flow::Notice(format!("无法在该文件夹中新建文件。\n{err}")),
            },
            SideAction::Jump(offset) => self.follow(self.location(), Some(offset)),
            SideAction::Error(message) => self.flow = Flow::Notice(message),
        }
    }

    fn sidebar_content(&mut self, ui: &mut Ui<'_>) -> Option<SideAction> {
        let tab = self.tabs.current();
        let tabs = self.tabs.pages.iter().map(Tab::info).collect::<Vec<_>>();
        let action = self.sidebar.show(
            ui,
            &tabs,
            tab.id,
            || tab.editor.outline(&tab.document.source),
            tab.revision,
            tab.editor.caret(),
        );
        let line = Palette::get(ui).line;
        ui.row().w_fill().h(1).bg(line);
        let height = footer_height(ui) - 1.;
        let trash = ui
            .row()
            .w_fill()
            .h(height)
            .px(10)
            .items_center()
            .children(|ui| {
                self.settings(ui);
                ui.spacer();
                Icon::TRASH_2
                    .small_button(ui, "Fenlune 回收站")
                    .with(|b| b.sidebar_size())
                    .disabled(self.blocked())
                    .clicked()
            });
        trash.then_some(SideAction::Trash).or(action)
    }

    fn sidebar_panel(&mut self, ui: &mut Ui<'_>, width: f32, shown: f32) -> Option<SideAction> {
        let colors = Palette::get(ui);
        let open = self.docked(ui) || self.floating;
        ui.row()
            .w(shown)
            .h_fill()
            .bg(colors.chrome)
            .overflow_hidden()
            .disabled(!open)
            .children(|ui| {
                // 滑动时只改变露出的宽度。列表、标题和按钮始终按完整侧栏排版。
                let result = ui
                    .column()
                    .absolute()
                    .right(1)
                    .inset_y(0)
                    .w(width - 1.)
                    .children(|ui| self.sidebar_content(ui));
                ui.column()
                    .absolute()
                    .right(0)
                    .inset_y(0)
                    .w(1)
                    .bg(colors.line);
                result
            })
    }

    pub(crate) fn appearance(&self) -> Appearance {
        self.preferences.look.theme
    }

    fn settings(&mut self, ui: &mut Ui<'_>) {
        if Icon::SETTINGS
            .small_button(ui, Binding::Settings.hint(ui, "设置"))
            .with(|b| b.sidebar_size())
            .aria_label("设置")
            .disabled(self.blocked())
            .clicked()
        {
            self.open_settings(ui);
        }
    }

    pub(crate) fn open_settings(&mut self, ui: &mut Ui<'_>) {
        self.floating = false;
        self.tabs.current_mut().editor.activate();
        settings::open(ui);
    }

    fn status(&mut self, ui: &mut Ui<'_>, reveal: f32) {
        let colors = Palette::get(ui);
        let width = ui.available_width();
        // 齿轮随侧栏滑出后才移到状态栏，先逐渐为它让出空间。
        let gear = ((ui.theme().control_height_sm.min(30.) + STATUS_GAP) * (1. - reveal)).round();
        let reserved = if reveal > 0. { gear } else { 0. };
        let mut height = footer_height(ui) - 1.;
        if self.delivery.busy() {
            height = height.max(ui.theme().control_height_sm + 6.);
        }
        ui.row().w_fill().h(1).bg(colors.line);
        ui.row()
            .w_fill()
            .h(height)
            .pl(12. + reserved)
            .pr(12)
            .gap(STATUS_GAP)
            .items_center()
            .text_size(STATUS_SIZE)
            .text_color(colors.muted)
            .children(|ui| {
                if reveal == 0. {
                    self.settings(ui);
                }
                let tab = self.tabs.current();
                let failure = self
                    .recovery
                    .as_ref()
                    .filter(|r| tab.dirty_indicator && r.failed(tab.id));
                let state = if failure.is_some() {
                    "草稿备份失败，请手动保存"
                } else if tab.dirty_indicator {
                    "未保存"
                } else if tab.document.path.is_none() {
                    "新文稿"
                } else {
                    "已保存"
                };
                if tab.dirty_indicator {
                    ui.row().gap(6).items_center().children(|ui| {
                        ui.column().w(7).h(7).rounded_full().bg(colors.dirty);
                        let label = ui.text(state).truncate().response();
                        if let Some(dir) = failure.and_then(Recovery::directory) {
                            crate::style::tooltip(ui, &label, dir.display());
                        }
                    });
                } else {
                    ui.text(state);
                }
                if self.delivery.visible() {
                    if self.delivery.status(ui) && !tab.is_start() {
                        self.tabs.current_mut().editor.activate();
                    }
                    return;
                }
                let dot = if tab.dirty_indicator { 13. } else { 0. };
                let room = width - 24. - gear - dot;
                document_stats(ui, tab, state, room);
            });
    }

    fn editor_controls(&mut self, ui: &mut Ui<'_>, previous: View) {
        let blocked = self.blocked();
        let line = Palette::get(ui).line;
        ui.column()
            .w_fill()
            .h(TOOLBAR_HEIGHT)
            .disabled(blocked)
            .children(|ui| {
                let directions = self.navigation.directions(&self.tabs);
                let tab = self.tabs.current_mut();
                if let Some(command) = tab.editor.toolbar(ui, &tab.document, directions) {
                    self.pending = Some(DocumentAction::Title(TitleAction::File(command)));
                }
                if tab.editor.view != previous && editing(ui) {
                    self.pending = Some(DocumentAction::View(tab.editor.view));
                    tab.editor.view = previous;
                }
            });
        ui.row().w_fill().h(1).bg(line);
        let tab = self.tabs.current_mut();
        ui.key(("search", tab.id), |ui| {
            tab.editor
                .search_bar(ui, &tab.document.source, tab.revision, |ui| {
                    // 扣除标题栏、工具栏、状态栏和两条分隔线，至少保留一行命中正文。
                    let body = ui.theme().with_font_size(self.preferences.look.font_size);
                    ui.window_size().1
                        - chrome::HEIGHT
                        - TOOLBAR_HEIGHT
                        - footer_height(ui)
                        - 2.
                        - text_metrics(ui, body.font_size).1
                });
        });
    }

    fn writing_area(
        &mut self,
        ui: &mut Ui<'_>,
        previous: View,
        reveal: f32,
        slide_width: Option<f32>,
    ) {
        let start = self.tabs.current().is_start();
        self.title.prepare(self.tabs.current().title());
        if !start {
            self.editor_controls(ui, previous);
        }
        // 侧栏显隐和文稿排序都不能改变输入框身份。
        let (_, page) = ui.key("pages", |ui| {
            ui.stack()
                .when(!start, |stack| stack.font(crate::style::BODY))
                .fill()
                .overflow_hidden()
                .children_with_response(|ui| {
                    if start {
                        self.start_page(ui, reveal);
                    }
                    let active = self.tabs.current().id;
                    let theme = ui.theme().with_font_size(self.preferences.look.font_size);
                    ui.with_theme(theme, |ui| {
                        for tab in self.tabs.pages.iter_mut().filter(|tab| !tab.is_start()) {
                            ui.key(tab.id, |ui| {
                                if tab.id == active {
                                    tab.editor.settings = self.tabs.editing;
                                    let (source, base) = tab.document.editor_parts();
                                    let mut gallery =
                                        Gallery::new(&mut self.images, base, tab.editor.view);
                                    if let Some(change) = tab.editor.show(
                                        ui,
                                        source,
                                        previous,
                                        PageMetrics {
                                            body_font: self.preferences.look.fonts.body_kind(),
                                            slide_width,
                                        },
                                        &mut self.title,
                                        &mut gallery,
                                    ) {
                                        self.navigation.edited(tab, &change);
                                        tab.apply_edit(change);
                                    }
                                } else if self.tabs.previous == Some(tab.id) {
                                    tab.editor.keep_layout(ui);
                                } else {
                                    tab.editor.inactive(ui);
                                }
                            });
                        }
                    });
                })
        });
        if !start && !self.blocked() && !self.floating {
            self.preferences.wheel_zoom(ui, &page);
        }
        if !start || self.delivery.visible() {
            self.status(ui, reveal);
        }
    }

    fn keyboard(&mut self, ui: &mut Ui<'_>) -> Option<DocumentAction> {
        let tab = self.tabs.current();
        if self.title.state == TitleState::Idle && tab.editor.accepts_shortcut(ui) {
            if Binding::Image.pressed(ui) {
                return Some(DocumentAction::Title(TitleAction::File(
                    workflow::Command::InsertImage,
                )));
            }
            if let Some(command) = Editor::shortcut(ui) {
                return Some(DocumentAction::Edit(command));
            }
        }
        if Binding::Sidebar.pressed(ui) {
            return Some(DocumentAction::Title(TitleAction::ToggleSidebar));
        }
        if Binding::Files.pressed(ui) {
            return Some(DocumentAction::ShowSidebar(Section::Files));
        }
        if Binding::Outline.pressed(ui) && !tab.is_start() {
            return Some(DocumentAction::ShowSidebar(Section::Outline));
        }
        if Binding::CloseAll.pressed(ui) {
            return Some(DocumentAction::Title(TitleAction::CloseAll));
        }
        if Binding::CopyPath.pressed(ui)
            && let Some(path) = &tab.document.path
        {
            return Some(DocumentAction::Sidebar(SideAction::File(
                path.clone(),
                FileAction::CopyPath,
            )));
        }
        if !tab.is_start()
            && let Some(size) = self.preferences.zoom_shortcut(ui)
        {
            return Some(DocumentAction::FontSize(size));
        }
        if Binding::NewTab.pressed(ui)
            || self.tabs.current().is_start() && Binding::StartTab.pressed(ui)
        {
            return Some(DocumentAction::Title(TitleAction::NewTab));
        } else if Binding::NextTab.pressed(ui) {
            ui.take_key(Key::Tab);
            return Some(DocumentAction::Cycle(1));
        } else if Binding::PreviousTab.pressed(ui) {
            ui.take_key(Key::Tab);
            return Some(DocumentAction::Cycle(-1));
        } else if ui.key_pressed(Key::Escape) && self.floating {
            self.floating = false;
            self.tabs.current_mut().editor.activate();
        } else {
            return workflow::shortcut(ui).map(|cmd| DocumentAction::Title(TitleAction::File(cmd)));
        }
        ui.request_repaint();
        None
    }

    fn prepare_view(&mut self, ui: &mut Ui<'_>) {
        if self.blocked() {
            return;
        }
        if self.pending.is_none() && self.title.state == TitleState::Idle {
            // 文件名和浮动侧栏先处理退出键，避免下层查找栏抢走焦点并提交改名。
            if !self.floating && ui.key_pressed(Key::Escape) {
                self.tabs.current_mut().editor.dismiss_search(ui);
            }
            self.pending = self
                .take_navigation_shortcut(ui)
                .map(|command| DocumentAction::Title(TitleAction::File(command)))
                .or_else(|| {
                    self.tabs
                        .current()
                        .editor
                        .take_input_shortcut(ui)
                        .map(DocumentAction::Edit)
                });
        }
        if self.pending.is_none()
            && !self.tabs.current().is_start()
            && let Some(view) = self.tabs.current().editor.view.shortcut(ui)
        {
            self.pending = Some(DocumentAction::View(view));
        }
        if !editing(ui)
            && !self.tabs.current().editor.pending_input
            && let Some(action) = self.pending.as_ref()
        {
            ui.clear_focus();
            if let DocumentAction::View(view) = action {
                self.tabs.current_mut().editor.view = *view;
            }
        }
    }

    fn dispatch(&mut self, ui: &mut Ui<'_>, action: DocumentAction) {
        match action {
            DocumentAction::Edit(command) => {
                let tab = self.tabs.current_mut();
                tab.editor.execute(ui, &tab.document.source, command);
            }
            // 视图需在布局前切换，其他操作等编辑器写回后再执行。
            DocumentAction::View(_) => {}
            DocumentAction::FontSize(size) => self.preferences.set_font_size(ui, size),
            DocumentAction::ShowSidebar(section) => {
                self.sidebar.section = section;
                self.show_files(ui);
            }
            DocumentAction::Quit => self.request_close_all(ui, CloseTarget::Window),
            DocumentAction::Title(title) => self.navigation(ui, title),
            DocumentAction::Sidebar(side) => self.sidebar_action(ui, side),
            DocumentAction::OpenLink(address) => self.open_link(ui, address),
            DocumentAction::OpenDropped(paths) => self.open_dropped(ui, paths),
            DocumentAction::Cycle(step) => self.tabs.cycle(step),
        }
    }

    fn finish_title(&mut self, ui: &mut Ui<'_>) {
        let state = std::mem::take(&mut self.title.state);
        if state == TitleState::Idle {
            return;
        }
        if state != TitleState::Blur {
            ui.clear_focus();
            self.tabs.current_mut().editor.activate();
        }
        ui.request_repaint();
        if state == TitleState::Cancel || self.title.text == self.tabs.current().title() {
            return;
        }
        let before = self.tabs.current().document.path.clone();
        if let Err(err) = self.tabs.rename_current(&self.title.text) {
            self.flow = Flow::Notice(format!("无法修改文件名。\n{err}"));
        } else if let (Some(from), Some(to)) = (before, &self.tabs.current().document.path) {
            self.sidebar.renamed(&from, to);
        }
    }

    fn workspace(&mut self, ui: &mut Ui<'_>) {
        let blocked = self.blocked();
        let narrow = ui.window_size().0 < NARROW;
        self.floating &= narrow;
        let docked = self.docked(ui);
        let renaming = self.sidebar.prepare_rename();
        let previous = self.tabs.current().editor.view;
        // 即时段落在本轮提交文字，CPUI 在同帧下一轮才把修改写进全文。
        // 先让输入控件接收文字，避免切换、保存或关闭读到旧内容。
        let committing = editing(ui) || self.tabs.current().editor.pending_input;
        if !renaming {
            self.prepare_view(ui);
        }
        let mut side = None;
        let tabs = self.tabs.pages.iter().map(Tab::info).collect::<Vec<_>>();
        // 固定侧栏给正文保留应用的最小宽度，浮动侧栏留出点击关闭的区域。
        let room = ui.window_size().0.floor() - if narrow { 48. } else { MIN_WINDOW_WIDTH };
        let limits = 164.0..=room.max(164.);
        let width = self.sidebar_width.shown(&limits);
        // 窗口跨过窄窗边界时直接采用新布局，只有主动开关侧栏才滑动。
        let reveal = ui.animate_with(
            ("sidebar", narrow),
            f32::from(docked || self.floating),
            ease_out(0.2),
        );
        let shown = (width * reveal).round();
        let slide_width =
            (!narrow && shown > 0. && shown < width).then_some(ui.window_size().0 - width);
        let sidebar = if narrow {
            SidebarLayout::Floating
        } else {
            SidebarLayout::Docked(width)
        };
        let title = ui
            .column()
            .w_fill()
            .h(chrome::HEIGHT)
            .disabled(blocked)
            .children(|ui| chrome::title_bar(ui, &tabs, self.tabs.current().id, sidebar, reveal));
        ui.key("workspace", |ui| {
            ui.stack().fill().children(|ui| {
                ui.row().fill().children(|ui| {
                    if !narrow && shown > 0. {
                        side = self.sidebar_panel(ui, width, shown);
                    }
                    ui.key("writing", |ui| {
                        // 浮动侧栏挡住正文时，Tab 只在可操作的控件之间移动。
                        ui.column()
                            .fill()
                            .disabled(self.floating)
                            .children(|ui| self.writing_area(ui, previous, reveal, slide_width));
                    });
                });
                if narrow && shown > 0. {
                    let shade = ui.theme().scrim.alpha(0.12 * reveal);
                    let (_, backdrop) = ui.row().fill().bg(shade).children_with_response(|_| {});
                    if !blocked && backdrop.clicked() {
                        self.floating = false;
                        self.tabs.current_mut().editor.activate();
                    }
                    ui.row()
                        .absolute()
                        .inset_y(0)
                        .left(0)
                        .w(shown)
                        .children(|ui| {
                            side = self.sidebar_panel(ui, width, shown);
                        });
                }
            });
        });
        if reveal == 1. && (docked || self.floating) {
            let top = if docked { 0. } else { chrome::HEIGHT };
            ui.column()
                .absolute()
                .left(width - 4.)
                .top(top)
                .bottom(0)
                .w(7)
                .disabled(blocked)
                .children(|ui| self.sidebar_width.horizontal(ui, limits));
        }
        self.sidebar.finish_rename(ui, &mut self.tabs);
        let image = self.tabs.current_mut().editor.image_action.take();
        let link = self.tabs.current_mut().editor.open_link.take();
        let naming = renaming || self.title.state != TitleState::Idle;
        if !blocked && let Some(action) = image {
            if !naming || !matches!(action, ImageAction::Drop(..)) {
                self.handle_image(ui, action);
            }
        } else if !blocked {
            let action = self
                .pending
                .take()
                .or_else(|| title.map(DocumentAction::Title))
                .or_else(|| side.map(DocumentAction::Sidebar))
                .or_else(|| link.map(DocumentAction::OpenLink))
                .or_else(|| if renaming { None } else { self.keyboard(ui) })
                .or_else(|| {
                    // 编辑区已优先接收图片。文稿和文件夹等本帧正文写回后再打开。
                    (!naming && !ui.dropped_files().is_empty())
                        .then(|| DocumentAction::OpenDropped(ui.dropped_files().to_vec()))
                });
            // 先处理旧标签的名称，再切页或用新名称打开保存对话框。
            if self.title.state != TitleState::Editing || action.is_some() {
                self.finish_title(ui);
            }
            if !self.blocked()
                && let Some(action) = action
            {
                if committing {
                    self.pending = Some(action);
                } else {
                    self.dispatch(ui, action);
                }
                ui.request_repaint();
            }
        }
        let tab = self.tabs.current();
        let mark = if tab.dirty_indicator { "● " } else { "" };
        ui.set_title(format_args!("{mark}{}", tab.name()));
    }
}

impl App for Fenlune {
    fn update(&mut self, app: &mut AppControl<'_>) {
        if !app.windows().contains(&Window::MAIN) {
            app.quit();
            return;
        }
        self.close_waker.get_or_insert_with(|| app.waker());
        if self.preferences.browse_history {
            app.focus_window(Window::MAIN);
        }
        // 最小化时 CPUI 暂停绘制。从任务栏关闭时恢复窗口，让编辑器处理输入和保存提示。
        if matches!(self.pending, Some(DocumentAction::Quit))
            && app.is_window_minimized(Window::MAIN)
        {
            app.focus_window(Window::MAIN);
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.poll(&self.tabs);
        }
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.popups = popup::show(ui, |ui| self.show(ui));
    }

    fn paint(&mut self, tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.popups.paint(tag, frame, rect);
    }

    fn close_requested(&mut self, window: Window) -> bool {
        if window == settings::window_id() {
            self.preferences.closed();
            return true;
        }
        // Windows 可能先发关闭请求再重绘。留到编辑器消费完本轮输入后判断是否需要保存。
        if !self.blocked() && self.pending.is_none() {
            self.pending = Some(DocumentAction::Quit);
            if let Some(waker) = &self.close_waker {
                waker.wake();
            }
        }
        false
    }
}

impl Fenlune {
    fn show(&mut self, ui: &mut Ui<'_>) {
        self.preferences.sync_fonts(ui);
        #[cfg(windows)]
        icon::install(ui);
        if ui.keymap() != &self.preferences.keymap {
            ui.set_keymap(self.preferences.keymap.clone());
        }
        if ui.window() == settings::window_id() {
            #[cfg(windows)]
            if self.preferences.opening_picker()
                && let Some(recovery) = &mut self.recovery
            {
                recovery.checkpoint(&self.tabs);
            }
            let history = self.preferences.history;
            self.preferences.show(ui, &mut self.tabs, self.edition);
            if history != self.preferences.history {
                self.versions.configure(ui, self.preferences.history);
            }
            // 设置窗提交成功才更新主窗下载队列，切到手动时立即撤回尚未发出的请求。
            self.images.set_remote(self.tabs.images.remote);
            return;
        }
        #[cfg(windows)]
        self.preferences.poll_update(ui, self.edition);
        if let Some(reason) = self.data_warning.take() {
            ui.toast("本机数据读写已暂停，请手动保存文稿")
                .description(reason)
                .warning();
        }
        if let Some(reason) = self.config_warning.take() {
            ui.toast("无法读取设置，已保留原文件")
                .description(reason)
                .warning();
        }
        self.versions.poll(ui);
        self.window.observe(ui);
        if self.tabs.pages.iter().all(Tab::is_start) {
            self.images = ImageCache::default();
        } else {
            self.images.set_remote(self.tabs.images.remote);
            self.images.poll();
        }
        if let Some(recovery) = &mut self.recovery {
            recovery.poll(&self.tabs);
            // 系统对话框会进入自己的消息循环，先把待写入的恢复副本交给后台线程。
            #[cfg(windows)]
            if matches!(self.flow, Flow::SystemDialog(..)) {
                recovery.checkpoint(&self.tabs);
            }
        }
        self.receive_path(ui);
        self.check_recovery();
        self.composing = !ui.input().preedit.is_empty();
        if !self.blocked() && std::mem::take(&mut self.preferences.browse_history) {
            self.show_current_history(ui);
        }
        let viewing = matches!(self.flow, Flow::Preview(_));
        if self.composing || viewing {
            // CPUI 会在帧末处理 Tab，避免组词或查看原图时把焦点移到别的输入框。
            ui.take_key(Key::Tab);
        }
        // 原图可以铺满窗口。先截住退出键，避免同时收起下面的查找栏或图片标记。
        let escape = viewing && ui.take_key(Key::Escape);
        ui.column().fill().children(|ui| {
            self.workspace(ui);
            #[cfg(windows)]
            self.default_reminder(ui);
        });
        self.images.finish_frame();
        if let Flow::Preview(preview) = &mut self.flow
            && (escape || ui.key("image-preview", |ui| preview.show(ui)))
        {
            self.flow = Flow::Idle;
            self.tabs.current_mut().editor.activate();
            ui.request_repaint();
        }
        if let Some(link) = self.tabs.current_mut().editor.link.take() {
            self.flow = Flow::Link(link);
        }
        // 等当前弹窗和输入法组词结束，避免后台错误覆盖用户正在处理的操作。
        if (!self.blocked() || matches!(self.flow, Flow::Trash(_)))
            && let Some(result) = self.reveal.as_ref().and_then(|task| task.poll(ui))
        {
            self.reveal = None;
            if let Err(message) = result {
                if matches!(self.flow, Flow::Trash(_)) {
                    ui.toast(message).warning();
                } else {
                    self.flow = Flow::Notice(message);
                }
            }
        }
        if !self.blocked() {
            self.poll_delivery(ui);
        }
        self.prompt(ui);
        self.save_pending(ui);
        self.sidebar.report_storage_errors(ui);
        if let Some(recovery) = &mut self.recovery {
            recovery.update(ui, &self.tabs);
        }
    }
}
