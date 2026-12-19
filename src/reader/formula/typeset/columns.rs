use cpui::{Font, FontKind};
use winc_preview::markdown::math::Grid;

use super::{Composer, Content, Mode, Sign, Style, Tile};

struct Row {
    cells: Vec<Tile>,
    above: f32,
    below: f32,
}

impl Composer<'_, '_> {
    pub(super) fn grid(&mut self, grid: &Grid, style: Style) -> Tile {
        let count = grid.rows.iter().map(Vec::len).max().unwrap_or_default();
        if count == 0 {
            return Tile::blank(0.);
        }
        let mode = if grid.display {
            Mode::Display
        } else {
            Mode::Inline
        };
        let mut rows = Vec::with_capacity(grid.rows.len());
        let mut widths = vec![0_f32; count];
        // 只为实际存在的单元格分配内容。短行与长行用同一组列宽。
        for line in &grid.rows {
            let mut row = Row {
                cells: Vec::with_capacity(line.len()),
                above: 0.74 * style.em,
                below: 0.24 * style.em,
            };
            for (node, width) in line.iter().zip(&mut widths) {
                let cell = self.compose(node, Style { mode, ..style });
                *width = width.max(cell.width);
                row.above = row.above.max(cell.above);
                row.below = row.below.max(cell.below);
                row.cells.push(cell);
            }
            rows.push(row);
        }

        let mut width = 0.;
        let mut starts = Vec::with_capacity(count);
        let pairs = !grid.gap && grid.align == ['r', 'l'];
        for (i, w) in widths.iter().enumerate() {
            // 对齐环境中，等号前保留关系符间距，下一组等式另起一列。
            if i > 0 {
                width += match (grid.gap, pairs, i % 2) {
                    (true, _, _) => style.em,
                    (_, true, 0) => 1.6 * style.em,
                    _ => style.em * 5. / 18.,
                };
            }
            starts.push(width);
            width += w;
        }

        let gap = style.em * 0.26;
        let height =
            rows.iter().map(|r| r.above + r.below).sum::<f32>() + gap * (rows.len() - 1) as f32;
        let above = height / 2. + style.axis;
        let mut y = -above;
        let mut parts = Vec::new();
        for row in rows {
            y += row.above;
            for (i, cell) in row.cells.into_iter().enumerate() {
                let column = if pairs { i % 2 } else { i };
                let align = grid
                    .align
                    .get(column)
                    .or_else(|| grid.align.last())
                    .copied()
                    .unwrap_or('c');
                let free = widths[i] - cell.width;
                let x = starts[i]
                    + match align {
                        'r' => free,
                        'l' => 0.,
                        _ => free / 2.,
                    };
                parts.push(cell.at(x, y));
            }
            y += row.below + gap;
        }
        let block = Tile {
            width,
            above,
            below: height - above,
            content: Content::Parts(parts),
        };
        self.fenced(&grid.left, block, &grid.right, style)
    }

    pub(super) fn fenced(&mut self, left: &str, body: Tile, right: &str, style: Style) -> Tile {
        if left.is_empty() && right.is_empty() {
            return body;
        }
        // 上下对称覆盖正文离数学轴较远的一端。空定界符也不额外占用边距。
        let radius = (body.above - style.axis).max(body.below + style.axis);
        let height = (2. * radius + 2. * style.rule).max(style.em);
        let opening = self.delimiter(left, height, style);
        let closing = self.delimiter(right, height, style);
        let mid = opening.width;
        let end = mid + body.width;
        Tile::group(
            end + closing.width,
            vec![opening.at(0., 0.), body.at(mid, 0.), closing.at(end, 0.)],
        )
    }

    pub(super) fn delimiter(&mut self, value: &str, height: f32, style: Style) -> Tile {
        let Some(ch) = value.chars().next() else {
            return Tile::blank(0.);
        };
        let lead = 0.10 * style.em;
        let span = match ch {
            '(' | ')' => 0.25,
            '[' | ']' | '⌊' | '⌋' | '⌈' | '⌉' => 0.24,
            '{' | '}' => 0.40,
            '|' | '∣' => 0.,
            '‖' | '∥' => 0.19,
            '↑' | '↓' | '↕' => 0.32,
            '⇑' | '⇓' | '⇕' => 0.46,
            '⟨' | '⟩' | '<' | '>' | '/' | '\\' => 0.38,
            _ => {
                let natural = self.upright(value, style);
                let size = style.em
                    * (height / (natural.above + natural.below).max(style.rule)).clamp(1., 4.);
                let mark = self.text(value, Font::new(FontKind::Math, size), style.color);
                let y = (mark.above - mark.below) * 0.5 - style.axis;
                return Tile::group(mark.width, vec![mark.at(0., y)]);
            }
        };
        let stretch = (height / style.em).sqrt().min(1.55);
        let width = span * style.em * stretch + style.rule;
        let curve = style.figure(Sign::Fence(ch), width, height);
        let top = -style.axis - height * 0.5;
        Tile::group(width + lead * 2., vec![curve.at(lead, top)])
    }
}
