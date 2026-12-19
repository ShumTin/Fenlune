use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use cpui::{Align, Key, Sizing, Ui};
use cpui_render::{FontFamily, installed_fonts};

use crate::style::{Families, Icon, Palette, popup, tooltip};

use super::{Panel, Preferences, Target, divider, store};

const PICKER: &str = "font-picker";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Interface,
    Body,
    Mono,
}

impl Category {
    fn row(self) -> (Target, &'static str, &'static str) {
        match self {
            Self::Interface => (
                Target::InterfaceFont,
                "界面字体",
                "用于菜单、侧栏和设置等界面文字。",
            ),
            Self::Body => (
                Target::BodyFont,
                "正文字体",
                "用于即时编辑和阅读视图中的正文。",
            ),
            Self::Mono => (
                Target::MonoFont,
                "等宽字体",
                "用于代码块、行内代码和 Markdown 源码。",
            ),
        }
    }

    fn default_name(self) -> &'static str {
        match self {
            Self::Interface => "系统默认",
            Self::Body => "跟随界面字体",
            Self::Mono => "默认等宽字体",
        }
    }

    fn current(self, fonts: &Families) -> &str {
        match self {
            Self::Interface => &fonts.interface,
            Self::Body => &fonts.body,
            Self::Mono => &fonts.mono,
        }
    }

    fn apply(self, fonts: &mut Families, name: String) {
        match self {
            Self::Interface => fonts.interface = name,
            Self::Body => fonts.body = name,
            Self::Mono => fonts.mono = name,
        }
    }
}

