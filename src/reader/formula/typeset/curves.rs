use cpui::{LineCap, LineJoin, Path, Rect, StrokeStyle};
use winc_preview::markdown::math::Accent;

#[derive(Clone, Copy)]
pub(super) enum Sign {
    Rule,
    Frame,
    Radical(f32),
    Fence(char),
    Accent(Accent),
}

pub(in super::super) struct Figure {
    sign: Sign,
    width: f32,
    height: f32,
    pen: f32,
}

impl Figure {
    pub(super) fn new(sign: Sign, width: f32, height: f32, rule: f32) -> Self {
        let pen = match sign {
            Sign::Accent(Accent::Dot | Accent::DDot) => height,
            _ => rule,
        };
        Self {
            sign,
            width,
            height,
            pen,
        }
    }

    // 缩放时同时改变路径和笔宽，端点留出半个笔宽，屏幕与透明图片都不会切掉线帽。
    pub(in super::super) fn trace(
        &self,
        x: f32,
        y: f32,
        scale: f32,
    ) -> (Path, StrokeStyle<'static>) {
        let pen = self.pen * scale;
        let rect = Rect::new(
            x + pen / 2.,
            y + pen / 2.,
            (self.width * scale - pen).max(0.),
            (self.height * scale - pen).max(0.),
        );
        let mut path = Path::new();
        let style = StrokeStyle::new(pen)
            .cap(LineCap::Round)
            .join(LineJoin::Round);
        match self.sign {
            Sign::Rule => {
                path.move_to(rect.x, rect.y).line_to(rect.right(), rect.y);
            }
            Sign::Frame => {
                path.move_to(rect.x, rect.y)
                    .line_to(rect.right(), rect.y)
                    .line_to(rect.right(), rect.bottom())
                    .line_to(rect.x, rect.bottom())
                    .close();
            }
            Sign::Radical(hook) => {
                let hook = hook * scale;
                let foot = rect.bottom();
                let knee = foot - (0.38 * hook).min(rect.h * 0.52);
                path.move_to(rect.x, knee + 0.09 * hook)
                    .line_to(rect.x + hook * 0.17, knee)
                    .line_to(rect.x + hook * 0.39, foot)
                    .line_to(rect.x + hook * 0.86, rect.y)
                    .line_to(rect.right(), rect.y);
            }
            Sign::Fence(c) => fence(&mut path, rect, c),
            Sign::Accent(mark) => accent(&mut path, rect, mark),
        }
        (path, style)
    }
}

fn fence(path: &mut Path, r: Rect, ch: char) {
    let mid = r.y + r.h / 2.;
    let (edge, inside) = match ch {
        ')' | ']' | '⌋' | '⌉' | '}' | '⟩' | '>' => (r.right(), r.x),
        _ => (r.x, r.right()),
    };
    match ch {
        '(' | ')' => {
            path.move_to(inside, r.y)
                .cubic_to(edge, r.y + r.h * 0.21, edge, mid - r.h * 0.20, edge, mid)
                .cubic_to(
                    edge,
                    mid + r.h * 0.20,
                    edge,
                    r.bottom() - r.h * 0.21,
                    inside,
                    r.bottom(),
                );
        }
        '{' | '}' => {
            brace(path, |along, out| {
                (inside + (edge - inside) * out, r.y + r.h * along)
            });
        }
        '⟨' | '⟩' | '<' | '>' => {
            path.move_to(inside, r.y)
                .line_to(edge, mid)
                .line_to(inside, r.bottom());
        }
        '/' => {
            path.move_to(r.right(), r.y).line_to(r.x, r.bottom());
        }
        '\\' => {
            path.move_to(r.x, r.y).line_to(r.right(), r.bottom());
        }
        '‖' | '∥' => {
            path.move_to(r.x, r.y)
                .line_to(r.x, r.bottom())
                .move_to(r.right(), r.y)
                .line_to(r.right(), r.bottom());
        }
        '↑' | '↓' | '↕' | '⇑' | '⇓' | '⇕' => vertical_arrow(path, r, ch),
        _ => {
            if matches!(ch, '[' | ']' | '⌈' | '⌉') {
                path.move_to(inside, r.y).line_to(edge, r.y);
            } else {
                path.move_to(edge, r.y);
            }
            path.line_to(edge, r.bottom());
            if matches!(ch, '[' | ']' | '⌊' | '⌋') {
                path.line_to(inside, r.bottom());
            }
        }
    }
}

