use std::ops::Range;

use cpui::{Key, Motion, Response, Theme, Ui};
use fenlune_editor::Edit;

use crate::reader::{TextHighlight, hit};
use crate::style::{Icon, Palette, ease_out, fit_row, reveal_opacity, tooltip};

use super::{Editor, View};

mod folded;
#[cfg(test)]
mod selection_tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Find,
    Replace,
}

#[derive(Default)]
pub(super) struct Search {
    mode: Option<Mode>,
    query: String,
    replacement: String,
    revision: u64,
    matches: Vec<usize>,
    ends: Vec<usize>,
    ignore_case: bool,
    selection_only: bool,
    selection: Option<Range<usize>>,
    observed_selection: Option<Range<usize>>,
    replaced_selection: Option<Range<usize>>,
    index: usize,
    resume_at: Option<usize>,
    opening: bool,
    pub(super) focused: bool,
}

impl Search {
    pub(super) fn locked_selection(&self) -> Option<&Range<usize>> {
        self.selection
            .as_ref()
            .filter(|s| self.selection_only && !s.is_empty())
    }

    // 只扩大绘制范围。选区结束于下一行开头时，那一行不属于选区。
    pub(super) fn locked_lines(&self, source: &str) -> Option<Range<usize>> {
        let selection = self.locked_selection()?;
        let text = source.get(selection.clone())?;
        let start = source[..selection.start].rfind('\n').map_or(0, |i| i + 1);
        let end = if text.ends_with('\n') {
            selection.end
        } else {
            source[selection.end..]
                .find('\n')
                .map_or(source.len(), |i| selection.end + i + 1)
        };
        Some(start..end)
    }

    pub(super) fn source_background(
        &self,
        ui: &mut Ui<'_>,
        source: &str,
        area: Range<usize>,
        input: &Response,
    ) {
        let Some(lines) = self.locked_lines(source) else {
            return;
        };
        let lines = lines.start.max(area.start)..lines.end.min(area.end);
        if lines.is_empty() {
            return;
        }
        let width = ui.available_width().max(1.);
        let key = (
            "search-lines",
            self.revision,
            area.start,
            lines.clone(),
            width.to_bits(),
            ui.theme().font_size.to_bits(),
            ui.font_system().revision(),
        );
        // 滚动和切换命中只移动色带，正文或排版变化后才重新测量折行。
        let band = ui.local(&key, || None).unwrap_or_else(|| {
            let local = lines.start - area.start..lines.end - area.start;
            let band = hit::source_band(ui, &source[area], width, local);
            ui.local_mut(&key, || None, |stored| *stored = Some(band.clone()));
            band
        });
        let color = Palette::get(ui).mist;
        let top = band.start - ui.scroll_offset(input);
        ui.column()
            .absolute()
            .left(0)
            .right(0)
            .top(top)
            .h(band.end - band.start)
            .bg(color);
    }

    pub(super) fn current(&self) -> Option<Range<usize>> {
        self.hit(self.index)
    }

    fn hit(&self, index: usize) -> Option<Range<usize>> {
        let start = *self.matches.get(index)?;
        Some(start..self.end(index))
    }

    fn end(&self, index: usize) -> usize {
        self.ends
            .get(index)
            .copied()
            .unwrap_or_else(|| self.matches[index] + self.query.len())
    }

