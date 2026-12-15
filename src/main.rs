#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cpui::{App, IconName, Options, Shortcut, Ui};

#[derive(Default)]
struct Fenlune {
    source: String,
    read_only: bool,
}

impl Fenlune {
    fn toolbar(&mut self, ui: &mut Ui<'_>) {
        let composing = !ui.input().preedit.is_empty();
        if !composing && ui.shortcut_pressed(Shortcut::command('e')) {
            self.read_only = !self.read_only;
        }

        ui.row()
            .w_fill()
            .px(20)
            .py(10)
            .gap(8)
            .items_center()
            .children(|ui| {
                ui.icon(IconName::FileText);
                ui.text("未命名").font_semibold();
                ui.spacer();
                ui.segmented(&mut self.read_only)
                    .aria_label("视图")
                    .children(|group| {
                        group
                            .item(false, "源码")
                            .icon(IconName::Edit)
                            .disabled(composing);
                        group
                            .item(true, "只读")
                            .icon(IconName::Eye)
                            .disabled(composing);
                    });
            });
    }
}

impl App for Fenlune {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().children(|ui| {
            let was_read_only = self.read_only;
            self.toolbar(ui);
            ui.separator();
            ui.column().fill().p(24).children(|ui| {
                // 两种视图共用输入框，保留选区、滚动位置和撤销历史。
                let editor = ui
                    .textarea(&mut self.source)
                    .aria_label("Markdown 源码")
                    .placeholder("开始写作…")
                    .large()
                    .unframed()
                    .h_fill()
                    .autofocus();
                let editor = if self.read_only {
                    editor.read_only()
                } else {
                    editor
                };
                let response = editor.response();
                if was_read_only && !self.read_only {
                    ui.focus(&response);
                }
            });
            ui.separator();
            ui.row()
                .w_fill()
                .px(20)
                .py(8)
                .items_center()
                .children(|ui| {
                    ui.text("临时草稿，关闭窗口后不保留").text_sm().muted();
                    ui.spacer();
                    ui.text("Ctrl+E 切换视图").text_sm().muted();
                });
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    let options = Options::new("Fenlune").size(960, 680).min_size(400, 280);
    cpui::run(options, Fenlune::default())
}

#[cfg(test)]
mod tests;
