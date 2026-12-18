use std::ops::Range;
use std::path::PathBuf;

use cpui::{FileDialog, FileDialogOutcome, Ui};

use crate::app::Fenlune;
use crate::app::shortcuts::Binding;
use crate::chrome::TabInfo;
use crate::document::images::{TYPES as IMAGE_TYPES, address_from, is_image as is_image_file};
use crate::editor::{ImageAction, ImagePreview, Link, LinkDecision, image_reference};
use crate::file::FileError;
use crate::reader::{Picture, html, pdf};
use crate::style::Icon;
use crate::tabs::Tab;

#[cfg(windows)]
pub(crate) use self::dialog::owner as window_handle;
#[cfg(windows)]
pub(crate) use self::dialog::show as show_system_dialog;
pub(crate) use self::explorer::Reveal;

#[cfg(windows)]
mod dialog;
mod explorer;
mod files;
mod links;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Command {
    New,
    Open,
    Folder,
    Save,
    SaveAs,
    Close,
    Settings,
    ExportPdf,
    ExportHtml,
    InsertImage,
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
    #[cfg(windows)]
    SystemDialog(Picker, FileDialog),
    Unsaved(Save),
    Saving(Save),
    Normalize(PathBuf, Save),
    Conflict(String, Save),
    Recover(Vec<String>),
    DiscardDrafts(Vec<String>),
    Rename(files::Rename),
    Delete(files::Deletion),
    Permanent(files::Deletion),
    Deleting(files::Pending),
    Link(Link),
    Preview(ImagePreview),
    Notice(String),
}

#[derive(Clone)]
pub(crate) enum Picker {
    Open,
    Folder,
    Image {
        id: u64,
        revision: u64,
        placement: ImagePlacement,
    },
    Save(Save),
    ExportPdf(u64),
    ExportHtml(u64),
}

#[derive(Clone)]
pub(crate) enum ImagePlacement {
    Insert(Range<usize>),
    Replace(Picture),
}

enum Choice {
    Accept,
    Discard,
    Cancel,
}

const PICKER: &str = "file-picker";
const PROMPT: &str = "file-prompt";

impl Command {
    fn enabled(self, tab: &TabInfo<'_>) -> bool {
        !tab.start
            || matches!(
                self,
                Self::New | Self::Open | Self::Folder | Self::Close | Self::Settings
            )
    }
}

