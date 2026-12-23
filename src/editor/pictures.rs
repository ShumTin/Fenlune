use std::ops::Range;
use std::path::{Path, PathBuf};

use cpui::{Align, Bitmap, ClipboardImage, CursorIcon, Key, Rect, Response, Ui};
use fenlune_editor::splice;

use crate::document::images;
use crate::reader::Picture;
use crate::style::{Icon, Palette, STANDARD_WIDTH, interface_theme, popup, tooltip};

pub(crate) use self::cache::Cache as ImageCache;
use self::cache::{Preview, Source};
pub(crate) use self::viewer::ImagePreview;
use super::link::image_reference;
use super::menu::Request;
use super::{Editor, View};

mod cache;
mod controls;
#[cfg(test)]
mod tests;
mod viewer;

pub(crate) enum ImageAction {
    Paste(Range<usize>, ClipboardImage),
    Drop(usize, Vec<PathBuf>),
    Replace(Picture),
    Reveal(PathBuf),
    Preview(ImagePreview),
}

pub(super) fn min_height(ui: &Ui<'_>) -> f32 {
    28. * ui.theme().text_scale
}

pub(crate) struct Gallery<'a> {
    cache: &'a mut ImageCache,
    note: Option<&'a Path>,
    view: View,
    pub(super) viewport: f32,
    pub(super) selection: Range<usize>,
    pub(super) request: Option<Request>,
    pub(super) captured: bool,
}

