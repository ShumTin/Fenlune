use std::path::PathBuf;

use cpui::{App, Appearance, IconName, Key, Shortcut, Ui, Window};

use crate::chrome::{self, TitleAction};
use crate::editor::View;
use crate::sidebar::{SideAction, Sidebar};
use crate::style::Palette;
use crate::tabs::{Tab, Tabs};
use crate::workflow::{self, Command, Flow};

const SIDEBAR: f32 = 210.0;
const NARROW: f32 = 700.0;

enum DocumentAction {
    View(View),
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
    pub(crate) tabs: Tabs,
    pub(crate) flow: Flow,
    pub(crate) sidebar: Sidebar,
    collapsed: bool,
    floating: bool,
    focus: bool,
    composing: bool,
    pending: Option<DocumentAction>,
    font_size: i32,
}

impl Default for Fenlune {
    fn default() -> Self {
        Self {
            tabs: Tabs::default(),
            flow: Flow::Idle,
            sidebar: Sidebar::default(),
            collapsed: false,
            floating: false,
            focus: false,
            composing: false,
            pending: None,
            font_size: 16,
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

    pub(crate) fn show_files(&mut self, ui: &Ui<'_>) {
        self.focus = false;
        self.collapsed = false;
        self.floating = ui.window_size().0 < NARROW;
    }

    fn blocked(&self) -> bool {
        self.composing || !matches!(self.flow, Flow::Idle)
    }

    fn docked(&self, ui: &Ui<'_>) -> bool {
        !self.focus && !self.collapsed && ui.window_size().0 >= NARROW
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, action: TitleAction) {
        match action {
            TitleAction::File(command) => self.command(ui, command),
            TitleAction::Activate(id) => self.tabs.activate(id),
            TitleAction::Close(id) => self.close_tab(id),
            TitleAction::Move(from, to) => self.tabs.reorder(from, to),
            TitleAction::ToggleSidebar => {
                if ui.window_size().0 < NARROW {
                    self.floating = !self.floating;
                } else {
                    self.collapsed = !self.collapsed;
                }
                self.tabs.current_mut().editor.activate();
            }
        }
    }

    fn sidebar_action(&mut self, ui: &mut Ui<'_>, action: SideAction) {
        self.floating = false;
        match action {
            SideAction::Activate(id) => self.tabs.activate(id),
            SideAction::Open(path) => self.open(path),
            SideAction::ChooseFolder => self.command(ui, Command::Folder),
            SideAction::Jump(offset) => self.tabs.current_mut().editor.jump(offset),
            SideAction::Error(message) => self.flow = Flow::Notice(message),
        }
    }

    fn sidebar_panel(&mut self, ui: &mut Ui<'_>) -> Option<SideAction> {
        let colors = Palette::get(ui);
        ui.row()
            .w(SIDEBAR)
            .h_fill()
            .bg(colors.chrome)
            .children(|ui| {
                let result = ui.column().fill().children(|ui| {
                    let tab = self.tabs.current();
                    let tabs = self.tabs.pages.iter().map(Tab::info).collect::<Vec<_>>();
                    let action = self.sidebar.show(
                        ui,
                        &tabs,
                        tab.id,
                        &tab.document.source,
                        tab.revision,
                        tab.editor.caret(ui),
                    );
                    ui.row().w_fill().h(1).bg(colors.line);
                    ui.row()
                        .w_fill()
                        .h(31)
                        .px(10)
                        .items_center()
                        .children(|ui| {
                            self.settings(ui);
                            ui.spacer();
                            self.theme_button(ui);
                        });
                    action
                });
                ui.column().w(1).h_fill().bg(colors.line);
                result
            })
    }

    fn settings(&mut self, ui: &mut Ui<'_>) {
        let trigger = ui
            .button("写作设置")
            .icon(IconName::Settings)
            .icon_only()
            .small()
            .ghost()
            .tooltip("写作设置")
            .response();
        ui.popover(&trigger).w(210).children(|ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.text("正文字号");
                ui.spacer();
                if ui
                    .button("减小字号")
                    .icon(IconName::Minus)
                    .icon_only()
                    .small()
                    .ghost()
                    .tooltip("减小字号")
                    .disabled(self.font_size <= 12)
                    .clicked()
                {
                    self.font_size -= 1;
                }
                ui.text(self.font_size);
                if ui
                    .button("增大字号")
                    .icon(IconName::Plus)
                    .icon_only()
                    .small()
                    .ghost()
                    .tooltip("增大字号")
                    .disabled(self.font_size >= 24)
                    .clicked()
                {
                    self.font_size += 1;
                }
            });
        });
    }

    fn status(&mut self, ui: &mut Ui<'_>) {
        let docked = self.docked(ui);
        let colors = Palette::get(ui);
        let width = ui.available_width();
        ui.row().w_fill().h(1).bg(colors.line);
        ui.row()
            .w_fill()
            .h(31)
            .px(12)
            .gap(10)
            .items_center()
            .text_size(12)
            .text_color(colors.muted)
            .children(|ui| {
                if !docked {
                    self.settings(ui);
                    self.theme_button(ui);
                }
                let tab = self.tabs.current();
                if tab.document.dirty() {
                    ui.row().gap(6).items_center().children(|ui| {
                        ui.column().w(7).h(7).rounded_full().bg(colors.gold);
                        ui.text("未保存");
                    });
                } else if tab.document.path.is_none() {
                    ui.text("新文稿");
                } else {
                    ui.text("已保存");
                }
                ui.spacer();
                ui.text(format_args!("{} 字", tab.characters));
                if width >= 475. {
                    let (row, col) = tab.position(tab.editor.caret(ui));
                    ui.text(format_args!("行 {row}，列 {col}"));
                    ui.text(tab.document.encoding());
                }
                ui.text(tab.document.line_ending());
            });
    }

    fn writing_area(&mut self, ui: &mut Ui<'_>, previous: View) {
        let blocked = self.blocked();
        let mut enter_focus = false;
        if !self.focus {
            let line = Palette::get(ui).line;
            ui.column().w_fill().h(44).disabled(blocked).children(|ui| {
                let tab = self.tabs.current_mut();
                enter_focus = tab.editor.toolbar(ui, &tab.document.source);
                if tab.editor.view != previous && editing(ui) {
                    self.pending = Some(DocumentAction::View(tab.editor.view));
                    tab.editor.view = previous;
                }
            });
            ui.row().w_fill().h(1).bg(line);
        }
        // 显式固定编辑器的祖先键，导航栏的显隐和文稿排序都不能改变输入框身份。
        ui.key("pages", |ui| {
            ui.stack().fill().overflow_hidden().children(|ui| {
                let active = self.tabs.current().id;
                let theme = ui.theme().with_font_size(self.font_size);
                ui.with_theme(theme, |ui| {
                    for tab in &mut self.tabs.pages {
                        ui.key(tab.id, |ui| {
                            if tab.id == active {
                                if tab.editor.show(ui, &mut tab.document.source, previous) {
                                    tab.edited();
                                }
                            } else {
                                tab.editor.inactive(ui, &mut tab.document.source);
                            }
                        });
                    }
                });
            });
        });
        if self.focus {
            ui.row()
                .absolute()
                .top(4)
                .right(8)
                .disabled(blocked)
                .children(|ui| {
                    if ui
                        .button("退出专注")
                        .icon(IconName::Shrink)
                        .icon_only()
                        .ghost()
                        .tooltip("退出专注  Esc")
                        .clicked()
                    {
                        self.focus = false;
                        self.tabs.current_mut().editor.activate();
                    }
                });
        } else {
            self.status(ui);
        }
        if enter_focus && !blocked {
            self.focus = true;
            self.tabs.current_mut().editor.activate();
            ui.request_repaint();
        }
    }

    fn keyboard(&mut self, ui: &mut Ui<'_>) -> Option<DocumentAction> {
        if ui.shortcut_pressed(Shortcut::command(Key::Tab)) {
            ui.take_key(Key::Tab);
            return Some(DocumentAction::Cycle(1));
        } else if ui.shortcut_pressed(Shortcut::command(Key::Tab).shift()) {
            ui.take_key(Key::Tab);
            return Some(DocumentAction::Cycle(-1));
        } else if ui.key_pressed(Key::F11) || ui.shortcut_pressed(Shortcut::new(Key::F11)) {
            self.focus = !self.focus;
            self.floating = false;
            self.tabs.current_mut().editor.activate();
        } else if ui.key_pressed(Key::Escape) && (self.focus || self.floating) {
            self.focus = false;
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
        if self.pending.is_none() && ui.shortcut_pressed(Shortcut::command('e')) {
            self.pending = Some(DocumentAction::View(
                match self.tabs.current().editor.view {
                    View::Source | View::Live => View::Read,
                    View::Read => View::Source,
                },
            ));
        }
        if !editing(ui)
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
            // 视图需在布局前切换，其他操作等编辑器写回后再执行。
            DocumentAction::View(_) => {}
            DocumentAction::Quit => {
                if self.confirm_quit() {
                    ui.close_window();
                }
            }
            DocumentAction::Title(title) => self.navigation(ui, title),
            DocumentAction::Sidebar(side) => self.sidebar_action(ui, side),
            DocumentAction::Cycle(step) => self.tabs.cycle(step),
        }
    }

    fn workspace(&mut self, ui: &mut Ui<'_>) {
        let blocked = self.blocked();
        let narrow = ui.window_size().0 < NARROW;
        self.floating &= narrow && !self.focus;
        let docked = self.docked(ui);
        let previous = self.tabs.current().editor.view;
        // 即时段落在本轮提交文字，CPUI 在同帧下一轮才把修改写进全文。
        // 先让输入控件接收文字，避免切换、保存或关闭读到旧内容。
        let committing = editing(ui);
        self.prepare_view(ui);
        let mut title = None;
        let mut side = None;
        if !self.focus {
            let tabs = self.tabs.pages.iter().map(Tab::info).collect::<Vec<_>>();
            let width = if docked { SIDEBAR } else { 0. };
            title = ui
                .column()
                .w_fill()
                .h(41)
                .disabled(blocked)
                .children(|ui| chrome::title_bar(ui, &tabs, self.tabs.current().id, width));
        }
        ui.key("workspace", |ui| {
            ui.stack().fill().children(|ui| {
                ui.row().fill().children(|ui| {
                    if docked {
                        side = self.sidebar_panel(ui);
                    }
                    ui.key("writing", |ui| {
                        ui.column()
                            .fill()
                            .children(|ui| self.writing_area(ui, previous));
                    });
                });
                if self.floating {
                    let shade = ui.theme().scrim.alpha(0.12);
                    let (_, backdrop) = ui.row().fill().bg(shade).children_with_response(|_| {});
                    if !blocked && backdrop.clicked() {
                        self.floating = false;
                    }
                    ui.row()
                        .absolute()
                        .inset_y(0)
                        .left(0)
                        .w(SIDEBAR)
                        .children(|ui| {
                            side = self.sidebar_panel(ui);
                        });
                }
            });
        });
        if !blocked
            && let Some(action) = self
                .pending
                .take()
                .or_else(|| title.map(DocumentAction::Title))
                .or_else(|| side.map(DocumentAction::Sidebar))
                .or_else(|| self.keyboard(ui))
        {
            if committing {
                self.pending = Some(action);
            } else {
                self.dispatch(ui, action);
            }
            ui.request_repaint();
        }
        let tab = self.tabs.current();
        let mark = if tab.document.dirty() { "● " } else { "" };
        ui.set_title(format_args!("{mark}{}", tab.name()));
    }

    fn theme_button(&mut self, ui: &mut Ui<'_>) {
        let (label, icon, appearance) = if ui.theme().is_dark() {
            ("切换到浅色", IconName::Sun, Appearance::Light)
        } else {
            ("切换到深色", IconName::Moon, Appearance::Dark)
        };
        if ui
            .button(label)
            .icon(icon)
            .icon_only()
            .small()
            .ghost()
            .tooltip(label)
            .clicked()
        {
            ui.set_appearance(appearance);
            self.tabs.current_mut().editor.activate();
            ui.request_repaint();
        }
    }
}

impl App for Fenlune {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.receive_path(ui);
        self.composing = !ui.input().preedit.is_empty();
        if self.composing {
            // CPUI 会在帧末用 Tab 移走焦点，组词时须保留候选框及输入目标。
            ui.take_key(Key::Tab);
        }
        ui.column().fill().children(|ui| self.workspace(ui));
        self.prompt(ui);
        self.save_pending(ui);
    }

    fn close_requested(&mut self, _: Window) -> bool {
        // Windows 可能先发关闭请求再重绘。留到编辑器消费完本轮输入后判断是否需要保存。
        if !self.blocked() && self.pending.is_none() {
            self.pending = Some(DocumentAction::Quit);
        }
        false
    }
}