    // 即时视图只取当前行相交的命中，不为每一行遍历整篇文稿。
    pub(super) fn highlights(
        &self,
        area: Range<usize>,
        colors: Palette,
    ) -> impl Iterator<Item = TextHighlight> + '_ {
        let first = if self.ends.is_empty() {
            self.matches
                .partition_point(|&start| start + self.query.len() <= area.start)
        } else {
            self.ends.partition_point(|&end| end <= area.start)
        };
        self.matches[first..]
            .iter()
            .take_while(move |&&start| start < area.end)
            .enumerate()
            .map(move |(i, &start)| TextHighlight {
                range: start.max(area.start)..self.end(first + i).min(area.end),
                color: if first + i == self.index {
                    colors.find_current
                } else {
                    colors.find_other
                },
            })
    }

    pub(super) fn invalidate(&mut self) {
        // 正文已写回，下一轮才按新版本重算。旧字节位置可能落在中文字符中间。
        self.matches.clear();
        self.ends.clear();
        self.selection = self.replaced_selection.take();
        self.observed_selection = None;
        self.selection_only &= self.selection.is_some();
    }

    fn close(&mut self) {
        self.mode = None;
        self.opening = false;
        self.focused = false;
        self.resume_at = None;
        self.selection = None;
        self.observed_selection = None;
        self.replaced_selection = None;
        self.selection_only = false;
        self.matches = Vec::new();
        self.ends = Vec::new();
    }

    fn scope(&self, source: &str) -> Range<usize> {
        if self.selection_only {
            // 失效的范围不能悄悄扩大到整篇文稿。
            return self.selection.clone().unwrap_or(0..0);
        }
        0..source.len()
    }

    fn refresh(&mut self, source: &str, revision: u64) {
        self.revision = revision;
        self.matches.clear();
        self.ends.clear();
        let scope = self.scope(source);
        if !self.query.is_empty()
            && let Some(text) = source.get(scope.clone())
        {
            if self.ignore_case {
                folded::scan(text, &self.query, |range| {
                    self.matches.push(scope.start + range.start);
                    self.ends.push(scope.start + range.end);
                });
            } else {
                self.matches.extend(
                    text.match_indices(&self.query)
                        .map(|(start, _)| scope.start + start),
                );
            }
        }
        // 替换文本可能包含查找词，继续时跳过刚写入的部分。
        let from = self.resume_at.take().unwrap_or_default();
        self.index = self.matches.partition_point(|&start| start < from);
        if self.index == self.matches.len() {
            self.index = 0;
        }
    }

    fn observe_selection(&mut self, source: &str, position: Range<usize>) {
        let range = position.start.min(position.end)..position.start.max(position.end);
        if self.observed_selection.as_ref() != Some(&position) {
            // 正文修改后先记下新的光标位置，撤销恢复的选区不自动成为查找范围。
            let first = self.observed_selection.replace(position).is_none();
            if !self.selection_only && (self.opening || !first) {
                self.selection = (!range.is_empty() && source.get(range.clone()).is_some())
                    .then(|| range.clone());
            }
        }
        if !self.opening {
            return;
        }
        if self.current().as_ref() == Some(&range) {
            self.resume_at = Some(range.start);
        } else if !self.selection_only
            && self.selection.as_ref() == Some(&range)
            && let Some(text) = source.get(range.clone())
            && !text.contains('\n')
        {
            text.clone_into(&mut self.query);
            self.resume_at = Some(range.start);
        }
    }

    fn options(&mut self, ui: &mut Ui<'_>) -> bool {
        let composing = !ui.input().preedit.is_empty();
        let mut sensitive = !self.ignore_case;
        let case = ui
            .toggle(&mut sensitive, "Aa")
            .aria_label("区分大小写")
            .small()
            .disabled(composing)
            .response();
        tooltip(ui, &case, "区分大小写");
        self.ignore_case = !sensitive;
        let available = self.selection.is_some();
        let color = if self.selection_only {
            ui.theme().foreground
        } else {
            ui.theme().muted_foreground
        };
        let icon = Icon::TEXT_SELECT.bitmap(ui, color);
        let hint = if composing {
            "请先完成输入法组词"
        } else if !available {
            "仅在选区\n请先在正文中选中文字"
        } else {
            "仅在选区"
        };
        let disabled = !available || composing;
        let theme = Theme {
            spacing: 0.,
            ..ui.theme()
        };
        let (selection, area) = ui
            .column()
            .w(theme.control_height_sm)
            .children_with_response(|ui| {
                ui.with_theme(theme, |ui| {
                    ui.toggle(&mut self.selection_only, "")
                        .aria_label("仅在选区")
                        .aria_description(hint)
                        .icon(&icon)
                        .small()
                        .self_stretch()
                        .disabled(disabled)
                        .response()
                })
            });
        // 禁用的开关收不到悬停事件，提示由外层区域显示。
        tooltip(ui, if disabled { &area } else { &selection }, hint);
        case.changed() || selection.changed()
    }

    fn query_field(&mut self, ui: &mut Ui<'_>) -> Response {
        let search = Icon::SEARCH.bitmap(ui, Palette::get(ui).muted);
        ui.text_input(&mut self.query)
            .aria_label("查找内容")
            .placeholder("查找")
            .icon(&search)
            .small()
            .response()
    }

    fn find_bar(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        revision: u64,
        selection: Range<usize>,
        share: f32,
    ) -> (bool, Option<Range<usize>>) {
        if self.mode.is_some() {
            self.observe_selection(source, selection);
        }
        let opening = std::mem::take(&mut self.opening);
        // 窄窗只把选项和导航移到下一行，计数始终紧跟查找框。
        let compact = stacked_search(ui);
        let (field, close, mut reveal) = search_row(ui, share, |ui| {
            let field = self.query_field(ui);
            if opening {
                ui.focus(&field);
                ui.select_text(&field, 0..self.query.len());
            }
            self.focused = opening || field.focused();
            let mut reveal = opening || field.changed() || self.resume_at.is_some();
            if self.mode.is_some() && (reveal || self.revision != revision) {
                self.refresh(source, revision);
            }
            self.match_count(ui);
            if !compact {
                reveal |= self.match_controls(ui, source, revision, &field);
            }
            let close = Icon::X
                .small_button(ui, "关闭查找  Esc")
                .aria_label("关闭查找")
                .clicked();
            (field, close, reveal)
        });
        if compact {
            reveal |= search_row(ui, share, |ui| {
                self.match_controls(ui, source, revision, &field)
            });
        }
        if reveal && let Some(range) = self.current() {
            // 自动定位的命中不能取代用户在正文中手动选定的范围。
            self.observed_selection = Some(range.clone());
            return (close, Some(range));
        }
        (close, None)
    }

    fn match_count(&self, ui: &mut Ui<'_>) {
        // 收起时命中范围已清空，只保留最后显示的数字，避免短暂跳到 0/0。
        let (pos, count) = ui.local_mut(
            "match-count",
            || (0, 0),
            |last| {
                if self.mode.is_some() {
                    let count = self.matches.len();
                    *last = (if count == 0 { 0 } else { self.index + 1 }, count);
                }
                *last
            },
        );
        let base = ui.theme().font_size / ui.theme().text_scale;
        let size = if count >= 10_000 { base.min(11.) } else { base };
        ui.text(format_args!("{pos}/{count}")).text_size(size).mx(4);
    }

    fn match_controls(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        revision: u64,
        field: &Response,
    ) -> bool {
        let changed = self.options(ui);
        if changed {
            self.refresh(source, revision);
        }
        let moved = self.navigate(ui, field);
        if changed || moved {
            ui.focus(field);
            self.focused = true;
        }
        changed || moved
    }

    fn navigate(&mut self, ui: &mut Ui<'_>, field: &Response) -> bool {
        let count = self.matches.len();
        let previous = Icon::ARROW_UP
            .small_button(ui, "上一个  Shift+Enter")
            .aria_label("上一个")
            .disabled(count == 0)
            .clicked();
        let next = Icon::ARROW_DOWN
            .small_button(ui, "下一个  Enter")
            .aria_label("下一个")
            .disabled(count == 0)
            .clicked();
        if count == 0 || !(previous || next || field.submitted()) {
            return false;
        }
        self.index = if previous || field.submitted() && ui.input().shift {
            (self.index + count - 1) % count
        } else {
            (self.index + 1) % count
        };
        true
    }

    fn replace_all(&self, source: &str) -> (Range<usize>, String) {
        // 一次写回首末命中之间的源码。范围外的大段正文不参与复制。
        let first = self.matches[0];
        let mut cursor = first;
        let mut text = String::new();
        for (i, &start) in self.matches.iter().enumerate() {
            text.push_str(&source[cursor..start]);
            text.push_str(&self.replacement);
            cursor = self.end(i);
        }
        (first..cursor, text)
    }

    fn replace_row(&mut self, ui: &mut Ui<'_>, source: &str) -> Option<Edit> {
        let replace = Icon::REPLACE.bitmap(ui, Palette::get(ui).muted);
        let field = ui
            .text_input(&mut self.replacement)
            .aria_label("替换为")
            .placeholder("替换为")
            .icon(&replace)
            .small()
            .response();
        self.focused |= field.focused();
        let disabled = self.mode != Some(Mode::Replace)
            || self.matches.is_empty()
            || !self.ignore_case && self.query == self.replacement
            || !ui.input().preedit.is_empty();
        let one = Icon::REPLACE
            .small_button(ui, "替换")
            .disabled(disabled)
            .clicked();
        let all = Icon::REPLACE_ALL
            .small_button(ui, "全部替换")
            .disabled(disabled)
            .clicked();
        if disabled {
            return None;
        }
        let (range, text) = if all {
            self.replace_all(source)
        } else if (one || field.submitted())
            && let Some(range) = self.current()
        {
            (range, self.replacement.clone())
        } else {
            return None;
        };
        let caret = range.start + text.len();
        self.resume_at = Some(if all { range.start } else { caret });
        if self.selection_only
            && let Some(scope) = &self.selection
            && source[range.clone()] != text
        {
            self.replaced_selection = Some(scope.start..scope.end - range.len() + text.len());
        }
        self.matches.clear();
        self.ends.clear();
        // 连续按回车替换时保持输入框焦点，避免下一次回车在正文中插入换行。
        self.focused = field.submitted();
        Some(Edit {
            target: range,
            text,
            selection: caret..caret,
        })
    }
}

