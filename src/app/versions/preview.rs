use std::time::Duration;

use cpui::{Color, Ui};

use crate::style::{Icon, Palette, tooltip};

use super::compare::{Comparison, Kind};

pub(super) fn show(
    ui: &mut Ui<'_>,
    diff: &Comparison,
    copied_until: &mut Option<Duration>,
) -> bool {
    let scale = ui.theme().text_scale;
    let compact = ui.available_width() < 366. * scale;
    let same = diff.added == 0 && diff.removed == 0;
    let (added, removed) = if ui.theme().is_dark() {
        (Color::hex(0x72dbaa), Color::hex(0xff9c9c))
    } else {
        (Color::hex(0x116744), Color::hex(0xa23138))
    };
    ui.row().w_fill().items_center().gap(12).children(|ui| {
        if same {
            ui.text("与当前正文相同").muted().text_size(12);
        } else {
            ui.text(if compact {
                "当前"
            } else {
                "从快照到当前正文"
            })
            .text_size(12)
            .muted();
            ui.text(format!("+ {} 行", diff.added))
                .text_color(added)
                .text_size(12);
            ui.text(format!("− {} 行", diff.removed))
                .text_color(removed)
                .text_size(12);
        }
    });
    let colors = Palette::get(ui);
    if diff.lines.is_empty() {
        ui.column().fill().center().children(|ui| {
            ui.text("正文为空").muted();
        });
    } else {
        ui.list(diff.lines.len())
            .h_fill()
            .estimated_row_height(26. * scale)
            .scrollbar_gutter()
            .bordered()
            .rounded_md()
            .show(|ui, i| {
                let line = &diff.lines[i];
                let (prefix, ink, background) = match line.kind {
                    Kind::Context => (" ", colors.ink, colors.paper),
                    Kind::Added => ("+", added, colors.paper.mix(added, 0.09)),
                    Kind::Removed => ("−", removed, colors.paper.mix(removed, 0.09)),
                };
                ui.row()
                    .w_fill()
                    .px(8)
                    .py(3)
                    .gap(5)
                    .bg(background)
                    .children(|ui| {
                        ui.text(prefix).mono().w(15. * scale).text_color(ink);
                        let text = diff.text(line);
                        let body = text.strip_suffix('\n').unwrap_or(text);
                        ui.text(if body.is_empty() { " " } else { body })
                            .mono()
                            .w_fill()
                            .text_color(ink);
                    });
            });
    }
    ui.row()
        .w_fill()
        .items_center()
        .gap(8)
        .justify_end()
        .children(|ui| {
            if ui.available_width() > 520. * scale {
                ui.text("恢复后可撤销，保存时才写入文件。")
                    .w_fill()
                    .muted()
                    .text_size(12);
            }
            let copied = copied_until.is_some_and(|until| ui.elapsed() < until);
            let copy = if compact {
                let icon = if copied { Icon::CHECK } else { Icon::COPY };
                icon.button(ui, "复制旧版正文").clicked()
            } else {
                ui.button(if copied {
                    "已复制"
                } else {
                    "复制旧版正文"
                })
                .aria_label("复制旧版正文")
                .clicked()
            };
            if copy {
                ui.copy_text(&diff.old);
                let delay = Duration::from_secs(2);
                *copied_until = Some(ui.elapsed() + delay);
                ui.request_repaint_after(delay);
            }
            let restore = ui.button("恢复此版本").primary().disabled(same).response();
            tooltip(ui, &restore, "恢复到编辑区，可撤销。保存时才写入文件。");
            restore.clicked()
        })
}
