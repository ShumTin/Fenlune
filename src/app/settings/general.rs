use std::path::Path;

use cpui::{Appearance, Theme, Ui};

use crate::document::images::{Location, Settings};
use crate::editor::{EditorSettings, Indent, View};
use crate::file::trash::{DeleteMethod, TrashSettings};
use crate::style::{Icon, Palette};
use crate::workflow::Reveal;

use super::store::{Look, MAX_FONT, MIN_FONT};
use super::{HINT_SIZE, OPTION_SIZE, Panel, Target, divider, group, reset_heading, segment_theme};

impl Panel {
    pub(super) fn general(
        &mut self,
        ui: &mut Ui<'_>,
        look: &mut Look,
        images: &mut Settings,
        trash: &mut TrashSettings,
        root: Option<&Path>,
    ) {
        let defaults = Look::default();
        let reset = (*look != defaults).then_some(|| *look = defaults);
        reset_heading(ui, "外观", reset);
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
            divider(ui);
            self.setting(
                ui,
                Target::WheelZoom,
                "快速调节字号",
                "按住 Ctrl 并滚动鼠标滚轮，放大或缩小正文。",
                |ui| {
                    ui.switch(&mut look.wheel_zoom, "")
                        .aria_label("快速调节字号");
                },
            );
        });
        ui.row().h(21);
        let defaults = root.map(Settings::defaults).unwrap_or_default();
        let reset = (*images != defaults).then_some(|| images.clone_from(&defaults));
        reset_heading(ui, "图片与截图", reset);
        group(ui, |ui| {
            self.location(ui, images);
            if images.location == Location::Shared {
                divider(ui);
                self.directory(ui, images, &defaults, root);
            }
        });
        ui.row().h(21);
        self.trash_settings(ui, trash, root);
        storage_hint(ui, root);
    }

    fn trash_settings(&mut self, ui: &mut Ui<'_>, trash: &mut TrashSettings, root: Option<&Path>) {
        let default = root.map(|dir| dir.join("trash"));
        let custom = trash.directory != default;
        let mut reset = false;
        let changed = custom || trash.method != DeleteMethod::System;
        reset_heading(ui, "文件与回收站", changed.then_some(|| reset = true));
        let mut browse = false;
        let mut open = false;
        let opening = self.opening_folder.is_some();
        let mut restore = reset;
        group(ui, |ui| {
            self.setting(
                ui,
                Target::DeleteMethod,
                "默认删除方式",
                "每次删除时仍可改选，永久删除须再次确认。",
                |ui| {
                    let width = (202. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut trash.method, &DeleteMethod::OPTIONS)
                        .w(width)
                        .aria_label("默认删除方式");
                },
            );
            divider(ui);
            let hint = match &trash.directory {
                None => "目录不可用，请重新选择本机文件夹。".to_owned(),
                Some(_) if cfg!(windows) && !custom => r"%LOCALAPPDATA%\Fenlune\trash".to_owned(),
                Some(dir) => dir.display().to_string(),
            };
            self.setting(
                ui,
                Target::TrashDirectory,
                "Fenlune 回收站目录",
                &hint,
                |ui| {
                    ui.row().gap(6).items_center().children(|ui| {
                        open = Icon::FOLDER_OPEN
                            .small_button(ui, "打开回收站目录")
                            .disabled(trash.directory.is_none() || opening)
                            .clicked();
                        if let Some(dir) = &trash.directory
                            && Icon::COPY.small_button(ui, "复制回收站路径").clicked()
                        {
                            ui.copy_text(dir.to_string_lossy());
                        }
                        if custom
                            && root.is_some()
                            && Icon::ROTATE_CCW
                                .small_button(ui, "恢复默认回收站目录")
                                .clicked()
                        {
                            restore = true;
                        }
                        browse = ui.button("更改目录…").outline().clicked();
                    });
                },
            );
        });
        let muted = Palette::get(ui).muted;
        ui.text("更改目录只影响之后移入的文件，原目录中的文件会保留。")
            .text_size(HINT_SIZE)
            .text_color(muted)
            .w_fill();
        if open && let Some(dir) = &trash.directory {
            match Reveal::folder(ui.waker(), dir.clone()) {
                Ok(task) => self.opening_folder = Some(task),
                Err(message) => {
                    ui.toast(message).warning();
                }
            }
        }
        if browse {
            self.pick_directory(
                ui,
                super::TRASH_PICKER,
                "选择 Fenlune 回收站目录",
                trash.directory.as_deref(),
            );
        }
        if restore
            && let Some(root) = root
            && let Err(err) = trash.reset_directory(root)
        {
            ui.toast("无法创建默认回收站目录")
                .description(err)
                .warning();
            return;
        }
        if reset {
            trash.method = DeleteMethod::System;
        }
    }

    pub(super) fn editor(
        &mut self,
        ui: &mut Ui<'_>,
        editing: &mut EditorSettings,
        root: Option<&Path>,
    ) {
        let defaults = EditorSettings::default();
        let reset = (*editing != defaults).then_some(|| *editing = defaults);
        reset_heading(ui, "编辑器", reset);
        group(ui, |ui| {
            let views = [
                (View::Live, "即时模式"),
                (View::Source, "源码视图"),
                (View::Read, "阅读视图"),
                (View::Split, "分栏模式"),
            ];
            self.setting(
                ui,
                Target::DefaultView,
                "默认打开视图",
                "仅用于新打开的文件。新建和恢复的草稿使用即时模式。",
                |ui| {
                    let width = (154. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut editing.default_view, &views)
                        .w(width)
                        .aria_label("默认打开视图");
                },
            );
            divider(ui);
            let widths = [(Indent::Two, "2 个空格"), (Indent::Four, "4 个空格")];
            self.setting(
                ui,
                Target::Indent,
                "缩进宽度",
                "设置正文每级缩进的空格数。列表和表格保持原有规则。",
                |ui| {
                    let width = (154. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut editing.indent, &widths)
                        .w(width)
                        .aria_label("缩进宽度");
                },
            );
            for (target, title, hint, value) in [
                (
                    Target::AutoPair,
                    "自动配对 Markdown 符号",
                    "补全格式标记，选中文字时用标记包住选区。",
                    &mut editing.auto_pair,
                ),
                (
                    Target::ContinueLists,
                    "回车延续列表和引用",
                    "即时模式下按 Enter 续写，按 Shift+Enter 只换行。",
                    &mut editing.continue_lists,
                ),
            ] {
                divider(ui);
                self.setting(ui, target, title, hint, |ui| {
                    ui.switch(value, "").aria_label(title);
                });
            }
        });
        storage_hint(ui, root);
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
        let stacked = ui.available_width() < 450. * ui.theme().text_scale;
        let highlight = ui.theme().selection;
        let (_, row) = ui
            .row()
            .w_fill()
            .min_h(64)
            .py(10)
            .gap(12)
            .when(stacked, |row| row.flex_col().items_start().gap(7))
            .when(!stacked, |row| row.items_center())
            .when(self.highlighted(target), |row| row.bg(highlight).rounded(6))
            .children_with_response(|ui| {
                ui.column().w_fill().gap(3).children(|ui| {
                    ui.text(title).text_size(OPTION_SIZE).font_medium();
                    ui.text(hint)
                        .text_size(HINT_SIZE)
                        .text_color(colors.muted)
                        .w_fill();
                });
                control(ui);
            });
        self.reveal(ui, target, &row);
    }

    fn location(&mut self, ui: &mut Ui<'_>, images: &mut Settings) {
        let hint = match images.location {
            Location::Shared => "截图保存到统一目录，文稿中使用绝对路径。",
            Location::Assets => "截图保存到文稿旁的 assets 文件夹，文稿中使用相对路径。",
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
            self.pick_directory(ui, super::PICKER, "选择截图目录", images.shared());
        }
    }
}

fn storage_hint(ui: &mut Ui<'_>, root: Option<&Path>) {
    if root.is_none() {
        let muted = Palette::get(ui).muted;
        ui.text("本机数据目录不可用，偏好仅在本次运行中生效。")
            .text_size(HINT_SIZE)
            .text_color(muted);
    }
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
    let theme = segment_theme(ui);
    let icon = |choice, icon: Icon| {
        let color = if *selected == choice {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        icon.bitmap(ui, color)
    };
    let sun = icon(Appearance::Light, Icon::SUN);
    let moon = icon(Appearance::Dark, Icon::MOON);
    let system = icon(Appearance::System, Icon::MONITOR);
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
    let scale = ui.theme().text_scale;
    let width = (224. * scale).min(ui.available_width());
    let track = Theme {
        muted: colors.edge,
        ..ui.theme()
    };
    ui.row().w(width).items_center().gap(9).children(|ui| {
        ui.with_theme(track, |ui| {
            ui.slider(value, MIN_FONT..=MAX_FONT).aria_label("正文字号");
        });
        ui.row().w(34. * scale).center().children(|ui| {
            ui.text(*value)
                .text_size(*value)
                .font_medium()
                .text_color(colors.brand);
        });
    });
}