impl Editor {
    pub(crate) fn open_find(&mut self) {
        if self.view == View::Read {
            self.view = View::Source;
        }
        self.active = None;
        self.core.split();
        self.search.mode = Some(Mode::Find);
        self.search.opening = true;
    }

    pub(crate) fn open_replace(&mut self) {
        self.open_find();
        self.search.mode = Some(Mode::Replace);
    }

    pub(crate) fn dismiss_search(&mut self, ui: &mut Ui<'_>) {
        if self.search.mode.is_some() && ui.take_key(Key::Escape) {
            self.search.close();
            self.activate();
        }
    }

    pub(crate) fn search_bar(
        &mut self,
        ui: &mut Ui<'_>,
        source: &str,
        revision: u64,
        available: impl FnOnce(&Ui<'_>) -> f32,
    ) {
        let Some(input) = self.input else {
            return;
        };
        if self.view == View::Read && self.search.mode.is_some() {
            self.search.close();
        }
        let open = self.search.mode.is_some();
        let replacing = self.search.mode == Some(Mode::Replace);
        let hide = Motion::new(0.15).ease_in_out();
        let reveal = ui.animate_with(
            "find",
            f32::from(open),
            if open { ease_out(0.22) } else { hide },
        );
        let extra = ui.animate_with(
            "replace",
            f32::from(replacing),
            if replacing { ease_out(0.16) } else { hide },
        );
        if !open && reveal == 0. {
            return;
        }
        let theme = search_theme(ui, available(ui));
        // 保持输入框的原始高度和身份。展开第一帧就能输入，收起第一帧就把焦点交还正文。
        let close = ui.with_theme(theme, |ui| {
            ui.column().w_fill().disabled(!open).children(|ui| {
                let (close, found) =
                    self.search
                        .find_bar(ui, source, revision, self.selection(), reveal);
                if let Some(range) = found {
                    if self.window.is_some() {
                        self.jump_to = Some(range.clone());
                    }
                    self.select_document(ui, &input, range);
                }
                if !close && (replacing || extra > 0.) {
                    let edit = ui.column().w_fill().disabled(!replacing).children(|ui| {
                        search_row(ui, extra, |ui| self.search.replace_row(ui, source))
                    });
                    if let Some(edit) = edit {
                        self.apply_edit(ui, edit);
                        self.activate();
                    }
                }
                close
            })
        });
        if close {
            self.search.close();
            self.activate();
            ui.request_repaint();
        }
        let line = ui.theme().border.alpha(reveal);
        ui.row().w_fill().h(1).bg(line);
    }
}

fn stacked_search(ui: &mut Ui<'_>) -> bool {
    ui.available_width() < 365. * ui.theme().text_scale
}

fn search_theme(ui: &mut Ui<'_>, available: f32) -> Theme {
    // 查找和替换沿用同一行高，展开替换时第一行的焦点、位置和字号不变。
    let rows = if stacked_search(ui) { 3. } else { 2. };
    let mut theme = ui.theme();
    let height = (theme.control_height_sm + 8.).max(36.);
    let row = (available / rows).floor().clamp(30., height);
    if row < height {
        // 输入框上下各留 2 像素，图标按钮至少保留常规的小按钮尺寸。
        let control = (row - 8.).max(24.);
        theme = fit_row(ui, control - 4.);
        theme.control_height_sm = control;
    }
    theme.row_height = row;
    theme
}

fn search_row<R>(ui: &mut Ui<'_>, share: f32, build: impl FnOnce(&mut Ui<'_>) -> R) -> R {
    let height = ui.theme().row_height;
    ui.row()
        .w_fill()
        .h((height * share).round())
        .opacity(reveal_opacity(share))
        .overflow_hidden()
        .px(12)
        .gap(4)
        .items_center()
        .children(build)
}

