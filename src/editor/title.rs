use cpui::{Font, FontKind, Key, Rect, Side, Sizing, Ui};

use crate::style::{Palette, interface_theme, metrics, tooltip_at};

use super::menu::title_menu;

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) enum TitleState {
    #[default]
    Idle,
    Editing,
    Blur,
    Submit,
    Cancel,
}

#[derive(Default)]
pub(crate) struct FileTitle {
    pub text: String,
    pub state: TitleState,
}

impl FileTitle {
    pub fn prepare(&mut self, name: &str) {
        if self.state == TitleState::Editing {
            // 虚拟列表滚出首行时，输入框也会离开焦点。
            self.state = TitleState::Blur;
        } else {
            name.clone_into(&mut self.text);
            self.state = TitleState::Idle;
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui<'_>, limit: f32) {
        let base = ui.theme();
        let size = (base.font_size / base.text_scale * 1.25).round();
        let theme = base.with_font_size(size);
        let face = Font::ui(theme.font_size);
        let (line, _) = metrics(ui, face);
        let colors = Palette::get(ui);
        ui.column()
            .w_fill()
            .min_w(0)
            .max_w(limit)
            .font(FontKind::Ui)
            .gap(8)
            .mb(14)
            .children(|ui| {
                ui.stack()
                    .w_fill()
                    .min_w(0)
                    .h(line)
                    .overflow_hidden()
                    .children(|ui| {
                        ui.with_theme(theme, |ui| {
                            if self.state == TitleState::Idle && !self.label(ui, face, line) {
                                return;
                            }
                            ui.key("rename", |ui| self.input(ui));
                        });
                    });
                ui.canvas(Sizing::FILL, 1).pointer_events_none().paint(|p| {
                    let mut x = 0.;
                    while x < p.size().0 {
                        p.rect(Rect::new(x, 0., 4., 1.), colors.edge);
                        x += 8.;
                    }
                });
            });
    }

    fn label(&self, ui: &mut Ui<'_>, face: Font, line: f32) -> bool {
        // 只在文件名上接收双击，右侧空白仍交给正文。展示时不创建输入框。
        let width = ui.font_system().measure(face, &self.text) + 4.;
        let (_, area) = ui
            .row()
            .w_fill()
            .max_w(width)
            .h(line)
            .children_with_response(|_| {});
        if area.double_clicked() {
            return true;
        }
        let hint = "双击重命名文件";
        let color = Palette::get(ui).muted;
        ui.row().w_fill().max_w(width).min_w(0).children(|ui| {
            ui.text(&self.text)
                .w_fill()
                .truncate()
                .text_color(color)
                .aria_label("文件名")
                .aria_description(hint);
        });
        // 避开正文首行。右侧还需容纳提示内边距、与标题的间隔和窗口边距。
        let font = Font::ui(interface_theme(ui.theme()).font_size);
        let space = ui.window_size().0 - area.rect().right();
        let side = if space >= ui.font_system().measure(font, hint) + 24. {
            Side::Right
        } else {
            Side::Top
        };
        tooltip_at(ui, &area, hint, side);
        false
    }

    fn input(&mut self, ui: &mut Ui<'_>) {
        let field = ui
            .text_input(&mut self.text)
            .aria_label("文件名")
            .placeholder("未命名")
            .unframed()
            .w_fill()
            .response();
        if self.state == TitleState::Idle {
            ui.focus(&field);
            ui.select_text(&field, 0..self.text.len());
            self.state = TitleState::Editing;
            ui.request_repaint();
        } else if title_menu(ui, &field, &self.text) {
            self.state = TitleState::Editing;
        } else if ui.input().preedit.is_empty() && ui.key_pressed(Key::Escape) {
            ui.take_key(Key::Escape);
            self.state = TitleState::Cancel;
        } else if field.submitted() && ui.input().preedit.is_empty() {
            ui.take_key(Key::Enter);
            self.state = TitleState::Submit;
        } else if field.focused() {
            self.state = TitleState::Editing;
        }
    }
}
