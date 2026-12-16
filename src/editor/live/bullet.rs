use std::ops::Range;

use cpui::{Key, Response, Ui};

use crate::editor::Editor;
use crate::reader::Bullet;

use super::line_metrics;

impl Editor {
    // 圆点和分隔空白共用一个可选单位，缩进与引用前缀仍属于外层结构。
    pub(in super::super) fn bullet_key(&mut self, ui: &mut Ui<'_>, key: Key) {
        let input = ui.input();
        let (Some(full), Some(reader)) = (self.input, &self.reader) else {
            return;
        };
        let selection = self.selection(ui);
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
            ui.select_text(&full, b.marker..b.content);
            ui.focus(&full);
            self.active = None;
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
        ui.select_text(&full, anchor..end);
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
        text: &str,
        prefix: Bullet,
        selection: &Range<usize>,
        full: &Response,
    ) -> Self {
        let (line, advance) = line_metrics(ui);
        let (_, area) = ui.stack().mb(advance - line).children_with_response(|ui| {
            let theme = ui.theme();
            if selection.is_empty() {
                if selection.start == prefix.marker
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
            } else if selection.start < prefix.content && selection.end > prefix.marker {
                ui.column()
                    .absolute()
                    .inset(0)
                    .left(Self::CARET_X)
                    .right(-10)
                    .bg(theme.selection);
            }
            ui.text(text)
                .font_semibold()
                .text_color(theme.muted_foreground)
                .line_height(line / theme.text_scale);
        });
        Self { prefix, area }
    }

    pub fn caret_x(self) -> f32 {
        self.area.rect().x + Self::CARET_X
    }

    pub fn before(self, point: (f32, f32)) -> bool {
        let rect = self.area.rect();
        point.0 < rect.x + rect.w / 2. && point.1 < rect.bottom()
    }
}
