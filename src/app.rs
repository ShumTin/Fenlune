use std::path::PathBuf;

use cpui::{App, IconName, Shortcut, Ui, Window};

use crate::document::Document;
use crate::editor::{Editor, View};
use crate::workflow::{self, Command, Flow, Next};

#[derive(Default)]
pub(crate) struct Fenlune {
    pub(crate) document: Document,
    pub(crate) flow: Flow,
    generation: u64,
    pub(crate) editor: Editor,
}

impl Fenlune {
    pub(crate) fn start(path: Option<PathBuf>) -> Self {
        let mut app = Self::default();
        if let Some(path) = path {
            app.open(path);
        }
        app
    }

    pub(crate) fn open(&mut self, path: PathBuf) {
        match Document::open(&path) {
            Ok(document) => self.install(document),
            Err(err) => self.flow = Flow::Notice(format!("无法打开文档。\n{err}")),
        }
    }

    pub(crate) fn install(&mut self, document: Document) {
        self.generation += 1;
        self.editor = Editor::default();
        self.document = document;
        if self.document.mixed() {
            self.flow = Flow::Notice("检测到混合换行符。保存更改前将询问是否统一为 LF。".into());
        }
    }

    fn toolbar(&mut self, ui: &mut Ui<'_>) -> Option<Command> {
        let blocked = !matches!(self.flow, Flow::Idle) || !ui.input().preedit.is_empty();
        if !blocked && ui.shortcut_pressed(Shortcut::command('e')) {
            self.editor.view = match self.editor.view {
                View::Source | View::Live => View::Read,
                View::Read => View::Source,
            };
        }
        let name = self
            .document
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("未命名");
        let mark = if self.document.dirty() { "● " } else { "" };
        ui.set_title(format_args!("{mark}{name} — Fenlune"));
        ui.row()
            .w_fill()
            .px(12)
            .py(9)
            .gap(8)
            .items_center()
            .disabled(blocked)
            .children(|ui| {
                let mut action = workflow::file_menu(ui);
                if ui
                    .button("保存文档")
                    .icon(IconName::Save)
                    .icon_only()
                    .ghost()
                    .tooltip("保存  Ctrl+S")
                    .clicked()
                {
                    action = Some(Command::Save);
                }
                ui.column().w_fill().children(|ui| {
                    ui.text(format_args!("{mark}{name}"))
                        .font_semibold()
                        .truncate();
                });
                ui.segmented(&mut self.editor.view)
                    .aria_label("视图")
                    .children(|group| {
                        group.item(View::Source, "源码").icon(IconName::Edit);
                        group.item(View::Live, "即时").icon(IconName::Zap);
                        group.item(View::Read, "阅读").icon(IconName::Eye);
                    });
                action.filter(|_| !blocked)
            })
    }

    fn status(&self, ui: &mut Ui<'_>) {
        ui.row()
            .w_fill()
            .px(18)
            .py(7)
            .gap(14)
            .items_center()
            .children(|ui| {
                let hint = match self.editor.view {
                    View::Live => "点击段落编辑 · Shift+点击跨段选择",
                    _ => "Ctrl+E 切换源码与阅读",
                };
                ui.text(hint).text_sm().muted();
                ui.spacer();
                ui.text(self.document.encoding()).text_sm().muted();
                ui.text(self.document.line_ending()).text_sm().muted();
            });
    }
}

impl App for Fenlune {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.receive_path(ui);
        ui.column().fill().children(|ui| {
            let previous = self.editor.view;
            let action = self.toolbar(ui);
            ui.separator();
            ui.key(self.generation, |ui| {
                self.editor.show(ui, &mut self.document.source, previous);
            });
            if let Some(action) = action {
                self.command(ui, action);
                ui.request_repaint();
            }
            ui.separator();
            self.status(ui);
        });
        self.prompt(ui);
    }

    fn close_requested(&mut self, _: Window) -> bool {
        if !matches!(self.flow, Flow::Idle) {
            return false;
        }
        if self.document.dirty() {
            self.flow = Flow::Unsaved(Next::Close);
            return false;
        }
        true
    }
}