#[cfg(test)]
mod tests {
    use cpui::{Key, Rect, Shortcut};
    use cpui_test::{Harness, Role, Setup};

    use crate::app::Fenlune;
    use crate::style;
    use crate::tests::SettledInput;

    use super::View;

    fn backgrounds(h: &mut Harness<Fenlune>, area: Rect) -> [usize; 3] {
        let frame = h.snapshot();
        let mut counts = [0; 3];
        for y in area.y.ceil() as usize..area.bottom() as usize {
            for x in area.x.ceil() as usize..area.right() as usize {
                let rgb = frame.pixels[y * frame.width as usize + x] & 0xffffff;
                match rgb {
                    0xffad42 | 0x904c08 => counts[0] += 1,
                    0xbce4ff | 0x204e68 => counts[1] += 1,
                    0xffed9e | 0x655421 => counts[2] += 1,
                    _ => {}
                }
            }
        }
        counts
    }

    // 选区叠加后颜色深浅会变化，橙色、蓝色和黄色仍应能彼此区分。
    fn visible_marks(h: &Harness<Fenlune>, area: Rect) -> [usize; 3] {
        let frame = h.snapshot();
        let mut counts = [0; 3];
        for y in area.y.ceil() as usize..area.bottom() as usize {
            for x in area.x.ceil() as usize..area.right() as usize {
                let pixel = frame.pixels[y * frame.width as usize + x];
                let (r, g, b) = ((pixel >> 16) & 255, (pixel >> 8) & 255, pixel & 255);
                if r > g + 35 && g > b + 30 {
                    counts[0] += 1;
                } else if b > g + 12 && g > r + 20 {
                    counts[1] += 1;
                } else if r.abs_diff(g) < 28 && g > b + 28 {
                    counts[2] += 1;
                }
            }
        }
        counts
    }

