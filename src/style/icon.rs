use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;

use cpui::{
    Bitmap, Color, Element, LineCap, LineJoin, MenuItem, Path, Response, StrokeStyle, Theme, Ui,
    Widget,
};
use zeno::{Angle, Cap, Command, Join, Mask, PathData, Stroke, Transform};

use super::{Palette, tooltip};

mod paths;
#[cfg(windows)]
mod zoom;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Icon(&'static [&'static str]);

pub(crate) struct IconButton<T> {
    icon: Icon,
    hint: T,
    height: f32,
    font_size: f32,
    pub color: Color,
}

impl<T> IconButton<T> {
    // 侧栏图标加大两像素。大字模式下按钮也要完整放进标题栏和底栏。
    pub fn sidebar_size(&mut self) {
        self.height = self.height.min(30.);
        self.font_size += 2.;
    }
}

impl<T: Display> Widget for IconButton<T> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        // CPUI 的纯图标按钮固定使用内置提示。用方形按钮居中显示图标，保留焦点与按键行为。
        let theme = Theme {
            spacing: 0.,
            control_height: self.height,
            // 图标槽比字号宽 2 像素，固定尺寸按钮的四边仍需各留至少 2 像素。
            font_size: self.font_size.min(self.height - 6.),
            ..ui.theme()
        };
        let response = ui.with_theme(theme, |ui| {
            let image = self.icon.bitmap(ui, self.color);
            ui.button("")
                .aria_label(&self.hint)
                .icon(&image)
                .ghost()
                .w(self.height)
                .response()
        });
        tooltip(ui, &response, self.hint);
        response
    }
}

type Cache = HashMap<(Icon, u32, [u8; 4]), Bitmap>;

// 在原图四周各留半个网格单位，让外沿笔画落在同一个像素范围内。
const GRID: f32 = 25.;

fn placement(size: f32) -> Transform {
    let scale = size / GRID;
    Transform::scale(scale, scale).then_translate(scale / 2., scale / 2.)
}

thread_local! {
    static BITMAPS: RefCell<Cache> = RefCell::new(HashMap::new());
}

impl Icon {
    fn commands(self) -> impl Iterator<Item = Command> {
        // 每条路径从自己的原点开始，不能直接拼接使用相对坐标的 SVG。
        self.0.iter().flat_map(|path| path.commands())
    }

    fn stroke_mask(self, pixels: u32, width: f32) -> Vec<u8> {
        let commands: Vec<_> = self.commands().collect();
        Mask::new(&commands)
            .size(pixels, pixels)
            .transform(Some(placement(pixels as f32)))
            .style(Stroke::new(width).cap(Cap::Round).join(Join::Round))
            .render()
            .0
    }

    fn render(self, pixels: u32, ink: [u8; 4]) -> Bitmap {
        let mask = self.stroke_mask(pixels, 2.);
        let [r, g, b, a] = ink;
        let rgba: Vec<_> = mask
            .into_iter()
            .flat_map(|v| [r, g, b, (u16::from(v) * u16::from(a) / 255) as u8])
            .collect();
        Bitmap::from_rgba(pixels, pixels, rgba).expect("图标像素尺寸与蒙版一致")
    }

    pub(crate) fn zoom_cursor(ui: &mut Ui<'_>) {
        ui.set_cursor(cpui::CursorIcon::ZoomIn);
        #[cfg(windows)]
        zoom::show(ui);
    }

    pub fn bitmap(self, ui: &Ui<'_>, color: Color) -> Bitmap {
        // 与 CPUI 图标槽同宽，换屏时按新的物理像素重新栅格化。
        let pixels = ((ui.theme().font_size + 2.) * ui.scale_factor())
            .round()
            .max(1.) as u32;
        let ink = [color.r, color.g, color.b, color.a].map(|v| (v * 255.).round() as u8);
        BITMAPS.with_borrow_mut(|cache| {
            cache
                .entry((self, pixels, ink))
                .or_insert_with(|| self.render(pixels, ink))
                .clone()
        })
    }

    pub fn button<'u, 'a, T: Display>(
        self,
        ui: &'u mut Ui<'a>,
        hint: T,
    ) -> Element<'u, 'a, IconButton<T>> {
        ui.add(IconButton {
            icon: self,
            hint,
            height: ui.theme().control_height,
            font_size: ui.theme().font_size,
            color: Palette::get(ui).muted,
        })
    }

    pub fn small_button<'u, 'a, T: Display>(
        self,
        ui: &'u mut Ui<'a>,
        hint: T,
    ) -> Element<'u, 'a, IconButton<T>> {
        let theme = ui.theme();
        self.button(ui, hint).with(|b| {
            b.height = theme.control_height_sm;
            b.font_size = theme.font_size_sm;
        })
    }

    pub fn menu<'u, 'a>(self, ui: &'u mut Ui<'a>, label: &str) -> Element<'u, 'a, MenuItem> {
        let image = self.bitmap(ui, ui.theme().foreground);
        ui.menu_item(label).icon(&image)
    }

    pub fn show(self, ui: &mut Ui<'_>, color: Color) {
        self.show_sized(ui, color, ui.theme().font_size + 2.);
    }

