use std::ops::Range;
use std::time::Duration;

use cpui::accesskit::Toggled;
use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::{Fenlune, config};
use crate::editor::View;
use crate::style::{self, LineSpacing};
use crate::tests::{SettledInput, draft};

fn scoped(text: &str, selection: Range<usize>, view: View) -> Harness<Fenlune> {
    let mut h = draft(text);
    let editor = &mut h.app.tabs.current_mut().editor;
    editor.view = view;
    editor.reveal(selection);
    h.settle();
    h.shortcut_and_settle(Shortcut::command('h'));
    let scope = h.get(Role::Button, "仅在选区");
    assert_eq!(scope.node.toggled(), Some(Toggled::False));
    assert_eq!(scope.rect().w, scope.rect().h);
    h.click_and_settle(Role::Button, "仅在选区");
    assert_eq!(
        h.get(Role::Button, "仅在选区").node.toggled(),
        Some(Toggled::True)
    );
    assert!(h.app.tabs.current().editor.search.selection_only);
    h
}

#[test]
fn locked_rows_cover_blank_lines_and_spacing_without_covering_adjacent_text() {
    let raw = "月光在前\n只选月光\n中间一行\n\n==标记==\n\n月光至此\n月光在后";
    let start = raw.find("选月").unwrap();
    let end = raw.find("至此").unwrap();
    for (theme, shade) in [(style::light(), 0xeaeaea), (style::dark(), 0x313131)] {
        for view in View::EDITABLE {
            let mut app = Fenlune::with_draft_in(view);
            app.tabs.editing.layout.spacing = LineSpacing::Loose;
            let setup = Setup::new()
                .size(1024, 640)
                .theme(theme)
                .fonts(style::fonts());
            let mut h = Harness::with(setup, app);
            h.type_text(raw);
            h.app.tabs.current_mut().editor.reveal(end..start);
            h.settle();
            h.shortcut_and_settle(Shortcut::command('h'));
            h.click_and_settle(Role::Button, "仅在选区");
            let name = if view == View::Live {
                "当前段落"
            } else {
                "Markdown 源码"
            };
            h.type_and_settle("月光");
            h.get(Role::Label, "1/2");
            let field = h.get(Role::MultilineTextInput, name).rect();
            let x = (field.right() - 24.) as usize;
            let top = field.y as usize;
            let band = |h: &Harness<Fenlune>| {
                let frame = h.snapshot();
                (top..top + 248)
                    .filter(|&y| frame.pixels[y * frame.width as usize + x] & 0xffffff == shade)
                    .collect::<Vec<_>>()
            };
            let rows = band(&h);
            assert!(
                rows.len() >= 6 * 23 && rows.len() <= 6 * 30,
                "{view:?} {rows:?}"
            );
            assert!(rows[0] > top + 15 && rows[0] < top + 33);
            assert_eq!(
                rows.last().unwrap() + 1 - rows[0],
                rows.len(),
                "{view:?} 行间有空隙"
            );
            h.click_and_settle(Role::Button, "下一个");
            h.get(Role::Label, "2/2");
            assert_eq!(band(&h), rows);
            h.click(Role::TextInput, "替换为");
            h.type_and_settle("星光");
            assert_eq!(band(&h), rows);
            h.click_and_settle(Role::Button, "全部替换");
            assert_eq!(band(&h), rows);
            assert_eq!(
                h.app.source(),
                "月光在前\n只选星光\n中间一行\n\n==标记==\n\n星光至此\n月光在后"
            );
            h.click_and_settle(Role::Button, "仅在选区");
            assert!(band(&h).is_empty());
        }
    }
}

