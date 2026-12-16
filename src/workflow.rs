#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::ptr::{null, null_mut};

use cpui::{FileDialog, FileDialogOutcome, IconName, Shortcut, Ui};
#[cfg(windows)]
use windows_sys::Win32::System::Com::{CoInitialize, CoTaskMemFree, CoUninitialize};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName};

use crate::app::Fenlune;
use crate::chrome::TabInfo;
use crate::file::FileError;
use crate::reader::pdf;
use crate::tabs::Tab;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Command {
    New,
    Open,
    Folder,
    Save,
    SaveAs,
    Close,
    ExportPdf,
    Find,
    Replace,
    Reveal,
}

#[derive(Clone, Copy)]
pub(crate) enum CloseTarget {
    Tabs,
    Window,
}

#[derive(Clone, Copy)]
enum After {
    Stay,
    CloseTab,
    CloseAll(CloseTarget),
}

#[derive(Clone, Copy)]
pub(crate) struct Save {
    id: u64,
    after: After,
}

#[derive(Default)]
pub(crate) enum Flow {
    #[default]
    Idle,
    Picking(Picker),
    Unsaved(Save),
    Saving(Save),
    Normalize(PathBuf, Save),
    Conflict(String, Save),
    Notice(String),
}

pub(crate) enum Picker {
    Open,
    Folder,
    Save(Save),
    ExportPdf(u64),
}

enum Choice {
    Accept,
    Discard,
    Cancel,
}

const PICKER: &str = "file-picker";
const PROMPT: &str = "file-prompt";

