use cpui::{Color, Font, FontKind};
use winc_preview::markdown::math::{Class, Font as Alphabet, Node};

use super::super::super::mixed::baseline;
use super::{Composer, Content, Ink, Mode, Style, Tile};
use crate::style::body_font;

impl Composer<'_, '_> {
    pub(super) fn row(&mut self, nodes: &[Node], style: Style) -> Tile {
        let mut parts = Vec::with_capacity(nodes.len());
        let mut cursor = 0_f32;
        let mut right = 0_f32;
        let mut previous = None;
        for (i, node) in nodes.iter().enumerate() {
            if let Some(mut role) = classify(node) {
                // 一元负号、行尾的符号等没有两个操作数，不能套用二元运算间距。
                if role == Class::Bin {
                    let next = nodes[i + 1..].iter().find_map(classify);
                    if !matches!(previous, Some(Class::Ord | Class::Close))
                        || matches!(next, None | Some(Class::Rel | Class::Close | Class::Punct))
                    {
                        role = Class::Ord;
                    }
                }
                if let Some(left) = previous {
                    cursor += style.gap(left, role);
                }
                previous = Some(role);
            }
            let cell = self.compose(node, style);
            let width = cell.width;
            parts.push(cell.at(cursor, 0.));
            cursor = (cursor + width).max(0.);
            // 负间距可使下一项回退，不能裁掉已经放下的笔画。
            right = right.max(cursor);
        }
        Tile::group(right, parts)
    }

    pub(super) fn upright(&mut self, value: &str, style: Style) -> Tile {
        self.text(value, Font::new(FontKind::Math, style.em), style.color)
    }

    pub(super) fn symbol(&mut self, value: &str, alphabet: Alphabet, style: Style) -> Tile {
        let math = Font::new(FontKind::Math, style.em);
        let face = match alphabet {
            Alphabet::Roman => math,
            Alphabet::Text => body_font(style.em),
            Alphabet::Mono => Font::mono(style.em),
            Alphabet::Bold => math.bold(),
            Alphabet::Italic | Alphabet::BoldItalic => {
                // 单字母优先使用专门设计的数学斜体。文本和没有数学变体的符号交由字体系统处理。
                if let Some(letter) = italic_letter(value, alphabet) {
                    return self.text(letter.encode_utf8(&mut [0; 4]), math, style.color);
                }
                if alphabet == Alphabet::BoldItalic {
                    math.bold().italic()
                } else {
                    math.italic()
                }
            }
        };
        self.text(value, face, style.color)
    }

    pub(super) fn text(&mut self, value: &str, face: Font, color: Color) -> Tile {
        let width = self.frame.measure(face, value);
        let mut above = 0_f32;
        let mut below = 0_f32;
        for ch in value.chars() {
            if let Some((a, b)) = self.frame.ink(face, ch) {
                above = above.max(a);
                below = below.max(b);
            }
        }
        if above + below == 0. {
            return Tile::blank(width);
        }
        let offset = baseline(&self.frame.metrics(face));
        let ink = Ink::Text {
            face,
            text: value.to_owned(),
            offset,
        };
        Tile {
            width,
            above,
            below,
            content: Content::Mark(color, ink),
        }
    }

    pub(super) fn large_operator(&mut self, value: &str, style: Style) -> Tile {
        // 积分号比求和号细长，正文与独立公式分别留出侧标空间。
        let factor = match (value, style.mode) {
            ("∫" | "∬" | "∭" | "∮" | "∯" | "∰", Mode::Display) => 1.92,
            ("∫" | "∬" | "∭" | "∮" | "∯" | "∰", Mode::Inline) => 1.16,
            (_, Mode::Display) => 1.50,
            (_, Mode::Inline) => 1.05,
        };
        let op = self.text(
            value,
            Font::new(FontKind::Math, style.em * factor),
            style.color,
        );
        let shift = (op.above - op.below) * 0.5 - style.axis;
        Tile::group(op.width, vec![op.at(0., shift)])
    }
}

fn classify(node: &Node) -> Option<Class> {
    match node {
        Node::Space(_) => None,
        Node::Sym(_, class, _) | Node::Big(_, _, class) | Node::Class(class, _) => Some(*class),
        Node::Op(..) => Some(Class::Op),
        Node::Scripts(base, ..)
        | Node::Stack(base, ..)
        | Node::Color(_, base)
        | Node::Style(_, base) => classify(base),
        _ => Some(Class::Ord),
    }
}

impl Style {
    fn gap(self, left: Class, right: Class) -> f32 {
        let units = match (left, right) {
            (Class::Open, _) | (_, Class::Close | Class::Punct) => 0.,
            (Class::Op, Class::Open) => 0.,
            (Class::Punct, _) => 3.,
            (Class::Rel, _) | (_, Class::Rel) => 5.,
            (Class::Bin, _) | (_, Class::Bin) => 4.,
            (Class::Op, _) | (_, Class::Op) => 3.,
            _ => 0.,
        };
        let unit = if self.level == 0 {
            self.em / 18.
        } else {
            self.em / 36.
        };
        units * unit
    }
}

fn italic_letter(value: &str, alphabet: Alphabet) -> Option<char> {
    let mut chars = value.chars();
    let letter = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    // 斜体小写 h 与无点字母在 Unicode 中单独编码，重音符号可直接放在无点字母上方。
    let start = match alphabet {
        Alphabet::Italic if letter == 'h' => return Some('ℎ'),
        Alphabet::Italic if letter == 'ı' => return Some('𝚤'),
        Alphabet::Italic if letter == 'ȷ' => return Some('𝚥'),
        Alphabet::Italic => (0x1D434, 0x1D6E2),
        Alphabet::BoldItalic => (0x1D468, 0x1D71C),
        _ => return None,
    };
    let code = match letter {
        'A'..='Z' => start.0 + (letter as u32 - 'A' as u32),
        'a'..='z' => start.0 + 26 + (letter as u32 - 'a' as u32),
        'Α'..='Ω' => start.1 + (letter as u32 - 'Α' as u32),
        'α'..='ω' => start.1 + 26 + (letter as u32 - 'α' as u32),
        _ => start.1 + 52 + "ϵϑϰϕϱϖ".chars().position(|ch| ch == letter)? as u32,
    };
    char::from_u32(code)
}

pub(super) fn color(name: &str) -> Option<Color> {
    let normalized = name.trim().to_ascii_lowercase();
    let rgb = match normalized.as_str() {
        "black" => 0x000000,
        "blue" => 0x0000ff,
        "brown" => 0xa52a2a,
        "cyan" => 0x00ffff,
        "gray" | "grey" => 0x808080,
        "green" => 0x008000,
        "lime" => 0x00ff00,
        "magenta" => 0xff00ff,
        "maroon" => 0x800000,
        "navy" => 0x000080,
        "olive" => 0x808000,
        "orange" => 0xffa500,
        "pink" => 0xffc0cb,
        "purple" => 0x800080,
        "red" => 0xff0000,
        "teal" => 0x008080,
        "violet" => 0xee82ee,
        "white" => 0xffffff,
        "yellow" => 0xffff00,
        value => {
            let digits = value.strip_prefix('#').unwrap_or(value);
            if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u32::from_str_radix(digits, 16).ok()?
        }
    };
    Some(Color::hex(rgb))
}
