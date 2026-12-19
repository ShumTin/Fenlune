use std::path::Path;

use cpui::{Bitmap, Response, Ui};
use fenlune::Edition;
#[cfg(windows)]
use fenlune::integration::update;
use miniz_oxide::inflate::decompress_to_vec_zlib;

use crate::style::{Icon, Palette, tooltip};
use crate::workflow::Reveal;

use super::{
    HINT_SIZE, OPTION_SIZE, Panel, Target, divider, group, heading, information_dialog,
    segment_theme,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const LICENSE_DIALOG: &str = "settings-license";
const PROJECT_LICENSE: &str = include_str!("../../../LICENSE");

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum LicensePage {
    Project,
    Notice,
    ThirdParty,
}

pub(super) struct License {
    page: LicensePage,
    text: String,
    trigger: Response,
}

impl License {
    fn show(&mut self, ui: &mut Ui<'_>, height: f32) {
        let previous = self.page;
        ui.with_theme(segment_theme(ui), |ui| {
            ui.segmented(&mut self.page)
                .aria_label("许可内容")
                .children(|tabs| {
                    tabs.item(LicensePage::Project, "Fenlune");
                    tabs.item(LicensePage::Notice, "品牌声明");
                    tabs.item(LicensePage::ThirdParty, "第三方声明");
                });
        });
        if previous != self.page {
            self.text = match self.page {
                LicensePage::Project => PROJECT_LICENSE.to_owned(),
                LicensePage::Notice => include_str!("../../../NOTICE").to_owned(),
                LicensePage::ThirdParty => {
                    decompress_to_vec_zlib(include_bytes!("../../../assets/third-party.zlib"))
                        .ok()
                        .and_then(|bytes| String::from_utf8(bytes).ok())
                        .unwrap_or_else(|| "无法读取内置第三方声明。".to_owned())
                }
            };
        }
        let label = match self.page {
            LicensePage::Project => "Apache License 2.0 全文",
            LicensePage::Notice => "Fenlune 名称与应用图标声明",
            LicensePage::ThirdParty => "第三方组件清单和许可全文",
        };
        ui.key(self.page, |ui| {
            ui.textarea(&mut self.text)
                .h(height)
                .read_only()
                .aria_label(label);
        });
    }
}

// 编译时只取关于页需要的 PNG，避免把整套 Windows 图标再次打进程序。
const fn logo_png(pixels: u8) -> &'static [u8] {
    let icon = include_bytes!("../../../assets/fenlune.ico");
    let count = u16::from_le_bytes([icon[4], icon[5]]) as usize;
    let (entries, _) = icon.split_at(6).1.as_chunks::<16>();
    let mut i = 0;
    while i < count {
        let entry = entries[i];
        if entry[0] == pixels {
            let (fields, _) = entry.as_chunks::<4>();
            let len = u32::from_le_bytes(fields[2]) as usize;
            let offset = u32::from_le_bytes(fields[3]) as usize;
            return icon.split_at(offset).1.split_at(len).0;
        }
        i += 1;
    }
    panic!("应用图标缺少关于页所需的尺寸")
}

fn logo(ui: &mut Ui<'_>, size: f32) {
    static NORMAL: [u8; logo_png(80).len()] = *logo_png(80).first_chunk().unwrap();
    static LARGE: [u8; logo_png(128).len()] = *logo_png(128).first_chunk().unwrap();
    let png: &[u8] = if size * ui.scale_factor() <= 80. {
        &NORMAL
    } else {
        &LARGE
    };
    let image = ui.local(("fenlune-logo", png.len()), || Bitmap::from_png(png).ok());
    if let Some(image) = image {
        ui.image(&image).size(size, size).alt("Fenlune 应用图标");
    }
}

fn platform(edition: Option<Edition>) -> String {
    let system = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "Windows x64".to_owned(),
        ("windows", "aarch64") => "Windows ARM64".to_owned(),
        (system, arch) => format!("{system} · {arch}"),
    };
    match edition {
        Some(Edition::Portable) => format!("便携版 · {system}"),
        Some(Edition::Installed) => format!("安装版 · {system}"),
        None => system,
    }
}

impl Panel {
    pub(super) fn about(&mut self, ui: &mut Ui<'_>, data: Option<(&Path, Edition)>) {
        self.product(ui, data.map(|(_, edition)| edition));
        #[cfg(windows)]
        {
            self.update_rows(ui, data);
            ui.row().h(21);
        }
        self.links(ui);
    }

