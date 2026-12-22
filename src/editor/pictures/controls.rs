use cpui::accesskit::Role;
use cpui::{Color, Key, LineCap, Path, Response, StrokeStyle, Ui};

use crate::style::interface_theme;

use super::{Gallery, Icon, Palette, Picture, edit_markup};

pub(super) struct Frame {
    pub w: f32,
    pub h: f32,
    pub available: f32,
    pub visible: bool,
}

pub(super) fn outline(ui: &mut Ui<'_>, radius: f32) {
    let scale = ui.scale_factor();
    // 先画灰框，再从图片边缘向外铺白边。外扩量与边框取整一致，避免分数缩放下出现细缝。
    for (width, color) in [(4., Palette::get(ui).muted), (2., Color::hex(0xffffff))] {
        let width = (width * scale).floor().max(1.) / scale;
        ui.column()
            .absolute()
            .inset(-width)
            .rounded(radius + width)
            .border(width, color);
    }
}

impl Gallery<'_> {
    pub(super) fn controls(&mut self, ui: &mut Ui<'_>, picture: &Picture, frame: &Frame) {
        let theme = interface_theme(ui.theme());
        let width = 32. * theme.text_scale;
        let short = frame.h < 36. * theme.text_scale + 24.;
        let compact = short || frame.w < width + 24.;
        let anchor = ui.row().absolute();
        // 小图把按钮放到旁边，留出连续的悬停区域。横幅没有侧边空位时避开拖动角。
        let anchor = if compact && frame.w + width + 8. <= frame.available {
            anchor.left(frame.w).top(0).pl(8)
        } else if short {
            anchor.right(26).top(0)
        } else {
            anchor.right(8).top(8)
        };
        let (edit, bar) = anchor.children_with_response(|ui| ui.with_theme(theme, edit_button));
        self.captured |= bar.hovered() || bar.pressed();
        if edit {
            self.request = Some(edit_markup(picture));
        }
    }
}

fn edit_button(ui: &mut Ui<'_>) -> bool {
    let colors = Palette::get(ui);
    ui.row()
        .items_center()
        .px(4)
        .py(2)
        .bg(colors.paper)
        .border(1, colors.line)
        .rounded(7)
        .shadow(5, 1, Color::hex(0).alpha(0.12))
        .children(|ui| Icon::CODE_XML.small_button(ui, "编辑图片标记").clicked())
}

impl Frame {
    pub(super) fn handle(&self, ui: &mut Ui<'_>) -> Response {
        let size = 22_f32.min((self.w * 0.5).max(10.)).min(self.h);
        ui.column()
            .absolute()
            .right(0)
            .bottom(0)
            .w(size)
            .h(size)
            .children(|ui| {
                ui.canvas(size, size)
                    .aria_role(Role::Splitter)
                    .aria_label("等比调整图片大小")
                    .aria_range(self.w as f64, 1., self.available as f64)
                    .keys(&[Key::Left, Key::Right, Key::Home])
                    .paint(|p| {
                        if !self.visible
                            && !p.response().hovered()
                            && p.response().focus_ring() == 0.
                        {
                            return;
                        }
                        let end = size - 4.;
                        let start = (end - 10.).max(2.);
                        let mut path = Path::new();
                        path.move_to(start, end);
                        path.line_to(end - 3., end);
                        path.quad_to(end, end, end, end - 3.);
                        path.line_to(end, start);
                        // 浅色衬边让深色照片上的拖动角也清晰可见。
                        for (width, ink) in [
                            (4., Color::hex(0xffffff).alpha(0.85)),
                            (2., Color::hex(0x505050)),
                        ] {
                            p.stroke_path(&path, StrokeStyle::new(width).cap(LineCap::Round), ink);
                        }
                    })
            })
    }
}
