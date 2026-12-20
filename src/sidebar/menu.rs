use cpui::{Response, Ui};

use crate::style::{Icon, popup};

use super::{Entry, EntryKind, FileAction, ItemAction, RenameFocus, SideAction, Sidebar};

pub(crate) const FILE_MENU: &str = "sidebar-file-menu";

impl Sidebar {
    pub(crate) fn menu_prompt(&mut self, ui: &mut Ui<'_>, entry: &Entry) -> Option<SideAction> {
        let opening = !ui.is_dialog_open(FILE_MENU);
        if opening {
            ui.open_dialog(FILE_MENU);
        }
        let name = entry
            .path
            .file_name()
            .unwrap_or(entry.path.as_os_str())
            .to_string_lossy();
        let (first, choice) = popup::dialog(ui, FILE_MENU, name).children(|ui| {
            ui.column()
                .w_fill()
                .gap(2)
                .children(|ui| entry.kind.actions(ui, entry.depth))
        })?;
        if opening {
            ui.focus(&first);
        }
        let choice = choice?;
        ui.close_dialog(FILE_MENU);
        match choice {
            ItemAction::Rename(_) => Some(SideAction::Rename(entry.clone(), RenameFocus::Row)),
            ItemAction::Open => Some(SideAction::Open(entry.path.clone())),
            ItemAction::File(action) => Some(SideAction::File(entry.path.clone(), action)),
            ItemAction::Create => Some(entry.create_action()),
            ItemAction::CloseFolder => {
                // 展开结果可能在菜单显示期间写回，按原路径重新定位根目录。
                if let Some(index) = self
                    .entries
                    .iter()
                    .position(|e| e.depth == 0 && e.path == entry.path)
                {
                    self.close_folder(index);
                }
                None
            }
            ItemAction::Menu => unreachable!(),
        }
    }
}

impl Entry {
    pub(super) fn create_action(&self) -> SideAction {
        SideAction::Create {
            folder: self.path.clone(),
            depth: self.depth,
        }
    }
}

impl EntryKind {
    pub(super) fn actions(self, ui: &mut Ui<'_>, level: usize) -> (Response, Option<ItemAction>) {
        if matches!(self, Self::File | Self::Recent) {
            return self.file_menu(ui);
        }
        let create = Icon::FILE_PLUS.menu(ui, "新建文件").response();
        let choice = if create.clicked() {
            Some(ItemAction::Create)
        } else if level == 0 && Icon::X.menu(ui, "关闭文件夹").clicked() {
            Some(ItemAction::CloseFolder)
        } else {
            None
        };
        (create, choice)
    }

    fn file_menu(self, ui: &mut Ui<'_>) -> (Response, Option<ItemAction>) {
        let open = Icon::FILE.menu(ui, "打开").response();
        let choice = if open.clicked() {
            Some(ItemAction::Open)
        } else {
            self.file_commands(ui)
        };
        (open, choice)
    }

    fn file_commands(self, ui: &mut Ui<'_>) -> Option<ItemAction> {
        if Icon::PENCIL.menu(ui, "重命名").clicked() {
            return Some(ItemAction::Rename(RenameFocus::Editor));
        }
        if Icon::COPY.menu(ui, "复制路径").clicked() {
            return Some(ItemAction::File(FileAction::CopyPath));
        }
        if Icon::FOLDER_OPEN.menu(ui, "在资源管理器中显示").clicked() {
            return Some(ItemAction::File(FileAction::Reveal));
        }
        if Icon::ROTATE_CCW.menu(ui, "历史版本").clicked() {
            return Some(ItemAction::File(FileAction::History));
        }
        ui.menu_separator();
        if self == Self::Recent && Icon::X.menu(ui, "从最近打开移除").clicked() {
            return Some(ItemAction::File(FileAction::Forget));
        }
        Icon::TRASH_2
            .menu(ui, "删除")
            .danger()
            .clicked()
            .then_some(ItemAction::File(FileAction::Delete))
    }
}
