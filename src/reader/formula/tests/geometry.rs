use cpui::{Bitmap, Color, FontKind};
use cpui_render::Renderer;

use super::super::{BACKGROUND, Export, Ink, Item, MathBox, Mode, SCALE, measure};
use crate::style::BODY;

fn formula(mode: Mode, tex: &str) -> MathBox {
    let mut renderer = Renderer::offscreen(1., 1., SCALE, BACKGROUND).unwrap();
    measure(&mut renderer, mode, tex, 20., Color::hex(0x303030)).unwrap()
}

fn glyphs<'a>(math: &'a MathBox, value: &str) -> Vec<&'a Item> {
    math.items
        .iter()
        .filter(|item| matches!(&item.ink, Ink::Text {text, ..} if text == value))
        .collect()
}

#[test]
fn math_alphabets_keep_variants_distinct_and_text_respects_the_requested_face() {
    let math = formula(
        Mode::Inline,
        concat!(
            r"Ahx\alpha\epsilon\varepsilon\vartheta\varkappa\phi\varphi\varrho\varpi",
            r"\boldsymbol{x\alpha}\imath\jmath\mathrm{h}\text{速度}\mathtt{k}"
        ),
    );
    let mut letters = String::new();
    for item in &math.items {
        let Ink::Text { face, text, .. } = &item.ink else {
            panic!()
        };
        let kind = match text.as_str() {
            "速度" => BODY,
            "k" => FontKind::Mono,
            _ => FontKind::Math,
        };
        assert_eq!(face.kind, kind);
        assert!(!face.italic, "数学字母不应再应用一次斜体");
        letters.push_str(text);
    }
    assert_eq!(letters, "𝐴ℎ𝑥𝛼𝜖𝜀𝜗𝜘𝜙𝜑𝜚𝜛𝒙𝜶𝚤𝚥h速度k");
}

#[test]
fn limits_and_side_scripts_follow_operator_and_explicit_placement() {
    for (mode, tex) in [
        (Mode::Display, r"\sum^1_2"),
        (Mode::Inline, r"\sum\limits^1_2"),
        (Mode::Display, r"\int\limits^1_2"),
        (Mode::Display, r"\operatorname*{argmax}^1_2"),
        (Mode::Inline, r"\overset{1}{\underset{2}{=}}"),
    ] {
        let math = formula(mode, tex);
        let upper = glyphs(&math, "1")[0];
        let lower = glyphs(&math, "2")[0];
        assert!(upper.y < 0. && lower.y > 0., "{tex}");
        assert!(upper.x < math.w / 2. && lower.x < math.w / 2., "{tex}");
    }
    for (mode, tex, name) in [
        (Mode::Inline, r"\sum^1_2", "∑"),
        (Mode::Display, r"\sum\nolimits^1_2", "∑"),
        (Mode::Display, r"\int^1_2", "∫"),
        (Mode::Display, r"\mathop{T}^1_2", "𝑇"),
    ] {
        let math = formula(mode, tex);
        let body = formula(mode, tex.split('^').next().unwrap());
        let upper = glyphs(&math, "1")[0];
        let lower = glyphs(&math, "2")[0];
        let operator = glyphs(&math, name)[0];
        assert!(upper.y < operator.y && lower.y > operator.y, "{tex}");
        assert!(upper.x >= body.w && lower.x >= body.w, "{tex}");
    }
}

#[test]
fn aligned_pairs_share_relation_columns_even_with_nested_cells_and_short_rows() {
    let math = formula(
        Mode::Display,
        concat!(
            r"\begin{aligned}a&=1&b&=2\\",
            r"\frac{a+b}{c}&=3&bbb&=4\\",
            r"d&=5\end{aligned}"
        ),
    );
    let equals = glyphs(&math, "=");
    assert_eq!(equals.len(), 5);
    assert_eq!(equals[0].x, equals[2].x);
    assert_eq!(equals[2].x, equals[4].x);
    assert_eq!(equals[1].x, equals[3].x);
    assert!(equals[1].x > equals[0].x);
    assert!(equals[0].y < equals[2].y && equals[2].y < equals[4].y);
    let c = glyphs(&math, "𝑐")[0];
    assert!(c.y > equals[2].y && c.y < equals[4].y);
}

#[test]
fn invisible_material_and_negative_spacing_preserve_the_visible_extent() {
    let visible = formula(Mode::Inline, r"a\frac{X}{Y}b");
    let phantom = formula(Mode::Inline, r"a\phantom{\frac{X}{Y}}b");
    assert_eq!(
        (visible.w, visible.asc, visible.desc),
        (phantom.w, phantom.asc, phantom.desc)
    );
    assert_eq!(phantom.items.len(), 2);
    assert!(formula(Mode::Inline, r"a\!b").w < formula(Mode::Inline, "ab").w);
    let x = formula(Mode::Inline, "x");
    assert_eq!(formula(Mode::Inline, r"x\!\!\!\!").w, x.w);
    let binary = formula(Mode::Inline, "x-x");
    let unary = formula(Mode::Inline, "-xx");
    assert!(binary.w > unary.w);
}

