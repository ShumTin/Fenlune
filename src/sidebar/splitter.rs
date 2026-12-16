use std::ops::RangeInclusive;

use cpui::accesskit::Role;
use cpui::{Color, CursorIcon, FillRule, Key, Painter, Path, Response, Sizing, Ui};

use crate::style::Palette;

pub(crate) struct Splitter {
    size: f32,
    grab: Option<f32>,
}

impl Splitter {
    pub fn new(size: f32) -> Self {
        Self { size, grab: None }
    }

    // 窗口缩小时只限制本次显示，放大后仍可恢复用户设置。
    pub fn shown(&self, limits: &RangeInclusive<f32>) -> f32 {
        self.size.clamp(*limits.start(), *limits.end()).round()
    }

    pub fn horizontal(&mut self, ui: &mut Ui<'_>, limits: RangeInclusive<f32>) {
        let response = self.handle(ui, "侧栏宽度", &limits);
        if response.hovered() || response.pressed() {
            ui.set_cursor(CursorIcon::ResizeHorizontal);
        }
        self.resize(ui, response, ui.pointer().map(|p| p.0), limits);
    }

    pub fn vertical(&mut self, ui: &mut Ui<'_>, limits: RangeInclusive<f32>) {
        let response = self.handle(ui, "最近打开高度", &limits);
        if response.hovered() || response.pressed() {
            ui.set_cursor(CursorIcon::ResizeVertical);
        }
        self.resize(ui, response, ui.pointer().map(|p| p.1), limits);
    }

    fn handle(&self, ui: &mut Ui<'_>, label: &str, limits: &RangeInclusive<f32>) -> Response {
        let colors = Palette::get(ui);
        let highlight = colors.line.mix(colors.muted, 0.62);
        let response = ui
            .canvas(Sizing::FILL, Sizing::FILL)
            .keys(&[
                Key::Left,
                Key::Right,
                Key::Up,
                Key::Down,
                Key::Home,
                Key::End,
            ])
            .aria_role(Role::Splitter)
            .aria_label(label)
            .aria_range(
                self.shown(limits) as f64,
                *limits.start() as f64,
                *limits.end() as f64,
            )
            .paint(|p| {
                let response = p.response();
                if response.hovered() || response.pressed() || response.focus_ring() > 0. {
                    draw_highlight(p, highlight);
                }
            });
        ui.grab(&response);
        response
    }

    fn resize(
        &mut self,
        ui: &mut Ui<'_>,
        response: Response,
        pointer: Option<f32>,
        limits: RangeInclusive<f32>,
    ) {
        let shown = self.shown(&limits);
        let mut next = shown;
        if response.pressed() && ui.input().pressed {
            self.grab = pointer.map(|at| at - shown);
        }
        // 快速拖动可能只有按下和松开两帧，也要按最初抓住的位置计算终点。
        if !ui.input().cancel
            && (response.pressed() || response.released())
            && let (Some(at), Some(offset)) = (pointer, self.grab)
        {
            next = at - offset;
        }
        if !response.pressed() {
            self.grab = None;
        }
        let key = |key| ui.key_pressed_on(&response, key);
        if key(Key::Home) {
            next = *limits.start();
        } else if key(Key::End) {
            next = *limits.end();
        } else if key(Key::Left) || key(Key::Up) {
            next -= 16.;
        } else if key(Key::Right) || key(Key::Down) {
            next += 16.;
        }
        let next = next.round().clamp(*limits.start(), *limits.end());
        if next != shown {
            self.size = next;
            ui.request_repaint();
        }
    }
}

fn draw_highlight(p: &mut Painter<'_>, color: Color) {
    let (w, h) = p.size();
    let (x, y) = (w / 2., h / 2.);
    let mut path = Path::new();
    // 两侧用对称的二次曲线，端点半宽 0.5，中点半宽 (0.5 + 2.5) / 2 = 1.5。
    if w > h {
        path.move_to(0., y - 0.5)
            .quad_to(x, y - 2.5, w, y - 0.5)
            .line_to(w, y + 0.5)
            .quad_to(x, y + 2.5, 0., y + 0.5);
    } else {
        path.move_to(x - 0.5, 0.)
            .quad_to(x - 2.5, y, x - 0.5, h)
            .line_to(x + 0.5, h)
            .quad_to(x + 2.5, y, x + 0.5, 0.);
    }
    p.fill_path(path.close(), FillRule::NonZero, color);
}
