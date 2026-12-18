use std::fs;
use std::io;
use std::path::PathBuf;

use cpui::{Rect, Ui};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{POINT, RECT};
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

use crate::file;
#[cfg(windows)]
use crate::workflow::window_handle;

use super::{INITIAL_SIZE, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct WindowState {
    file: Option<PathBuf>,
    unavailable: Option<PathBuf>,
    pub(crate) normal: Option<Rect>,
    pub(crate) maximized: bool,
    placed: bool,
}

impl WindowState {
    pub(super) fn restore(&mut self, path: PathBuf) {
        match fs::read_to_string(&path) {
            Ok(text) => {
                if let Some((normal, maximized)) = parse(&text) {
                    self.normal = Some(normal);
                    self.maximized = maximized;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(_) => {
                self.unavailable = Some(path);
                self.file = None;
                return;
            }
        }
        self.file = Some(path);
    }

    pub(super) fn observe(&mut self, ui: &mut Ui<'_>) {
        if let Some(path) = self.unavailable.take() {
            ui.toast("无法读取窗口状态，本次不保存窗口位置")
                .description(path.display())
                .warning();
        }
        let Some((x, y)) = ui.window_position() else {
            return;
        };
        // 最大化时保留普通窗口的位置和尺寸，供下一次还原使用。
        self.maximized = ui.window_maximized();
        if self.maximized {
            return;
        }
        let (w, h) = ui.window_size();
        let current = Rect::new(x, y, w, h);
        self.normal = Some(if self.placed {
            current
        } else {
            self.placed = true;
            fit_first_window(ui, current)
        });
    }

    pub(crate) fn save(&self, ui: &Ui<'_>) -> Result<(), String> {
        let (Some(path), Some(r)) = (&self.file, self.restore_bounds(ui)) else {
            return Ok(());
        };
        let text = format!("{} {} {} {} {}\n", r.x, r.y, r.w, r.h, self.maximized);
        let dir = path.parent().ok_or("窗口状态路径无效。")?;
        fs::create_dir_all(dir)
            .and_then(|()| file::store(path, text.as_bytes()))
            .map_err(|err| format!("{}\n{err}", path.display()))
    }

    fn restore_bounds(&self, ui: &Ui<'_>) -> Option<Rect> {
        if !self.maximized {
            return self.normal;
        }
        let Some(screen) = ui.window_monitor() else {
            return self.normal;
        };
        // 最大化时也可以用系统快捷键换屏，普通窗口在新屏上保留原来的相对位置。
        let work = screen.work_area;
        let Some(mut r) = self.normal else {
            return Some(initial_bounds((work.x, work.y), INITIAL_SIZE, work));
        };
        let center = (r.x + r.w / 2., r.y + r.h / 2.);
        if screen.bounds.contains(center.0, center.1) {
            return Some(r);
        }
        if let Some(previous) = ui
            .monitors()
            .iter()
            .find(|m| m.bounds.contains(center.0, center.1))
        {
            r.x += work.x - previous.work_area.x;
            r.y += work.y - previous.work_area.y;
        }
        Some(initial_bounds((r.x, r.y), (r.w, r.h), work))
    }
}

fn parse(text: &str) -> Option<(Rect, bool)> {
    let mut values = text.split_whitespace();
    let x: f32 = values.next()?.parse().ok()?;
    let y: f32 = values.next()?.parse().ok()?;
    let w: f32 = values.next()?.parse().ok()?;
    let h: f32 = values.next()?.parse().ok()?;
    let maximized = values.next()?.parse().ok()?;
    // 创建原生窗口前先排除损坏的记录，避免分配异常大的绘图缓冲区。
    if values.next().is_some()
        || !x.is_finite()
        || !y.is_finite()
        || !(MIN_WINDOW_WIDTH..=16384.).contains(&w)
        || !(MIN_WINDOW_HEIGHT..=16384.).contains(&h)
    {
        return None;
    }
    Some((Rect::new(x, y, w, h), maximized))
}

pub(super) fn initial_bounds((x, y): (f32, f32), size: (f32, f32), work: Rect) -> Rect {
    let w = size.0.min(work.w);
    let h = size.1.min(work.h);
    let x = x.clamp(work.x, work.x + (work.w - w));
    let y = y.clamp(work.y, work.y + (work.h - h));
    Rect::new(x, y, w, h)
}

// 只在第一次显示普通窗口时检查。最大化启动的窗口等到还原时再检查。
fn fit_first_window(ui: &mut Ui<'_>, current: Rect) -> Rect {
    let Some(screen) = ui.window_monitor() else {
        return current;
    };
    #[cfg(windows)]
    let inset = left_inset(ui).unwrap_or_default();
    #[cfg(not(windows))]
    let inset = 0.;
    let mut visible = current;
    visible.x += inset;
    if fully_visible(visible, ui.monitors().iter().map(|m| m.work_area)) {
        return current;
    }
    let mut fitted = initial_bounds(
        (visible.x, visible.y),
        (visible.w, visible.h),
        screen.work_area,
    );
    fitted.x -= inset;
    if (current.w, current.h) != (fitted.w, fitted.h) {
        ui.set_window_size(fitted.w, fitted.h);
    }
    if (current.x, current.y) != (fitted.x, fitted.y) {
        ui.set_window_position(fitted.x, fitted.y);
    }
    fitted
}

// 横跨相邻显示器的窗口也可能完整可见。
fn fully_visible(window: Rect, areas: impl Iterator<Item = Rect>) -> bool {
    let covered: f32 = areas
        .map(|area| window.intersect(area))
        .map(|r| r.w * r.h)
        .sum();
    covered >= window.w * window.h
}

#[cfg(windows)]
fn left_inset(ui: &Ui<'_>) -> Option<f32> {
    let hwnd = window_handle(ui)?.0;
    let mut outer = RECT::default();
    let mut client = POINT::default();
    // CPUI 的起点包含系统拖动边框，尺寸只包含客户区。用本窗口的实际差值换算逻辑像素。
    if unsafe { GetWindowRect(hwnd, &mut outer) == 0 || ClientToScreen(hwnd, &mut client) == 0 } {
        return None;
    }
    Some((client.x - outer.left) as f32 / ui.scale_factor())
}