#[test]
fn navigation_in_a_long_locked_paragraph_reveals_only_the_requested_match() {
    let raw = "月光\n".repeat(120);
    let step = "月光\n".len();
    for view in View::EDITABLE {
        let mut h = scoped(&raw, 16 * step..80 * step, view);
        h.type_and_settle("月光");
        h.get(Role::Label, "1/64");
        let visible = |h: &Harness<Fenlune>| {
            h.snapshot()
                .pixels
                .iter()
                .filter(|&&p| p & 0xffffff == 0xffad42)
                .count()
                > 60
        };
        assert!(visible(&h), "{view:?} 首次命中未进入视口");
        let name = if view == View::Live {
            "当前段落"
        } else {
            "Markdown 源码"
        };
        let field = h.get(Role::MultilineTextInput, name).rect();
        h.scroll_at((field.x + 32., 290.), 0., 720.);
        h.settle();
        assert!(!visible(&h), "{view:?} 应允许手动滚离命中");
        h.click_and_settle(Role::Button, "上一个");
        h.get(Role::Label, "64/64");
        assert!(visible(&h), "{view:?} 最后一处命中未进入视口");
        h.resize(580, 350);
        h.settle();
        assert!(visible(&h), "{view:?} 缩小窗口后丢失当前命中");
        h.click_and_settle(Role::Button, "下一个");
        h.get(Role::Label, "1/64");
        assert!(visible(&h));
        h.key_and_settle(Key::Escape);
        assert_eq!(h.app.source(), raw);
        assert!(!h.app.tabs.current().editor.search.selection_only);
    }
}

#[test]
fn dragging_in_the_document_after_opening_replace_enables_the_scope() {
    let raw = "月在前\n\n月中月\n\n月在后";
    let mut h = draft(raw);
    h.shortcut_and_settle(Shortcut::command('h'));
    h.type_and_settle("月");
    h.get(Role::Label, "1/4");
    assert!(h.get(Role::Button, "仅在选区").node.is_disabled());
    h.hover(Role::Button, "仅在选区");
    h.advance(Duration::from_millis(500));
    h.only(Role::Tooltip);
    assert!(
        h.get(Role::Button, "仅在选区")
            .node
            .description()
            .unwrap()
            .contains("正文")
    );
    h.leave();
    let row = h.get(Role::Label, "月中月").rect();
    h.drag_at((row.x + 1., row.y + 6.), (row.right() - 1., row.y + 6.));
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月中月"));
    assert!(!h.get(Role::Button, "仅在选区").node.is_disabled());
    h.click_and_settle(Role::Button, "仅在选区");
    h.get(Role::Label, "1/2");
    h.click(Role::Button, "下一个");
    h.get(Role::Label, "2/2");
    h.click(Role::TextInput, "替换为");
    h.type_text("星星");
    h.click_and_settle(Role::Button, "全部替换");
    assert_eq!(h.app.source(), "月在前\n\n星星中星星\n\n月在后");
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), raw);
}

#[test]
fn finding_and_switching_to_replace_does_not_turn_a_hit_into_a_manual_selection() {
    let mut h = draft("甲乙甲乙");
    h.shortcut_and_settle(Shortcut::command('f'));
    h.type_text("甲");
    h.click_and_settle(Role::Button, "下一个");
    h.get(Role::Label, "2/2");
    assert!(h.get(Role::Button, "仅在选区").node.is_disabled());
    h.shortcut_and_settle(Shortcut::command('h'));
    h.get(Role::Label, "2/2");
    assert!(h.get(Role::Button, "仅在选区").node.is_disabled());
    h.key_and_settle(Key::Backspace);
    h.get(Role::Label, "0/0");
    assert!(h.get(Role::Button, "仅在选区").node.is_disabled());
}

