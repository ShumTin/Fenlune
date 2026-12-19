use std::fmt::Display;

use cpui::accesskit::Role;
use cpui::{
    Color, Element, Font, FontKind, FontSet, FontSpec, FontStack, FontSystem, Locale, Motion,
    Place, Rect, Response, Sizing, Text, Theme, Ui, Widget,
};
use cpui_render::Renderer;
#[cfg(all(test, windows))]
use cpui_test::{Harness, Setup};
use serde::{Deserialize, Serialize};

pub(crate) use self::icon::{Icon, menu_row};

mod icon;
pub(crate) mod popup;

pub(crate) const CODE_SCALE: f32 = 0.85;

// 横轴匀速，纵轴为 Winc 的三次缓出。反向、重绘和关闭动效都交给 CPUI。
pub(crate) fn ease_out(seconds: f32) -> Motion {
    Motion::new(seconds).cubic_bezier(1. / 3., 1., 2. / 3., 1.)
}

// 空间展开七成后再淡入内容，避免在窄缝里露出半截文字或图标。
pub(crate) fn reveal_opacity(share: f32) -> f32 {
    let t = ((share - 0.7) / 0.3).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) fn tooltip(ui: &mut Ui<'_>, target: &Response, text: impl Display) {
    ui.tooltip_with(target, &text).children(|ui| {
        tooltip_content(ui, &text);
    });
}

fn tooltip_content<'u, 'a>(ui: &'u mut Ui<'a>, text: impl Display) -> Element<'u, 'a, Text> {
    let theme = ui.theme();
    let edge = theme.tooltip.mix(theme.tooltip_foreground, 0.22);
    // 阴影会画进圆角所在的方形区域，需要在同一层用底色盖住内侧。
    ui.column()
        .absolute()
        .inset(0)
        .bg(theme.tooltip)
        .rounded_sm()
        .border(1, edge)
        .shadow(6, 0, theme.shadow);
    ui.text(text).text_sm().text_color(theme.tooltip_foreground)
}

// 正文里的多个链接共用一个段落控件，按各自的文字位置放置提示框。
struct LinkTooltip<'a> {
    anchor: Rect,
    address: &'a str,
}

impl Widget for LinkTooltip<'_> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let theme = ui.theme();
        let (width, height) = ui.window_size();
        let (line, advance) = metrics(ui, Font::ui(theme.font_size_sm));
        // 预留上下内边距各 4 像素，以及 CPUI 在链接和窗口两端各留的 4 像素。
        let room = self.anchor.y.max(height - self.anchor.bottom()) - 16.;
        let lines = 1 + ((room - line) / advance) as u32;
        ui.overlay(Place::Below(self.anchor))
            .max_w((320. * theme.text_scale).min(width - 8.))
            .px(8)
            .py(4)
            .children_with_response(|ui| {
                tooltip_content(ui, format_args!("Ctrl + 单击打开链接\n{}", self.address))
                    .w(Sizing::Percent(1.))
                    .line_clamp(lines);
            })
            .1
    }
}

pub(crate) fn link_tooltip(ui: &mut Ui<'_>, anchor: Rect, address: &str) {
    ui.add(LinkTooltip { anchor, address })
        .aria_role(Role::Tooltip)
        .aria_label(address);
}

pub(crate) fn locale() -> Locale {
    let mut locale = Locale::zh_cn();
    locale.copy = "复制";
    locale
}

pub(crate) const STANDARD_WIDTH: f32 = 700.;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BodyWidth {
    Narrow,
    #[default]
    Standard,
    Wide,
    Window,
}

impl BodyWidth {
    pub fn limit(self, ui: &Ui<'_>) -> f32 {
        match self {
            Self::Narrow => 580.,
            Self::Standard => STANDARD_WIDTH,
            Self::Wide => 880.,
            Self::Window => ui.window_size().0.max(1.),
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LineSpacing {
    Compact,
    #[default]
    Standard,
    Loose,
}

impl LineSpacing {
    pub fn reading(self, size: f32) -> f32 {
        let ratio = match self {
            Self::Compact => 1.6,
            Self::Standard => 1.9,
            Self::Loose => 2.2,
        };
        (size * ratio).round()
    }

    // 原生多行输入框自行处理软换行。只改变逻辑行间距，保留字形与选区的完整高度。
    pub fn live_gap(self, size: f32, line: f32, advance: f32) -> f32 {
        match self {
            Self::Compact => (size * 1.3).round().max(line) - advance,
            Self::Standard => 0.,
            Self::Loose => (size * 1.8).round().max(advance) - advance,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageLayout {
    pub width: BodyWidth,
    pub spacing: LineSpacing,
}

pub(crate) fn code_size(size: f32) -> f32 {
    size * CODE_SCALE
}

// 与 CPUI 无边框文字使用相同的首行高度和行距。
pub(crate) fn text_metrics(ui: &Ui<'_>, size: f32) -> (f32, f32) {
    metrics(ui, body_font(size))
}

pub(crate) fn metrics(ui: &Ui<'_>, font: Font) -> (f32, f32) {
    let size = font.size;
    let metrics = ui.font_system().metrics(font);
    let line = (metrics.ascent + metrics.descent).ceil();
    let advance = (size * 1.5).max(line).round();
    (line, advance)
}

pub(crate) fn code_line_height(theme: Theme) -> f32 {
    (theme.font_size / theme.text_scale * 1.45).round() * theme.text_scale
}

// 未指定独立正文时，CPUI 会把没有注册的字体栈回退到界面字体。
pub(crate) const BODY: FontKind = FontKind::Custom(0);

pub(crate) fn body_font(size: f32) -> Font {
    Font::new(BODY, size)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Families {
    pub interface: String,
    pub body: String,
    pub mono: String,
}

impl Families {
    pub(crate) fn body_kind(&self) -> FontKind {
        if self.body.is_empty() {
            FontKind::Ui
        } else {
            BODY
        }
    }

    // 官方渲染器共享同一个字体系统。仅在选择变化时创建离屏渲染器，替换所有窗口的字体并清空旧的字形缓存。
    pub(crate) fn install(&self, fonts: &FontSystem) -> Result<(), cpui_render::Error> {
        let mut renderer = Renderer::offscreen(1., 1., 1., Color::hex(0))?;
        renderer.set_font_system(fonts.clone());
        renderer.set_fonts(&self.font_set())
    }

    pub(crate) fn font_set(&self) -> FontSet {
        let mut set = fonts();
        if !self.interface.is_empty() {
            set.ui.push(FontSpec::Name(self.interface.clone()));
        }
        if !self.body.is_empty() {
            set.add(FontStack::proportional(vec![FontSpec::Name(
                self.body.clone(),
            )]));
        }
        if !self.mono.is_empty() {
            set.mono.insert(0, FontSpec::Name(self.mono.clone()));
        }
        set
    }
}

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
    // 取自应用图标的蓝色月弧，和写作区的中性强调色分开。
    pub brand: Color,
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
    brand: Color::hex(0x445fad),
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
    brand: Color::hex(0x9eb7fa),
    dirty: Color::hex(0xcccccc),
    select: Color::hex(0x404040),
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
        selection: DARK.select,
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
