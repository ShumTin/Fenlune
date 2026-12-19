use std::path::Path;

use cpui::{Action, Align, Key, KeyCode, Keymap, Shortcut, Ui};

use crate::app::shortcuts::{self, Binding, Group};
use crate::file::FileError;
use crate::style::{Icon, Palette};

use super::{
    Panel, Preferences, Target, content_padding, divider, group, heading, search_input,
    segment_theme, store, write_warning,
};

pub(super) fn modified(ui: &Ui<'_>) -> bool {
    Binding::all()
        .iter()
        .any(|binding| binding.key(ui) != binding.default_key())
}

pub(super) struct Capture {
    binding: Binding,
    candidate: Option<Shortcut>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyClick {
    Edit(Binding),
    Clear(Binding),
    Reset,
}

impl Panel {
    pub(super) fn record_shortcut(&mut self, ui: &mut Ui<'_>) {
        let Some(capture) = &mut self.capture else {
            return;
        };
        let Some(&key) = ui.input().shortcuts.last() else {
            return;
        };
        if !ui.input().preedit.is_empty() {
            return;
        }
        if let KeyCode::Named(named) = key.key {
            // 录入时 Tab 和 Enter 也可能是默认快捷键，不能触发控件的焦点切换。
            ui.take_key(named);
            if named == Key::Escape {
                self.capture = None;
                self.key_error = None;
                return;
            }
        }
        capture.candidate = Some(key);
        self.key_error = capture
            .binding
            .validate(key, ui.keymap())
            .err()
            .map(|message| (capture.binding, message));
    }
}

impl Preferences {
    pub(super) fn finish_shortcut(&mut self, ui: &mut Ui<'_>) {
        let click = self.panel.key_click.take();
        if click.is_none() && ui.window_focused() && !ui.input().released && !ui.input().secondary {
            return;
        }
        if let Some(edit) = self.panel.capture.take() {
            if click == Some(KeyClick::Edit(edit.binding)) {
                self.panel.capture = Some(edit);
                return;
            }
            if click != Some(KeyClick::Reset)
                && click != Some(KeyClick::Clear(edit.binding))
                && self.panel.key_error.is_none()
                && let Some(key) = edit.candidate
            {
                self.set_shortcut(ui, edit.binding, Some(key));
            }
            ui.request_repaint();
        } else if self.panel.key_error.take().is_some() {
            ui.request_repaint();
        }
        if click.is_some() {
            self.panel.key_error = None;
        }
        match click {
            Some(KeyClick::Edit(binding)) => {
                self.panel.capture = Some(Capture {
                    binding,
                    candidate: None,
                });
                ui.clear_focus();
                ui.request_repaint();
            }
            Some(KeyClick::Clear(binding)) => self.set_shortcut(ui, binding, None),
            Some(KeyClick::Reset) => self.apply_keymap(ui, shortcuts::parse([]), store::reset_keys),
            None => {}
        }
    }

    fn set_shortcut(&mut self, ui: &mut Ui<'_>, binding: Binding, key: Option<Shortcut>) {
        if key == binding.resolve(&self.keymap) {
            return;
        }
        let next = shortcuts::changed(&self.keymap, binding, key);
        self.apply_keymap(ui, next, |root| store::save_key(root, binding, key));
    }

