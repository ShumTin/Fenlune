use std::path::Path;

use cpui::{Bitmap, Ui};
use fenlune::Edition;
#[cfg(windows)]
use fenlune::integration::update;

use crate::style::{Icon, Palette, tooltip};
use crate::workflow::Reveal;

use super::{HINT_SIZE, OPTION_SIZE, Panel, Target, divider, group, heading};

const VERSION: &str = env!("CARGO_PKG_VERSION");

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
                (
                    Target::Syntax,
                    "公式解析与代码高亮",
                    "Winc",
                    "https://github.com/DEEIX-AI/Winc",
                ),
                (Target::Icons, "界面图标", "Lucide", "https://lucide.dev/"),
            ]
            .into_iter()
            .enumerate()
            {
                if index > 0 {
                    divider(ui);
                }
                self.link_row(ui, target, name, link, url);
            }
        });
    }

    fn link_row(&mut self, ui: &mut Ui<'_>, target: Target, name: &str, link: &str, url: &str) {
        let colors = Palette::get(ui);
        let highlight = ui.theme().selection;
        let (clicked, row) = ui
            .row()
            .w_fill()
            .min_h(46)
            .py(6)
            .items_center()
            .when(self.highlighted(target), |row| row.bg(highlight).rounded(6))
            .children_with_response(|ui| {
                ui.text(name).text_size(OPTION_SIZE).w_fill();
                let arrow = Icon::EXTERNAL_LINK.bitmap(ui, colors.brand);
                let button = ui
                    .button(link)
                    .link()
                    .icon_end(&arrow)
                    .aria_description(url)
                    .disabled(self.opening.is_some())
                    .response();
                tooltip(ui, &button, url);
                button.clicked()
            });
        self.reveal(ui, target, &row);
        if clicked {
            self.open_link(ui, url.to_owned());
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
