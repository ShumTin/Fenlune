use cpui::{Response, Ui};

use crate::reader::table::TableRow;

#[derive(Default)]
pub(in crate::editor) struct Viewports {
    rows: Vec<Viewport>,
}

struct Viewport {
    first: usize,
    area: Response,
    hovered: bool,
    active: Option<usize>,
    step: f32,
}

#[derive(Clone, Copy, Default)]
struct Offset {
    x: f32,
    focus: Option<(usize, f32, f32)>,
}

impl Viewports {
    // 能放下两字宽的列就按正文净宽平分。更窄时为每格保留输入和选字的空间。
    pub fn show<T>(
        &mut self,
        ui: &mut Ui<'_>,
        index: usize,
        row: &TableRow,
        active: Option<usize>,
        draw: impl FnOnce(&mut Ui<'_>) -> T,
    ) -> T {
        let size = ui.theme().font_size;
        let count = row.cells.len() as f32;
        if ui.available_width() >= (size * 2. + 3.) * count + 1. {
            return draw(ui);
        }
        let step = (size * 5.).round();
        let ((result, content), area) =
            ui.scroll()
                .flex_row()
                .w_fill()
                .children_with_response(|ui| {
                    ui.column()
                        .w(step * count + 1.)
                        .children_with_response(draw)
                });
        self.rows.push(Viewport {
            first: index - row.index,
            area,
            hovered: content.hovered(),
            active,
            step,
        });
        result
    }

    // 每行由虚拟列表独立创建，只同步本帧可见的行。换列、缩放时才主动跟随光标。
    pub fn align(&self, ui: &mut Ui<'_>) {
        for rows in self.rows.chunk_by(|a, b| a.first == b.first) {
            let key = ("table-x", rows[0].first);
            let mut state = ui.local(key, Offset::default);
            let focus = rows
                .iter()
                .find_map(|r| Some((r.active?, r.step, ui.scroll_metrics(&r.area)?.viewport)));
            if let Some((column, step, width)) = focus.filter(|f| Some(*f) != state.focus) {
                let left = column as f32 * step;
                state.x = state
                    .x
                    .clamp((left + step + 1. - width).clamp(0., left), left);
            } else if let Some(row) = rows.iter().find(|r| r.hovered)
                && let Some(metrics) = ui.scroll_metrics(&row.area)
            {
                state.x = metrics.offset;
            }
            state.focus = focus;
            ui.local_mut(key, Offset::default, |slot| *slot = state);
            for row in rows {
                if (ui.scroll_offset(&row.area) - state.x).abs() > 0.5 {
                    ui.set_scroll_offset(&row.area, state.x);
                }
            }
        }
    }
}
