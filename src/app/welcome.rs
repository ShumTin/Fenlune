use cpui::{ButtonVariant, Shortcut, Theme, Ui, accesskit::Role};

use crate::style::{Icon, Palette};
use crate::workflow::{self, Command};

use super::{DocumentAction, Fenlune, TitleAction};

mod wordmark;

impl Fenlune {
    pub(super) fn start_page(&mut self, ui: &mut Ui<'_>) {
        let command = ui
            .column()
            .fill()
            .center()
            .gap(22)
            .disabled(self.blocked())
            .children(|ui| {
                ui.canvas(196, 56)
                    .aria_role(Role::Heading)
                    .aria_label("Fenlune")
                    .pointer_events_none()
                    .paint(wordmark::draw);
                actions(ui)
            });
        if let Some(command) = command {
            self.pending = Some(DocumentAction::Title(TitleAction::File(command)));
        }
        if !self.docked(ui) && !self.floating {
            // 窄窗放大文字时，纵向排列以避开居中的操作按钮。
            let narrow = ui.window_size().0 < 300. * ui.theme().text_scale;
            ui.row()
                .absolute()
                .left(10)
                .bottom(4)
                .gap(10)
                .when(narrow, |row| row.flex_col().left(1).gap(2))
                .children(|ui| {
                    self.settings(ui);
                    self.theme_button(ui);
                });
        }
    }
}

fn actions(ui: &mut Ui<'_>) -> Option<Command> {
    let base = ui.theme();
    let height = base.control_height + 6.;
    let theme = Theme {
        radius: height / 2.,
        control_height: height,
        border_strong: base.border,
        ..base
    };
    ui.with_theme(theme, |ui| {
        ui.column().min_w(210).gap(9).children(|ui| {
            let mut chosen = None;
            for (command, _, icon, binding) in workflow::commands() {
                let label = match command {
                    Command::New => "新建文件",
                    Command::Open => "打开文件",
                    Command::Folder => "打开文件夹",
                    _ => continue,
                };
                if action_button(ui, command, icon, label, binding.key(ui)) {
                    chosen = Some(command);
                }
            }
            chosen
        })
    })
}

fn action_button(
    ui: &mut Ui<'_>,
    command: Command,
    icon: Icon,
    label: &str,
    shortcut: Option<Shortcut>,
) -> bool {
    let theme = ui.theme();
    let colors = Palette::get(ui);
    let (variant, ink, hint, keycap) = if command == Command::New {
        let text = theme.accent_foreground;
        (ButtonVariant::Primary, text, text, text.alpha(0.13))
    } else {
        (
            ButtonVariant::Outline,
            colors.ink,
            colors.muted,
            colors.chrome,
        )
    };
    ui.stack().w_fill().h(theme.control_height).children(|ui| {
        let clicked = ui
            .button("")
            .w_fill()
            .variant(variant)
            .aria_label(label)
            .when_some(shortcut, |button, key| button.aria_description(key))
            .clicked();
        ui.row()
            .fill()
            .pl(15)
            .pr(9)
            .gap(8)
            .items_center()
            .children(|ui| {
                icon.show(ui, ink);
                ui.text(label).text_color(ink);
                let Some(shortcut) = shortcut else { return };
                ui.spacer();
                ui.row()
                    .px(8)
                    .py(3)
                    .rounded_full()
                    .bg(keycap)
                    .children(|ui| {
                        ui.text(shortcut).text_size(12).text_color(hint);
                    });
            });
        clicked
    })
}