enum Catalog {
    Loading(Receiver<&'static [FontFamily]>),
    Ready(&'static [FontFamily]),
    Failed,
}

pub(super) struct Picker {
    category: Category,
    catalog: Catalog,
    query: String,
    focus: bool,
}

impl Preferences {
    pub(in super::super) fn sync_fonts(&mut self, ui: &mut Ui<'_>) {
        if self.applied_fonts != self.look.fonts {
            self.applied_fonts = self.look.fonts.clone();
            if self.applied_fonts.install(ui.font_system()).is_err() {
                ui.toast("无法加载所选字体，暂时沿用原字体").warning();
            } else {
                ui.waker().wake();
            }
        }
        // 各窗口独立跟踪重绘区域。字体变化不一定改变布局，固定宽度的文字也要重画。
        let revision = ui.font_system().revision();
        ui.stack().absolute().inset(0).children(|ui| {
            ui.custom_area(0, Sizing::FILL, Sizing::FILL)
                .pointer_events_none()
                .revision(revision);
        });
    }

    pub(super) fn font_dialog(&mut self, ui: &mut Ui<'_>, fonts: &mut Families) {
        let Some(picker) = &mut self.panel.font_picker else {
            return;
        };
        let choice = picker.show(ui, fonts);
        let dismissed = ui.dialog_dismissed(PICKER);
        if let Some(name) = choice {
            picker.category.apply(fonts, name);
        } else if !dismissed && ui.is_dialog_open(PICKER) {
            return;
        }
        ui.close_dialog(PICKER);
        self.panel.font_picker = None;
    }
}

impl Panel {
    pub(super) fn font_rows(&mut self, ui: &mut Ui<'_>, fonts: &Families) {
        for category in [Category::Interface, Category::Body, Category::Mono] {
            if category != Category::Interface {
                divider(ui);
            }
            let (target, title, hint) = category.row();
            let mut open = false;
            self.setting(ui, target, title, hint, |ui| {
                let value = category.current(fonts);
                let name = if value.is_empty() {
                    category.default_name()
                } else {
                    value
                };
                let width = (224. * ui.theme().text_scale).min(ui.available_width());
                let height = ui.theme().control_height;
                let colors = Palette::get(ui);
                ui.stack().w(width).h(height).children(|ui| {
                    let response = ui
                        .button("")
                        .ghost()
                        .w_fill()
                        .aria_label(format!("选择{title}"))
                        .aria_description(name)
                        .response();
                    ui.row().fill().items_center().gap(8).px(8).children(|ui| {
                        ui.text(name)
                            .text_size(super::OPTION_SIZE)
                            .w_fill()
                            .text_align(Align::End)
                            .truncate()
                            .text_color(colors.muted);
                        Icon::CHEVRON_RIGHT.show(ui, colors.muted);
                    });
                    tooltip(ui, &response, name);
                    open = response.clicked();
                });
            });
            if open {
                self.font_picker = Some(Picker::new(ui, category));
                ui.open_dialog(PICKER);
            }
        }
    }
}

impl Picker {
    fn new(ui: &Ui<'_>, category: Category) -> Self {
        // 枚举字体会读本机字体文件，只在打开选择框时放到后台执行。
        let (tx, rx) = mpsc::channel();
        let waker = ui.waker();
        let task = thread::Builder::new()
            .name("fenlune-fonts".into())
            .spawn(move || {
                let _ = tx.send(installed_fonts());
                waker.wake();
            });
        let catalog = if task.is_ok() {
            Catalog::Loading(rx)
        } else {
            Catalog::Failed
        };
        Self {
            category,
            catalog,
            query: String::new(),
            focus: true,
        }
    }

    fn show(&mut self, ui: &mut Ui<'_>, fonts: &Families) -> Option<String> {
        if let Catalog::Loading(rx) = &self.catalog {
            match rx.try_recv() {
                Ok(families) => self.catalog = Catalog::Ready(families),
                Err(TryRecvError::Disconnected) => self.catalog = Catalog::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
        let (_, title, _) = self.category.row();
        let current = self.category.current(fonts);
        let scale = ui.theme().text_scale;
        let height = (ui.window_size().1 - 188. - (scale - 1.).max(0.) * 100.).clamp(72., 360.);
        popup::dialog(ui, PICKER, format!("选择{title}"))
            .children(|ui| {
                if Icon::X
                    .small_button(ui, "关闭字体选择")
                    .absolute()
                    .right(10)
                    .top(10)
                    .clicked()
                {
                    ui.close_dialog(PICKER);
                    return None;
                }
                let field = ui
                    .text_input(&mut self.query)
                    .placeholder("搜索本机字体")
                    .aria_label("搜索本机字体")
                    .w_fill()
                    .response();
                if std::mem::take(&mut self.focus) {
                    ui.focus(&field);
                }
                if option(ui, self.category.default_name(), current.is_empty()) {
                    return Some(String::new());
                }
                let families = match self.catalog {
                    Catalog::Ready(families) => families,
                    Catalog::Loading(_) => {
                        catalog_message(ui, height, "正在读取本机字体…");
                        return None;
                    }
                    Catalog::Failed => {
                        catalog_message(ui, height, "读取字体失败，请重新打开选择框。");
                        return None;
                    }
                };
                let term = self.query.trim().to_lowercase();
                let names: Vec<_> = families
                    .iter()
                    .filter(|family| self.category != Category::Mono || family.monospaced)
                    .filter(|family| {
                        store::valid_family(&family.name)
                            && (term.is_empty()
                                || family.name.to_lowercase().contains(&term)
                                || family
                                    .aliases
                                    .iter()
                                    .any(|alias| alias.to_lowercase().contains(&term)))
                    })
                    .map(|family| family.name.as_str())
                    .collect();
                if names.is_empty() {
                    catalog_message(ui, height, "没有匹配的本机字体");
                    return None;
                }
                if names.len() == 1
                    && field.focused()
                    && ui.input().preedit.is_empty()
                    && ui.key_pressed(Key::Enter)
                {
                    return Some(names[0].to_owned());
                }
                let mut choice = None;
                let row = ui.theme().control_height + 6.;
                ui.key(&term, |ui| {
                    ui.list(names.len())
                        .h(height)
                        .row_height(row)
                        .show(|ui, i| {
                            let name = names[i];
                            if option(ui, name, current == name) {
                                choice = Some(name.to_owned());
                            }
                        });
                });
                choice
            })
            .flatten()
    }
}

fn catalog_message(ui: &mut Ui<'_>, height: f32, message: &str) {
    // 提示与列表占用同样的高度，避免加载完成或搜索结果清空时输入框跳动。
    ui.column().w_fill().h(height).center().children(|ui| {
        ui.text(message).muted();
    });
}

fn option(ui: &mut Ui<'_>, name: &str, selected: bool) -> bool {
    let icon = selected.then(|| Icon::CHECK.bitmap(ui, Palette::get(ui).brand));
    ui.button(name)
        .ghost()
        .w_fill()
        .aria_label(name)
        .when_some(icon.as_ref(), |button, icon| button.icon_end(icon))
        .clicked()
}
