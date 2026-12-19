use std::rc::Rc;

use cpui::{Color, FontSystem};
use cpui_render::Renderer;
use cpui_test::{Harness, Role};

use crate::reader::{Body, Reader};
use crate::style;

use super::{BACKGROUND, Cache, Export, Mode, SCALE, measure, parse};

mod geometry;

#[test]
fn fractions_radicals_limits_and_grids_have_real_vertical_layout() {
    let mut renderer = Renderer::offscreen(1., 1., SCALE, BACKGROUND).unwrap();
    let mut run =
        |mode, raw: &str| measure(&mut renderer, mode, raw, 18., Color::hex(0x222222)).unwrap();
    let simple = run(Mode::Inline, "x");
    let shifted = run(Mode::Inline, r"x_i^2");
    assert!(shifted.asc > simple.asc && shifted.desc > simple.desc);
    let small = run(Mode::Inline, r"\frac{1}{2}");
    let large = run(Mode::Display, r"\frac{1}{2}");
    assert!(large.asc > small.asc && large.desc > small.desc);
    let nested = run(Mode::Display, r"\frac{1}{\sqrt{\frac{x}{y}}}");
    assert!(nested.desc > large.desc);
    let inline = run(Mode::Inline, r"\sum_{i=1}^{n}i");
    let display = run(Mode::Display, r"\sum_{i=1}^{n}i");
    assert!(display.asc + display.desc > inline.asc + inline.desc);
    let one = run(Mode::Display, r"\begin{bmatrix}a&b\end{bmatrix}");
    let two = run(Mode::Display, r"\begin{bmatrix}a&b\\c&d\end{bmatrix}");
    assert!(two.asc + two.desc > one.asc + one.desc);
}

#[test]
fn valid_input_uses_native_pixels_and_transparent_margins() {
    let mut export = Export::default();
    for raw in [
        r"$$\frac{-b\pm\sqrt{b^2-4ac}}{2a}$$",
        r"$$\left[\int_{0}^{\infty} e^{-x}\,dx \right]$$",
        r"$$\begin{aligned} f(x)&=\sin x \\ f'(x)&=\cos x\end{aligned}$$",
        r"$$\begin{cases}x^2 & x \ge 0 \\ -x & x<0\end{cases}$$",
        r"$$\vec{v}+\overline{AB}+\hat{\alpha}+\sqrt[3]{y}$$",
        r"$$\boxed{\text{速度}=\frac{s}{t}}$$",
        r"$$\left\{a,b\right\} \subset \mathbb{R}$$",
        r"$$\color{blue}{a}+\binom{n}{k}+\mathbf{x}$$",
    ] {
        let (bitmap, dims) = export
            .raster(Mode::Display, Mode::Display.tex(raw))
            .unwrap_or_else(|e| panic!("{raw} {e}"));
        let (w, h) = bitmap.size();
        assert!(w > 35 && h > 25 && dims.below > 0. && dims.below < dims.height);
        let visible: Vec<_> = bitmap
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, p)| p[3] > 48)
            .map(|(i, _)| i as u32)
            .collect();
        assert!(visible.len() > 35, "{raw}");
        assert!(
            visible
                .iter()
                .all(|&i| i >= w && i < w * (h - 1) && i % w != 0 && i % w != w - 1),
            "{raw} 边界被截断"
        );
    }
}

#[test]
fn unsupported_invalid_and_excessive_input_keeps_the_original_expression() {
    for raw in [
        r"\notACommand{x}",
        r"\frac{a}",
        r"\sqrt{a",
        r"\sqrt[3{x}",
        r"\left(x",
        r"x^",
        r"x}",
        r"\begin{array}{cc}a&b\end{matrix}",
        r"\begin{unknown}a&b\end{unknown}",
        "",
    ] {
        assert!(parse::parse(raw).is_err(), "{raw}");
    }
    for raw in [
        "x".repeat(8193),
        format!("{}x{}", "{".repeat(50), "}".repeat(50)),
        "x^x".repeat(400),
        "\\hat".repeat(550),
        "\\hat".repeat(120),
        "\\sqrt".repeat(110),
        "\\frac".repeat(100),
    ] {
        assert!(parse::parse(&raw).is_err());
    }
}

