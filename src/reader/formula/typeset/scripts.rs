use winc_preview::markdown::math::{Accent, Node};

use super::{Composer, Mode, Sign, Style, Tile};

impl Composer<'_, '_> {
    fn fraction_parts(&mut self, a: &Node, b: &Node, style: Style) -> (Tile, Tile) {
        let inner = match style.mode {
            Mode::Display => Style {
                mode: Mode::Inline,
                ..style
            },
            Mode::Inline => style.script(),
        };
        (self.compose(a, inner), self.compose(b, inner))
    }

    pub(super) fn fraction(&mut self, a: &Node, b: &Node, style: Style) -> Tile {
        let (num, den) = self.fraction_parts(a, b, style);
        let (gap, rise, drop) = match style.mode {
            Mode::Display => (3. * style.rule, 0.74 * style.em, 0.68 * style.em),
            Mode::Inline => (1.3 * style.rule, 0.45 * style.em, 0.38 * style.em),
        };
        // 分数线以数学轴为中心。先留出线宽和间隙，再由分子、分母的实际墨迹推开各自基线。
        let bar = -style.axis - style.rule / 2.;
        let upper = (-rise).min(bar - gap - num.below);
        let lower = drop.max(bar + style.rule + gap + den.above);
        let width = num.width.max(den.width) + style.em * 0.24;
        let line = style.figure(Sign::Rule, width, style.rule);
        Tile::group(
            width,
            vec![
                num.centered(width, upper),
                line.at(0., bar),
                den.centered(width, lower),
            ],
        )
    }

    pub(super) fn binomial(&mut self, a: &Node, b: &Node, style: Style) -> Tile {
        let (top, bottom) = self.fraction_parts(a, b, style);
        let half_gap = match style.mode {
            Mode::Display => 3.5 * style.rule,
            Mode::Inline => 1.5 * style.rule,
        };
        let width = top.width.max(bottom.width);
        let up = -style.axis - half_gap - top.below;
        let down = -style.axis + half_gap + bottom.above;
        let stack = Tile::group(
            width,
            vec![top.centered(width, up), bottom.centered(width, down)],
        );
        self.fenced("(", stack, ")", style)
    }

    pub(super) fn root(&mut self, index: Option<&Node>, body: &Node, style: Style) -> Tile {
        let value = self.compose(body, style);
        let clearance = match style.mode {
            Mode::Display => style.rule + style.x_height / 4.,
            Mode::Inline => 1.4 * style.rule,
        };
        let top = value.above.max(style.x_height) + clearance + style.rule;
        let foot = value.below.max(style.rule);
        let height = top + foot;
        let hook = 0.78 * style.em + 0.045 * height;
        let mut left = 0.;
        let mut parts = Vec::with_capacity(3);
        if let Some(degree) = index {
            let degree = self.compose(degree, style.script().script());
            // 角标靠在根号左上，较长的根指数把根号向右推，不能盖住斜边。
            let inset = 0.40 * hook;
            left = (degree.width - inset).max(0.);
            let x = left + inset - degree.width;
            let y = foot - height * 0.64 - degree.below;
            parts.push(degree.at(x, y));
        }
        let width = hook + value.width + 2. * style.rule;
        parts.push(
            style
                .figure(Sign::Radical(hook), width, height)
                .at(left, -top),
        );
        parts.push(value.at(left + hook + style.rule, 0.));
        Tile::group(left + width, parts)
    }
}

impl Style {
    pub(super) fn indices(self, anchor: Tile, upper: Option<Tile>, lower: Option<Tile>) -> Tile {
        let start = anchor.width + 0.045 * self.em;
        let mut width = anchor.width;
        let mut rise = (0.43 * self.em).max(anchor.above - self.x_height * 0.63);
        let mut drop = (0.24 * self.em).max(anchor.below + self.rule * 1.5);
        if let Some(hi) = &upper {
            rise = rise.max(hi.below + self.x_height * 0.48);
        }
        if let Some(lo) = &lower {
            drop = drop.max(lo.above - self.x_height * 0.78);
        }
        if let (Some(hi), Some(lo)) = (&upper, &lower) {
            // 上下标共用右侧空间。上下均分额外净距，嵌套根式与分数也不会重叠。
            let missing = (hi.below + lo.above + 4. * self.rule - rise - drop).max(0.);
            rise += missing / 2.;
            drop += missing / 2.;
        }
        let mut parts = vec![anchor.at(0., 0.)];
        if let Some(hi) = upper {
            width = width.max(start + hi.width);
            parts.push(hi.at(start, -rise));
        }
        if let Some(lo) = lower {
            width = width.max(start + lo.width);
            parts.push(lo.at(start, drop));
        }
        Tile::group(width + self.rule, parts)
    }

    pub(super) fn limits(self, anchor: Tile, upper: Option<Tile>, lower: Option<Tile>) -> Tile {
        let width = upper
            .iter()
            .chain(&lower)
            .fold(anchor.width, |w, t| w.max(t.width));
        let mut parts = Vec::with_capacity(3);
        let gap = self.rule * 2.4;
        if let Some(hi) = upper {
            let y = -anchor.above - gap - hi.below;
            parts.push(hi.centered(width, y));
        }
        if let Some(lo) = lower {
            let y = anchor.below + gap + lo.above;
            parts.push(lo.centered(width, y));
        }
        parts.push(anchor.centered(width, 0.));
        Tile::group(width, parts)
    }

    pub(super) fn enclose(self, body: Tile) -> Tile {
        let inset = self.em * 0.2 + self.rule;
        let width = body.width + 2. * inset;
        let height = body.above + body.below + 2. * inset;
        let border = self.figure(Sign::Frame, width, height);
        Tile::group(
            width,
            vec![border.at(0., -body.above - inset), body.at(inset, 0.)],
        )
    }

    pub(super) fn decorate(self, mark: Accent, body: Tile) -> Tile {
        let width = body.width.max(self.em * 0.36);
        let (span, height) = match mark {
            Accent::Bar | Accent::Underline => (width, self.rule),
            Accent::Dot => (self.em * 0.14, self.em * 0.14),
            Accent::DDot => (self.em * 0.36, self.em * 0.13),
            Accent::OverBrace | Accent::UnderBrace => (width, self.em * 0.31),
            Accent::Hat | Accent::Check => {
                (width, (0.24 * width).clamp(self.em * 0.18, self.em * 0.35))
            }
            Accent::Vec | Accent::LeftArrow => (width, self.em * 0.22),
            Accent::Tilde => (width, self.em * 0.18),
        };
        let gap = self.rule * 2.;
        let y = match mark {
            Accent::Underline | Accent::UnderBrace => body.below + gap,
            _ => -body.above - gap - height,
        };
        let decoration = self.figure(Sign::Accent(mark), span, height);
        Tile::group(
            width,
            vec![body.centered(width, 0.), decoration.centered(width, y)],
        )
    }
}