#[test]
fn shift_selection_while_find_is_open_can_be_reselected_or_cleared() {
    for view in View::EDITABLE {
        let mut h = draft("甲乙甲乙");
        h.app.tabs.current_mut().editor.view = view;
        h.settle();
        h.shortcut_and_settle(Shortcut::command('f'));
        h.type_and_settle("甲");
        let name = if view == View::Live {
            "当前段落"
        } else {
            "Markdown 源码"
        };
        let row = h.get(Role::MultilineTextInput, name).rect();
        h.click_at((row.x + 1., row.y + 6.));
        h.key(Key::End);
        for _ in 0..2 {
            h.shortcut(Shortcut::new(Key::Left).shift());
        }
        h.settle();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("甲乙"));
        assert!(
            !h.get(Role::Button, "仅在选区").node.is_disabled(),
            "{view:?}"
        );
        h.key_and_settle(Key::Left);
        assert!(
            h.get(Role::Button, "仅在选区").node.is_disabled(),
            "{view:?}"
        );
        h.key(Key::Home);
        h.shortcut_and_settle(Shortcut::new(Key::Right).shift());
        h.click_and_settle(Role::Button, "仅在选区");
        h.get(Role::Label, "1/1");
        assert_eq!(
            h.app.tabs.current().editor.search.current(),
            Some(0.."甲".len())
        );
        assert_eq!(h.app.source(), "甲乙甲乙");
    }
}

#[test]
fn locked_selection_stays_put_across_navigation_case_changes_and_replace_all() {
    let block = "**K** k K\n\n| k | 数字 |\n|---|---|\n| K | 2 |";
    let source = format!("k 前\n\n{block}\n\n后 K");
    let start = source.find(block).unwrap();
    let end = start + block.len();
    let replacement = "**更新** 更新 更新\n\n| 更新 | 数字 |\n|---|---|\n| 更新 | 2 |";
    for view in View::EDITABLE {
        for selection in [start..end, end..start] {
            let mut h = scoped(&source, selection, view);
            h.type_and_settle("k");
            h.get(Role::Label, "1/2");
            h.click_and_settle(Role::Button, "区分大小写");
            h.get(Role::Label, "1/5");
            h.click_and_settle(Role::Button, "上一个");
            h.get(Role::Label, "5/5");
            assert_eq!(
                h.app.tabs.current().editor.search.selection,
                Some(start..end)
            );
            h.click(Role::TextInput, "替换为");
            h.type_text("更新");
            h.click_and_settle(Role::Button, "全部替换");
            let tab = h.app.tabs.current();
            assert_eq!(tab.document.source, source.replace(block, replacement));
            assert!(tab.editor.search.selection_only);
            assert_eq!(
                tab.editor.search.selection,
                Some(start..start + replacement.len())
            );
            h.get(Role::Label, "0/0");
            h.key_and_settle(Key::Undo);
            let tab = h.app.tabs.current();
            assert_eq!(tab.document.source, source);
            assert!(tab.editor.search.selection.is_none());
            assert!(!tab.editor.search.selection_only);
            h.get(Role::Label, "1/7");
        }
    }
}

#[test]
fn deleting_the_entire_scope_cannot_replace_the_next_match_outside_it() {
    let source = "月月月月";
    let mut h = scoped(source, "月月月".len().."月".len(), View::Source);
    h.click(Role::TextInput, "查找内容");
    h.key(Key::SelectAll);
    h.type_and_settle("月");
    h.get(Role::Label, "1/2");
    for count in [1, 0] {
        h.click_and_settle(Role::Button, "替换");
        let tab = h.app.tabs.current();
        assert_eq!(tab.document.source, "月".repeat(2 + count));
        assert!(tab.editor.search.selection_only);
        assert_eq!(tab.editor.search.selection, Some(3..3 + count * 3));
    }
    h.get(Role::Label, "0/0");
    assert!(h.get(Role::Button, "全部替换").node.is_disabled());
    h.click_and_settle(Role::Button, "仅在选区");
    h.get(Role::Label, "1/2");
    assert_eq!(h.app.source(), "月月");
}

#[test]
fn matches_must_fit_in_the_original_selection_even_if_they_overlap_its_edges() {
    let raw = "ababa\naba";
    let mut h = scoped(raw, 2..8, View::Source);
    h.type_and_settle("aba");
    h.get(Role::Label, "1/1");
    assert_eq!(h.app.tabs.current().editor.search.current(), Some(2..5));
    h.click_and_settle(Role::Button, "关闭查找");
    h.type_and_settle("新");
    assert_eq!(h.app.source(), "ab新\naba");
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), raw);
}