#[cfg(windows)]
fn reveal(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("原文件已移动或不存在，无法在资源管理器中显示。".into());
    }
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut item = null_mut();
    // 只传入以零结尾的本地文件名，系统返回的标识列表在调用后释放。
    let status = unsafe {
        let init = CoInitialize(null());
        if init < 0 {
            return Err("无法初始化资源管理器。".into());
        }
        let parsed = SHParseDisplayName(name.as_ptr(), null_mut(), &mut item, 0, null_mut());
        let result = if parsed >= 0 && !item.is_null() {
            let opened = SHOpenFolderAndSelectItems(item, 0, null(), 0);
            CoTaskMemFree(item.cast());
            opened
        } else {
            parsed
        };
        CoUninitialize();
        result
    };
    if status < 0 {
        return Err(format!("无法在资源管理器中显示文件（{status:#x}）。"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn reveal(_: &Path) -> Result<(), String> {
    Err("此操作仅在 Windows 上可用。".into())
}

impl Command {
    fn enabled(self, tab: &TabInfo<'_>) -> bool {
        !tab.start || matches!(self, Self::New | Self::Open | Self::Folder | Self::Close)
    }
}

pub(crate) fn commands() -> [(Command, &'static str, IconName, Shortcut); 6] {
    [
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
            Command::Folder,
            "打开文件夹…",
            IconName::Folders,
            Shortcut::command('o').shift(),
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
        (
            Command::Close,
            "关闭标签",
            IconName::Close,
            Shortcut::command('w'),
        ),
    ]
}

pub(crate) fn shortcut(ui: &Ui<'_>) -> Option<Command> {
    if ui.shortcut_pressed(Shortcut::command('f')) {
        return Some(Command::Find);
    }
    if ui.shortcut_pressed(Shortcut::command('h')) {
        return Some(Command::Replace);
    }
    commands()
        .into_iter()
        .find(|item| ui.shortcut_pressed(item.3))
        .map(|item| item.0)
}

pub(crate) fn file_menu(ui: &mut Ui<'_>, tab: &TabInfo<'_>) -> Option<Command> {
    let trigger = ui
        .button("文件")
        .icon(IconName::Menu)
        .icon_only()
        .ghost()
        .small()
        .tooltip("文件")
        .response();
    let mut command = None;
    ui.dropdown_menu(&trigger).children(|ui| {
        for (action, label, icon, shortcut) in commands() {
            if ui
                .menu_item(label)
                .icon(icon)
                .shortcut(shortcut)
                .disabled(!action.enabled(tab))
                .clicked()
            {
                command = Some(action);
            }
        }
    });
    command
}

impl Fenlune {
    pub(crate) fn open(&mut self, path: PathBuf) {
        match self.tabs.open(&path) {
            Ok(opened) => {
                if opened.is_some_and(|tab| tab.document.mixed()) {
                    self.flow =
                        Flow::Notice("检测到混合换行符。保存更改前将询问是否统一为 LF。".into());
                }
                if let Some(path) = &self.tabs.current().document.path {
                    self.sidebar.opened(path);
                }
            }
            Err(err) => self.flow = Flow::Notice(format!("无法打开文档。\n{err}")),
        }
    }

    pub(crate) fn command(&mut self, ui: &mut Ui<'_>, action: Command) {
        if !action.enabled(&self.tabs.current().info()) {
            return;
        }
        let id = self.tabs.current().id;
        let save = Save {
            id,
            after: After::Stay,
        };
        match action {
            Command::Open => self.pick(ui, Picker::Open),
            Command::Folder => self.pick(ui, Picker::Folder),
            Command::New => self.tabs.new_draft(),
            Command::Save => self.flow = Flow::Saving(save),
            Command::SaveAs => self.pick(ui, Picker::Save(save)),
            Command::Close => self.close_tab(id),
            Command::Find => self.tabs.current_mut().editor.open_find(),
            Command::Replace => self.tabs.current_mut().editor.open_replace(),
            Command::ExportPdf => self.pick(ui, Picker::ExportPdf(id)),
            Command::Reveal => {
                if let Some(path) = &self.tabs.current().document.path
                    && let Err(message) = reveal(path)
                {
                    self.flow = Flow::Notice(message);
                }
            }
        }
    }

    pub(crate) fn close_tab(&mut self, id: u64) {
        let Some(tab) = self.tabs.get(id) else { return };
        if tab.document.dirty() {
            self.flow = Flow::Unsaved(Save {
                id,
                after: After::CloseTab,
            });
        } else {
            self.tabs.remove(id);
        }
    }

    pub(crate) fn request_close_all(&mut self, ui: &mut Ui<'_>, target: CloseTarget) {
        if let Some(task) = self.next_dirty(target) {
            self.flow = Flow::Unsaved(task);
        } else {
            self.finish_close_all(ui, target);
        }
    }

    fn finish_close_all(&mut self, ui: &mut Ui<'_>, target: CloseTarget) {
        match target {
            CloseTarget::Tabs => self.tabs.close_all(),
            CloseTarget::Window => ui.close_window(),
        }
    }

    fn next_dirty(&self, target: CloseTarget) -> Option<Save> {
        let tab = self.tabs.pages.iter().find(|tab| tab.document.dirty())?;
        Some(Save {
            id: tab.id,
            after: After::CloseAll(target),
        })
    }

    fn pick(&mut self, ui: &mut Ui<'_>, request: Picker) {
        let tab = match request {
            Picker::Save(task) => {
                let Some(tab) = self.tabs.get(task.id) else {
                    return;
                };
                tab
            }
            _ => self.tabs.current(),
        };
        let mut picker = match request {
            Picker::Open => FileDialog::open_file().title("打开文档"),
            Picker::Folder => FileDialog::open_folder().title("打开文件夹"),
            Picker::ExportPdf(_) => FileDialog::save_file()
                .title("导出为 PDF")
                .file_name(format!("{}.pdf", tab.title()))
                .filter("PDF", &["pdf"]),
            Picker::Save(_) => {
                let name = if tab.document.path.is_none() {
                    format!("{}.md", tab.name())
                } else {
                    tab.name().to_owned()
                };
                FileDialog::save_file().title("另存为").file_name(name)
            }
        };
        if let Some(parent) = tab.document.path.as_ref().and_then(|path| path.parent()) {
            picker = picker.directory(parent);
        }
        if matches!(request, Picker::Open | Picker::Save(_)) {
            picker = picker
                .filter("Markdown", &["md", "markdown", "mdown"])
                .filter("所有文件", &["*"]);
        }
        ui.show_file_dialog(PICKER, picker);
        self.flow = Flow::Picking(request);
    }

    pub(crate) fn receive_path(&mut self, ui: &mut Ui<'_>) {
        let Flow::Picking(_) = self.flow else { return };
        let Some(result) = ui.file_dialog_outcome(PICKER) else {
            return;
        };
        match (std::mem::take(&mut self.flow), result) {
            (Flow::Picking(Picker::Open), FileDialogOutcome::Chosen([path])) => {
                self.open(path.clone())
            }
            (Flow::Picking(Picker::Folder), FileDialogOutcome::Chosen([path])) => {
                match self.sidebar.add_folder(path.clone()) {
                    Ok(()) => self.show_files(ui),
                    Err(err) => self.flow = Flow::Notice(format!("无法打开文件夹。\n{err}")),
                }
            }
            (Flow::Picking(Picker::Save(task)), FileDialogOutcome::Chosen([path])) => {
                self.check_format(ui, path.clone(), task);
            }
            (Flow::Picking(Picker::ExportPdf(id)), FileDialogOutcome::Chosen([path])) => {
                if let Err(message) = self.export_pdf(id, path.clone()) {
                    self.flow = Flow::Notice(format!("导出 PDF 失败。\n{message}"));
                }
                self.tabs.current_mut().editor.activate();
            }
            (_, FileDialogOutcome::Cancelled) => self.tabs.current_mut().editor.activate(),
            _ => self.flow = Flow::Notice("无法打开系统文件选择器，请重试。".into()),
        }
    }

    fn export_pdf(&self, id: u64, mut path: PathBuf) -> Result<(), String> {
        let tab = self.tabs.get(id).ok_or("原文稿已关闭。")?;
        if path.extension().is_none() {
            path.set_extension("pdf");
            // 补后缀后的文件没有经过系统覆盖确认。
            if path.try_exists().map_err(|e| e.to_string())? {
                return Err("同名 PDF 已存在，请选择完整文件名并确认覆盖。".into());
            }
        }
        if self.tabs.owner(&path).is_some() {
            return Err(FileError::AlreadyOpen.to_string());
        }
        pdf::export(&tab.document.source, &path)
    }

    // 每次只处理一篇，遇到选路径、确认或错误就暂停，成功的保存不会回滚。
    pub(crate) fn save_pending(&mut self, ui: &mut Ui<'_>) {
        while let Flow::Saving(task) = self.flow {
            self.flow = Flow::Idle;
            let Some(tab) = self.tabs.get(task.id) else {
                return;
            };
            if let Some(path) = tab.document.path.clone() {
                self.check_format(ui, path, task);
            } else {
                self.pick(ui, Picker::Save(task));
            }
        }
    }

    fn check_format(&mut self, ui: &mut Ui<'_>, path: PathBuf, task: Save) {
        let Some(tab) = self.tabs.get(task.id) else {
            return;
        };
        let document = &tab.document;
        if document.mixed() && (document.dirty() || document.path.as_ref() != Some(&path)) {
            self.flow = Flow::Normalize(path, task);
        } else {
            self.write(ui, path, task);
        }
    }

    fn write(&mut self, ui: &mut Ui<'_>, path: PathBuf, task: Save) {
        match self.tabs.save(task.id, &path) {
            Ok(new_path) => {
                if let Some(path) = new_path {
                    self.sidebar.saved_as(&path);
                }
                match task.after {
                    After::Stay => self.tabs.current_mut().editor.activate(),
                    After::CloseTab => self.tabs.remove(task.id),
                    After::CloseAll(target) => {
                        if let Some(next) = self.next_dirty(target) {
                            self.flow = Flow::Saving(next);
                        } else {
                            self.finish_close_all(ui, target);
                        }
                    }
                }
            }
            Err(err) if err.is_conflict() => {
                let name = self.tabs.get(task.id).map_or("", Tab::name);
                // 批量保存遇到外部改动时中止关闭，另存副本不继续写入其余文稿。
                let mut copy = task;
                if matches!(task.after, After::CloseAll(_)) && self.tabs.pages.len() > 1 {
                    copy.after = After::Stay;
                }
                self.flow = Flow::Conflict(format!("《{name}》\n{err}"), copy);
            }
            Err(FileError::AlreadyOpen) => {
                self.flow = Flow::Notice(FileError::AlreadyOpen.to_string())
            }
            Err(err) => self.flow = Flow::Notice(format!("保存失败，当前内容已保留。\n{err}")),
        }
        ui.request_repaint();
    }

    fn prompt_text(&self) -> Option<(&'static str, String, &'static str)> {
        let text = match &self.flow {
            Flow::Unsaved(task) => {
                let names: Vec<_> = self
                    .tabs
                    .pages
                    .iter()
                    .filter(|tab| {
                        tab.id == task.id
                            || matches!(task.after, After::CloseAll(_)) && tab.document.dirty()
                    })
                    .map(|tab| match &tab.document.path {
                        Some(path) => path.display().to_string(),
                        None => tab.name().to_owned(),
                    })
                    .collect();
                let confirm = if names.len() > 1 {
                    "全部保存"
                } else {
                    "保存"
                };
                let title = match task.after {
                    After::CloseAll(CloseTarget::Tabs) => "关闭所有标签页前保存更改？",
                    _ => "保存更改？",
                };
                (
                    title,
                    format!(
                        "{}\n\n不保存将丢失以上 {} 个文档的更改。",
                        names.join("\n"),
                        names.len()
                    ),
                    confirm,
                )
            }
            Flow::Normalize(_, task) => {
                let name = self.tabs.get(task.id)?.name();
                (
                    "统一换行符？",
                    format!("《{name}》包含混合换行符。继续保存会将所有换行符统一为 LF。"),
                    "统一并保存",
                )
            }
            Flow::Conflict(reason, _) => ("已停止覆盖", reason.clone(), "另存为…"),
            Flow::Notice(message) => ("提示", message.clone(), "知道了"),
            _ => return None,
        };
        Some(text)
    }

    pub(crate) fn prompt(&mut self, ui: &mut Ui<'_>) {
        let Some((title, message, confirm)) = self.prompt_text() else {
            return;
        };
        if !ui.is_dialog_open(PROMPT) {
            ui.open_dialog(PROMPT);
        }
        let height = (ui.window_size().1 - 184.).clamp(60., 280.);
        let choice = ui
            .dialog(PROMPT)
            .title(title)
            .children(|ui| {
                ui.scroll().w_fill().max_h(height).children(|ui| {
                    ui.text(&message);
                });
                ui.row().w_fill().gap(8).children(|ui| {
                    ui.spacer();
                    if !matches!(self.flow, Flow::Notice(_))
                        && ui.button("取消").outline().clicked()
                    {
                        return Some(Choice::Cancel);
                    }
                    if matches!(self.flow, Flow::Unsaved(_))
                        && ui.button("不保存").outline().clicked()
                    {
                        return Some(Choice::Discard);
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
            self.tabs.current_mut().editor.activate();
        }
        let Some(choice) = choice else { return };
        ui.close_dialog(PROMPT);
        match (std::mem::take(&mut self.flow), choice) {
            (Flow::Unsaved(task), Choice::Discard) => match task.after {
                After::CloseTab => self.tabs.remove(task.id),
                After::CloseAll(target) => self.finish_close_all(ui, target),
                After::Stay => {}
            },
            (Flow::Unsaved(task), Choice::Accept) => self.flow = Flow::Saving(task),
            (Flow::Normalize(path, task), Choice::Accept) => self.write(ui, path, task),
            (Flow::Conflict(_, task), Choice::Accept) => self.pick(ui, Picker::Save(task)),
            _ => self.tabs.current_mut().editor.activate(),
        }
        ui.request_repaint();
    }
}
