use cpui::{Color, Theme, Ui};

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub paper: Color,
    pub chrome: Color,
    pub mist: Color,
    pub line: Color,
    pub edge: Color,
    pub ink: Color,
    pub muted: Color,
    pub jade: Color,
    pub gold: Color,
    pub select: Color,
}

const LIGHT: Palette = Palette {
    paper: Color::hex(0xfffefc),
    chrome: Color::hex(0xf3f6f4),
    mist: Color::hex(0xe9efeb),
    line: Color::hex(0xe1e6e2),
    edge: Color::hex(0xd6dfda),
    ink: Color::hex(0x1a2826),
    muted: Color::hex(0x61706d),
    jade: Color::hex(0x29756a),
    gold: Color::hex(0xc58a43),
    select: Color::hex(0xdcece6),
};

const DARK: Palette = Palette {
    paper: Color::hex(0x202626),
    chrome: Color::hex(0x1a2020),
    mist: Color::hex(0x262f2e),
    line: Color::hex(0x333e3d),
    edge: Color::hex(0x414c49),
    ink: Color::hex(0xeef5f0),
    muted: Color::hex(0xa2afad),
    jade: Color::hex(0x8acabb),
    gold: Color::hex(0xe9b774),
    select: Color::hex(0x2d4741),
};

impl Palette {
    pub fn get(ui: &Ui<'_>) -> Self {
        if ui.theme().is_dark() { DARK } else { LIGHT }
    }

    fn theme(self, base: Theme) -> Theme {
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
            selection: self.select,
            ..base.with_accent(self.jade).with_font_size(13)
        }
    }
}

pub(crate) fn light() -> Theme {
    LIGHT.theme(Theme::light())
}

pub(crate) fn dark() -> Theme {
    DARK.theme(Theme::dark())
}
