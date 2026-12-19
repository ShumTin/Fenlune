use cpui::{Bitmap, Color, Frame, Rect};
use cpui_render::{Renderer, Stroke as Segment};

use super::{BACKGROUND, Item, MathBox, Mode, NO_FONT, SCALE, Stroke, TOO_LARGE, measure};

const SIZE: f32 = 20.;
const PAD: f32 = 3.;

#[derive(Clone, Copy)]
pub(in super::super) struct Dimensions {
    pub width: f32,
    pub height: f32,
    pub below: f32,
}

#[derive(Default)]
pub(in super::super) struct Export {
    renderer: Option<Renderer>,
}

impl Export {
    // 导出使用固定字号的高分辨率透明图，宽高和基线按正文的 em 倍数保存。
    pub(in super::super) fn raster(
        &mut self,
        mode: Mode,
        tex: &str,
    ) -> Result<(Bitmap, Dimensions), &'static str> {
        if self.renderer.is_none() {
            self.renderer = Renderer::offscreen(1., 1., SCALE, BACKGROUND).ok();
        }
        let renderer = self.renderer.as_mut().ok_or(NO_FONT)?;
        let math = measure(renderer, mode, tex, SIZE, Color::hex(0x1f2328))?;
        let width = (math.w + 2. * PAD).ceil();
        let base = math.asc.ceil() + PAD;
        let height = base + math.desc.ceil() + PAD;
        // 单条异常公式不能使整个导出进程分配过大的图像缓冲区。
        if width * height * SCALE * SCALE > 8_000_000. || width * SCALE > 16384. {
            return Err(TOO_LARGE);
        }
        let image = renderer.draw_transparent(width, height, |frame| math.draw(frame, base));
        let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
        for pixel in image.pixels {
            let [a, r, g, b] = pixel.to_be_bytes();
            let straight = |c: u8| {
                if a == 0 {
                    0
                } else {
                    ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8
                }
            };
            rgba.extend([straight(r), straight(g), straight(b), a]);
        }
        let bitmap = Bitmap::from_rgba(image.width, image.height, rgba).ok_or(TOO_LARGE)?;
        Ok((
            bitmap,
            Dimensions {
                width: width / SIZE,
                height: height / SIZE,
                below: (height - base) / SIZE,
            },
        ))
    }
}

impl MathBox {
    fn draw(&self, frame: &mut Frame<'_>, base: f32) {
        let clip = frame.bounds();
        for item in &self.items {
            match item {
                Item::Text {
                    x,
                    baseline,
                    text,
                    face,
                    color,
                    ..
                } => {
                    frame.text(*face, (PAD + x, base + baseline), text, *color, clip);
                }
                Item::Fill {
                    rect,
                    radius,
                    color,
                } => {
                    let r = Rect::new(PAD + rect.x, base + rect.y, rect.w, rect.h);
                    frame.rounded(r, *radius, *color);
                }
                Item::Path {
                    lines,
                    width,
                    color,
                } => {
                    let shapes: Vec<_> = lines
                        .iter()
                        .map(|Stroke::Line(x0, y0, x1, y1)| {
                            Segment::Line(PAD + x0, base + y0, PAD + x1, base + y1)
                        })
                        .collect();
                    frame.stroke(&shapes, *width, *color, clip);
                }
            }
        }
    }
}