impl<'a> Gallery<'a> {
    pub(crate) fn new(cache: &'a mut ImageCache, note: Option<&'a Path>, view: View) -> Self {
        Self {
            cache,
            note,
            view,
            viewport: STANDARD_WIDTH,
            selection: 0..0,
            request: None,
            captured: false,
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui<'_>, pictures: &[Picture]) -> Rect {
        let available = ui.available_width().clamp(1., self.viewport);
        let first = &pictures[0];
        let Some(html) = &first.html else {
            return self.picture(ui, first, available);
        };
        // 一组徽章按原尺寸排在同一行，容不下时整枚换行。点击区域仍由各自的图片响应。
        let row = ui.flow().w_fill().gap(6).items_center();
        let row = match html.align {
            Align::Center => row.justify_center(),
            Align::End => row.justify_end(),
            _ => row,
        };
        row.children(|ui| {
            let mut bounds = self.picture(ui, first, available);
            for picture in &pictures[1..] {
                let next = self.picture(ui, picture, available);
                let x = bounds.x.min(next.x);
                let y = bounds.y.min(next.y);
                bounds = Rect::new(
                    x,
                    y,
                    bounds.right().max(next.right()) - x,
                    bounds.bottom().max(next.bottom()) - y,
                );
            }
            bounds
        })
    }

    fn picture(&mut self, ui: &mut Ui<'_>, picture: &Picture, available: f32) -> Rect {
        let html = picture.html.as_deref();
        let target = html
            .and_then(|image| image.dark.as_deref())
            .filter(|_| ui.theme().is_dark())
            .unwrap_or(&picture.target);
        ui.key(("picture", picture.span.start, target), |ui| {
            let path = images::resolve(self.note, target);
            let remote = images::remote_url(target);
            let preview = match (&path, remote) {
                (Some(file), _) => self.cache.get(ui, Source::Local(file.clone())),
                (_, Some(url)) => self.cache.get(ui, Source::Remote(url.to_owned())),
                _ => Preview::Missing,
            };
            let label = if picture.alt.is_empty() {
                "图片"
            } else {
                &picture.alt
            };
            let (area, size) = match &preview {
                Preview::Ready(bitmap) => {
                    let (area, width) = if html.is_some() {
                        self.bitmap(ui, picture, bitmap, label, available)
                    } else {
                        let line = min_height(ui);
                        ui.column()
                            .w_fill()
                            .min_h(line)
                            .children(|ui| self.bitmap(ui, picture, bitmap, label, available))
                    };
                    (area, Some((width, available)))
                }
                Preview::Loading
                    if let Some(width) = picture.width
                        && let Some(height) = html.and_then(|image| image.height)
                        && height <= 1024 =>
                {
                    let (w, h) = images::fitted((width, height), None, available);
                    (
                        ui.stack()
                            .size(w, h)
                            .rounded(4)
                            .bg_muted()
                            .children_with_response(|_| {})
                            .1,
                        None,
                    )
                }
                Preview::Deferred => (network_button(ui, label, "加载网络图片"), None),
                Preview::Loading => (placeholder(ui, label, "正在载入"), None),
                Preview::Missing if remote.is_some() => {
                    (network_button(ui, label, "加载失败，重试"), None)
                }
                Preview::Missing => (placeholder(ui, label, "图片不可用"), None),
            };
            let selected = selected_or_editing(picture, &self.selection);
            let link = html.and_then(|image| image.link.as_deref());
            let follow = link.filter(|_| self.view != View::Live || ui.input().command);
            if area.hovered() || area.pressed() || area.secondary_clicked() {
                if !self.captured && (size.is_some() || remote.is_some() || self.view != View::Read)
                {
                    if selected && size.is_some() && area.hovered() && follow.is_none() {
                        Icon::zoom_cursor(ui);
                    } else {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                }
                self.captured = true;
            }
            if area.clicked() && self.request.is_none() {
                self.request = match preview {
                    Preview::Ready(_) if let Some(url) = follow => {
                        Some(Request::OpenLink(url.to_owned()))
                    }
                    Preview::Ready(bitmap) if selected => {
                        let preview = match path.as_deref() {
                            Some(file) => ImagePreview::new(bitmap, file),
                            None => ImagePreview::named(bitmap, label.to_owned()),
                        };
                        Some(Request::Image(ImageAction::Preview(preview)))
                    }
                    Preview::Ready(_) => Some(Request::Select(picture.span.clone())),
                    Preview::Deferred | Preview::Missing if let Some(url) = remote => {
                        self.cache.request(url);
                        ui.request_repaint();
                        None
                    }
                    Preview::Loading if remote.is_some() => None,
                    _ if self.view != View::Read => Some(edit_markup(picture)),
                    _ => None,
                };
                self.captured = true;
            }
            if size.is_none() {
                tooltip(ui, &area, target);
            } else if let Some(url) = link {
                if self.view == View::Live {
                    tooltip(ui, &area, format_args!("Ctrl + 单击打开链接\n{url}"));
                } else {
                    tooltip(ui, &area, url);
                }
            }
            let theme = interface_theme(ui.theme());
            let menu = ui.with_theme(theme, |ui| {
                popup::context_menu(ui, &area, |ui| {
                    self.menu(ui, picture, target, path.as_deref(), size)
                })
            });
            if let Some(choice) = menu {
                self.captured = true;
                if choice.is_some() {
                    self.request = choice;
                }
            }
            area.rect()
        })
    }

    fn menu(
        &self,
        ui: &mut Ui<'_>,
        picture: &Picture,
        target: &str,
        path: Option<&Path>,
        size: Option<(f32, f32)>,
    ) -> Option<Request> {
        if self.view != View::Read && picture.html.is_some() {
            if Icon::CODE_XML.menu(ui, "编辑 HTML 源码").clicked() {
                return Some(edit_markup(picture));
            }
            ui.menu_separator();
        } else if self.view != View::Read {
            if size.is_none()
                && images::remote_url(target).is_some()
                && Icon::CODE_XML.menu(ui, "编辑图片链接").clicked()
            {
                return Some(edit_markup(picture));
            }
            if Icon::REPLACE.menu(ui, "替换图片…").clicked() {
                return Some(Request::Image(ImageAction::Replace(picture.clone())));
            }
            if let Some((width, available)) = size {
                if Icon::PLUS
                    .menu(ui, "放大图片")
                    .disabled(width >= available)
                    .clicked()
                {
                    let enlarged = (width * 1.25).ceil().min(available);
                    return Some(resize(picture, Some(enlarged as u32)));
                }
                if Icon::MINUS
                    .menu(ui, "缩小图片")
                    .disabled(width <= 1.)
                    .clicked()
                {
                    return Some(resize(picture, Some((width * 0.8).floor() as u32)));
                }
                if Icon::IMAGE
                    .menu(ui, "恢复原始尺寸")
                    .disabled(picture.width.is_none())
                    .clicked()
                {
                    return Some(resize(picture, None));
                }
            }
            ui.menu_separator();
        }
        if Icon::COPY.menu(ui, "复制图片路径").clicked() {
            if let Some(file) = path {
                ui.copy_text(file.to_string_lossy());
            } else {
                ui.copy_text(target);
            }
        }
        if Icon::FOLDER_OPEN
            .menu(ui, "在系统资源管理器中显示")
            .disabled(path.is_none())
            .clicked()
        {
            return Some(Request::Image(ImageAction::Reveal(path?.to_owned())));
        }
        None
    }

    fn bitmap(
        &mut self,
        ui: &mut Ui<'_>,
        picture: &Picture,
        bitmap: &Bitmap,
        label: &str,
        available: f32,
    ) -> (Response, f32) {
        let mut state = ui.local("image", Interaction::default);
        let mut grip = state.grip;
        if ui.input().cancel || ui.key_pressed(Key::Escape) {
            grip = None;
        }
        let width = grip
            .and_then(|g| g.width(ui, available))
            .or_else(|| picture.display_width(bitmap.size(), available));
        let (w, h) = images::fitted(bitmap.size(), width, available);
        let selected = selected_or_editing(picture, &self.selection) || grip.is_some();
        let radius = if picture.html.is_some() {
            0.
        } else {
            5_f32.min(w.min(h) / 4.)
        };
        let (handle, area) = ui.stack().w(w).h(h).children_with_response(|ui| {
            if selected {
                controls::outline(ui, radius);
            }
            ui.stack()
                .w(w)
                .h(h)
                .rounded(radius)
                .overflow_hidden()
                .children(|ui| {
                    ui.image(bitmap).alt(label).size(w, h);
                });
            let frame = controls::Frame {
                w,
                h,
                available,
                visible: selected || state.hovered,
            };
            // HTML 的宽高和路径由原标签管理，不套用 Markdown 的替换与缩放语法。
            if picture.html.is_some() {
                return None;
            }
            if self.view != View::Read && frame.visible && grip.is_none() {
                ui.key("actions", |ui| self.controls(ui, picture, &frame));
            }
            if self.view == View::Read || grip.is_none() && (w < 12. || h < 12.) {
                return None;
            }
            Some(ui.key("resize", |ui| frame.handle(ui)))
        });
        // 让布局系统裁掉滚出视口和被弹层遮住的部分，悬停范围包含按钮和拖动角。
        if state.hovered != area.hovered() {
            state.hovered = area.hovered();
            ui.request_repaint();
        }
        if let Some(handle) = handle {
            ui.grab(&handle);
            tooltip(ui, &handle, "拖动等比缩放，按 Home 恢复原始尺寸");
            if handle.hovered() || handle.pressed() || handle.released() {
                self.captured = true;
                ui.set_cursor(CursorIcon::ResizeNwse);
            }
            if handle.pressed() && ui.input().pressed {
                grip = ui.pointer().map(|(x, y)| Grip {
                    x,
                    y,
                    width: w,
                    ratio: h / w,
                });
            }
            // 拖动期间只改变预览，松开鼠标时才产生一条可撤销的编辑。
            if let Some(grab) = grip
                && ui.input().released
                && let Some(value) = grab.width(ui, available)
                && value != grab.width.round() as u32
            {
                self.request = Some(resize(picture, Some(value)));
            }
            if picture.width.is_some() && ui.key_pressed_on(&handle, Key::Home) {
                self.request = Some(resize(picture, None));
            }
            for (key, delta) in [(Key::Left, -16.), (Key::Right, 16.)] {
                if ui.key_pressed_on(&handle, key) {
                    self.request = Some(resize(
                        picture,
                        Some((w + delta).clamp(1., available) as u32),
                    ));
                }
            }
        }
        if !ui.input().down {
            grip = None;
        }
        state.grip = grip;
        ui.local_mut("image", Interaction::default, |slot| *slot = state);
        self.captured |= self.request.is_some() || grip.is_some();
        (area, w)
    }
}

#[derive(Clone, Copy, Default)]
struct Interaction {
    hovered: bool,
    grip: Option<Grip>,
}

#[derive(Clone, Copy)]
struct Grip {
    x: f32,
    y: f32,
    width: f32,
    ratio: f32,
}

impl Grip {
    fn width(self, ui: &Ui<'_>, available: f32) -> Option<u32> {
        let (x, y) = ui.pointer()?;
        // 投影到图片对角线，横向和纵向拖动都能调整尺寸。
        let delta = (x - self.x + (y - self.y) * self.ratio) / (1. + self.ratio * self.ratio);
        Some(
            (self.width + delta)
                .round()
                .clamp(12_f32.min(available), available) as u32,
        )
    }
}

fn resize(picture: &Picture, width: Option<u32>) -> Request {
    let (range, width) = picture.width_change(width);
    let at = picture.span.end - range.len() + width.len();
    let mut edit = splice(range, &width);
    edit.selection = picture.span.start..at;
    Request::Replace(edit)
}

fn selected_or_editing(picture: &Picture, selection: &Range<usize>) -> bool {
    selection.start >= picture.span.start
        && selection.end <= picture.span.end
        && selection.start < picture.span.end
        && selection.end > picture.span.start
}

fn edit_markup(picture: &Picture) -> Request {
    let at = picture.span.start + 2;
    Request::Select(at..at)
}

fn network_button(ui: &mut Ui<'_>, label: &str, action: &str) -> Response {
    let colors = Palette::get(ui);
    let height = ui.theme().control_height;
    ui.stack()
        .w_fill()
        .h(height)
        .rounded(6)
        .bg_muted()
        .children(|ui| {
            let button = ui
                .button("")
                .w_fill()
                .ghost()
                .aria_label(format_args!("{action} · {label}"))
                .response();
            ui.row().fill().items_center().px(10).gap(8).children(|ui| {
                Icon::IMAGE.show(ui, colors.muted);
                ui.text(label).text_color(colors.muted).w_fill().truncate();
                ui.text(action).text_color(colors.brand);
            });
            button
        })
}

fn placeholder(ui: &mut Ui<'_>, label: &str, status: &str) -> Response {
    let muted = Palette::get(ui).muted;
    ui.row()
        .w_fill()
        .items_center()
        .gap(8)
        .p(10)
        .bg_muted()
        .rounded(6)
        .children_with_response(|ui| {
            Icon::IMAGE.show(ui, muted);
            ui.text(format_args!("{label} · {status}"))
                .text_color(muted)
                .w_fill();
        })
        .1
}

pub(super) fn dropped(ui: &Ui<'_>, at: usize) -> Option<ImageAction> {
    if !ui.input().preedit.is_empty() {
        return None;
    }
    let paths: Vec<_> = ui
        .dropped_files()
        .iter()
        .filter(|p| images::is_image(p))
        .cloned()
        .collect();
    (!paths.is_empty()).then_some(ImageAction::Drop(at, paths))
}

impl Editor {
    pub(super) fn step_over_picture(&mut self, ui: &mut Ui<'_>, key: Key) -> bool {
        // 图文同一行或正在编辑标记时，保留输入框逐字选择说明文字的行为。
        if self.active.is_some() {
            return false;
        }
        let (Some(input), Some(reader)) = (self.input, &self.reader) else {
            return false;
        };
        let selected = self.selection();
        let caret = selected.end;
        if selected.start != caret && !ui.input().shift {
            return false;
        }
        let Some(to) = reader.blocks[reader.block_at(caret)]
            .pictures
            .iter()
            .find_map(|p| match key {
                Key::Left if p.span.end == caret => Some(p.span.start),
                Key::Right if p.span.start == caret => Some(p.span.end),
                _ => None,
            })
        else {
            return false;
        };
        let anchor = if ui.input().shift { selected.start } else { to };
        ui.take_key(key);
        self.select_document(ui, &input, anchor..to);
        self.activate();
        true
    }

    pub(super) fn leave_picture(&mut self, ui: &mut Ui<'_>) {
        let (Some(input), Some(reader)) = (self.input, &self.reader) else {
            return;
        };
        let selection = self.selection();
        let range = selection.start.min(selection.end)..selection.start.max(selection.end);
        let block = &reader.blocks[reader.block_at(range.start)];
        if let Some(picture) = block
            .pictures
            .iter()
            .find(|p| selected_or_editing(p, &range))
        {
            let end = if block.is_html() {
                block.range.end
            } else {
                picture.span.end
            };
            ui.take_key(Key::Escape);
            self.select_document(ui, &input, end..end);
            self.activate();
            ui.request_repaint();
        }
    }

    pub(crate) fn put_picture(&mut self, ui: &mut Ui<'_>, range: Range<usize>, text: &str) {
        self.apply_edit(ui, splice(range, text));
        self.activate();
        ui.request_repaint();
    }

    pub(crate) fn insert_screenshot(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        range: Range<usize>,
        address: &str,
    ) {
        let selected = source[range.clone()].replace('\n', " ");
        let alt = if selected.trim().is_empty() {
            "图片"
        } else {
            &selected
        };
        self.put_picture(ui, range, &image_reference(alt, address));
    }
}
