use std::path::Path;

use cpui::{Appearance, Theme, Ui};

use crate::document::images::{Location, RemoteImages, Settings};
use crate::editor::{EditorSettings, Indent, View};
use crate::file::trash::{DeleteMethod, TrashSettings};
use crate::style::{BodyWidth, Icon, LineSpacing, Palette};
use crate::tabs::Tabs;
use crate::workflow::Reveal;

use super::store::{Look, MAX_FONT, MIN_FONT};
use super::{
    HINT_SIZE, OPTION_SIZE, Panel, Preferences, Target, divider, group, heading, segment_theme,
    store,
};

#[derive(Default, PartialEq, Eq)]
pub(super) struct General {
    pub look: Look,
    pub images: Settings,
    pub trash: TrashSettings,
}

impl General {
    pub(super) fn defaults(root: Option<&Path>) -> Self {
        let Some(root) = root else {
            return Self::default();
        };
        Self {
            images: Settings::defaults(root),
            trash: TrashSettings::defaults(root),
            ..Self::default()
        }
    }
}

impl Preferences {
    pub(super) fn reset_general(&mut self, ui: &mut Ui<'_>, tabs: &mut Tabs, current: &General) {
        let mut defaults = General::defaults(self.root.as_deref());
        if let Some(root) = &self.root {
            if let Err(err) = defaults.trash.reset_directory(root) {
                ui.toast("无法创建默认回收站目录，常规设置未更改")
                    .description(err)
                    .warning();
                return;
            }
            if let Err(err) = store::reset_general(root, current, &defaults) {
                ui.toast("无法恢复常规默认值，请检查配置文件")
                    .description(err)
                    .warning();
                return;
            }
        }
        self.set_look(ui, defaults.look);
        tabs.images = defaults.images;
        tabs.trash = defaults.trash;
    }
}

impl Panel {
    pub(super) fn general(&mut self, ui: &mut Ui<'_>, settings: &mut General, root: Option<&Path>) {
        let General {
            look,
            images,
            trash,
        } = settings;
        heading(ui, "外观");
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
        heading(ui, "图片与截图");
        group(ui, |ui| {
            self.location(ui, images);
            if images.location == Location::Shared {
                divider(ui);
                self.directory(ui, images, root);
            }
            divider(ui);
            self.setting(
                ui,
                Target::RemoteImages,
                "网络图片",
                "选择点击后加载时，打开文稿不会自动请求网络图片。已加载的图片仍可使用。",
                |ui| {
                    let modes = [
                        (RemoteImages::Visible, "可见时自动加载"),
                        (RemoteImages::Click, "点击后加载"),
                    ];
                    let width = (174. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut images.remote, &modes)
                        .w(width)
                        .aria_label("网络图片");
                },
            );
        });
        ui.row().h(21);
        self.trash_settings(ui, trash, root);
        storage_hint(ui, root);
    }

    fn trash_settings(&mut self, ui: &mut Ui<'_>, trash: &mut TrashSettings, root: Option<&Path>) {
        let default = root.map(|dir| dir.join("trash"));
        let custom = trash.directory != default;
        heading(ui, "文件与回收站");
        let mut browse = false;
        let mut open = false;
        let opening = self.opening_folder.is_some();
        group(ui, |ui| {
            self.setting(
                ui,
                Target::DeleteMethod,
                "删除方式",
                "选择从侧栏删除文件时的处理方式。",
                |ui| {
                    let width = (202. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut trash.method, &DeleteMethod::OPTIONS)
                        .w(width)
                        .aria_label("删除方式");
                },
            );
            divider(ui);
            let permanent = trash.method == DeleteMethod::Permanent;
            self.setting(
                ui,
                Target::ConfirmDelete,
                "删除前确认",
                if permanent {
                    "永久删除无法撤销，始终需要确认。"
                } else {
                    "移至回收站前，询问是否删除文件。"
                },
                |ui| {
                    let mut confirm = trash.requires_confirmation();
                    if ui
                        .switch(&mut confirm, "")
                        .disabled(permanent)
                        .aria_label("删除前确认")
                        .changed()
                    {
                        trash.confirm = confirm;
                    }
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
    }

    pub(super) fn editor(
        &mut self,
        ui: &mut Ui<'_>,
        editing: &mut EditorSettings,
        root: Option<&Path>,
    ) {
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
        heading(ui, "正文排版");
        group(ui, |ui| {
            self.setting(
                ui,
                Target::BodyWidth,
                "正文宽度",
                "设置最大宽度。窗口较窄时，正文会随可用空间折行。",
                |ui| {
                    let widths = [
                        (BodyWidth::Narrow, "较窄"),
                        (BodyWidth::Standard, "标准"),
                        (BodyWidth::Wide, "较宽"),
                        (BodyWidth::Window, "随窗口"),
                    ];
                    let width = (154. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut editing.layout.width, &widths)
                        .w(width)
                        .aria_label("正文宽度");
                },
            );
            divider(ui);
            self.setting(
                ui,
                Target::LineSpacing,
                "正文行距",
                "调整即时模式的行间留白和阅读视图的行距。源码和代码块保持原行距。",
                |ui| {
                    let spacing = [
                        (LineSpacing::Compact, "紧凑"),
                        (LineSpacing::Standard, "标准"),
                        (LineSpacing::Loose, "宽松"),
                    ];
                    let width = (154. * ui.theme().text_scale).min(ui.available_width());
                    ui.select(&mut editing.layout.spacing, &spacing)
                        .w(width)
                        .aria_label("正文行距");
                },
            );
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

    fn directory(&mut self, ui: &mut Ui<'_>, images: &mut Settings, root: Option<&Path>) {
        let custom = images.shared() != root.map(|dir| dir.join("images")).as_deref();
        let hint = match images.shared() {
            None => "目录不可用，请重新选择本机文件夹。".to_owned(),
            Some(_) if cfg!(windows) && !custom => r"%LOCALAPPDATA%\Fenlune\images".to_owned(),
            Some(dir) => dir.display().to_string(),
        };
        let pick = Icon::FOLDER_OPEN.bitmap(ui, Palette::get(ui).muted);
        let mut browse = false;
        self.setting(ui, Target::Directory, "统一目录", &hint, |ui| {
            browse = ui.button("选择文件夹…").outline().icon(&pick).clicked();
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
