use std::path::{Path, PathBuf};
use std::time::Duration;

use cpui::{Appearance, FileDialog, Key, Options, Response, Shortcut, Theme, Ui, Window};

use crate::chrome;
use crate::document::images::{Location, Settings};
use crate::style::{Icon, Palette};
use crate::workflow;

use self::keys::Group;
use self::store::Look;
use super::window::initial_bounds;

#[cfg(windows)]
mod caption;
mod general;
mod keys;
mod store;
#[cfg(test)]
mod tests;

const SIZE: (f32, f32) = (960., 680.);
const MIN: (f32, f32) = (660., 400.);
const PICKER: &str = "settings-image-directory";

pub(super) fn window_id() -> Window {
    Window::named("settings")
}

pub(super) fn open(ui: &mut Ui<'_>) {
    let mut options = Options::new("设置").decorations(false);
    if let Some(screen) = ui.window_monitor() {
        let work = screen.work_area;
        let (x, y) = ui.window_position().unwrap_or((work.x, work.y));
        let (w, h) = ui.window_size();
        let origin = (x + (w - SIZE.0) / 2., y + (h - SIZE.1) / 2.);
        let r = initial_bounds(origin, SIZE, work);
        options = options
            .size(r.w, r.h)
            .min_size(MIN.0.min(r.w), MIN.1.min(r.h))
            .position(r.x, r.y);
    } else {
        options = options.size(SIZE.0, SIZE.1).min_size(MIN.0, MIN.1);
    }
    // 同名窗口已打开时由 CPUI 还原并置前，不重设用户调整过的大小和位置。
    ui.open_window(window_id(), options);
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Page {
    #[default]
    General,
    Keys,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Theme,
    Size,
    Location,
    Directory,
    Reference,
    Binding(Group, Shortcut),
    About,
}

struct Highlight {
    target: Target,
    until: Duration,
    reveal: bool,
}

#[derive(Default)]
struct Panel {
    page: Page,
    group: Group,
    query: String,
    highlight: Option<Highlight>,
    example: bool,
    #[cfg(windows)]
    picker: Option<FileDialog>,
    #[cfg(windows)]
    caption_scale: f32,
}

#[derive(Default)]
pub(super) struct Preferences {
    root: Option<PathBuf>,
    pub(super) look: Look,
    panel: Panel,
}

impl Preferences {
    pub(super) fn load(&mut self, dir: &Path, images: &mut Settings) {
        self.root = Some(dir.to_owned());
        self.look = Look::load(dir);
        *images = Settings::load(dir);
    }

    pub(super) fn closed(&mut self) {
        self.panel = Panel::default();
    }

    #[cfg(windows)]
    pub(super) fn opening_picker(&self) -> bool {
        self.panel.picker.is_some()
    }

    pub(super) fn set_theme(&mut self, ui: &mut Ui<'_>, theme: Appearance) {
        self.apply_look(ui, Look { theme, ..self.look });
    }

    fn apply_look(&mut self, ui: &mut Ui<'_>, next: Look) {
        if let Some(root) = &self.root
            && let Err(err) = next.save(root, self.look)
        {
            ui.toast("外观设置未保存，已保留原值")
                .description(err)
                .warning();
            return;
        }
        if next.theme != self.look.theme {
            ui.set_appearance(next.theme);
        }
        self.look = next;
        ui.request_repaint();
    }

    pub(super) fn show(&mut self, ui: &mut Ui<'_>, images: &mut Settings) {
        let mut look = self.look;
        let mut next = images.clone();
        self.panel.receive_directory(ui, &mut next);
        self.panel
            .show(ui, &mut look, &mut next, self.root.as_deref());
        if look != self.look {
            self.apply_look(ui, look);
        }
        if *images != next {
            if let Some(root) = &self.root
                && let Err(err) = store::save_images(root, &next, images)
            {
                ui.toast("图片设置未保存，已保留原值")
                    .description(err)
                    .warning();
                return;
            }
            *images = next;
            ui.request_repaint();
        }
    }
}

impl Panel {
    fn pick_directory(&mut self, ui: &mut Ui<'_>, images: &Settings) {
        let mut picker = FileDialog::open_folder().title("选择截图目录");
        if let Some(dir) = images.shared() {
            picker = picker.directory(dir);
        }
        #[cfg(windows)]
        if workflow::window_handle(ui).is_some() {
            self.picker = Some(picker);
            ui.request_repaint();
            return;
        }
        ui.show_file_dialog(PICKER, picker);
    }

    fn receive_directory(&mut self, ui: &mut Ui<'_>, images: &mut Settings) {
        let mut outcome = workflow::chosen_path(ui, PICKER);
        #[cfg(windows)]
        if let Some(picker) = self.picker.take() {
            outcome = Some(workflow::show_system_dialog(ui, &picker));
        }
        match outcome {
            Some(Ok(Some(dir))) => {
                if let Err(message) = images.choose_directory(dir) {
                    ui.toast(message).warning();
                }
            }
            Some(Err(())) => {
                ui.toast("无法打开系统文件夹选择器，请重试。").warning();
            }
            _ => {}
        }
    }

    fn show(
        &mut self,
        ui: &mut Ui<'_>,
        look: &mut Look,
        images: &mut Settings,
        root: Option<&Path>,
    ) {
        #[cfg(windows)]
        if self.caption_scale != ui.scale_factor() && caption::install(ui) {
            self.caption_scale = ui.scale_factor();
        }
        let colors = Palette::get(ui);
        let scale = ui.theme().text_scale;
        let width = ui.window_size().0;
        let sidebar = (width * 0.227)
            .clamp(174., 218.)
            .max((144. * scale).min(width * 0.34));
        let theme = Theme {
            control_height: ui.theme().control_height.max(34.),
            border: colors.edge,
            border_strong: colors.edge,
            ..ui.theme()
        };
        if let Some(mark) = &self.highlight {
            if ui.elapsed() >= mark.until {
                self.highlight = None;
            } else {
                ui.request_repaint_after(mark.until - ui.elapsed());
            }
        }
        ui.column().fill().bg(colors.paper).children(|ui| {
            title_bar(ui);
            ui.with_theme(theme, |ui| {
                ui.row().fill().children(|ui| {
                    ui.column()
                        .w(sidebar)
                        .h_fill()
                        .bg(colors.chrome)
                        .px(13)
                        .pt(18)
                        .children(|ui| {
                            self.navigation(ui, images);
                        });
                    ui.column().w(1).h_fill().bg(colors.line);
                    let searching = !self.query.trim().is_empty();
                    ui.key((self.page, searching, self.group), |ui| {
                        let padding = if width < 840. { 22. } else { 37. };
                        ui.scroll()
                            .fill()
                            .items_center()
                            .px(padding)
                            .py(29)
                            .children(|ui| {
                                ui.column().w_fill().max_w(810).children(|ui| {
                                    if searching {
                                        self.results(ui, images);
                                        return;
                                    }
                                    match self.page {
                                        Page::General => self.general(ui, look, images, root),
                                        Page::Keys => self.shortcuts(ui),
                                        Page::About => about(ui),
                                    }
                                });
                            });
                    });
                });
            });
        });
    }

    fn navigation(&mut self, ui: &mut Ui<'_>, images: &Settings) {
        let colors = Palette::get(ui);
        let composing = !ui.input().preedit.is_empty();
        let find = !composing && ui.shortcut_pressed(Shortcut::command('f'));
        let escape = !composing && ui.key_pressed(Key::Escape);
        let search = Icon::SEARCH.bitmap(ui, colors.muted);
        let slot = (!self.query.is_empty()).then(|| Icon::X.bitmap(ui, colors.muted.alpha(0.)));
        let mut clear = false;
        let field = ui.stack().w_fill().children(|ui| {
            let response = ui
                .text_input(&mut self.query)
                .icon(&search)
                .when_some(slot.as_ref(), |input, icon| input.icon_end(icon))
                .aria_label("搜索设置")
                .placeholder("搜索设置")
                .response();
            if slot.is_some() {
                let y = (ui.theme().control_height - ui.theme().control_height_sm) / 2.;
                clear = Icon::X
                    .small_button(ui, "清空搜索")
                    .absolute()
                    .right(3)
                    .top(y)
                    .clicked();
            }
            response
        });
        if find {
            ui.focus(&field);
            ui.select_text(&field, 0..self.query.len());
        }
        if escape && self.query.is_empty() {
            ui.request_close();
        } else if clear || escape {
            ui.replace_text(&field, 0..self.query.len(), "");
            ui.focus(&field);
        }
        if field.submitted()
            && !composing
            && !self.query.trim().is_empty()
            && let Some((_, target)) = self.matches(images).first()
        {
            self.navigate(ui, *target);
        }
        ui.column().w_fill().pt(18).gap(4).children(|ui| {
            for (page, name, icon) in [
                (Page::General, "常规", Icon::SETTINGS_2),
                (Page::Keys, "快捷键", Icon::KEYBOARD),
                (Page::About, "关于", Icon::INFO),
            ] {
                if page == Page::About {
                    ui.column().w_fill().px(9).py(9).children(divider);
                }
                if self.nav_button(ui, page, name, icon) && !composing {
                    self.page = page;
                    self.query.clear();
                    self.highlight = None;
                    ui.request_repaint();
                }
            }
        });
    }

    fn nav_button(&self, ui: &mut Ui<'_>, page: Page, name: &str, icon: Icon) -> bool {
        let colors = Palette::get(ui);
        let height = ui.theme().control_height;
        let selected = self.query.trim().is_empty() && self.page == page;
        ui.stack()
            .w_fill()
            .h(height)
            .rounded(7)
            .when(selected, |row| row.bg(colors.select))
            .children(|ui| {
                let clicked = ui.button("").w_fill().ghost().aria_label(name).clicked();
                ui.row()
                    .fill()
                    .items_center()
                    .px(12)
                    .gap(11)
                    .children(|ui| {
                        icon.show(ui, if selected { colors.ink } else { colors.muted });
                        ui.text(name)
                            .text_size(14)
                            .when(selected, |label| label.font_semibold());
                    });
                clicked
            })
    }

    fn matches(&self, images: &Settings) -> Vec<(&'static str, Target)> {
        let term = self.query.trim().to_lowercase();
        let mut matches = Vec::new();
        for (label, words, target) in [
            (
                "界面主题",
                "常规 外观 浅色 深色 明暗 夜间 颜色 跟随系统 theme dark light",
                Target::Theme,
            ),
            (
                "正文字号",
                "常规 外观 字体 文字 大小 阅读 编辑 缩放 font size",
                Target::Size,
            ),
            (
                "截图保存位置",
                "常规 图片与截图 随文稿存放 assets 粘贴",
                Target::Location,
            ),
            (
                "统一目录",
                "常规 图片与截图 保存位置 路径 选择文件夹",
                Target::Directory,
            ),
            (
                "图片引用方式",
                "常规 图片与截图 绝对路径 优先相对路径 跟随保存位置 路径示例",
                Target::Reference,
            ),
            ("关于 Fenlune", "版本 平台 框架 界面图标", Target::About),
        ] {
            if !label.to_lowercase().contains(&term) && !words.contains(&term) {
                continue;
            }
            // 随文稿存放时目录行不可见，跳转到可以切回统一目录的控件。
            let item = match (target, images.location) {
                (Target::Directory, Location::Assets) => ("截图保存位置", Target::Location),
                _ => (label, target),
            };
            if !matches.contains(&item) {
                matches.push(item);
            }
        }
        // 完整组合键精确比较，避免 Ctrl+T 同时匹配 Ctrl+Tab。
        let chord = if term.contains('+') {
            Shortcut::parse(&term.replace(' ', "").replace('+', "-"))
        } else {
            None
        };
        for group in Group::ALL {
            for (name, shortcut) in group.bindings() {
                let found = match chord {
                    Some(key) => shortcut == key,
                    None => {
                        name.contains(&term)
                            || format!("快捷键 {} {shortcut}", group.label())
                                .to_lowercase()
                                .contains(&term)
                    }
                };
                if found {
                    matches.push((name, Target::Binding(group, shortcut)));
                }
            }
        }
        matches
    }

    fn results(&mut self, ui: &mut Ui<'_>, images: &Settings) {
        heading(ui, "搜索结果");
        let matches = self.matches(images);
        if matches.is_empty() {
            let muted = Palette::get(ui).muted;
            ui.text("没有找到匹配的设置或快捷键").text_color(muted);
        }
        for (name, target) in matches {
            let hint = match target {
                Target::About => "关于".to_owned(),
                Target::Binding(_, key) => key.to_string(),
                _ => "常规".to_owned(),
            };
            if result_button(ui, name, &hint) {
                self.navigate(ui, target);
            }
        }
    }

    fn navigate(&mut self, ui: &mut Ui<'_>, target: Target) {
        self.query.clear();
        self.page = match target {
            Target::Binding(group, _) => {
                self.group = group;
                Page::Keys
            }
            Target::About => Page::About,
            _ => Page::General,
        };
        let duration = Duration::from_millis(1600);
        self.highlight = Some(Highlight {
            target,
            until: ui.elapsed() + duration,
            reveal: true,
        });
        ui.clear_focus();
        ui.request_repaint();
    }

    fn highlighted(&self, target: Target) -> bool {
        self.highlight.as_ref().is_some_and(|h| h.target == target)
    }

    fn reveal(&mut self, ui: &mut Ui<'_>, target: Target, row: &Response) {
        if let Some(mark) = &mut self.highlight
            && mark.target == target
            && mark.reveal
        {
            ui.scroll_into_view(row);
            mark.reveal = false;
        }
    }
}

fn title_bar(ui: &mut Ui<'_>) {
    let colors = Palette::get(ui);
    ui.row()
        .w_fill()
        .h(chrome::CAPTION)
        .items_center()
        .bg(colors.chrome)
        .drag_window()
        .children(|ui| {
            ui.row().w(chrome::WINDOW_CONTROLS_WIDTH);
            ui.spacer();
            ui.text("设置").font_semibold();
            ui.spacer();
            chrome::window_controls(ui);
        });
    divider(ui);
}

fn result_button(ui: &mut Ui<'_>, name: &str, hint: &str) -> bool {
    let colors = Palette::get(ui);
    let stacked = ui.available_width() < 285. * ui.theme().text_scale;
    let height = ui.theme().control_height * if stacked { 2. } else { 1. };
    ui.stack().w_fill().h(height).children(|ui| {
        let theme = Theme {
            control_height: height,
            ..ui.theme()
        };
        let clicked = ui.with_theme(theme, |ui| {
            ui.button("")
                .w_fill()
                .ghost()
                .aria_label(name)
                .aria_description(hint)
                .clicked()
        });
        ui.row()
            .fill()
            .items_center()
            .px(10)
            .gap(10)
            .children(|ui| {
                if stacked {
                    ui.column().w_fill().children(|ui| {
                        ui.text(name);
                        ui.text(hint).text_color(colors.muted);
                    });
                } else {
                    ui.text(name);
                    ui.spacer();
                    ui.text(hint).text_color(colors.muted);
                }
                Icon::CHEVRON_RIGHT.show(ui, colors.muted);
            });
        clicked
    })
}

fn heading(ui: &mut Ui<'_>, text: &str) {
    ui.row().w_fill().pb(13).children(|ui| {
        ui.text(text).text_size(17).font_semibold();
    });
}

fn divider(ui: &mut Ui<'_>) {
    let line = Palette::get(ui).line;
    ui.row().w_fill().h(1).bg(line);
}

fn group(ui: &mut Ui<'_>, draw: impl FnOnce(&mut Ui<'_>)) {
    let colors = Palette::get(ui);
    let background = if ui.theme().is_dark() {
        colors.chrome
    } else {
        colors.paper.mix(colors.chrome, 0.7)
    };
    ui.column()
        .w_fill()
        .px(20)
        .rounded(11)
        .bg(background)
        .children(draw);
}

fn about(ui: &mut Ui<'_>) {
    heading(ui, "关于 Fenlune");
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "Windows x64".to_owned(),
        ("windows", "aarch64") => "Windows ARM64".to_owned(),
        (system, arch) => format!("{system} · {arch}"),
    };
    let colors = Palette::get(ui);
    group(ui, |ui| {
        for (name, value) in [
            ("当前版本", env!("CARGO_PKG_VERSION")),
            ("运行平台", &platform),
            ("界面框架", "CPUI"),
            ("界面图标", "Lucide"),
        ] {
            if name != "当前版本" {
                divider(ui);
            }
            ui.row().w_fill().min_h(65).items_center().children(|ui| {
                ui.text(name).text_size(14);
                ui.spacer();
                ui.text(value).text_color(colors.muted);
            });
        }
    });
}