#[test]
fn fraction_style_can_override_context_and_fences_cover_the_whole_stack() {
    let small = formula(Mode::Display, r"\tfrac{1}{2}");
    let large = formula(Mode::Inline, r"\dfrac{1}{2}");
    assert!(large.asc > small.asc && large.desc > small.desc);
    let bare = formula(Mode::Display, r"\frac{1}{\sqrt{2}}");
    let open = formula(Mode::Display, r"\left.\frac{1}{\sqrt{2}}\right|");
    let both = formula(Mode::Display, r"\left|\frac{1}{\sqrt{2}}\right|");
    assert!(open.asc >= bare.asc && open.desc >= bare.desc);
    assert_eq!(glyphs(&bare, "1")[0].x, glyphs(&open, "1")[0].x);
    assert!(bare.w < open.w && open.w < both.w);
    assert!(formula(Mode::Inline, r"\Biggl(").asc > formula(Mode::Inline, r"\bigl(").asc);
}

// 只看不透明的像素，避免抗锯齿边缘的取整影响颜色比较。
fn pixels(image: &Bitmap, rgb: [u8; 3]) -> Vec<(usize, usize)> {
    let width = image.size().0 as usize;
    image
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| p[3] == 255 && p[..3] == rgb)
        .map(|(i, _)| (i % width, i / width))
        .collect()
}

#[test]
fn raster_separates_colored_terms_and_draws_the_rule_only_for_a_fraction() {
    let mut export = Export::default();
    let terms = r"{\textcolor{red}{\sqrt[3]{x}}}{\textcolor{blue}{y_2}}";
    for command in [r"\frac", r"\binom"] {
        let (image, _) = export
            .raster(Mode::Display, &format!("{command}{terms}"))
            .unwrap();
        let top = pixels(&image, [255, 0, 0]);
        let bottom = pixels(&image, [0, 0, 255]);
        let strokes = pixels(&image, [0x1f, 0x23, 0x28]);
        let last_red = top.iter().map(|&(_, y)| y).max().unwrap();
        let first_blue = bottom.iter().map(|&(_, y)| y).min().unwrap();
        assert!(last_red < first_blue && !strokes.is_empty());
        let middle = image.size().0 as usize / 2;
        let bar = strokes
            .iter()
            .any(|&(x, y)| x == middle && last_red < y && y < first_blue);
        assert_eq!(bar, command == r"\frac");
    }
}

fn column_groups(mut columns: Vec<usize>) -> usize {
    columns.sort_unstable();
    columns.chunk_by(|a, b| *b <= *a + 1).count()
}

#[test]
fn tall_arrow_fences_keep_their_shaft_count_and_stroke_width() {
    let mut export = Export::default();
    for (arrow, count) in [
        ("uparrow", 1),
        ("downarrow", 1),
        ("updownarrow", 1),
        ("Uparrow", 2),
        ("Downarrow", 2),
    ] {
        let mut heights = Vec::new();
        let mut widths = Vec::new();
        for body in ["x", r"\frac{x}{\sqrt{y}}"] {
            let tex = format!(r"\left\{arrow}\textcolor{{blue}}{{{body}}}\right.");
            let (image, _) = export.raster(Mode::Display, &tex).unwrap();
            let ink = pixels(&image, [0x1f, 0x23, 0x28]);
            let first = ink.iter().map(|&(_, y)| y).min().unwrap();
            let last = ink.iter().map(|&(_, y)| y).max().unwrap();
            let middle = first.midpoint(last);
            let columns: Vec<_> = ink
                .into_iter()
                .filter(|&(_, y)| y == middle)
                .map(|(x, _)| x)
                .collect();
            heights.push(last - first);
            widths.push(columns.len());
            assert_eq!(column_groups(columns), count, "{tex}");
        }
        assert!(heights[1] > heights[0], "{arrow}");
        assert!(widths[1].abs_diff(widths[0]) <= count, "{arrow}");
    }
}

#[test]
fn dots_are_separate_visible_marks_above_their_base() {
    let mut export = Export::default();
    for (mark, count) in [("dot", 1), ("ddot", 2)] {
        let tex = format!(r"\{mark}{{\textcolor{{blue}}{{x}}}}");
        let (image, _) = export.raster(Mode::Inline, &tex).unwrap();
        let dots = pixels(&image, [0x1f, 0x23, 0x28]);
        let top = pixels(&image, [0, 0, 255])
            .into_iter()
            .map(|(_, y)| y)
            .min()
            .unwrap();
        assert!(dots.iter().all(|&(_, y)| y < top));
        let columns = dots.into_iter().map(|(x, _)| x).collect();
        assert_eq!(column_groups(columns), count);
    }
}
