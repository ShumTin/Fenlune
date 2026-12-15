use cpui::{Response, Ui};

use crate::reader::Reader;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    #[default]
    Source,
    Read,
}

#[derive(Default)]
pub(crate) struct Editor {
    pub view: View,
    input: Option<Response>,
    reader: Option<Reader>,
    scroll: f32,
}

impl Editor {
    pub fn show(&mut self, ui: &mut Ui<'_>, source: &mut String, previous: View) {
        ui.stack().fill().overflow_hidden().children(|ui| {
            let visible = self.view == View::Source;
            if previous == View::Source && !visible {
                ui.clear_focus();
            }
            let width = ui.window_size().0;
            let pane = ui.column().fill().p(24);
            let pane = if visible {
                pane
            } else {
                pane.absolute().left(-width).w(width).inset_y(0)
            };
            let input = pane.children(|ui| {
                // 保留同一个控件。移除一帧也会让 CPUI 回收选区和撤销历史。
                let field = ui
                    .textarea(source)
                    .aria_label("Markdown 源码")
                    .placeholder("开始写作…")
                    .large()
                    .unframed()
                    .h_fill()
                    .autofocus();
                if visible {
                    field.response()
                } else {
                    field.read_only().tab_stop(false).response()
                }
            });
            if input.changed() {
                self.reader = None;
            }
            if self.input.is_none() && !source.is_empty() {
                ui.select_text(&input, 0..0);
            }
            self.input = Some(input);
            if visible {
                if previous != self.view {
                    ui.focus(&input);
                    ui.set_scroll_offset(&input, self.scroll);
                }
                return;
            }

            let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
            let target = if previous != self.view {
                self.scroll = ui.scroll_offset(&input);
                ui.text_selection(&input).map(|s| reader.block_at(s.caret))
            } else {
                None
            };
            let list = ui
                .list(reader.blocks.len())
                .estimated_row_height(52)
                .h_fill()
                .show(|ui, index| {
                    ui.column().w_fill().items_center().children(|ui| {
                        ui.column()
                            .w_fill()
                            .max_w(760)
                            .px(24)
                            .py(8)
                            .children(|ui| reader.blocks[index].show(ui));
                    });
                });
            if let Some(index) = target {
                ui.set_top_row(&list, index, 0);
            }
        });
    }
}
