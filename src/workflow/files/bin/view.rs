use std::path::Path;

use cpui::{Theme, Ui, accesskit::Role};

use crate::file::trash::TrashItem;
use crate::style::{Icon, Palette, popup, tooltip};

use super::{Action, CLEAR, TRASH, TrashDialog};

const TITLE: &str = "Fenlune 回收站";

impl TrashDialog {
    pub(super) fn show(&self, ui: &mut Ui<'_>) -> Option<Action> {
        if self.confirming {
            return self.confirm_clear(ui);
        }
        if !ui.is_dialog_open(TRASH) {
            ui.open_dialog(TRASH);
        }
        let theme = ui.theme();
        // 保留对话框的无障碍名称和标准标题行高，在同一行绘制图标、标题和篇数。
        let frame = Theme {
            foreground: theme.foreground.alpha(0.),
            ..theme
        };
        ui.with_theme(frame, |ui| {
            popup::dialog(ui, TRASH, TITLE)
                .children(|ui| ui.with_theme(theme, |ui| self.contents(ui)))
                .flatten()
        })
    }

    fn contents(&self, ui: &mut Ui<'_>) -> Option<Action> {
        let colors = Palette::get(ui);
        let theme = ui.theme();
        let scale = theme.text_scale;
        let extra = (scale - 1.).max(0.);
        let compact = ui.available_width() < 415. || scale > 1.45;
        let count = self.items.len();
        let close = ui
            .row()
            .absolute()
            .left(20)
            .right(12)
            .top(12)
            .h(32. + 18. * extra)
            .gap(9)
            .items_center()
            .children(|ui| {
                Icon::TRASH_2.show_sized(ui, colors.ink, 18. + 5. * extra);
                ui.text(TITLE).text_size(15).font_semibold().truncate();
                let label = if compact && scale > 1.45 {
                    format!("{count} 篇")
                } else {
                    format!("{count} 篇文稿")
                };
                ui.text(label).text_size(12).muted().truncate();
                ui.spacer();
                Icon::X.small_button(ui, "关闭回收站").clicked()
            });
        if close {
            return Some(Action::Close);
        }
        let mut action = None;
        let height = (ui.window_size().1 - 158. - extra * 48.).clamp(80., 440.);
        ui.column().w_fill().gap(0).children(|ui| {
            ui.row().w_fill().h(1).bg(colors.line);
            if self.items.is_empty() {
                ui.column()
                    .w_fill()
                    .h(height.min(110.))
                    .center()
                    .children(|ui| {
                        ui.text("回收站为空").muted();
                    });
            } else {
                let row = 60. + 28. * extra;
                let line = row + theme.font_size - theme.with_text_scale(1.).font_size;
                let visible = (height / line).floor().clamp(1., count as f32);
                ui.list(count)
                    .h(line * visible)
                    .row_height(row)
                    .show(|ui, index| {
                        let item = &self.items[index];
                        ui.key(&item.path, |ui| {
                            if let Some(choice) = item_row(ui, item, index) {
                                action = Some(choice);
                            }
                        });
                    });
            }
            ui.row().w_fill().h(1).bg(colors.line);
            ui.row()
                .w_fill()
                .pt(14)
                .gap(10)
                .items_center()
                .children(|ui| {
                    let image = Icon::FOLDER_OPEN.bitmap(ui, colors.muted);
                    let folder = ui
                        .button("打开回收站文件夹")
                        .icon(&image)
                        .ghost()
                        .when(compact, |button| {
                            button.icon_only().tooltip("打开回收站文件夹")
                        })
                        .response();
                    if !compact {
                        tooltip(ui, &folder, self.directory.display());
                    }
                    if folder.clicked() {
                        action = Some(Action::OpenFolder);
                    }
                    ui.spacer();
                    let disabled = count == 0;
                    if ui.with_theme(danger(theme), |ui| {
                        ui.button("全部删除").outline().disabled(disabled).clicked()
                    }) {
                        action = Some(Action::DeleteAll);
                    }
                    if ui.button("全部恢复").primary().disabled(disabled).clicked() {
                        action = Some(Action::RestoreAll);
                    }
                });
        });
        action
    }