    fn product(&mut self, ui: &mut Ui<'_>, edition: Option<Edition>) {
        let colors = Palette::get(ui);
        let highlight = ui.theme().selection;
        let compact = ui.window_size().1 < 500.;
        let (_, product) = ui
            .column()
            .w_fill()
            .items_center()
            .pt(if compact { 16 } else { 30 })
            .pb(if compact { 16 } else { 26 })
            .children_with_response(|ui| {
                logo(ui, if compact { 56. } else { 80. });
                ui.row().pt(8).children(|ui| {
                    ui.text("Fenlune").text_size(26).font_semibold();
                });
                ui.row()
                    .items_center()
                    .gap(5)
                    .rounded(6)
                    .px(6)
                    .when(self.highlighted(Target::About), |row| row.bg(highlight))
                    .children(|ui| {
                        ui.text("当前版本")
                            .text_size(HINT_SIZE)
                            .text_color(colors.muted);
                        ui.text(VERSION).text_size(HINT_SIZE).font_medium();
                        if Icon::COPY.small_button(ui, "复制版本号").clicked() {
                            ui.copy_text(VERSION);
                            ui.toast("已复制版本号");
                        }
                    });
                ui.text(platform(edition))
                    .text_size(HINT_SIZE)
                    .text_color(colors.muted);
            });
        self.reveal(ui, Target::About, &product);
    }

    fn links(&mut self, ui: &mut Ui<'_>) {
        heading(ui, "项目与致谢");
        group(ui, |ui| {
            #[cfg(windows)]
            let project = update::project_page();
            for (index, (target, name, link, url)) in [
                #[cfg(windows)]
                (Target::Project, "项目主页", "GitHub", project.as_str()),
                (Target::Framework, "界面框架", "CPUI", "https://cpui.io/"),
                (Target::Icons, "界面图标", "Lucide", "https://lucide.dev/"),
            ]
            .into_iter()
            .enumerate()
            {
                if index > 0 {
                    divider(ui);
                }
                let busy = self.opening.is_some();
                let button = self.about_row(ui, target, name, &|ui| {
                    let arrow = Icon::EXTERNAL_LINK.bitmap(ui, Palette::get(ui).brand);
                    ui.button(link)
                        .link()
                        .icon_end(&arrow)
                        .aria_description(url)
                        .disabled(busy)
                        .response()
                });
                tooltip(ui, &button, url);
                if button.clicked() {
                    self.open_link(ui, url.to_owned());
                }
            }
            divider(ui);
            let trigger = self.about_row(ui, Target::License, "开源许可", &|ui| {
                ui.button(env!("CARGO_PKG_LICENSE"))
                    .link()
                    .aria_description("查看 Apache License 2.0 全文、品牌声明和第三方声明")
                    .response()
            });
            if trigger.clicked() {
                self.license = Some(License {
                    page: LicensePage::Project,
                    text: PROJECT_LICENSE.to_owned(),
                    trigger,
                });
                ui.open_dialog(LICENSE_DIALOG);
            }
        });
    }

    fn about_row(
        &mut self,
        ui: &mut Ui<'_>,
        target: Target,
        name: &str,
        action: &dyn Fn(&mut Ui<'_>) -> Response,
    ) -> Response {
        let highlight = ui.theme().selection;
        let (button, row) = ui
            .row()
            .w_fill()
            .min_h(46)
            .py(6)
            .items_center()
            .when(self.highlighted(target), |row| row.bg(highlight).rounded(6))
            .children_with_response(|ui| {
                ui.text(name).text_size(OPTION_SIZE).w_fill();
                action(ui)
            });
        self.reveal(ui, target, &row);
        button
    }

    pub(super) fn license_dialog(&mut self, ui: &mut Ui<'_>) {
        let Some(license) = &mut self.license else {
            return;
        };
        let height = (ui.window_size().1
            - 180.
            - ui.theme().control_height
            - (ui.theme().text_scale - 1.).max(0.) * 32.)
            .clamp(80., 460.);
        let closed = information_dialog(
            ui,
            LICENSE_DIALOG,
            "Fenlune 开源许可",
            "关闭",
            &mut |ui| license.show(ui, height),
        );
        if closed {
            ui.focus(&license.trigger);
            self.license = None;
        }
    }

    pub(super) fn open_link(&mut self, ui: &mut Ui<'_>, url: String) {
        match Reveal::url(ui.waker(), url) {
            Ok(task) => self.opening = Some(task),
            Err(message) => {
                ui.toast(message).warning();
            }
        }
    }
}
