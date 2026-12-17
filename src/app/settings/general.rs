use std::path::Path;

use cpui::{Appearance, Theme, Ui};

use crate::document::images::{Location, Reference, Settings};
use crate::editor::image_reference;
use crate::style::{Icon, Palette};

use super::store::{Look, MAX_FONT, MIN_FONT};
use super::{Panel, Target, divider, group};

impl Panel {
    pub(super) fn general(
        &mut self,
        ui: &mut Ui<'_>,
        look: &mut Look,
        images: &mut Settings,
        root: Option<&Path>,
    ) {
        reset_heading(ui, "外观", look, &Look::default());
        group(ui, |ui| {
            let hint = match look.theme {
                Appearance::System => "随系统自动切换浅色和深色。",
                Appearance::Light => "所有窗口使用浅色主题。",
                Appearance::Dark => "所有窗口使用深色主题。",
            };
            self.setting(ui, Target::Theme, "界面主题", hint, |ui| {
                theme(ui, &mut look.theme)
            });
            divider(ui);
            self.setting(
                ui,
                Target::Size,
                "正文字号",
                "同时应用于编辑和阅读视图。",
                |ui| {
                    font_size(ui, &mut look.font_size);
                },
            );
        });
        ui.row().h(26);
        let defaults = root.map(Settings::defaults).unwrap_or_default();
        reset_heading(ui, "图片与截图", images, &defaults);
        group(ui, |ui| {
            self.location(ui, images);
            if images.location == Location::Shared {
                divider(ui);
                self.directory(ui, images, &defaults, root);
            }
            divider(ui);
            self.reference(ui, images);
            if self.example {
                divider(ui);
                example(ui, images);
            }
        });
        let muted = Palette::get(ui).muted;
        let icon = if self.example {
            Icon::CHEVRON_UP
        } else {
            Icon::CHEVRON_DOWN
        };
        let chevron = icon.bitmap(ui, muted);
        ui.row()
            .w_fill()
            .items_center()
            .pt(9)
            .gap(10)
            .children(|ui| {
                ui.text("更改设置不会移动已有图片，也不会改写现有文稿。")
                    .text_color(muted)
                    .text_size(12)
                    .w_fill();
                if ui
                    .button("路径示例")
                    .small()
                    .ghost()
                    .icon_end(&chevron)
                    .clicked()
                {
                    self.example = !self.example;
                    ui.request_repaint();
                }
            });
        if root.is_none() {
            ui.text("本机数据目录不可用，偏好仅在本次运行中生效。")
                .text_color(muted);
        }
    }

    fn setting(
        &mut self,
        ui: &mut Ui<'_>,
        target: Target,
        title: &str,
        hint: &str,
        control: impl FnOnce(&mut Ui<'_>),
    ) {
        let colors = Palette::get(ui);
        let stacked = ui.available_width() < 480. * ui.theme().text_scale;
        let (_, row) = ui
            .row()
            .w_fill()
            .min_h(75)
            .py(13)
            .gap(14)
            .when(stacked, |row| row.flex_col().items_start().gap(9))
            .when(!stacked, |row| row.items_center())
            .when(self.highlighted(target), |row| {
                row.bg(colors.select).rounded(6)
            })
            .children_with_response(|ui| {
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text(title).text_size(14).font_medium();
                    ui.text(hint).text_color(colors.muted).w_fill();
                });
                control(ui);
            });
        self.reveal(ui, target, &row);
    }

    fn location(&mut self, ui: &mut Ui<'_>, images: &mut Settings) {
        let hint = match images.location {
            Location::Shared => "将粘贴的截图保存到同一个文件夹。",
            Location::Assets => "保存到文稿旁的 assets 文件夹，草稿首次保存时转存。",
        };
        let options = [
            (Location::Shared, "统一目录"),
            (Location::Assets, "随文稿存放"),
        ];
        self.setting(ui, Target::Location, "截图保存位置", hint, |ui| {
            let width = (154. * ui.theme().text_scale).min(ui.available_width());
            ui.select(&mut images.location, &options)
                .w(width)
                .aria_label("截图保存位置");
        });
    }

    fn directory(
        &mut self,
        ui: &mut Ui<'_>,
        images: &mut Settings,
        defaults: &Settings,
        root: Option<&Path>,
    ) {
        let custom = images.shared() != defaults.shared();
        let hint = match images.shared() {
            None => "目录不可用，请重新选择本机文件夹。".to_owned(),
            Some(_) if cfg!(windows) && !custom => r"%LOCALAPPDATA%\Fenlune\images".to_owned(),
            Some(dir) => dir.display().to_string(),
        };
        let pick = Icon::FOLDER_OPEN.bitmap(ui, Palette::get(ui).muted);
        let mut browse = false;
        self.setting(ui, Target::Directory, "统一目录", &hint, |ui| {
            ui.row().gap(6).items_center().children(|ui| {
                if custom
                    && let Some(root) = root
                    && Icon::ROTATE_CCW.small_button(ui, "恢复默认目录").clicked()
                {
                    images.reset_directory(root);
                }
                browse = ui.button("选择文件夹…").outline().icon(&pick).clicked();
            });
        });
        if browse {
            self.pick_directory(ui, images);
        }
    }

    fn reference(&mut self, ui: &mut Ui<'_>, images: &mut Settings) {
        let hint = match images.reference {
            Reference::Auto => "统一目录用绝对路径，随文稿存放时用相对路径。",
            Reference::Relative => "从文稿所在目录计算，跨盘时使用绝对路径。",
            Reference::Absolute => "写入图片在本机的完整路径。",
        };
        let options = [
            (Reference::Auto, "跟随保存位置"),
            (Reference::Relative, "优先相对路径"),
            (Reference::Absolute, "绝对路径"),
        ];
        self.setting(ui, Target::Reference, "图片引用方式", hint, |ui| {
            let width = (154. * ui.theme().text_scale).min(ui.available_width());
            ui.select(&mut images.reference, &options)
                .w(width)
                .aria_label("图片引用方式");
        });
    }
}

