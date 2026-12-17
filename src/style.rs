use std::fmt::Display;

use cpui::{Color, FontSet, FontSpec, Locale, Response, Theme, Ui};
#[cfg(test)]
use cpui::{Font, FontSystem};
#[cfg(all(test, windows))]
use cpui_test::{Harness, Setup};

pub(crate) use self::icon::{Icon, menu_row};

mod icon;

pub(crate) const CODE_SCALE: f32 = 0.85;

pub(crate) fn tooltip(ui: &mut Ui<'_>, target: &Response, text: impl Display) {
    ui.tooltip_with(target, &text).children(|ui| {
        let theme = ui.theme();
        let edge = theme.tooltip.mix(theme.tooltip_foreground, 0.22);
        // 边框覆盖提示框的外沿，不占用文字空间，也不改变悬停命中范围。
        ui.column()
            .absolute()
            .inset(0)
            .rounded_sm()
            .border(1, edge)
            .shadow(6, 0, theme.shadow);
        ui.text(&text)
            .text_sm()
            .text_color(theme.tooltip_foreground);
    });
}

pub(crate) fn locale() -> Locale {
    let mut locale = Locale::zh_cn();
    locale.copy = "复制";
    locale
}

pub(crate) fn code_size(size: f32) -> f32 {
    size * CODE_SCALE
}

pub(crate) fn code_line_height(theme: Theme) -> f32 {
    (theme.font_size / theme.text_scale * 1.45).round() * theme.text_scale
}

// 只指定等宽字体，正文和缺字回退仍交给 CPUI。
pub(crate) fn fonts() -> FontSet {
    let mut set = FontSet::default();
    let families = [
        "Cascadia Mono",
        "Consolas",
        "JetBrains Mono",
        "Menlo",
        "DejaVu Sans Mono",
    ];
    set.mono
        .extend(families.map(|name| FontSpec::Name(name.into())));
    set
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub paper: Color,
    pub chrome: Color,
    pub mist: Color,
    pub line: Color,
    pub edge: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub dirty: Color,
    pub select: Color,
    pub find_current: Color,
    pub find_other: Color,
}

const LIGHT: Palette = Palette {
    paper: Color::hex(0xffffff),
    chrome: Color::hex(0xf5f5f5),
    mist: Color::hex(0xeaeaea),
    line: Color::hex(0xe4e4e4),
    edge: Color::hex(0xd6d6d6),
    ink: Color::hex(0x222222),
    muted: Color::hex(0x646464),
    accent: Color::hex(0x292929),
    dirty: Color::hex(0x545454),
    select: Color::hex(0xdedede),
    find_current: Color::hex(0xffad42),
    find_other: Color::hex(0xbce4ff),
};

const DARK: Palette = Palette {
    paper: Color::hex(0x1c1c1c),
    chrome: Color::hex(0x282828),
    mist: Color::hex(0x313131),
    line: Color::hex(0x333333),
    edge: Color::hex(0x333333),
    ink: Color::hex(0xdadada),
    muted: Color::hex(0x9e9e9e),
    accent: Color::hex(0xdadada),
    dirty: Color::hex(0xcccccc),
    select: Color::hex(0x363636),
    find_current: Color::hex(0x904c08),
    find_other: Color::hex(0x204e68),
};

impl Palette {
    pub fn get(ui: &Ui<'_>) -> Self {
        if ui.theme().is_dark() { DARK } else { LIGHT }
    }

    fn theme(self, base: Theme) -> Theme {
        let base = base.with_accent(self.accent).with_font_size(13);
        Theme {
            background: self.paper,
            foreground: self.ink,
            surface: self.paper,
            muted: self.chrome,
            muted_foreground: self.muted,
            border: self.line,
            border_strong: self.edge,
            secondary: self.mist,
            secondary_foreground: self.ink,
            font_size_sm: base.font_size,
            ..base
        }
    }
}

pub(crate) fn light() -> Theme {
    Theme {
        tooltip: LIGHT.paper,
        tooltip_foreground: LIGHT.ink,
        selection: LIGHT.select,
        ..LIGHT.theme(Theme::light())
    }
}

pub(crate) fn dark() -> Theme {
    Theme {
        muted: Color::hex(0x2b2b2b),
        tooltip: Color::hex(0x030303),
        tooltip_foreground: Color::hex(0xfafafa),
        selection: Color::hex(0x404040),
        ..DARK.theme(Theme::dark())
    }
}

#[test]
fn code_uses_system_monospace_without_changing_body_metrics() {
    let set = fonts();
    #[cfg(windows)]
    assert!(
        set.mono
            .iter()
            .any(|font| matches!(font, FontSpec::Name(_)) && font.check().is_ok())
    );
    let system = FontSystem::new(&set).unwrap();
    let mono = Font::mono(code_size(16.));
    let width = system.measure(mono, "0");
    assert!(width > 0.);
    assert_eq!(width, system.measure(Font::mono(13.6), "0"));
    for text in ["iiii", "WWWW", "0{};"] {
        assert!((system.measure(mono, text) - 4. * width).abs() < 0.1);
    }
    let default = FontSystem::new(&FontSet::default()).unwrap();
    let body = Font::ui(16.);
    let sample = "按 Ctrl+E 切换";
    assert_eq!(system.measure(body, sample), default.measure(body, sample));
}

#[cfg(windows)]
#[test]
fn code_has_distinct_chinese_fallback_glyphs() {
    struct Glyph(&'static str);

    impl cpui::App for Glyph {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.text(self.0).mono().text_size(code_size(16.));
        }
    }

    let setup = Setup::new().size(64, 48).fonts(fonts());
    let mut h = Harness::with(setup, Glyph("中"));
    let first = h.snapshot().pixels.to_vec();
    h.app.0 = "文";
    h.frame();
    // 没有中文回退时，两次绘制都会得到相同的缺字框。
    assert!(first != h.snapshot().pixels);
}

#[test]
fn light_tooltips_use_white_paper_and_dark_text() {
    let theme = light();
    assert_eq!(theme.tooltip, Color::hex(0xffffff));
    assert_eq!(theme.tooltip_foreground, LIGHT.ink);
}

#[test]
fn dark_workspace_has_a_lighter_sidebar_and_light_text_on_dark_tooltips() {
    let theme = dark();
    assert!(DARK.chrome.r > theme.background.r);
    assert!(DARK.select.r > theme.muted.r);
    assert!(theme.tooltip.r < theme.background.r);
    assert!(theme.tooltip_foreground.r > theme.foreground.r);
}

#[test]
fn default_appearances_have_neutral_controls_and_distinct_selection() {
    for (theme, palette) in [(light(), LIGHT), (dark(), DARK)] {
        for color in [
            theme.background,
            theme.foreground,
            theme.surface,
            theme.muted,
            theme.muted_foreground,
            theme.border,
            theme.border_strong,
            theme.accent,
            theme.accent_foreground,
            theme.secondary,
            theme.selection,
            theme.ring,
            theme.tooltip,
            theme.tooltip_foreground,
            palette.dirty,
        ] {
            assert!(color.r == color.g && color.g == color.b, "{color:?}");
        }
        assert_ne!(palette.dirty, palette.paper);
        assert_ne!(palette.dirty, palette.select);
        assert_ne!(theme.selection, theme.background);
        assert_ne!(theme.selection, theme.muted);
        assert_ne!(theme.selection, theme.foreground);
        assert_ne!(theme.accent, theme.accent_foreground);
    }
}
