use std::ops::Range;

use cpui::{Key, Response, Theme, Ui};

use crate::reader::TextHighlight;
use crate::style::{Icon, Palette};

use super::{Editor, View};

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
    index: usize,
    resume_at: Option<usize>,
    opening: bool,
    pub(super) focused: bool,
}

impl Search {
    pub(super) fn current(&self) -> Option<Range<usize>> {
        let start = *self.matches.get(self.index)?;
        Some(start..start + self.query.len())
    }

    // 即时视图只取当前行相交的命中，不为每一行遍历整篇文稿。
    pub(super) fn highlights(
        &self,
        area: Range<usize>,
        colors: Palette,
    ) -> impl Iterator<Item = TextHighlight> + '_ {
        let len = self.query.len();
        let first = self
            .matches
            .partition_point(|&start| start + len <= area.start);
        self.matches[first..]
            .iter()
            .take_while(move |&&start| start < area.end)
            .enumerate()
            .map(move |(i, &start)| TextHighlight {
                range: start.max(area.start)..(start + len).min(area.end),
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
    }

    fn close(&mut self) {
        self.mode = None;
        self.opening = false;
        self.focused = false;
        self.resume_at = None;
        self.matches = Vec::new();
    }

    fn refresh(&mut self, source: &str, revision: u64) {
        self.revision = revision;
        self.matches.clear();
        if !self.query.is_empty() {
            self.matches
                .extend(source.match_indices(&self.query).map(|(start, _)| start));
        }
        // 替换文本可能包含查找词，继续时跳过刚写入的部分。
        let from = self.resume_at.take().unwrap_or_default();
        self.index = self.matches.partition_point(|&start| start < from);
        if self.index == self.matches.len() {
            self.index = 0;
        }
    }

    fn use_selection(&mut self, ui: &Ui<'_>, source: &str, input: &Response) {
        if let Some(selection) = ui.text_selection(input)
            && let Some(text) = source.get(selection.range())
            && !text.is_empty()
            && !text.contains('\n')
        {
            text.clone_into(&mut self.query);
            self.resume_at = Some(selection.range().start);
        }
    }

    fn query_field(&mut self, ui: &mut Ui<'_>) -> Response {
        let color = Palette::get(ui).muted;
        let search = Icon::SEARCH.bitmap(ui, color);
        let clear = !self.query.is_empty();
        // 用输入框的尾部图标槽为清除按钮留位，避免长查询的文字盖住按钮。
        let slot = clear.then(|| Icon::X.bitmap(ui, color.alpha(0.)));
        ui.stack().w_fill().children(|ui| {
            let field = ui
                .text_input(&mut self.query)
                .aria_label("查找内容")
                .placeholder("查找")
                .icon(&search)
                .when_some(slot.as_ref(), |field, image| field.icon_end(image))
                .small()
                .response();
            if clear {
                let theme = Theme {
                    control_height_sm: ui.theme().control_height_sm - 4.,
                    ..ui.theme()
                };
                let clicked = ui.with_theme(theme, |ui| {
                    Icon::X
                        .small_button(ui, "清除")
                        .absolute()
                        .right(4)
                        .top(2)
                        .clicked()
                });
                if clicked {
                    ui.replace_text(&field, 0..self.query.len(), "");
                    ui.focus(&field);
                }
            }
            field
        })
    }

    fn find_row(&mut self, ui: &mut Ui<'_>, source: &str, revision: u64, input: &Response) -> bool {
        let opening = std::mem::take(&mut self.opening);
        if opening {
            self.use_selection(ui, source, input);
        }
        let field = self.query_field(ui);
        if opening {
            ui.focus(&field);
            ui.select_text(&field, 0..self.query.len());
        }
        self.focused = opening || field.focused();
        let reveal = opening || field.changed() || self.resume_at.is_some();
        if reveal || self.revision != revision {
            self.refresh(source, revision);
        }
        if (self.navigate(ui, &field) || reveal)
            && let Some(range) = self.current()
        {
            ui.select_text(input, range);
        }
        Icon::X
            .small_button(ui, "关闭查找  Esc")
            .aria_label("关闭查找")
            .clicked()
    }

    fn navigate(&mut self, ui: &mut Ui<'_>, field: &Response) -> bool {
        let count = self.matches.len();
        let pos = if count == 0 { 0 } else { self.index + 1 };
        ui.text(format_args!("{pos}/{count}"));
        let previous = Icon::CHEVRON_UP
            .small_button(ui, "上一个  Shift+Enter")
            .aria_label("上一个")
            .disabled(count == 0)
            .clicked();
        let next = Icon::CHEVRON_DOWN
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
        ui.focus(field);
        self.focused = true;
        true
    }

    fn replace_row(&mut self, ui: &mut Ui<'_>, source: &str, input: &Response) -> bool {
        let replace = Icon::REPLACE.bitmap(ui, Palette::get(ui).muted);
        let field = ui
            .text_input(&mut self.replacement)
            .aria_label("替换为")
            .placeholder("替换为")
            .icon(&replace)
            .small()
            .response();
        self.focused |= field.focused();
        let disabled = self.matches.is_empty()
            || self.query == self.replacement
            || !ui.input().preedit.is_empty();
        let one = ui
            .button("替换")
            .small()
            .outline()
            .disabled(disabled)
            .clicked();
        let all = ui
            .button("全部替换")
            .small()
            .outline()
            .disabled(disabled)
            .clicked();
        if disabled {
            return false;
        }
        if all {
            let replaced = source.replace(&self.query, &self.replacement);
            ui.replace_text(input, 0..source.len(), &replaced);
        } else if (one || field.submitted())
            && let Some(range) = self.current()
        {
            self.resume_at = Some(range.start + self.replacement.len());
            ui.replace_text(input, range, &self.replacement);
        } else {
            return false;
        }
        self.matches.clear();
        // 连续按回车替换时保持输入框焦点，避免下一次回车在正文中插入换行。
        self.focused = field.submitted();
        true
    }
}

impl Editor {
    pub(crate) fn open_find(&mut self) {
        if self.view == View::Read {
            self.view = View::Source;
        }
        self.active = None;
        self.history.split();
        self.search.mode = Some(Mode::Find);
        self.search.opening = true;
    }

