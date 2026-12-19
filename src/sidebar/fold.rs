use std::io;
use std::path::PathBuf;

use cpui::Ui;

use crate::style::ease_out;

use super::{Entry, EntryKind, FILE_ROW, ItemAction, Sidebar, file_row_height};

pub(super) struct Fold {
    parent: usize,
    path: PathBuf,
    total: usize,
    added: usize,
    removed: Vec<Entry>,
}

impl Sidebar {
    pub(super) fn toggle_folder(&mut self, ui: &mut Ui<'_>, index: usize) -> io::Result<()> {
        let before = self.entries.len();
        let expanded = self.entries[index].kind != EntryKind::Collapsed;
        let limit = if ui.theme().motion > 0. {
            (ui.window_size().1 / file_row_height(ui.theme())).ceil() as usize
        } else {
            0
        };
        let mut removed = Vec::new();
        if expanded {
            // 收起立即更新目录状态，只保留一屏用于绘制，隐藏行不能再响应文件操作。
            removed.extend(self.collapse(index).take(limit));
        } else {
            self.expand(index)?;
        }
        let total = self.entries.len();
        self.fold = if limit > 0 && before != total {
            let path = self.entries[index].path.clone();
            ui.animate_with(
                ("branch", index, &path),
                f32::from(expanded),
                ease_out(0.16),
            );
            Some(Fold {
                parent: index,
                path,
                total,
                added: total.saturating_sub(before),
                removed,
            })
        } else {
            None
        };
        self.save_folder_state();
        ui.request_repaint();
        Ok(())
    }

    fn fold_frame(&mut self, ui: &mut Ui<'_>) -> Frame {
        let Some(fold) = self.fold.as_ref() else {
            return Frame::default();
        };
        let target = f32::from(fold.added > 0);
        let share = ui.animate_with(("branch", fold.parent, &fold.path), target, ease_out(0.16));
        // 后台恢复或其他操作已改变列表时，丢弃旧行号，直接显示新目录。
        if share == target
            || self.entries.len() != fold.total
            || self.entries[fold.parent].path != fold.path
        {
            self.fold = None;
            return Frame::default();
        }
        let height = file_row_height(ui.theme());
        // 超长目录按一屏的距离展开，避免数千条记录在首帧就填满整栏。
        let span = fold.added.max(fold.removed.len()) as f32;
        let rows = span.min((ui.window_size().1 / height).ceil()) * share;
        Frame {
            start: fold.parent + 1,
            added: fold.added,
            visible: rows.ceil() as usize,
            clip: ((rows.ceil() - rows) * height).round(),
        }
    }

    pub(super) fn tree_rows(
        &mut self,
        ui: &mut Ui<'_>,
        mut draw: impl FnMut(&mut Ui<'_>, &Entry) -> Option<ItemAction>,
    ) -> Option<(usize, ItemAction)> {
        let frame = self.fold_frame(ui);
        let removed = self
            .fold
            .as_ref()
            .map_or(&[][..], |fold| fold.removed.as_slice());
        let entries = &self.entries;
        let end = frame.start + frame.visible;
        let count = entries.len() - frame.added + frame.visible;
        let mut action = None;
        let height = file_row_height(ui.theme());
        ui.list(count)
            .h_fill()
            .row_height(FILE_ROW)
            .show(|ui, slot| {
                let ghost = (frame.start..end).contains(&slot) && !removed.is_empty();
                let index = if slot >= end {
                    slot - frame.visible + frame.added
                } else {
                    slot
                };
                let entry = if ghost {
                    &removed[slot - frame.start]
                } else {
                    &entries[index]
                };
                // 保留定高虚拟列表。子行末尾不足一行时裁掉余量，后续行连同命中区一起上移。
                let clicked = ui
                    .row()
                    .w_fill()
                    .h(height)
                    .when(slot + 1 == end && frame.visible > 0, |row| {
                        row.h(height - frame.clip).overflow_hidden()
                    })
                    .when(slot >= end, |row| row.offset(0, -frame.clip))
                    .disabled(ghost)
                    .children(|ui| draw(ui, entry));
                if !ghost && let Some(clicked) = clicked {
                    action = Some((index, clicked));
                }
            });
        action
    }
}

#[derive(Default)]
struct Frame {
    start: usize,
    added: usize,
    visible: usize,
    clip: f32,
}