// 箭头大小由横向跨度决定，伸长定界符时保持与分数线相同的笔宽。
fn vertical_arrow(path: &mut Path, r: Rect, ch: char) {
    let center = r.x + r.w / 2.;
    let head = (r.w * 0.65).min(r.h / 3.);
    let top = matches!(ch, '↑' | '↕' | '⇑' | '⇕');
    let bottom = matches!(ch, '↓' | '↕' | '⇓' | '⇕');
    if top {
        path.move_to(r.x, r.y + head)
            .line_to(center, r.y)
            .line_to(r.right(), r.y + head);
    }
    if bottom {
        path.move_to(r.x, r.bottom() - head)
            .line_to(center, r.bottom())
            .line_to(r.right(), r.bottom() - head);
    }
    let shafts: &[f32] = match ch {
        '⇑' | '⇓' | '⇕' => &[-0.32, 0.32],
        _ => &[0.],
    };
    for &offset in shafts {
        let x = center + offset * r.w / 2.;
        let inset = offset.abs() * head;
        let y1 = if top { r.y + inset } else { r.y };
        let y2 = if bottom {
            r.bottom() - inset
        } else {
            r.bottom()
        };
        path.move_to(x, y1).line_to(x, y2);
    }
}

fn accent(path: &mut Path, r: Rect, mark: Accent) {
    let (x, y) = (r.x, r.y);
    let (right, bottom) = (r.right(), r.bottom());
    let (cx, cy) = (x + r.w / 2., y + r.h / 2.);
    match mark {
        Accent::Dot | Accent::DDot => {
            // 零长度路径的两个圆形线帽组成一个圆点。
            path.move_to(x, cy).line_to(x, cy);
            if mark == Accent::DDot {
                path.move_to(right, cy).line_to(right, cy);
            }
        }
        Accent::Bar | Accent::Underline => {
            path.move_to(x, cy).line_to(right, cy);
        }
        Accent::Hat => {
            path.move_to(x, bottom)
                .line_to(cx, y)
                .line_to(right, bottom);
        }
        Accent::Check => {
            path.move_to(x, y).line_to(cx, bottom).line_to(right, y);
        }
        Accent::Tilde => {
            path.move_to(x, cy).cubic_to(
                x + 0.18 * r.w,
                y - r.h,
                right - 0.18 * r.w,
                bottom + r.h,
                right,
                cy,
            );
        }
        Accent::LeftArrow | Accent::Vec => {
            let length = (r.h * 1.15).min(r.w * 0.6);
            let (tip, wing) = match mark {
                Accent::LeftArrow => (x, x + length),
                _ => (right, right - length),
            };
            path.move_to(x, cy)
                .line_to(right, cy)
                .move_to(wing, y)
                .line_to(tip, cy)
                .line_to(wing, bottom);
        }
        Accent::OverBrace => brace(path, |along, out| (x + r.w * along, bottom - r.h * out)),
        Accent::UnderBrace => brace(path, |along, out| (x + r.w * along, y + r.h * out)),
    }
}

// 大括号只构造半边，另一边沿中点镜像。长轴与朝向由上下括号或左右定界符决定。
fn brace(path: &mut Path, point: impl Fn(f32, f32) -> (f32, f32)) {
    for direction in [-1_f32, 1.] {
        let at = |t: f32, d| point(0.5 + direction * t, d);
        let tip = at(0., 1.);
        let a = at(0.05, 0.48);
        let b = at(0.11, 0.48);
        let c = at(0.39, 0.48);
        let bend = at(0.5, 0.48);
        let end = at(0.5, 0.);
        path.move_to(tip.0, tip.1)
            .quad_to(a.0, a.1, b.0, b.1)
            .line_to(c.0, c.1)
            .quad_to(bend.0, bend.1, end.0, end.1);
    }
}