pub(crate) fn commands() -> [(Command, &'static str, Icon, Binding); 7] {
    [
        (Command::New, "新建", Icon::FILE_PLUS, Binding::New),
        (Command::Open, "打开…", Icon::FOLDER_OPEN, Binding::Open),
        (
            Command::Folder,
            "打开文件夹…",
            Icon::FOLDERS,
            Binding::Folder,
        ),
        (Command::Save, "保存", Icon::SAVE, Binding::Save),
        (Command::SaveAs, "另存为…", Icon::FILES, Binding::SaveAs),
        (Command::Close, "关闭标签", Icon::X, Binding::Close),
        (Command::Settings, "设置", Icon::SETTINGS, Binding::Settings),
    ]
}

pub(crate) fn shortcut(ui: &Ui<'_>) -> Option<Command> {
    if Binding::Find.pressed(ui) {
        return Some(Command::Find);
    }
    if Binding::Replace.pressed(ui) {
        return Some(Command::Replace);
    }
    commands()
        .into_iter()
        .find(|item| item.3.pressed(ui))
        .map(|item| item.0)
}

pub(crate) fn file_menu(ui: &mut Ui<'_>, tab: &TabInfo<'_>) -> Option<Command> {
    let trigger = Icon::MENU.small_button(ui, "文件").response();
    let mut command = None;
    ui.dropdown_menu(&trigger).children(|ui| {
        for (action, label, icon, binding) in commands() {
            if action == Command::Settings {
                ui.menu_separator();
            }
            let shortcut = binding.key(ui);
            if icon
                .menu(ui, label)
                .when_some(shortcut, |item, key| item.shortcut(key))
                .disabled(!action.enabled(tab))
                .clicked()
            {
                command = Some(action);
            }
        }
    });
    command
}

pub(crate) fn chosen_path(ui: &Ui<'_>, key: &str) -> Option<Result<Option<PathBuf>, ()>> {
    Some(match ui.file_dialog_outcome(key)? {
        FileDialogOutcome::Chosen([path]) => Ok(Some(path.clone())),
        FileDialogOutcome::Cancelled => Ok(None),
        _ => Err(()),
    })
}

impl Fenlune {
    pub(crate) fn open(&mut self, path: PathBuf) {
        match self.tabs.open(&path, self.tabs.editing.default_view) {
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
            Command::Settings => self.open_settings(ui),
            Command::Find => self.tabs.current_mut().editor.open_find(),
            Command::Replace => self.tabs.current_mut().editor.open_replace(),
            Command::ExportPdf => self.pick(ui, Picker::ExportPdf(id)),
            Command::ExportHtml => self.pick(ui, Picker::ExportHtml(id)),
            Command::InsertImage => {
                let tab = self.tabs.current();
                let target = Picker::Image {
                    id,
                    revision: tab.revision,
                    placement: ImagePlacement::Insert(tab.editor.selection(ui)),
                };
                self.pick(ui, target);
            }
            Command::Reveal => {
                if let Some(path) = &self.tabs.current().document.path {
                    self.show_in_explorer(ui, path.clone());
                }
            }
        }
    }

    pub(crate) fn handle_image(&mut self, ui: &mut Ui<'_>, action: ImageAction) {
        let tab = self.tabs.current();
        let note = tab.document.path.as_deref();
        match action {
            ImageAction::Preview(preview) => {
                self.flow = Flow::Preview(preview);
                ui.request_repaint();
            }
            ImageAction::Paste(range, png) => {
                if tab.document.source.get(range.clone()).is_none() {
                    return;
                }
                match self.tabs.images.paste(note, png) {
                    Ok(target) => {
                        let tab = self.tabs.current_mut();
                        tab.editor
                            .insert_screenshot(ui, &tab.document.source, range, &target);
                    }
                    Err(err) => {
                        self.flow = Flow::Notice(format!("无法保存截图，正文未更改。\n{err}"))
                    }
                }
            }
            ImageAction::Drop(at, paths) => {
                if !tab.document.source.is_char_boundary(at) {
                    return;
                }
                let text = paths
                    .iter()
                    .map(|path| {
                        let label = path.file_stem().and_then(|s| s.to_str()).unwrap_or("图片");
                        image_reference(label, &address_from(note, path))
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n");
                self.tabs
                    .current_mut()
                    .editor
                    .put_picture(ui, at..at, &text);
            }
            ImageAction::Replace(picture) => {
                let request = Picker::Image {
                    id: tab.id,
                    revision: tab.revision,
                    placement: ImagePlacement::Replace(picture),
                };
                self.pick(ui, request);
            }
            ImageAction::Reveal(path) => self.show_in_explorer(ui, path),
        }
    }

    fn show_in_explorer(&mut self, ui: &mut Ui<'_>, path: PathBuf) {
        if self.reveal.is_none() {
            match Reveal::file(ui.waker(), path) {
                Ok(task) => self.reveal = Some(task),
                Err(message) => self.flow = Flow::Notice(message),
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
            CloseTarget::Window => {
                self.finish_recovery();
                self.window.save(ui);
                ui.close_window();
            }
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
        let mut picker = match &request {
            Picker::Open => FileDialog::open_file().title("打开文档"),
            Picker::Folder => FileDialog::open_folder().title("打开文件夹"),
            Picker::Image { placement, .. } => FileDialog::open_file()
                .title(match placement {
                    ImagePlacement::Insert(_) => "插入图片",
                    ImagePlacement::Replace(_) => "替换图片",
                })
                .filter("图片", IMAGE_TYPES),
            Picker::ExportPdf(_) => FileDialog::save_file()
                .title("导出为 PDF")
                .file_name(format!("{}.pdf", tab.title()))
                .filter("PDF", &["pdf"]),
            Picker::ExportHtml(_) => FileDialog::save_file()
                .title("导出为 HTML")
                .file_name(format!("{}.html", tab.title()))
                .filter("HTML", &["html"]),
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
        // 等下一帧打开，让菜单先收起，上一帧的文字和选区也已写回。
        #[cfg(windows)]
        if dialog::owner(ui).is_some() {
            self.flow = Flow::SystemDialog(request, picker);
            ui.request_repaint();
            return;
        }
        ui.show_file_dialog(PICKER, picker);
        self.flow = Flow::Picking(request);
    }

    pub(crate) fn receive_path(&mut self, ui: &mut Ui<'_>) {
        let (request, result) = match &self.flow {
            #[cfg(windows)]
            Flow::SystemDialog(request, picker) => (request, dialog::show(ui, picker)),
            Flow::Picking(request) => {
                let Some(result) = chosen_path(ui, PICKER) else {
                    return;
                };
                (request, result)
            }
            _ => return,
        };
        let request = request.clone();
        self.flow = Flow::Idle;
        match (request, result) {
            (Picker::Open, Ok(Some(path))) => self.open(path),
            (
                Picker::Image {
                    id,
                    revision,
                    placement,
                },
                Ok(Some(path)),
            ) => {
                let tab = self.tabs.current();
                if tab.id != id || tab.revision != revision {
                    self.flow = Flow::Notice("文稿已更改，请重新选择插入位置。".into());
                } else if !is_image_file(&path) {
                    self.flow = Flow::Notice("请选择有效的图片文件。".into());
                } else {
                    let target = address_from(tab.document.path.as_deref(), &path);
                    let tab = self.tabs.current_mut();
                    match placement {
                        ImagePlacement::Insert(selection) => {
                            tab.editor
                                .insert_image(ui, &tab.document, selection, &path, &target);
                        }
                        ImagePlacement::Replace(picture) => {
                            let text = picture.replace(&tab.document.source, &target);
                            tab.editor.put_picture(ui, picture.span, &text);
                        }
                    }
                }
            }
            (Picker::Folder, Ok(Some(path))) => match self.sidebar.add_folder(path) {
                Ok(()) => self.show_files(ui),
                Err(err) => self.flow = Flow::Notice(format!("无法打开文件夹。\n{err}")),
            },
            (Picker::Save(task), Ok(Some(path))) => {
                self.check_format(ui, path, task);
            }
            (Picker::ExportPdf(id), Ok(Some(path))) => {
                if let Err(message) = self.export_pdf(id, path) {
                    self.flow = Flow::Notice(format!("导出 PDF 失败。\n{message}"));
                }
                self.tabs.current_mut().editor.activate();
            }
            (Picker::ExportHtml(id), Ok(Some(path))) => {
                if let Err(message) = self.export_html(id, path) {
                    self.flow = Flow::Notice(format!("导出 HTML 失败。\n{message}"));
                }
                self.tabs.current_mut().editor.activate();
            }
            (_, Ok(None)) => self.tabs.current_mut().editor.activate(),
            (_, Err(())) => self.flow = Flow::Notice("无法打开系统文件选择器，请重试。".into()),
        }
    }

    fn export_path(&self, mut path: PathBuf, extension: &str) -> Result<PathBuf, String> {
        if path.extension().is_none() {
            path.set_extension(extension);
            // 补后缀后的文件没有经过系统覆盖确认。
            if path.try_exists().map_err(|e| e.to_string())? {
                let kind = extension.to_ascii_uppercase();
                return Err(format!("同名 {kind} 已存在，请选择完整文件名并确认覆盖。"));
            }
        }
        if self.tabs.owner(&path).is_some() {
            return Err(FileError::AlreadyOpen.to_string());
        }
        Ok(path)
    }

    fn export_pdf(&self, id: u64, path: PathBuf) -> Result<(), String> {
        let tab = self.tabs.get(id).ok_or("原文稿已关闭。")?;
        let path = self.export_path(path, "pdf")?;
        pdf::export(&tab.document.source, tab.document.image_base(), &path)
    }

    fn export_html(&self, id: u64, path: PathBuf) -> Result<(), String> {
        let tab = self.tabs.get(id).ok_or("原文稿已关闭。")?;
        let path = self.export_path(path, "html")?;
        html::export(
            &tab.document.source,
            tab.title(),
            tab.document.image_base(),
            &path,
        )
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
                    .map(|tab| tab.name())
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
            Flow::Recover(names) => (
                "恢复未保存的草稿？",
                format!(
                    "上次有 {} 篇文稿未保存。恢复后将打开独立草稿，原文件保持不变。\n\n{}",
                    names.len(),
                    names.join("\n")
                ),
                if names.len() > 1 {
                    "全部恢复"
                } else {
                    "恢复"
                },
            ),
            Flow::DiscardDrafts(names) => (
                "确认丢弃草稿？",
                format!(
                    "将永久删除以下 {} 份恢复副本，原文件保持不变。\n\n{}",
                    names.len(),
                    names.join("\n")
                ),
                "确认丢弃",
            ),
            Flow::Permanent(deletion) => (
                "永久删除文件？",
                format!(
                    "此操作无法撤销，文件不会进入任何回收站。\n\n{}",
                    deletion.file.path.display()
                ),
                "确认永久删除",
            ),
            Flow::Notice(message) => ("提示", message.clone(), "知道了"),
            _ => return None,
        };
        Some(text)
    }

    pub(crate) fn prompt(&mut self, ui: &mut Ui<'_>) {
        if self.file_prompt(ui) {
            return;
        }
        if let Flow::Link(link) = &mut self.flow {
            if let Some(choice) = link.prompt(ui) {
                let tab = self.tabs.current_mut();
                match choice {
                    LinkDecision::Insert => tab.editor.insert_link(ui, &tab.document.source, link),
                    LinkDecision::Cancel => tab.editor.activate(),
                }
                self.flow = Flow::Idle;
                ui.request_repaint();
            }
            return;
        }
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
                    let recovering = matches!(self.flow, Flow::Recover(_));
                    let cancel = if recovering { "稍后" } else { "取消" };
                    if !matches!(self.flow, Flow::Notice(_))
                        && ui.button(cancel).outline().clicked()
                    {
                        return Some(Choice::Cancel);
                    }
                    if recovering && ui.button("丢弃…").outline().clicked() {
                        return Some(Choice::Discard);
                    }
                    if matches!(self.flow, Flow::Unsaved(_))
                        && ui.button("不保存").outline().clicked()
                    {
                        return Some(Choice::Discard);
                    }
                    let permanent = matches!(self.flow, Flow::Permanent(_));
                    ui.button(confirm)
                        .when(permanent, |button| button.danger())
                        .when(!permanent, |button| button.primary())
                        .clicked()
                        .then_some(Choice::Accept)
                })
            })
            .flatten();
        if ui.dialog_dismissed(PROMPT) {
            if matches!(self.flow, Flow::Recover(_)) {
                self.postpone_recovery();
            }
            self.flow = Flow::Idle;
            self.tabs.current_mut().editor.activate();
        }
        let Some(choice) = choice else { return };
        ui.close_dialog(PROMPT);
        match (std::mem::take(&mut self.flow), choice) {
            (Flow::Permanent(deletion), Choice::Accept) => self.start_deletion(ui, deletion),
            (Flow::Recover(_), Choice::Accept) => self.restore_drafts(ui),
            (Flow::Recover(_), Choice::Cancel) => self.postpone_recovery(),
            (Flow::Recover(names), Choice::Discard) => self.flow = Flow::DiscardDrafts(names),
            (Flow::DiscardDrafts(_), Choice::Accept) => self.discard_drafts(),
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