    pub(crate) fn open_replace(&mut self) {
        self.open_find();
        self.search.mode = Some(Mode::Replace);
    }

    pub(crate) fn search_bar(&mut self, ui: &mut Ui<'_>, source: &str, revision: u64) {
        let (Some(mode), Some(input)) = (self.search.mode, self.input) else {
            return;
        };
        if self.view == View::Read {
            self.search.close();
            return;
        }
        if ui.input().preedit.is_empty() && ui.key_pressed(Key::Escape) {
            ui.take_key(Key::Escape);
            self.search.close();
            self.activate();
            return;
        }
        let close = search_row(ui, |ui| self.search.find_row(ui, source, revision, &input));
        if close {
            self.search.close();
            self.activate();
        } else if mode == Mode::Replace
            && search_row(ui, |ui| self.search.replace_row(ui, source, &input))
        {
            self.activate();
        }
        let line = ui.theme().border;
        ui.row().w_fill().h(1).bg(line);
    }
}

fn search_row(ui: &mut Ui<'_>, build: impl FnOnce(&mut Ui<'_>) -> bool) -> bool {
    ui.row()
        .w_fill()
        .h(36)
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
            h.shortcut(Shortcut::command('f'));
            h.settle();
            h.type_text("月光");
            h.settle();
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
            h.key(Key::Enter);
            h.settle();
            h.get(Role::Label, "3/5");
            let active = h.get(Role::MultilineTextInput, "当前段落").rect();
            let [current, other, _] = backgrounds(&mut h, active);
            assert!(
                current > 100 && other > 100,
                "当前混排段 {current} / {other}"
            );
            h.key(Key::Escape);
            h.settle();
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
            h.key(Key::End);
            h.settle();
            let [current, other, authored] = backgrounds(&mut h, Rect::new(0., 0., 960., 680.));
            assert_eq!((current, other), (0, 0));
            assert!(authored > 100, "退出查找应恢复作者高亮");
            let tab = h.app.tabs.current();
            assert_eq!(tab.document.source, raw);
            assert_eq!(tab.revision, revision);
        }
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
        h.type_text(&raw);
        h.settle();
        let code_area = h.get(Role::Label, code).rect();
        let table_area = h.get(Role::Label, "月光石").rect();
        h.shortcut(Shortcut::command('f'));
        h.settle();
        h.type_text("月光");
        h.settle();
        h.get(Role::Label, "1/3");
        for (text, before) in [(code, code_area), ("月光石", table_area)] {
            let area = h.get(Role::Label, text).rect();
            assert_eq!((area.x, area.w, area.h), (before.x, before.w, before.h));
            let [current, other, _] = backgrounds(&mut h, area);
            assert!(current == 0 && other > 100, "{text} {current} / {other}");
        }
        h.key(Key::Enter);
        h.settle();
        let active = h.get(Role::MultilineTextInput, "当前段落").rect();
        assert!(backgrounds(&mut h, active)[0] > 100);
        h.key(Key::Enter);
        h.settle();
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
        h.shortcut(Shortcut::command('f'));
        h.settle();
        h.type_text("[ ]");
        h.settle();
        h.get(Role::Label, "1/2");
        let first = h.get(Role::Label, "甲").rect();
        let second = h.get(Role::Label, "乙").rect();
        let marker = |r: Rect| Rect::new(r.x - 28., r.y, 28., r.h);
        assert!(backgrounds(&mut h, marker(first))[0] > 12);
        assert!(backgrounds(&mut h, marker(second))[1] > 12);
        h.key(Key::Enter);
        h.settle();
        assert!(backgrounds(&mut h, marker(first))[1] > 12);
        assert!(backgrounds(&mut h, marker(second))[0] > 12);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }

    #[test]
    fn source_search_colors_survive_navigation_and_clear_without_editing() {
        for view in [View::Source, View::Split] {
            let mut app = Fenlune::with_draft();
            app.tabs.current_mut().editor.view = view;
            let mut h = Harness::with(Setup::new().size(960, 680).theme(style::light()), app);
            let raw = "月光 🌙\n\n[月光](月光.md)";
            h.type_text(raw);
            h.shortcut(Shortcut::command('f'));
            h.settle();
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
            h.click(Role::Button, "清除");
            h.settle();
            let area = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
            assert_eq!(backgrounds(&mut h, area), [0; 3]);
            assert_eq!(h.app.tabs.current().document.source, raw);
        }
    }

    #[test]
    fn clearing_a_query_keeps_keyboard_input_in_search_and_does_not_close_it() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 300);
        h.type_text("潮汐表");
        h.shortcut(Shortcut::command('f'));
        h.settle();
        h.type_text("潮");
        h.settle();
        let clear = h.get(Role::Button, "清除").rect();
        assert!(clear.right() < h.get(Role::Label, "1/1").rect().x);
        h.click(Role::Button, "清除");
        h.settle();
        h.get(Role::Label, "0/0");
        assert!(h.find(Role::Button, "清除").is_none());
        h.type_text("表");
        h.get(Role::Label, "1/1");
        assert_eq!(h.app.tabs.current().document.source, "潮汐表");
    }

    #[test]
    fn find_keeps_composition_out_of_the_document_and_wraps_both_ways() {
        let mut h = Harness::new(Fenlune::with_draft());
        let original = "甲月光🌙乙月光";
        h.type_text(original);
        h.shortcut(Shortcut::command('f'));
        h.settle();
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
        h.key(Key::Escape);
        h.settle();
        assert!(h.find(Role::TextInput, "查找内容").is_none());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
        h.type_text("日光");
        assert_eq!(h.app.tabs.current().document.source, "甲月光🌙乙日光");
    }

    #[test]
    fn replace_skips_inserted_matches_and_undo_restores_each_step() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 300);
        h.type_text("甲/月/乙/月");
        h.shortcut(Shortcut::command('h'));
        h.settle();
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
        h.click(Role::Button, "阅读视图");
        h.settle();
        h.click(Role::Button, "分栏模式");
        h.settle();
        h.click(Role::Button, "更多操作");
        h.click(Role::MenuItem, "替换");
        h.settle();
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
        h.click(Role::MenuItem, "查找");
        h.settle();
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
        h.get(Role::Label, "2/2");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
        h.click(Role::Button, "更多操作");
        h.key(Key::Escape);
        h.settle();
        h.click(Role::Button, "下一个");
        h.get(Role::Label, "1/2");
        h.click(Role::Button, "关闭查找");
        h.settle();
        h.type_text("月");
        assert_eq!(h.app.tabs.current().document.source, "月 与 🌙");
    }

    #[test]
    fn empty_query_and_input_undo_leave_the_document_untouched() {
        let mut h = Harness::new(Fenlune::with_draft());
        h.type_text("示例");
        h.click(Role::Button, "阅读视图");
        h.settle();
        h.shortcut(Shortcut::command('h'));
        h.settle();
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
