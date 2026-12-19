use std::ops::Range;

use cpui::{Color, Font, Rect, Sizing, Ui};

use crate::reader::{Block, hit};

use super::{Projection, Row, RowLayout};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Band {
    top: f32,
    end: Option<f32>,
}

impl Band {
    pub fn paint(self, ui: &mut Ui<'_>, color: Color) -> Rect {
        ui.key("search-background", |ui| {
            ui.column().absolute().inset(0).children(|ui| {
                ui.canvas(Sizing::FILL, Sizing::FILL)
                    .pointer_events_none()
                    .paint(|p| {
                        let (w, h) = p.size();
                        p.rect(
                            Rect::new(0., self.top, w, (self.end.unwrap_or(h) - self.top).max(0.)),
                            color,
                        );
                    })
                    .rect()
            })
        })
    }
}

impl RowLayout<'_> {
    pub(super) fn position_band(
        &self,
        ui: &mut Ui<'_>,
        source: &str,
        row: &Row,
        projection: &Projection<'_>,
        body: Rect,
        lines: &Range<usize>,
    ) {
        // 一个段落可包含多行，只在选区两端按实际排版截断，其余段落连同行距一起着色。
        let bounds = self.text_rect();
        let band = ui.with_theme(self.style, |ui| {
            let advance = self.advance(ui);
            let y = |offset| {
                let top = if self.field.is_some() && self.preview.is_none_or(Block::editable) {
                    let pos = projection.visible(offset);
                    bounds.y + projection.cursor(ui, pos, bounds.w, advance).0.y
                } else {
                    let content = if self.field.is_some() {
                        hit::Content::Raw(Font::mono(self.style.font_size))
                    } else {
                        self.content(row)
                    };
                    hit::caret_at(
                        ui,
                        source,
                        row.range.clone(),
                        content,
                        bounds,
                        offset,
                        advance,
                    )
                    .y
                };
                (top - body.y).clamp(0., body.h)
            };
            Band {
                top: if lines.start > row.range.start {
                    y(lines.start)
                } else {
                    0.
                },
                end: (lines.end < row.range.end).then(|| y(lines.end)),
            }
        });
        let changed = ui.local_mut("search-band", Band::default, |old| {
            std::mem::replace(old, band) != band
        });
        if changed {
            ui.request_repaint();
        }
    }
}
