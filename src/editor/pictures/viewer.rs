use std::path::Path;

use cpui::{Align, Bitmap, Color, Place, Response, Ui};

use crate::style::{self, Icon};

pub(crate) struct ImagePreview {
    bitmap: Bitmap,
    name: String,
    opening: bool,
}

impl ImagePreview {
    pub(super) fn new(bitmap: Bitmap, file: &Path) -> Self {
        Self::named(
            bitmap,
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        )
    }

    pub(super) fn named(bitmap: Bitmap, name: String) -> Self {
        Self {
            bitmap,
            name,
            opening: true,
        }
    }

    pub(crate) fn show(&mut self, ui: &mut Ui<'_>) -> bool {
        let (width, height) = ui.window_size();
        let (px, py) = self.bitmap.size();
        let header = 36. * ui.theme().text_scale;
        // 上下等量留出标题高度。按窗口两边中较紧的一边缩小，最多显示到原图物理像素。
        let available = (height - 2. * header).max(1.);
        let pixel = ui.scale_factor().recip();
        let scale = pixel.min(width / px as f32).min(available / py as f32);
        // 极细长的图也要留一个物理像素，避免两边取整后重合。
        let w = (px as f32 * scale).max(pixel);
        let h = (py as f32 * scale).max(pixel);
        let (close, backdrop) = ui
            .overlay(Place::Fill)
            .items_center()
            .justify_center()
            .bg(Color::hex(0).alpha(0.90))
            .children_with_response(|ui| {
                // 图片本身接住点击，只有图外的遮罩用于关闭预览。
                ui.stack().w(w).h(h).children_with_response(|ui| {
                    ui.image(&self.bitmap).size(w, h).alt("原始尺寸预览");
                });
                title_bar(ui, header, &self.name)
            });
        if self.opening {
            ui.focus(&close);
            self.opening = false;
        }
        close.clicked() || backdrop.clicked()
    }
}

fn title_bar(ui: &mut Ui<'_>, height: f32, name: &str) -> Response {
    let theme = style::dark().with_text_scale(ui.theme().text_scale);
    let white = Color::hex(0xffffff);
    ui.with_theme(theme, |ui| {
        ui.row()
            .absolute()
            .top(0)
            .inset_x(height + 8.)
            .h(height)
            .items_center()
            .children(|ui| {
                ui.text(name)
                    .text_color(white)
                    .font_medium()
                    .w_fill()
                    .text_align(Align::Center)
                    .truncate();
            });
        ui.row()
            .absolute()
            .top(0)
            .right(8)
            .h(height)
            .items_center()
            .children(|ui| {
                Icon::X
                    .button(ui, "关闭原图预览")
                    .with(|b| b.color = white)
                    .response()
            })
    })
}
