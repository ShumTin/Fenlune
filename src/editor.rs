use cpui::{Response, Ui};

use crate::reader::Reader;

use self::live::Paragraph;

mod live;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    #[default]
    Source,
    Live,
    Read,
}

#[derive(Default)]
pub(crate) struct Editor {
    pub view: View,
    input: Option<Response>,
    reader: Option<Reader>,
    scroll: Option<f32>,
    active: Option<live::ActiveParagraph>,
}

impl Editor {
    pub fn show(&mut self, ui: &mut Ui<'_>, source: &mut String, previous: View) {
        if previous != self.view {
            self.active = None;
            if self.view != View::Source {
                ui.clear_focus();
            }
        }
        let forward = self.view == View::Live
            && self.active.is_some_and(|p| p.focused)
            && live::uses_document_keys(ui);
        if forward && let Some(input) = self.input {
            ui.focus(&input);
            self.active = None;
        }
        ui.stack().fill().overflow_hidden().children(|ui| {
            let input = self.source_field(ui, source);
            if input.changed() {
                self.reader = None;
            }
            if self.input.is_none() && !source.is_empty() {
                ui.select_text(&input, 0..0);
            }
            self.input = Some(input);
            if self.view == View::Source {
                if previous != self.view {
                    ui.focus(&input);
                    if let Some(scroll) = self.scroll.take() {
                        ui.set_scroll_offset(&input, scroll);
                    }
                }
                return;
            }
            if previous != self.view {
                self.scroll = (previous == View::Source && self.view == View::Read)
                    .then(|| ui.scroll_offset(&input));
            }
            let Some(selection) = ui.text_selection(&input) else {
                return;
            };
            let reader = self.reader.get_or_insert_with(|| Reader::parse(source));
            let index = reader.block_at(selection.caret);
            let list = match self.view {
                View::Read => page(ui, reader, |ui, row| reader.blocks[row].show(ui)),
                View::Live => {
                    let Some(paragraph) =
                        Paragraph::from_selection(source, &reader.blocks[index], selection)
                    else {
                        self.view = View::Source;
                        ui.focus(&input);
                        return;
                    };
                    let result =
                        paragraph.show(ui, reader, index, &input, self.active.map(|p| p.start));
                    self.active = result.active;
                    if let Some(range) = result.selection {
                        self.view = View::Source;
                        ui.select_text(&input, range);
                        ui.focus(&input);
                    }
                    result.list
                }
                View::Source => return,
            };
            if previous != self.view {
                ui.set_top_row(&list, index, 0);
            } else if forward || input.changed() {
                ui.scroll_to_row(&list, index);
            }
        });
    }

    fn source_field(&self, ui: &mut Ui<'_>, source: &mut String) -> Response {
        // 将非活动的全文移出可见区。移除一帧也会让 CPUI 回收选区和撤销历史。
        let width = ui.window_size().0;
        let pane = ui.column().fill().p(24);
        let pane = if self.view == View::Source {
            pane
        } else {
            pane.absolute().left(-width).w(width).inset_y(0)
        };
        pane.children(|ui| {
            let field = ui
                .textarea(source)
                .aria_label("Markdown 源码")
                .placeholder("开始写作…")
                .large()
                .unframed()
                .h_fill()
                .autofocus();
            match self.view {
                View::Source => field.response(),
                View::Read => field.read_only().tab_stop(false).response(),
                View::Live => field.tab_stop(false).response(),
            }
        })
    }
}

fn page(ui: &mut Ui<'_>, reader: &Reader, mut show: impl FnMut(&mut Ui<'_>, usize)) -> Response {
    ui.list(reader.blocks.len())
        .estimated_row_height(52)
        .h_fill()
        .show(|ui, row| {
            ui.column().w_fill().items_center().children(|ui| {
                ui.column()
                    .w_fill()
                    .max_w(760)
                    .px(24)
                    .py(8)
                    .children(|ui| show(ui, row));
            });
        })
}
