use cpui::{Font, Key, Ui};

use super::MAX_TEXT_WIDTH;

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

    pub(super) fn show(&mut self, ui: &mut Ui<'_>) {
        let base = ui.theme();
        let theme = base.with_font_size((base.font_size / base.text_scale * 1.6).round());
        let field = ui
            .column()
            .w_fill()
            .max_w(MAX_TEXT_WIDTH)
            .pb(14)
            .children(|ui| {
                // 只有文件名本身可以进入改名，右侧的页边空白仍交给正文处理。
                let width = (ui
                    .font_system()
                    .measure(Font::ui(theme.font_size), &self.text)
                    + 12.)
                    .min(ui.available_width());
                ui.with_theme(theme, |ui| {
                    ui.text_input(&mut self.text)
                        .aria_label("文件名")
                        .placeholder("未命名")
                        .unframed()
                        .w_fill()
                        .when(self.state == TitleState::Idle, |input| input.w(width))
                        .response()
                })
            });
        if self.state == TitleState::Blur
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
}