    #[test]
    fn dragging_over_find_hits_keeps_both_colors_visible_in_each_editor() {
        for theme in [style::light(), style::dark()] {
            for view in View::EDITABLE {
                let setup = Setup::new()
                    .size(960, 540)
                    .theme(theme)
                    .fonts(style::fonts());
                let app = Fenlune::with_draft_in(view);
                let mut h = Harness::with(setup, app);
                let raw = "月光落在窗台，月光照亮了书页。";
                h.type_text(raw);
                h.shortcut_and_settle(Shortcut::command('f'));
                h.type_and_settle("月光");
                let name = if view == View::Live {
                    "当前段落"
                } else {
                    "Markdown 源码"
                };
                let rect = h.get(Role::MultilineTextInput, name).rect();
                let check = |h: &mut Harness<Fenlune>| {
                    let [current, other, _] = visible_marks(h, rect);
                    assert!(current > 100 && other > 100, "{view:?} {current} / {other}");
                    assert_eq!(backgrounds(h, rect), [0; 3], "选中部分还应看得出选区");
                };
                let end = (rect.x + 174., rect.y + 7.);
                h.press_at((rect.x + 1., rect.y + 7.));
                h.move_to(end);
                h.frame();
                check(&mut h);
                h.release_at(end);
                h.settle();
                check(&mut h);
                assert!(
                    h.key(Key::Copy)
                        .clipboard
                        .unwrap()
                        .contains("月光落在窗台，月光")
                );
                h.key_and_settle(Key::End);
                let [current, other, _] = backgrounds(&mut h, rect);
                assert!(current > 100 && other > 100);
                assert_eq!(h.app.tabs.current().document.source, raw);
            }
        }
    }