    fn apply_keymap(
        &mut self,
        ui: &mut Ui<'_>,
        next: Keymap,
        save: impl FnOnce(&Path) -> Result<(), FileError>,
    ) {
        if let Some(root) = &self.root
            && let Err(err) = save(root)
        {
            write_warning(
                ui,
                "快捷键未保存，已保留原值",
                &root.join(super::config::NAME),
                err,
            );
            return;
        }
        self.keymap = next;
        ui.set_keymap(self.keymap.clone());
        ui.request_repaint();
    }
}

pub(super) fn matches(group: Group, query: &str, map: &Keymap) -> Vec<Binding> {
    let term = query.trim().to_lowercase().replace(' ', "");
    if term.is_empty() {
        return group.bindings().collect();
    }
    // 完整组合键精确比较，避免 Ctrl+T 同时匹配 Ctrl+Tab。
    let chord = if term.contains('+')
        || term.contains('-')
        || term
            .strip_prefix('f')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        Shortcut::parse(&term.replace('+', "-"))
    } else {
        None
    };
    group
        .bindings()
        .filter(|&binding| {
            let key = binding.resolve(map);
            if let Some(chord) = chord {
                return key == Some(chord);
            }
            match term.as_str() {
                "未设置" | "未绑定" => return key.is_none(),
                "已设置" | "已绑定" => return key.is_some(),
                _ => {}
            }
            binding
                .label()
                .to_lowercase()
                .replace(' ', "")
                .contains(&term)
                || binding.group().label().contains(&term)
                || "快捷键".contains(&term)
                || binding.aliases().contains(&term)
                || key.is_some_and(|key| key.to_string().to_lowercase().contains(&term))
        })
        .collect()
}

impl Panel {
    pub(super) fn shortcut_filters(&mut self, ui: &mut Ui<'_>) {
        let padding = content_padding(ui);
        ui.column()
            .w_fill()
            .px(padding)
            .items_center()
            .pb(14)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .max_w(810)
                    .gap(12)
                    .items_center()
                    .children(|ui| {
                        let scale = ui.theme().text_scale;
                        let width = ui.available_width() / scale;
                        if width < 564. {
                            let choices = Group::FILTERS.map(|group| (group, group.label()));
                            ui.select(&mut self.group, &choices)
                                .w(80. * scale + 26.)
                                .aria_label("快捷键分组");
                        } else {
                            ui.with_theme(segment_theme(ui), |ui| {
                                ui.segmented(&mut self.group)
                                    .aria_label("快捷键分组")
                                    .children(|tabs| {
                                        for group in Group::FILTERS {
                                            tabs.item(group, group.label());
                                        }
                                    });
                            });
                        }
                        let placeholder = if width < 255. {
                            "搜索"
                        } else {
                            "搜索命令或快捷键"
                        };
                        let (field, clear) = search_input(
                            ui,
                            &mut self.key_query,
                            "搜索快捷键",
                            placeholder,
                            "清空快捷键搜索",
                        );
                        if clear {
                            ui.replace_text(&field, 0..self.key_query.len(), "");
                            ui.focus(&field);
                        }
                    });
            });
    }

    pub(super) fn shortcuts(&mut self, ui: &mut Ui<'_>) {
        let bindings = matches(self.group, &self.key_query, ui.keymap());
        if bindings.is_empty() {
            let muted = Palette::get(ui).muted;
            ui.text("没有找到匹配的快捷键").text_color(muted);
            return;
        }
        for (index, section) in bindings.chunk_by(|a, b| a.group() == b.group()).enumerate() {
            if index != 0 {
                ui.row().h(19);
            }
            if self.group == Group::All {
                heading(ui, section[0].group().label());
            }
            group(ui, |ui| {
                for (index, &binding) in section.iter().enumerate() {
                    if index != 0 {
                        divider(ui);
                    }
                    ui.key(binding, |ui| self.shortcut_row(ui, binding));
                }
            });
        }
    }

    fn shortcut_row(&mut self, ui: &mut Ui<'_>, binding: Binding) {
        let target = Target::Binding(binding);
        let name = binding.label();
        let current = binding.key(ui);
        let editing = self.capture.as_ref().filter(|edit| edit.binding == binding);
        let scale = ui.theme().text_scale;
        let stacked = ui.available_width() < 364. * scale;
        let theme = ui.theme();
        let (_, row) = ui
            .column()
            .w_fill()
            .px(4)
            .py(3)
            .when(self.highlighted(target), |row| {
                row.bg(theme.selection).rounded(5)
            })
            .children_with_response(|ui| {
                ui.row()
                    .w_fill()
                    .gap(3)
                    .items_center()
                    .when(stacked, |row| row.flex_col().items_start().py(4))
                    .children(|ui| {
                        ui.text(name);
                        if !stacked {
                            ui.spacer();
                        }
                        ui.row()
                            .items_center()
                            .gap(2)
                            .when(stacked, |row| row.w_fill().justify_end())
                            .children(|ui| {
                                if shortcut_button(ui, name, current, editing) {
                                    self.key_click = Some(KeyClick::Edit(binding));
                                }
                                if Icon::X
                                    .small_button(ui, format_args!("清除{name}快捷键"))
                                    .disabled(current.is_none() && editing.is_none())
                                    .clicked()
                                {
                                    self.key_click = Some(KeyClick::Clear(binding));
                                }
                            });
                    });
                if let Some((action, message)) = &self.key_error
                    && *action == binding
                {
                    ui.row()
                        .w_fill()
                        .pt(2)
                        .pb(4)
                        .pr(theme.control_height_sm + 8.)
                        .children(|ui| {
                            ui.text(message)
                                .w_fill()
                                .text_align(Align::End)
                                .text_size(12)
                                .text_color(theme.danger);
                        });
                }
            });
        if self.key_click == Some(KeyClick::Edit(binding))
            || editing.is_some() && !ui.input().shortcuts.is_empty()
        {
            ui.scroll_into_view(&row);
        }
        self.reveal(ui, target, &row);
    }
}