#[test]
fn case_insensitive_single_replace_expands_source_range_and_skips_inserted_match() {
    let text = "前 STRASSE Straße straße 后";
    let mut h = draft(text);
    h.shortcut_and_settle(Shortcut::command('h'));
    assert!(h.get(Role::Button, "仅在选区").node.is_disabled());
    h.type_and_settle("straße");
    h.get(Role::Label, "1/1");
    h.click_and_settle(Role::Button, "区分大小写");
    h.get(Role::Label, "1/3");
    h.click(Role::TextInput, "替换为");
    h.type_text("新Straße");
    h.click_and_settle(Role::Button, "替换");
    h.get(Role::Label, "2/3");
    assert_eq!(h.app.source(), "前 新Straße Straße straße 后");
    h.click_and_settle(Role::Button, "替换");
    assert_eq!(h.app.source(), "前 新Straße 新Straße straße 后");
}

#[test]
fn replace_keeps_the_current_match_visible_above_the_footer_in_a_short_window() {
    for (scale, size) in [(1.5, 16), (2., 16), (2.25, 16), (2.25, 24)] {
        let dir = tempdir().unwrap();
        config::seed(dir.path(), serde_json::json!({"font_size": size}));
        let mut app = Fenlune::with_draft();
        app.restore_local(dir.path());
        let setup = Setup::new()
            .size(440, 300)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, app);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.type_and_settle("湖边\n\n岸边\n\n今晚有月亮。\n\n船已经靠岸。");
        h.shortcut_and_settle(Shortcut::command('h'));
        h.type_and_settle("月亮");
        let replacement = h.get(Role::TextInput, "替换为").rect();
        let status = h.get(Role::Label, "未保存").rect();
        let line = h.get(Role::MultilineTextInput, "当前段落").rect();
        assert!(
            replacement.bottom() < line.y && line.bottom() <= status.y,
            "{scale} {size} {replacement:?} {line:?} {status:?}"
        );
        h.click_and_settle(Role::TextInput, "替换为");
        h.type_and_settle("星星");
        h.click_and_settle(Role::Button, "替换");
        assert!(h.app.source().contains("今晚有星星。"));
    }
}

#[test]
fn long_match_counts_leave_space_for_the_search_and_replacement_fields() {
    let raw = "文".repeat(12345);
    let mut h = draft(&raw);
    h.resize(440, 300);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    h.shortcut_and_settle(Shortcut::command('h'));
    h.type_and_settle("文");
    h.click_and_settle(Role::Button, "上一个");
    let query = h.get(Role::TextInput, "查找内容").rect();
    let replacement = h.get(Role::TextInput, "替换为").rect();
    let count = h.get(Role::Label, "12345/12345").rect();
    let close = h.get(Role::Button, "关闭查找").rect();
    let case = h.get(Role::Button, "区分大小写").rect();
    let scope = h.get(Role::Button, "仅在选区").rect();
    let previous = h.get(Role::Button, "上一个").rect();
    let one = h.get(Role::Button, "替换").rect();
    let all = h.get(Role::Button, "全部替换").rect();
    assert!(
        query.w >= 100.
            && query.right() <= count.x
            && count.y < query.bottom()
            && count.right() <= close.x
            && query.bottom() + 6. <= case.y
            && case.bottom() + 6. <= replacement.y
            && case.right() <= scope.x
            && scope.right() <= previous.x
            && close.right() <= 440.,
        "{query:?} {case:?} {scope:?} {count:?} {previous:?} {close:?}"
    );
    assert!(
        replacement.w >= 100.
            && replacement.right() <= one.x
            && one.w == one.h
            && one.right() <= all.x
            && all.w == all.h
            && all.right() <= 440.,
        "{replacement:?} {one:?} {all:?}"
    );
    assert_eq!(h.app.source(), raw);
}