    #[test]
    fn selecting_rich_text_and_table_cells_preserves_search_and_authored_marks() {
        for theme in [style::light(), style::dark()] {
            let setup = Setup::new()
                .size(960, 600)
                .theme(theme)
                .fonts(style::fonts());
            let mut h = Harness::with(setup, Fenlune::with_draft());
            let raw =
                "月光落在窗台。\n\n请==慢读==这一句**月光**。\n\n| 章节 |\n| --- |\n| 月光和影子 |";
            h.type_text(raw);
            let revision = h.app.tabs.current().revision;
            h.shortcut_and_settle(Shortcut::command('f'));
            h.type_and_settle("月光");
            let rich = h.get(Role::Label, "请慢读这一句月光。").rect();
            h.drag_at((rich.x + 1., rich.y + 7.), (rich.right() - 1., rich.y + 7.));
            h.settle();
            let editor = h.get(Role::MultilineTextInput, "当前段落").rect();
            let [_, other, marked] = visible_marks(&h, editor);
            assert!(other > 100 && marked > 100, "段落 {other} / {marked}");
            h.key_and_settle(Key::SelectAll);
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(raw));
            let cell = h.get(Role::Label, "月光和影子").rect();
            assert!(visible_marks(&h, cell)[1] > 100);
            let rich = h.get(Role::Label, "请慢读这一句月光。").rect();
            let [_, other, marked] = visible_marks(&h, rich);
            assert!(other > 100 && marked > 100, "跨段 {other} / {marked}");
            let tab = h.app.tabs.current();
            assert_eq!(tab.document.source, raw);
            assert_eq!(tab.revision, revision);
        }
    }

    #[test]
    fn marked_words_stay_on_their_background_after_leaving_the_selection() {
        let setup = Setup::new()
            .size(1120, 600)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        let text = "阅读提示，==留意节奏==，朗读**月光**这一句。";
        let table = "| 章节 |\n| --- |\n| 朗读==第二段==的开头 |";
        let raw = format!("{text}\n\n{table}\n\n尾段");
        h.type_and_settle(&raw);
        let start = raw.find("留意节奏").unwrap();
        h.app
            .tabs
            .current_mut()
            .editor
            .reveal(start..start + "留意节奏".len());
        h.settle();
        let active = h.get(Role::MultilineTextInput, "当前段落").rect();
        assert!(visible_marks(&h, active)[2] > 100);
        h.shortcut_and_settle(Shortcut::command(Key::End));
        for view in [View::Live, View::Split, View::Read] {
            h.app.tabs.current_mut().editor.view = view;
            h.settle();
            let frame = h.snapshot();
            for label in ["阅读提示，留意节奏，朗读月光这一句。", "朗读第二段的开头"]
            {
                let area = h.get(Role::Label, label).rect();
                let mut ink = 0;
                for x in area.x.ceil() as usize..area.right() as usize {
                    let column = (area.y.ceil() as usize..area.bottom() as usize)
                        .map(|y| frame.pixels[y * frame.width as usize + x] & 0xffffff);
                    if column.clone().any(|rgb| rgb == 0xffed9e) {
                        ink += column.filter(|rgb| rgb >> 16 < 110).count();
                    }
                }
                assert!(ink > 20, "{view:?} {label} 高亮内的文字像素 {ink}");
            }
        }
        assert_eq!(h.app.tabs.current().document.source, raw);
    }

    #[test]
    fn find_colors_follow_the_current_word_and_leave_authored_highlights_intact() {
        for theme in [style::light(), style::dark()] {
            let setup = Setup::new()
                .size(960, 680)
                .theme(theme)
                .fonts(style::fonts());
            let mut h = Harness::with(setup, Fenlune::with_draft());
            let raw = "甲月光 与 **月光**\n\n==月光== 与 `月光`\n\n- 月光";
            h.type_text(raw);
            let revision = h.app.tabs.current().revision;
            h.shortcut_and_settle(Shortcut::command('f'));
            h.type_and_settle("月光");
            h.get(Role::Label, "1/5");
            let active = h.get(Role::MultilineTextInput, "当前段落").rect();
            let [current, other, _] = backgrounds(&mut h, active);
            assert!(current > 100 && other > 100, "首段 {current} / {other}");
            let mixed = h.get(Role::Label, "月光 与 月光").rect();
            let [current, other, authored] = backgrounds(&mut h, mixed);
            assert!(
                current == 0 && other > 300 && authored == 0,
                "混排 {current} / {other} / {authored}"
            );
            h.key(Key::Enter);
            h.key_and_settle(Key::Enter);
            h.get(Role::Label, "3/5");
            let active = h.get(Role::MultilineTextInput, "当前段落").rect();
            let [current, other, _] = backgrounds(&mut h, active);
            assert!(
                current > 100 && other > 100,
                "当前混排段 {current} / {other}"
            );
            h.key_and_settle(Key::Escape);
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
            h.key_and_settle(Key::End);
            let [current, other, authored] = backgrounds(&mut h, Rect::new(0., 0., 960., 680.));
            assert_eq!((current, other), (0, 0));
            assert!(authored > 100, "退出查找应恢复作者高亮");
            let tab = h.app.tabs.current();
            assert_eq!(tab.document.source, raw);
            assert_eq!(tab.revision, revision);
        }
    }

    #[test]
    fn navigating_matches_keeps_text_after_the_highlight_in_place() {
        let setup = Setup::new()
            .size(968, 560)
            .scale(1.)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        let first = "请问，读书会几点开始？";
        let second = "请问，集合地点在哪里？";
        let cell = "请问，怎么去学校？";
        let raw = format!("{first}\n\n{second}\n\n| 问题 |\n| --- |\n| {cell} |\n\n末段");
        h.type_and_settle(&raw);
        // 比较末字的位置，只有底色正确也可能出现后半句覆盖查找词的情况。
        let last_ink = |h: &Harness<Fenlune>, label| {
            let rect = h.get(Role::Label, label).rect();
            let image = h.snapshot();
            (rect.x as usize..rect.right() as usize)
                .rev()
                .find(|&x| {
                    (rect.y as usize..rect.bottom() as usize).any(|y| {
                        let pixel = image.pixels[y * image.width as usize + x];
                        (pixel >> 16) & 255 < 110
                    })
                })
                .unwrap()
        };
        let ends = [first, second, cell].map(|label| last_ink(&h, label));
        h.shortcut_and_settle(Shortcut::command('f'));
        h.type_and_settle("请问");
        h.get(Role::Label, "1/3");
        assert_eq!(last_ink(&h, second), ends[1]);
        assert_eq!(last_ink(&h, cell), ends[2]);
        h.click_and_settle(Role::Button, "下一个");
        h.get(Role::Label, "2/3");
        assert_eq!(last_ink(&h, first), ends[0]);
        assert_eq!(last_ink(&h, cell), ends[2]);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }

    #[test]
    fn find_marks_table_cells_and_indented_code_in_place() {
        let setup = Setup::new()
            .size(960, 680)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        let code = r#"let x = "月光";"#;
        let table = "| 名称 |\n| --- |\n| 月光石 |";
        let raw = format!("月光\n\n> ```rust\n> {code}\n> ```\n\n{table}\n\n尾段");
        h.type_and_settle(&raw);
        let code_area = h.get(Role::Label, code).rect();
        let table_area = h.get(Role::Label, "月光石").rect();
        h.shortcut_and_settle(Shortcut::command('f'));
        h.type_and_settle("月光");
        h.get(Role::Label, "1/3");
        for (text, before) in [(code, code_area), ("月光石", table_area)] {
            let area = h.get(Role::Label, text).rect();
            assert_eq!((area.x, area.w, area.h), (before.x, before.w, before.h));
            let [current, other, _] = backgrounds(&mut h, area);
            assert!(current == 0 && other > 100, "{text} {current} / {other}");
        }
        h.key_and_settle(Key::Enter);
        let active = h.get(Role::MultilineTextInput, "当前段落").rect();
        assert!(backgrounds(&mut h, active)[0] > 100);
        h.key_and_settle(Key::Enter);
        let active = h.get(Role::MultilineTextInput, "当前单元格").rect();
        assert!(backgrounds(&mut h, active)[0] > 100);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }

    #[test]
    fn searching_for_task_syntax_marks_the_boxes_without_toggling_them() {
        let mut h = Harness::with(
            Setup::new().size(960, 680).theme(style::light()),
            Fenlune::with_draft(),
        );
        let raw = "- [ ] 甲\n- [ ] 乙\n- [x] 丙";
        h.type_text(raw);
        h.shortcut_and_settle(Shortcut::command('f'));
        h.type_and_settle("[ ]");
        h.get(Role::Label, "1/2");
        let first = h.get(Role::Label, "甲").rect();
        let second = h.get(Role::Label, "乙").rect();
        let marker = |r: Rect| Rect::new(r.x - 28., r.y, 28., r.h);
        assert!(backgrounds(&mut h, marker(first))[0] > 12);
        assert!(backgrounds(&mut h, marker(second))[1] > 12);
        h.key_and_settle(Key::Enter);
        assert!(backgrounds(&mut h, marker(first))[1] > 12);
        assert!(backgrounds(&mut h, marker(second))[0] > 12);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }

    #[test]
    fn source_search_colors_survive_navigation_and_clear_without_editing() {
        for view in [View::Source, View::Split] {
            let app = Fenlune::with_draft_in(view);
            let mut h = Harness::with(Setup::new().size(960, 680).theme(style::light()), app);
            let raw = "月光 🌙\n\n[月光](月光.md)";
            h.type_text(raw);
            h.shortcut_and_settle(Shortcut::command('f'));
            h.type_text("月光");
            for _ in 0..3 {
                h.settle();
                let area = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
                let [current, other, _] = backgrounds(&mut h, area);
                assert!(
                    current > 100 && other > current,
                    "{view:?} {current} / {other}"
                );
                h.key(Key::Enter);
            }
            h.key(Key::SelectAll);
            h.key_and_settle(Key::Backspace);
            let area = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
            assert_eq!(backgrounds(&mut h, area), [0; 3]);
            assert_eq!(h.app.tabs.current().document.source, raw);
        }
    }

    #[test]
    fn match_count_follows_the_query_and_erasing_text_keeps_search_focused() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 300);
        h.type_text("潮汐表");
        h.shortcut_and_settle(Shortcut::command('f'));
        h.type_and_settle("潮");
        assert!(h.find(Role::Button, "清除").is_none());
        let field = h.get(Role::TextInput, "查找内容").rect();
        let count = h.get(Role::Label, "1/1").rect();
        let case = h.get(Role::Button, "区分大小写").rect();
        // 无障碍树提供的是文字区，右边距还包含输入框的内边距。
        let scope = h.get(Role::Button, "仅在选区").rect();
        assert!((0.0..scope.w).contains(&(count.x - field.right())));
        assert!(count.right() <= case.x && count.y < field.bottom());
        assert!(case.right() <= scope.x);
        h.key_and_settle(Key::Backspace);
        h.get(Role::Label, "0/0");
        assert!(h.get(Role::Button, "上一个").node.is_disabled());
        assert!(h.get(Role::Button, "下一个").node.is_disabled());
        h.type_text("表");
        h.get(Role::Label, "1/1");
        assert_eq!(h.app.tabs.current().document.source, "潮汐表");
    }

    #[test]
    fn find_keeps_composition_out_of_the_document_and_wraps_both_ways() {
        let mut h = Harness::new(Fenlune::with_draft());
        let original = "甲月光🌙乙月光";
        h.type_text(original);
        h.shortcut_and_settle(Shortcut::command('f'));
        h.compose("yueguang");
        h.type_text("月光");
        h.get(Role::Label, "1/2");
        assert_eq!(h.app.tabs.current().document.source, original);
        h.shortcut(Shortcut::new(Key::Enter).shift());
        h.get(Role::Label, "2/2");
        h.key(Key::Enter);
        h.get(Role::Label, "1/2");
        h.click(Role::Button, "上一个");
        h.get(Role::Label, "2/2");
        h.key_and_settle(Key::Escape);
        assert!(h.find(Role::TextInput, "查找内容").is_none());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
        h.type_text("日光");
        assert_eq!(h.app.tabs.current().document.source, "甲月光🌙乙日光");
    }

    #[test]
    fn enter_in_replace_stays_in_the_field_after_the_last_hit() {
        for mode in ["即时", "源码视图", "分栏模式"] {
            let mut h = crate::tests::draft("甲/月/乙/月");
            if mode != "即时" {
                crate::tests::select_view(&mut h, mode);
            }
            h.shortcut_and_settle(Shortcut::command('h'));
            h.type_text("月");
            h.click(Role::TextInput, "替换为");
            h.type_text("日");
            for expected in ["甲/日/乙/月", "甲/日/乙/日", "甲/日/乙/日"] {
                h.key_and_settle(Key::Enter);
                assert_eq!(h.app.tabs.current().document.source, expected, "{mode}");
                assert_eq!(h.focused().unwrap().name(), Some("替换为"), "{mode}");
            }
        }
    }

    #[test]
    fn replace_skips_inserted_matches_and_undo_restores_each_step() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 300);
        h.type_text("甲/月/乙/月");
        h.shortcut_and_settle(Shortcut::command('h'));
        h.type_text("月");
        h.click(Role::TextInput, "替换为");
        h.type_text("🌙月");
        h.click(Role::Button, "替换");
        assert_eq!(h.app.tabs.current().document.source, "甲/🌙月/乙/月");
        h.get(Role::Label, "2/2");
        h.click(Role::Button, "替换");
        assert_eq!(h.app.tabs.current().document.source, "甲/🌙月/乙/🌙月");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "甲/🌙月/乙/月");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "甲/月/乙/月");
    }

    #[test]
    fn menu_replace_all_in_split_refreshes_preview_and_undo_in_one_step() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.type_text("甲月乙月丙");
        h.click_and_settle(Role::Button, "阅读视图");
        h.click_and_settle(Role::Button, "分栏模式");
        h.click(Role::Button, "更多操作");
        h.click_and_settle(Role::MenuItem, "替换");
        assert_eq!(h.app.tabs.current().editor.view, View::Split);
        h.type_text("月");
        h.click(Role::Button, "全部替换");
        assert_eq!(h.app.tabs.current().document.source, "甲乙丙");
        h.get(Role::Label, "甲乙丙");
        h.get(Role::Label, "0/0");
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "甲月乙月丙");
        h.get(Role::Label, "1/2");
        h.key(Key::Redo);
        assert_eq!(h.app.tabs.current().document.source, "甲乙丙");
    }

    #[test]
    fn menu_find_uses_source_selection_and_yields_escape_to_the_popup() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.type_text("🌙 与 🌙");
        h.shortcut(Shortcut::new(Key::Left).shift());
        h.click(Role::Button, "更多操作");
        h.click_and_settle(Role::MenuItem, "查找");
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
        h.get(Role::Label, "2/2");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
        h.click(Role::Button, "更多操作");
        h.key_and_settle(Key::Escape);
        h.click(Role::Button, "下一个");
        h.get(Role::Label, "1/2");
        h.click_and_settle(Role::Button, "关闭查找");
        h.type_text("月");
        assert_eq!(h.app.tabs.current().document.source, "月 与 🌙");
    }

    #[test]
    fn empty_query_and_input_undo_leave_the_document_untouched() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.type_text("示例");
        h.click_and_settle(Role::Button, "阅读视图");
        h.shortcut_and_settle(Shortcut::command('h'));
        assert_eq!(h.app.tabs.current().editor.view, View::Source);
        h.type_text("示例");
        h.key(Key::Undo);
        h.get(Role::Label, "0/0");
        h.click(Role::TextInput, "替换为");
        h.type_text("月");
        h.key(Key::Enter);
        assert_eq!(h.app.tabs.current().document.source, "示例");
        h.click(Role::TextInput, "查找内容");
        h.type_text("示");
        h.click(Role::TextInput, "替换为");
        h.key(Key::Enter);
        h.key(Key::Enter);
        assert_eq!(h.app.tabs.current().document.source, "月例");
    }
}
