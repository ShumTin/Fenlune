use std::path::PathBuf;

use cpui::{FileDialog, FileDialogOutcome, IconName, Shortcut, Ui};

use crate::app::Fenlune;
use crate::document::Document;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Command {
    New,
    Open,
    Save,
    SaveAs,
}

pub(crate) enum Next {
    Stay,
    New,
    Open(PathBuf),
    Close,
}

#[derive(Default)]
pub(crate) enum Flow {
    #[default]
    Idle,
    Picking(Picker),
    Unsaved(Next),
    Normalize(PathBuf, Next),
    Conflict(String, Next),
    Notice(String),
}

pub(crate) enum Picker {
    Open,
    Save(Next),
}

enum Choice {
    Accept,
    Discard,
    Cancel,
}

const PICKER: &str = "file-picker";
const PROMPT: &str = "file-prompt";

pub(crate) fn file_menu(ui: &mut Ui<'_>) -> Option<Command> {
    let items = [
        (
            Command::New,
            "新建",
            IconName::FilePlus,
            Shortcut::command('n'),
        ),
        (
            Command::Open,
            "打开…",
            IconName::FolderOpen,
            Shortcut::command('o'),
        ),
        (
            Command::Save,
            "保存",
            IconName::Save,
            Shortcut::command('s'),
        ),
        (
            Command::SaveAs,
            "另存为…",
            IconName::Files,
            Shortcut::command('s').shift(),
        ),
    ];
    let trigger = ui
        .button("文件")
        .icon_end(IconName::ChevronDown)
        .ghost()
        .response();
    let mut command = None;
    ui.popover(&trigger).w(222).children(|ui| {
        for (action, label, icon, shortcut) in items {
            if ui.menu_item(label).icon(icon).shortcut(shortcut).clicked() {
                command = Some(action);
            }
        }
    });
    command.or_else(|| {
        items
            .into_iter()
            .find(|item| ui.shortcut_pressed(item.3))
            .map(|item| item.0)
    })
}

impl Fenlune {
    pub(crate) fn command(&mut self, ui: &mut Ui<'_>, action: Command) {
        match action {
            Command::Open => self.pick(ui, Picker::Open),
            Command::New => self.replace(ui, Next::New),
            Command::Save => self.save(ui, Next::Stay),
            Command::SaveAs => self.pick(ui, Picker::Save(Next::Stay)),
        }
    }

    fn pick(&mut self, ui: &mut Ui<'_>, request: Picker) {
        let mut picker = match request {
            Picker::Open => FileDialog::open_file().title("打开文档"),
            Picker::Save(_) => {
                let name = self
                    .document
                    .path
                    .as_ref()
                    .and_then(|path| path.file_name())
                    .and_then(|name| name.to_str())
                    .unwrap_or("未命名.md");
                FileDialog::save_file().title("另存为").file_name(name)
            }
        };
        if let Some(parent) = self.document.path.as_ref().and_then(|path| path.parent()) {
            picker = picker.directory(parent);
        }
        ui.show_file_dialog(
            PICKER,
            picker
                .filter("Markdown", &["md", "markdown", "mdown"])
                .filter("所有文件", &["*"]),
        );
        self.flow = Flow::Picking(request);
    }

    pub(crate) fn receive_path(&mut self, ui: &mut Ui<'_>) {
        let Flow::Picking(_) = self.flow else { return };
        let Some(result) = ui.file_dialog_outcome(PICKER) else {
            return;
        };
        let flow = std::mem::take(&mut self.flow);
        match (flow, result) {
            (Flow::Picking(Picker::Open), FileDialogOutcome::Chosen([path])) => {
                self.replace(ui, Next::Open(path.clone()));
            }
            (Flow::Picking(Picker::Save(next)), FileDialogOutcome::Chosen([path])) => {
                self.check_format(ui, path.clone(), next);
            }
            (_, FileDialogOutcome::Cancelled) => {}
            _ => self.flow = Flow::Notice("无法打开系统文件选择器，请重试。".into()),
        }
    }

    fn replace(&mut self, ui: &mut Ui<'_>, next: Next) {
        if self.document.dirty() {
            self.flow = Flow::Unsaved(next);
        } else {
            self.proceed(ui, next);
        }
    }

    fn proceed(&mut self, ui: &mut Ui<'_>, next: Next) {
        match next {
            Next::Stay => {}
            Next::New => self.install(Document::default()),
            Next::Open(path) => self.open(path),
            Next::Close => ui.close_window(),
        }
    }

    fn save(&mut self, ui: &mut Ui<'_>, next: Next) {
        if let Some(path) = self.document.path.clone() {
            self.check_format(ui, path, next);
        } else {
            self.pick(ui, Picker::Save(next));
        }
    }

    fn check_format(&mut self, ui: &mut Ui<'_>, path: PathBuf, next: Next) {
        if self.document.mixed()
            && (self.document.dirty() || self.document.path.as_ref() != Some(&path))
        {
            self.flow = Flow::Normalize(path, next);
        } else {
            self.write(ui, path, next);
        }
    }

    fn write(&mut self, ui: &mut Ui<'_>, path: PathBuf, next: Next) {
        match self.document.save(&path) {
            Ok(()) => self.proceed(ui, next),
            Err(err) if err.is_conflict() => self.flow = Flow::Conflict(err.to_string(), next),
            Err(err) => self.flow = Flow::Notice(format!("保存失败，当前内容已保留。\n{err}")),
        }
    }

    pub(crate) fn prompt(&mut self, ui: &mut Ui<'_>) {
        let (title, message, confirm) = match &self.flow {
            Flow::Unsaved(_) => (
                "保存更改？",
                "文档有未保存的更改。如果不保存，这些更改将丢失。",
                "保存",
            ),
            Flow::Normalize(..) => (
                "统一换行符？",
                "该文档包含混合换行符。继续保存会将所有换行符统一为 LF。",
                "统一并保存",
            ),
            Flow::Conflict(reason, _) => ("已停止覆盖", reason.as_str(), "另存为…"),
            Flow::Notice(message) => ("Fenlune", message.as_str(), "知道了"),
            _ => return,
        };
        if !ui.is_dialog_open(PROMPT) {
            ui.open_dialog(PROMPT);
        }
        let choice = ui
            .dialog(PROMPT)
            .title(title)
            .children(|ui| {
                ui.text(message);
                ui.row().w_fill().gap(8).children(|ui| {
                    if matches!(self.flow, Flow::Unsaved(_))
                        && ui.button("不保存").ghost().clicked()
                    {
                        return Some(Choice::Discard);
                    }
                    ui.spacer();
                    if !matches!(self.flow, Flow::Notice(_))
                        && ui.button("取消").outline().clicked()
                    {
                        return Some(Choice::Cancel);
                    }
                    ui.button(confirm)
                        .primary()
                        .clicked()
                        .then_some(Choice::Accept)
                })
            })
            .flatten();
        if ui.dialog_dismissed(PROMPT) {
            self.flow = Flow::Idle;
        }
        let Some(choice) = choice else { return };
        ui.close_dialog(PROMPT);
        match (std::mem::take(&mut self.flow), choice) {
            (Flow::Unsaved(next), Choice::Discard) => self.proceed(ui, next),
            (Flow::Unsaved(next), Choice::Accept) => self.save(ui, next),
            (Flow::Normalize(path, next), Choice::Accept) => self.write(ui, path, next),
            (Flow::Conflict(_, next), Choice::Accept) => self.pick(ui, Picker::Save(next)),
            _ => {}
        }
        ui.request_repaint();
    }
}