fn reset_heading<T: Clone + PartialEq>(
    ui: &mut Ui<'_>,
    title: &str,
    setting: &mut T,
    defaults: &T,
) {
    let height = ui.theme().control_height_sm;
    let compact = ui.available_width() < 230. * ui.theme().text_scale;
    ui.row()
        .w_fill()
        .min_h(height)
        .items_center()
        .children(|ui| {
            ui.text(title).text_size(17).font_semibold();
            if setting == defaults {
                return;
            }
            ui.spacer();
            let label = format!("恢复{title}默认值");
            let reset = if compact {
                Icon::ROTATE_CCW.small_button(ui, &label).clicked()
            } else {
                let icon = Icon::ROTATE_CCW.bitmap(ui, Palette::get(ui).muted);
                ui.button("恢复默认值")
                    .small()
                    .ghost()
                    .icon(&icon)
                    .aria_label(label)
                    .clicked()
            };
            if reset {
                setting.clone_from(defaults);
            }
        });
    ui.row().h(11);
}

fn theme(ui: &mut Ui<'_>, selected: &mut Appearance) {
    if ui.available_width() < 190. * ui.theme().text_scale + 54. {
        let options = [
            (Appearance::Light, "浅色"),
            (Appearance::Dark, "深色"),
            (Appearance::System, "跟随系统"),
        ];
        ui.select(selected, &options).aria_label("界面主题");
        return;
    }
    let colors = Palette::get(ui);
    let sun = Icon::SUN.bitmap(ui, colors.ink);
    let moon = Icon::MOON.bitmap(ui, colors.ink);
    let system = Icon::MONITOR.bitmap(ui, colors.ink);
    let theme = Theme {
        muted: colors.mist,
        ..ui.theme()
    };
    ui.with_theme(theme, |ui| {
        ui.segmented(selected)
            .aria_label("界面主题")
            .children(|tabs| {
                tabs.item(Appearance::Light, "浅色").icon(&sun);
                tabs.item(Appearance::Dark, "深色").icon(&moon);
                tabs.item(Appearance::System, "跟随系统").icon(&system);
            });
    });
}

fn font_size(ui: &mut Ui<'_>, value: &mut i32) {
    let colors = Palette::get(ui);
    let width = 134. * ui.theme().text_scale;
    ui.row()
        .w(width)
        .items_center()
        .bg(colors.paper)
        .border(1, colors.edge)
        .rounded(6)
        .children(|ui| {
            if Icon::MINUS
                .button(ui, "减小字号")
                .disabled(*value <= MIN_FONT)
                .clicked()
            {
                *value -= 1;
            }
            ui.spacer();
            ui.text(*value).text_size(*value).font_medium();
            ui.spacer();
            if Icon::PLUS
                .button(ui, "增大字号")
                .disabled(*value >= MAX_FONT)
                .clicked()
            {
                *value += 1;
            }
        });
}

fn example(ui: &mut Ui<'_>, images: &Settings) {
    let note = if cfg!(windows) {
        Path::new(r"D:\手记\随手记.md")
    } else {
        Path::new("/手记/随手记.md")
    };
    let colors = Palette::get(ui);
    ui.column().w_fill().py(12).gap(5).children(|ui| {
        ui.text(format_args!("在 {} 中粘贴截图", note.display()))
            .text_color(colors.muted);
        match images.example(note) {
            Ok(path) => {
                ui.text(image_reference("截图", &path))
                    .mono()
                    .w_fill()
                    .selectable();
            }
            Err(error) => {
                ui.text(error).text_color(colors.muted);
            }
        }
    });
}