#[test]
fn only_markdown_math_events_are_rendered_and_unchanged_bytes_are_preserved() {
    let source = concat!(
        "行内 $x^2$ 和 $y_1$。\n\n",
        "$$\n\\frac{1}{2}\n$$\n\n",
        "~~~math\n$a$ $$b$$\n~~~\n\n",
        "转义 \\$x\\$ 和 `$y$`，没有闭合的 $x"
    );
    let reader = Reader::parse(source);
    let formulas: Vec<_> = reader
        .blocks
        .iter()
        .flat_map(|b| b.formulas())
        .map(|(span, expression)| (expression.mode, &source[span]))
        .collect();
    assert_eq!(
        formulas,
        [
            (Mode::Inline, "$x^2$"),
            (Mode::Inline, "$y_1$"),
            (Mode::Display, "$$\n\\frac{1}{2}\n$$")
        ]
    );
    let Body::Prose(_, runs) = &reader.blocks[0].body else {
        panic!()
    };
    assert!(runs.iter().all(|r| source[r.span.clone()] == r.text));
}

#[test]
fn currency_ranges_do_not_consume_the_next_inline_formula() {
    for source in [
        "价格 $5 和 $10，折扣 $p^2$。",
        "价格 $5–$10，折扣 $p^2$。",
        "价格 $5到$10，折扣 $p^2$。",
    ] {
        let reader = Reader::parse(source);
        let spans: Vec<_> = reader
            .blocks
            .iter()
            .flat_map(|b| b.formulas())
            .map(|(span, _)| &source[span])
            .collect();
        assert_eq!(spans, ["$p^2$"], "{source}");
    }
}

#[test]
fn normalized_math_keeps_quoted_and_table_source_offsets() {
    let source = concat!(
        "> $$\n> \\frac{1}{2}\n> $$\n\n",
        "| 公式 | 字面值 |\n| --- | --- |\n| $x_i$ | `$x$` |\n\n",
        "价格 $5 和 $10，无需转义"
    );
    let reader = Reader::parse(source);
    let items: Vec<_> = reader
        .blocks
        .iter()
        .flat_map(|b| b.formulas())
        .map(|(span, expression)| (&source[span], expression.tex))
        .collect();
    assert_eq!(
        items,
        [
            ("$$\n> \\frac{1}{2}\n> $$", r"\frac{1}{2}"),
            ("$x_i$", "x_i")
        ]
    );
}

#[test]
fn measured_formulas_wrap_without_colliding_and_cache_tracks_the_font_system() {
    let block = "$$\\frac{x^2}{\\sqrt{y}}$$";
    let mut h = Harness::new(Reader::parse(&format!("上面\n\n{block}\n\n下面")));
    h.resize(300, 480);
    let above = h.get(Role::Label, "上面").rect();
    let center = h.get(Role::Label, block).rect();
    let below = h.get(Role::Label, "下面").rect();
    assert!(center.h > above.h && center.y >= above.bottom() && below.y >= center.bottom());
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let mut cache = Cache::default();
    let mut render = |tex: &str| {
        cache
            .get(&fonts, Mode::Inline, tex, 16., Color::hex(0))
            .unwrap()
    };
    let first = render("x");
    let again = render("x");
    assert!(Rc::ptr_eq(&first, &again));
    style::Families::default().install(&fonts).unwrap();
    assert!(!Rc::ptr_eq(&first, &render("x")));
    for n in 0..150 {
        render(&format!("x^{n}"));
    }
    assert!(cache.entries.len() <= 128);
}