fn shortcut_button(
    ui: &mut Ui<'_>,
    name: &str,
    current: Option<Shortcut>,
    editing: Option<&Capture>,
) -> bool {
    let colors = Palette::get(ui);
    let theme = ui.theme();
    let shown = editing.map_or(current, |edit| edit.candidate);
    let text = if editing.is_some() {
        "请输入快捷键"
    } else {
        "未设置"
    };
    ui.stack().h(theme.control_height).children(|ui| {
        let clicked = ui
            .button("")
            .ghost()
            .absolute()
            .inset(0)
            .aria_label(format_args!("修改{name}快捷键"))
            .aria_description(shown.map_or_else(|| text.to_owned(), |key| key.to_string()))
            .clicked();
        ui.row().h_fill().px(6).items_center().children(|ui| {
            if let Some(key) = shown {
                keycaps(ui, key);
            } else if editing.is_some() {
                ui.row()
                    .px(9)
                    .py(2)
                    .rounded_full()
                    .bg(theme.accent)
                    .center()
                    .children(|ui| {
                        ui.text(text)
                            .text_size(12)
                            .font_semibold()
                            .text_color(theme.accent_foreground);
                    });
            } else {
                ui.text(text).text_size(13).text_color(colors.muted);
            }
        });
        clicked
    })
}

fn keycaps(ui: &mut Ui<'_>, shortcut: Shortcut) {
    let colors = Palette::get(ui);
    let mods = shortcut.mods;
    let key = Shortcut::new(shortcut.key).to_string();
    let parts = [
        (mods.cmd, "Cmd"),
        (mods.ctrl, "Ctrl"),
        (mods.shift, "Shift"),
        (mods.alt, "Alt"),
        (true, key.as_str()),
    ];
    ui.row().gap(4).items_center().children(|ui| {
        for (index, (_, part)) in parts.into_iter().filter(|(show, _)| *show).enumerate() {
            if index != 0 {
                ui.text("+").text_size(11).text_color(colors.muted);
            }
            keycap(ui, part);
        }
    });
}

fn keycap(ui: &mut Ui<'_>, text: &str) {
    let colors = Palette::get(ui);
    ui.row()
        .min_w(19)
        .px(5)
        .py(1)
        .rounded(4)
        .center()
        .bg(colors.mist)
        .border(1, colors.edge)
        .children(|ui| {
            ui.text(text).text_size(11).text_color(colors.ink);
        });
}