    fn confirm_clear(&self, ui: &mut Ui<'_>) -> Option<Action> {
        if !ui.is_dialog_open(CLEAR) {
            ui.open_dialog(CLEAR);
        }
        popup::dialog(ui, CLEAR, "全部删除")
            .children(|ui| {
                ui.text(format!(
                    "确定永久删除回收站中列出的 {} 篇文稿吗？此操作无法撤销。",
                    self.items.len()
                ))
                .w_fill();
                let folder = ui
                    .text(self.directory.display())
                    .w_fill()
                    .text_size(12)
                    .muted()
                    .truncate()
                    .response();
                tooltip(ui, &folder, self.directory.display());
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.spacer();
                    if ui.button("取消").outline().clicked() {
                        return Some(Action::Back);
                    }
                    ui.button("确认永久删除")
                        .danger()
                        .clicked()
                        .then_some(Action::Confirm)
                })
            })
            .flatten()
    }
}

fn danger(mut theme: Theme) -> Theme {
    theme.foreground = if theme.is_dark() {
        theme.danger_hover
    } else {
        theme.danger
    };
    theme
}

fn location(original: Option<&Path>) -> String {
    let Some(folder) = original.and_then(Path::parent) else {
        return "原位置未知，恢复时选择位置".into();
    };
    let Some(name) = folder.file_name() else {
        return folder.display().to_string();
    };
    match folder.parent().and_then(Path::file_name) {
        Some(parent) => format!("{} / {}", parent.to_string_lossy(), name.to_string_lossy()),
        None => folder.display().to_string(),
    }
}

fn item_row(ui: &mut Ui<'_>, item: &TrashItem, index: usize) -> Option<Action> {
    let name = item.path.file_name().unwrap_or_default().to_string_lossy();
    let colors = Palette::get(ui);
    let theme = ui.theme();
    let compact = ui.available_width() < 415.;
    let icons = theme.text_scale > 1.45;
    ui.column().fill().gap(0).children(|ui| {
        if index != 0 {
            ui.row().w_fill().h(1).bg(colors.line);
        }
        ui.row().fill().pr(8).gap(8).items_center().children(|ui| {
            if !compact {
                Icon::FILE.show_sized(ui, colors.muted, 20.);
            }
            ui.column().w_fill().gap(3).children(|ui| {
                let label = ui
                    .text(&name)
                    .aria_role(Role::Label)
                    .aria_label(&name)
                    .w_fill()
                    .font_medium()
                    .truncate()
                    .response();
                tooltip(ui, &label, item.path.display());
                let original = location(item.original.as_deref());
                let path = ui
                    .text(&original)
                    .w_fill()
                    .text_size(12)
                    .text_color(colors.muted)
                    .truncate()
                    .response();
                if let Some(origin) = &item.original {
                    tooltip(ui, &path, origin.display());
                } else {
                    tooltip(ui, &path, &original);
                }
            });
            let undo = Icon::UNDO_2.bitmap(ui, theme.foreground);
            if ui
                .button("恢复")
                .aria_label(format!("恢复 {name}"))
                .icon(&undo)
                .small()
                .ghost()
                .when(icons, |button| button.icon_only().tooltip("恢复"))
                .clicked()
            {
                return Some(Action::Restore(index));
            }
            ui.with_theme(danger(theme), |ui| {
                let bin = Icon::TRASH_2.bitmap(ui, ui.theme().foreground);
                ui.button("永久删除")
                    .aria_label(format!("永久删除 {name}"))
                    .icon(&bin)
                    .small()
                    .ghost()
                    .when(icons, |button| button.icon_only().tooltip("永久删除"))
                    .clicked()
                    .then_some(Action::Delete(index))
            })
        })
    })
}
