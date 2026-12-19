use cpui::{Font, FontWeight, Key, Response, Theme, Ui};
use pulldown_cmark::HeadingLevel;

use crate::reader::{Fragment, Weight, draw_fragments, heading_metrics};

use super::menu::title_menu;

fn title_metrics(theme: Theme) -> (f32, f32) {
    heading_metrics(theme.font_size / theme.text_scale, HeadingLevel::H1)
}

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
        let (size, _) = title_metrics(base);
        self.draw(
            ui,
            crate::style::body_font(base.with_font_size(size).font_size),
            0.,
            limit,
        );
    }

    pub(super) fn show_reading(&mut self, ui: &mut Ui<'_>, limit: f32) {
        // 阅读和分栏预览的富文本分别缩放字号和行高，输入框在同一行高中居中。
        let base = ui.theme();
        let (size, height) = title_metrics(base);
        let face = crate::style::body_font(base.text_size(size));
        let metrics = ui.font_system().metrics(face);
        let line = (metrics.ascent + metrics.descent).ceil();
        self.draw(
            ui,
            face.bold(),
            (height * base.text_scale - line) / 2.,
            limit,
        );
    }

    fn draw(&mut self, ui: &mut Ui<'_>, face: Font, inset: f32, limit: f32) {
        let theme = Theme {
            font_size: face.size,
            ..ui.theme()
        };
        let field = ui
            .stack()
            .w_fill()
            .max_w(limit)
            .mt(inset)
            .mb(14. + inset)
            .overflow_hidden()
            .children(|ui| ui.with_theme(theme, |ui| self.input(ui, face)));
        if title_menu(ui, &field, &self.text) {
            self.state = TitleState::Editing;
        } else if self.state == TitleState::Blur
            && ui.input().preedit.is_empty()
            && ui.key_pressed(Key::Escape)
        {
            ui.take_key(Key::Escape);
            self.state = TitleState::Cancel;
        } else if field.submitted() && ui.input().preedit.is_empty() {
            ui.take_key(Key::Enter);
            self.state = TitleState::Submit;
        } else if field.focused() {
            self.state = TitleState::Editing;
        } else if field.lost_focus() {
            self.state = TitleState::Blur;
        }
        // 长文件名编辑结束后从开头显示，避免只看见名称末尾。
        if matches!(
            self.state,
            TitleState::Blur | TitleState::Submit | TitleState::Cancel
        ) {
            ui.select_text(&field, 0..0);
        }
    }

    fn input(&mut self, ui: &mut Ui<'_>, face: Font) -> Response {
        let mut theme = ui.theme();
        let idle = self.state == TitleState::Idle;
        let face = if idle {
            face
        } else {
            crate::style::body_font(face.size)
        };
        let composing = !idle && !ui.input().preedit.is_empty();
        // 输入框保留光标、选区和组词，文字与正文的一级标题复用同一套粗体绘制。
        if !composing {
            theme.foreground = theme.foreground.alpha(0.);
        }
        // 只有文件名本身可以进入改名，右侧的页边空白仍交给正文处理。
        let width = idle.then(|| ui.font_system().measure(face, &self.text) + 12.);
        let field = ui.with_theme(theme, |ui| {
            let available = ui.available_width();
            ui.text_input(&mut self.text)
                .font(crate::style::BODY)
                .aria_label("文件名")
                .placeholder("未命名")
                .unframed()
                .w_fill()
                .when_some(width, |input, width| input.w(width.min(available)))
                .response()
        });
        if !composing && !self.text.is_empty() {
            let part = Fragment {
                text: &self.text,
                weight: Weight::Bold,
                ..Default::default()
            };
            let part = if face.weight == FontWeight::BOLD {
                part
            } else {
                part.bold(ui)
            };
            // 长文件名保持单行，绘制位置跟随原生输入框横向滚动。
            let width = width.unwrap_or_else(|| ui.font_system().measure(face, &self.text) + 12.);
            let offset = ui.scroll_offset(&field);
            ui.stack()
                .absolute()
                .top(0)
                .left(-offset)
                .w(width)
                .children(|ui| {
                    draw_fragments(ui, &[part]).aria_value("");
                });
        }
        field
    }
}
