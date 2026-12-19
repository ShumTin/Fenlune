use cpui::{Color, Font, FontKind, Frame};
use winc_preview::markdown::math::{Accent, Node};

use self::curves::Sign;
use super::{Ink, Item, MathBox, Mode};

mod columns;
mod curves;
mod lettering;
mod scripts;

pub(super) use self::curves::Figure;

// 坐标向右、向下为正。每个子式先独立测量，只记录相对父基线的位移。
struct Tile {
    width: f32,
    above: f32,
    below: f32,
    content: Content,
}

enum Content {
    Blank,
    Mark(Color, Ink),
    Parts(Vec<Position>),
}

struct Position {
    x: f32,
    y: f32,
    body: Tile,
}

impl Tile {
    fn blank(width: f32) -> Self {
        Self {
            width,
            above: 0.,
            below: 0.,
            content: Content::Blank,
        }
    }

    fn at(self, x: f32, y: f32) -> Position {
        Position { x, y, body: self }
    }

    fn centered(self, width: f32, y: f32) -> Position {
        let x = (width - self.width) / 2.;
        self.at(x, y)
    }

    fn group(width: f32, parts: Vec<Position>) -> Self {
        let mut above = 0_f32;
        let mut below = 0_f32;
        for p in &parts {
            above = above.max(p.body.above - p.y);
            below = below.max(p.body.below + p.y);
        }
        Self {
            width,
            above,
            below,
            content: Content::Parts(parts),
        }
    }

    // 到根节点后只展开一次。缓存保留最终绘制指令，屏幕和导出共用相同的坐标。
    fn emit(self, x: f32, y: f32, items: &mut Vec<Item>) {
        match self.content {
            Content::Blank => {}
            Content::Mark(color, ink) => items.push(Item { x, y, color, ink }),
            Content::Parts(parts) => {
                for p in parts {
                    p.body.emit(x + p.x, y + p.y, items);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Style {
    em: f32,
    axis: f32,
    x_height: f32,
    rule: f32,
    level: u8,
    mode: Mode,
    color: Color,
}

impl Style {
    fn new(frame: &mut Frame<'_>, size: f32, mode: Mode, color: Color) -> Self {
        // 数学字母的字面比相同字号的正文小，按正文的视觉大小校准整条公式。
        let em = 1.10 * size;
        let font = Font::new(FontKind::Math, em);
        // 字体与回退字体可能不同。用实际减号的墨迹中心和厚度确定数学轴与笔宽。
        let (top, bottom) = frame.ink(font, '−').unwrap_or((0.28 * em, -0.23 * em));
        let axis = ((top - bottom) * 0.5).clamp(0.18 * em, 0.35 * em);
        let rule = (top + bottom).clamp(0.04 * em, 0.055 * em);
        let x_height = frame.metrics(font).x_height.clamp(0.36 * em, 0.62 * em);
        Self {
            em,
            axis,
            x_height,
            rule,
            level: 0,
            mode,
            color,
        }
    }

    fn script(self) -> Self {
        // 两级之后维持最小字号，避免嵌套分式或指数缩成不可辨认的点。
        let factor = match self.level {
            0 => 0.70,
            1 => 0.75,
            _ => 1.,
        };
        Self {
            em: self.em * factor,
            axis: self.axis * factor,
            x_height: self.x_height * factor,
            rule: (self.rule * factor).max(0.55),
            mode: Mode::Inline,
            level: self.level + 1,
            ..self
        }
    }

    // 线条的局部原点在外接矩形左上角。排版时把笔宽也算入矩形。
    fn figure(self, sign: Sign, width: f32, height: f32) -> Tile {
        Tile {
            width,
            above: 0.,
            below: height,
            content: Content::Mark(
                self.color,
                Ink::Figure(Figure::new(sign, width, height, self.rule)),
            ),
        }
    }
}

struct Composer<'a, 'frame> {
    frame: &'a mut Frame<'frame>,
}

pub(super) fn arrange(
    frame: &mut Frame<'_>,
    node: &Node,
    size: f32,
    mode: Mode,
    color: Color,
) -> MathBox {
    let style = Style::new(frame, size, mode, color);
    let root = Composer { frame }.compose(node, style);
    let mut items = Vec::new();
    let (w, asc, desc) = (root.width, root.above, root.below);
    root.emit(0., 0., &mut items);
    MathBox {
        w,
        asc,
        desc,
        items,
    }
}

impl Composer<'_, '_> {
    fn compose(&mut self, node: &Node, style: Style) -> Tile {
        match node {
            Node::Row(nodes) => self.row(nodes, style),
            Node::Sym(value, _, face) => self.symbol(value, *face, style),
            Node::Op(value, true, _) => self.large_operator(value, style),
            Node::Op(value, false, _) => self.upright(value, style),
            Node::Class(_, inner) => self.compose(inner, style),
            Node::Space(units) => {
                let mu = if *units == 0 { -3. } else { f32::from(*units) };
                Tile::blank(mu * style.em / 18.)
            }
            Node::Color(name, inner) => {
                let color = lettering::color(name).unwrap_or(style.color);
                self.compose(inner, Style { color, ..style })
            }
            Node::Style(display, inner) => {
                let mode = if *display {
                    Mode::Display
                } else {
                    Mode::Inline
                };
                self.compose(inner, Style { mode, ..style })
            }
            Node::Phantom(inner) => {
                let tile = self.compose(inner, style);
                Tile {
                    content: Content::Blank,
                    ..tile
                }
            }
            Node::Big(value, level, _) => {
                let height = style.em * (0.85 + 0.55 * f32::from(*level));
                self.delimiter(value, height, style)
            }
            Node::Fenced(left, inner, right) => {
                let body = self.compose(inner, style);
                self.fenced(left, body, right, style)
            }
            Node::Frac(top, bottom, rule, forced) => {
                let mode = match forced {
                    Some(true) => Mode::Display,
                    Some(false) => Mode::Inline,
                    None => style.mode,
                };
                let local = Style { mode, ..style };
                if *rule {
                    self.fraction(top, bottom, local)
                } else {
                    self.binomial(top, bottom, local)
                }
            }
            Node::Sqrt(index, body) => self.root(index.as_deref(), body, style),
            Node::Stack(base, high, low) | Node::Scripts(base, high, low) => {
                let anchor = self.compose(base, style);
                let upper = high.as_deref().map(|n| self.compose(n, style.script()));
                let lower = low.as_deref().map(|n| self.compose(n, style.script()));
                if matches!(node, Node::Stack(..)) || has_limits(base, style.mode) {
                    style.limits(anchor, upper, lower)
                } else {
                    style.indices(anchor, upper, lower)
                }
            }
            Node::Accent(mark, inner) => {
                let body = self.compose(inner, style);
                style.decorate(*mark, body)
            }
            Node::Boxed(inner) => {
                let body = self.compose(inner, style);
                style.enclose(body)
            }
            Node::Grid(grid) => self.grid(grid, style),
            Node::Error(_) => unreachable!("解析阶段已经排除不支持的命令"),
        }
    }
}

fn has_limits(node: &Node, mode: Mode) -> bool {
    match node {
        Node::Op(_, _, placement) => placement.unwrap_or(mode == Mode::Display),
        Node::Accent(Accent::OverBrace | Accent::UnderBrace, _) => true,
        Node::Color(_, inner) => has_limits(inner, mode),
        _ => false,
    }
}
