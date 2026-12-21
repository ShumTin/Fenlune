use std::ops::Range;

use cpui::{Color, Key, Response, TextSelection, Ui};
use fenlune_editor::{Edit, splice};

use crate::editor::Editor;
use crate::reader::{Bullet, ListMarker};

use super::line_metrics;

impl Editor {
    // 列表标记和分隔空白共用一个可选单位，缩进与引用前缀仍属于外层结构。
    pub(in super::super) fn bullet_key(&mut self, ui: &mut Ui<'_>, key: Key) {
        let input = ui.input();
        let (Some(full), Some(reader)) = (self.input, &self.reader) else {
            return;
        };
        let selection = self.selection();
        let caret = selection.end;
        let Some(b) = reader
            .blocks
            .get(reader.block_at(caret))
            .and_then(|block| block.bullet)
        else {
            return;
        };
        let collapsed = selection.start == caret;
        if collapsed
            && (key == Key::Backspace && caret == b.content
                || key == Key::Delete && caret == b.marker)
        {
            ui.take_key(key);
            self.apply_edit(ui, splice(b.marker..b.content, ""));
            self.activate();
            return;
        }
        if !collapsed && !input.shift {
            return;
        }
        let end = match key {
            Key::Left if caret == b.content => b.marker,
            Key::Right if caret == b.marker => b.content,
            _ => return,
        };
        let anchor = if input.shift { selection.start } else { end };
        ui.take_key(key);
        self.select_document(ui, &full, anchor..end);
        self.activate();
    }
}

#[derive(Clone, Copy)]
pub(super) struct Dot {
    pub prefix: Bullet,
    pub area: Response,
}

impl Dot {
    const CARET_X: f32 = -1.5;

    pub fn show(
        ui: &mut Ui<'_>,
        prefix: Bullet,
        label: &str,
        selection: &Range<usize>,
        full: &Response,
        hit: Option<Color>,
    ) -> Self {
        let (line, advance) = line_metrics(ui);
        let (checkbox, area) = ui.stack().mb(advance - line).children_with_response(|ui| {
            let theme = ui.theme();
            let selected = !selection.is_empty()
                && selection.start < prefix.content
                && selection.end > prefix.marker;
            for color in hit.into_iter().chain(selected.then_some(theme.selection)) {
                ui.column()
                    .absolute()
                    .inset(0)
                    .left(Self::CARET_X)
                    .bg(color);
            }
            if selection.is_empty()
                && selection.start == prefix.marker
                && full.focused()
                && ui.input().preedit.is_empty()
            {
                ui.column()
                    .absolute()
                    .left(Self::CARET_X)
                    .top(0)
                    .size(1.5, line)
                    .bg(theme.accent);
            }
            if let ListMarker::Task(task) = prefix.kind {
                let mut checked = task.checked;
                let label = if checked {
                    "标记为未完成"
                } else {
                    "标记为已完成"
                };
                // 将命中范围限定在标记列，避免空标签的间隔盖住正文。
                return Some(Bullet::task_row(ui, line, |ui| {
                    ui.checkbox(&mut checked, "")
                        .absolute()
                        .inset(0)
                        .aria_label(label)
                        .response()
                }));
            }
            if matches!(prefix.kind, ListMarker::Number) {
                Bullet::draw_number(ui, label, prefix.column_digits, line);
            } else {
                Bullet::draw(ui, line);
            }
            None
        });
        Self {
            prefix,
            area: checkbox.unwrap_or(area),
        }
    }

    pub fn toggle(self, selection: TextSelection) -> Option<Edit> {
        let task = self.prefix.task()?;
        self.area.changed().then(|| Edit {
            target: task.at..task.at + 1,
            text: if task.checked { " " } else { "x" }.into(),
            selection: selection.anchor..selection.caret,
        })
    }

    pub fn caret_x(self) -> f32 {
        self.area.rect().x + Self::CARET_X
    }

    pub fn before(self, point: (f32, f32)) -> bool {
        let rect = self.area.rect();
        point.0 < rect.x + rect.w / 2. && point.1 < rect.bottom()
    }
}
