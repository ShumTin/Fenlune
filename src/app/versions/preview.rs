use std::time::Duration;

use cpui::{Align, Color, Font, Sizing, Ui};
use unicode_segmentation::UnicodeSegmentation;

use crate::reader::{TextHighlight, source_line};
use crate::style::{Icon, Palette, code_line_height, tooltip};

use super::compare::{Comparison, Line, Row};

const GAP: f32 = 8.;

#[derive(Default)]
struct Common {
    prefix: usize,
    suffix: usize,
}

impl Common {
    // 替换行的相同首尾保留浅色，变化处加深。按字素比较，避免切开组合字符和表情。
    fn between(row: &Row<'_>) -> Self {
        let (Some(left), Some(right)) = (&row.before, &row.after) else {
            return Self::default();
        };
        let a = left.text.trim_end_matches('\n');
        let b = right.text.trim_end_matches('\n');
        let prefix = a
            .graphemes(true)
            .zip(b.graphemes(true))
            .take_while(|(x, y)| x == y)
            .map(|(x, _)| x.len())
            .sum::<usize>();
        let suffix = a[prefix..]
            .graphemes(true)
            .rev()
            .zip(b[prefix..].graphemes(true).rev())
            .take_while(|(x, y)| x == y)
            .map(|(x, _)| x.len())
            .sum();
        Self { prefix, suffix }
    }

    fn highlight(&self, text: &str, color: Color) -> Option<TextHighlight> {
        let range = self.prefix..text.len() - self.suffix;
        (!range.is_empty() && range.len() < text.len()).then_some(TextHighlight { range, color })
    }
}

struct Pane {
    title: &'static str,
    sign: &'static str,
    ink: Color,
    count: usize,
}

impl Pane {
    fn heading(&self, ui: &mut Ui<'_>) {
        ui.row().w_fill().items_center().gap(8).children(|ui| {
            ui.text(self.title).text_size(12).muted().truncate();
            ui.text(format!("{} {} 行", self.sign, self.count))
                .text_color(self.ink)
                .text_size(12)
                .truncate();
        });
    }

    fn cell(&self, ui: &mut Ui<'_>, line: Option<Line<'_>>, gutter: f32, change: Option<&Common>) {
        let colors = Palette::get(ui);
        let Some(line) = line else {
            placeholder(ui, colors);
            return;
        };
        let background = change.map_or(colors.paper, |_| colors.paper.mix(self.ink, 0.11));
        let text = line.text.strip_suffix('\n').unwrap_or(line.text);
        let advance = code_line_height(ui.theme()) / ui.theme().text_scale;
        ui.row()
            .w_fill()
            .min_w(0)
            .items_start()
            .mono()
            .px(6)
            .gap(4)
            .bg(background)
            .children(|ui| {
                if gutter > 0. {
                    ui.text(line.number)
                        .w(gutter)
                        .line_height(advance)
                        .text_align(Align::End)
                        .text_color(colors.muted);
                }
                ui.text(if change.is_some() { self.sign } else { " " })
                    .line_height(advance)
                    .text_color(self.ink);
                let hit = change.and_then(|c| c.highlight(text, colors.paper.mix(self.ink, 0.27)));
                ui.column()
                    .w_fill()
                    .min_w(0)
                    .children(|ui| source_line(ui, text, hit.as_slice()));
            });
    }
}

fn placeholder(ui: &mut Ui<'_>, colors: Palette) {
    ui.column()
        .w_fill()
        .min_w(0)
        .bg(colors.chrome)
        .children(|ui| {
            ui.canvas(Sizing::FILL, Sizing::FILL)
                .pointer_events_none()
                .paint(|p| {
                    let (w, h) = p.size();
                    let mut x = 0.;
                    while x < w + h {
                        p.line((x, 0.), (x - h, h), 1., colors.line);
                        x += 7.;
                    }
                });
        });
}

fn comparison(ui: &mut Ui<'_>, diff: &Comparison) {
    let theme = ui.theme();
    let scale = theme.text_scale;
    let (added, removed) = if theme.is_dark() {
        (Color::hex(0x72dbaa), Color::hex(0xff9c9c))
    } else {
        (Color::hex(0x116744), Color::hex(0xa23138))
    };
    let left = Pane {
        title: "历史快照",
        sign: "−",
        ink: removed,
        count: diff.removed,
    };
    let right = Pane {
        title: "当前正文",
        sign: "+",
        ink: added,
        count: diff.added,
    };
    let number = ui
        .font_system()
        .measure(Font::mono(theme.font_size), &diff.rows.to_string())
        .ceil();
    let gutter = if ui.available_width() > 2. * number + 250. * scale {
        number
    } else {
        0.
    };
    ui.row().w_fill().gap(GAP).children(|ui| {
        left.heading(ui);
        right.heading(ui);
    });
    ui.stack().fill().children(|ui| {
        ui.row().fill().gap(GAP).children(|ui| {
            for _ in 0..2 {
                ui.column().fill().bordered().rounded_sm();
            }
        });
        if diff.rows == 0 {
            ui.row().fill().gap(GAP).children(|ui| {
                for _ in 0..2 {
                    ui.column().fill().center().children(|ui| {
                        ui.text("正文为空").muted();
                    });
                }
            });
            return;
        }
        // 共用一个虚拟列表。每对正文按较高一侧折行，滚动时两栏始终对齐。
        ui.column().fill().p(1).children(|ui| {
            ui.list(diff.rows)
                .h_fill()
                .estimated_row_height(24. * scale)
                .show(|ui, i| {
                    let row = diff.row(i);
                    let change = row.changed.then(|| Common::between(&row));
                    ui.row()
                        .w_fill()
                        .items_stretch()
                        .gap(GAP + 2.)
                        .children(|ui| {
                            left.cell(ui, row.before, gutter, change.as_ref());
                            right.cell(ui, row.after, gutter, change.as_ref());
                        });
                });
        });
    });
}

pub(super) fn show(
    ui: &mut Ui<'_>,
    diff: &Comparison,
    copied_until: &mut Option<Duration>,
) -> bool {
    let scale = ui.theme().text_scale;
    let compact = ui.available_width() < 366. * scale;
    let same = diff.added == 0 && diff.removed == 0;
    comparison(ui, diff);
    ui.row()
        .w_fill()
        .items_center()
        .gap(8)
        .justify_end()
        .children(|ui| {
            if same {
                ui.text("与当前正文相同")
                    .w_fill()
                    .muted()
                    .text_size(12)
                    .truncate();
            } else if ui.available_width() > 520. * scale {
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