    pub fn show_sized(self, ui: &mut Ui<'_>, color: Color, size: f32) {
        self.draw(ui, color, size, placement(size));
    }

    pub fn disclosure(ui: &mut Ui<'_>, color: Color, size: f32, turn: f32) {
        let scale = size / GRID;
        let rotation =
            Transform::rotation(Angle::from_degrees(90. * turn)).then_scale(scale, scale);
        // 旋转后把图标原点阵的中心放回画布中央。
        let center = rotation.transform_point((12., 12.).into());
        let transform = rotation.then_translate(size / 2. - center.x, size / 2. - center.y);
        Self::CHEVRON_RIGHT.draw(ui, color, size, transform);
    }

    fn draw(self, ui: &mut Ui<'_>, color: Color, size: f32, transform: Transform) {
        // 叠在按钮上的图标只绘制，不截获底层按钮的悬停和点击。
        ui.canvas(size, size).pointer_events_none().paint(|p| {
            let mut path = Path::new();
            for command in self.commands() {
                match command.transform(&transform) {
                    Command::MoveTo(a) => path.move_to(a.x, a.y),
                    Command::LineTo(a) => path.line_to(a.x, a.y),
                    Command::CurveTo(a, b, c) => path.cubic_to(a.x, a.y, b.x, b.y, c.x, c.y),
                    Command::QuadTo(a, b) => path.quad_to(a.x, a.y, b.x, b.y),
                    Command::Close => path.close(),
                };
            }
            let stroke = StrokeStyle::new(2. * size / GRID)
                .cap(LineCap::Round)
                .join(LineJoin::Round);
            p.stroke_path(&path, stroke, color);
        });
    }
}

// 保留菜单行的键盘操作和无障碍状态，仅替换 CPUI 固定绘制的末尾符号。
pub(crate) fn menu_row<R>(
    ui: &mut Ui<'_>,
    trailing: Option<Icon>,
    row: impl FnOnce(&mut Ui<'_>) -> R,
) -> R {
    let theme = ui.theme();
    ui.stack().w_fill().children(|ui| {
        let bare = Theme {
            accent: theme.accent.alpha(0.),
            muted_foreground: theme.muted_foreground.alpha(0.),
            ..theme
        };
        let result = ui.with_theme(bare, row);
        if let Some(icon) = trailing {
            ui.row()
                .absolute()
                .inset_y(0)
                .right(6)
                .items_center()
                .children(|ui| {
                    icon.show(ui, Palette::get(ui).muted);
                });
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use cpui::{App, Color, Ui};
    use cpui_test::{Harness, Setup};

    use super::Icon;

    struct Arrows;

    impl App for Arrows {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.row().children(|ui| {
                let ink = Color::hex(0);
                Icon::CHEVRON_RIGHT.show_sized(ui, ink, 24.);
                for turn in [0., 0.5, 1.] {
                    Icon::disclosure(ui, ink, 24., turn);
                }
                Icon::CHEVRON_DOWN.show_sized(ui, ink, 24.);
            });
        }
    }

    #[test]
    fn rotating_chevron_stays_visible_and_matches_both_lucide_endpoints() {
        for scale in [1., 1.25, 2.] {
            let h = Harness::with(Setup::new().size(120, 24).scale(scale), Arrows);
            let frame = h.snapshot();
            let size = frame.height as usize;
            let cell = |i: usize| {
                frame
                    .pixels
                    .chunks_exact(size * 5)
                    .flat_map(|row| &row[i * size..(i + 1) * size])
                    .map(|p| p & 255 < 150)
                    .collect::<Vec<_>>()
            };
            assert_eq!(cell(0), cell(1));
            assert_eq!(cell(3), cell(4));
            let middle = cell(2);
            assert!(middle.iter().filter(|&&ink| ink).count() > 12);
            assert!(middle != cell(0) && middle != cell(4));
        }
    }

    #[test]
    fn list_keeps_a_visible_dot_beside_each_line() {
        let image = Icon::LIST.render(25, [60, 60, 60, 255]);
        for y in [5, 12, 19] {
            let alpha = |x: usize| image.rgba()[(y * 25 + x) * 4 + 3];
            assert!(alpha(3) > 160 && alpha(5) == 0 && alpha(10) > 160);
        }
    }

    #[test]
    fn lucide_paths_are_valid_and_fit_their_cells_at_each_display_scale() {
        for icon in Icon::ALL {
            for path in icon.0 {
                assert_eq!(zeno::validate_svg(path), Ok(()), "{path}");
            }
            for size in [15, 19, 23, 30] {
                let image = icon.render(size, [60, 60, 60, 255]);
                let (pixels, _) = image.rgba().as_chunks::<4>();
                assert!(pixels.iter().any(|c| c[3] > 160), "{icon:?}");
                for (i, pixel) in pixels.iter().enumerate() {
                    let (x, y) = (i as u32 % size, i as u32 / size);
                    if x == 0 || y == 0 || x == size - 1 || y == size - 1 {
                        assert!(pixel[3] < 160, "{icon:?}, {size}, {x}, {y}");
                    }
                }
            }
        }
    }
}
