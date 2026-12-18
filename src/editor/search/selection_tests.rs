use std::ops::Range;

use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Harness, Role};

use crate::app::Fenlune;
use crate::editor::View;
use crate::tests::draft;

fn scoped(text: &str, selection: Range<usize>, view: View) -> Harness<Fenlune> {
    let mut h = draft(text);
    let editor = &mut h.app.tabs.current_mut().editor;
    editor.view = view;
    editor.reveal(selection);
    h.settle();
    h.shortcut(Shortcut::command('h'));
    h.settle();
    h.click(Role::Button, "仅在选区");
    h.settle();
    assert!(h.app.tabs.current().editor.search.selection_only);
    h
}

#[test]
fn locked_selection_stays_put_across_navigation_case_changes_and_replace_all() {
    let block = "**K** k K\n\n| k | 数字 |\n|---|---|\n| K | 2 |";
    let source = format!("k 前\n\n{block}\n\n后 K");
    let start = source.find(block).unwrap();
    let end = start + block.len();
    let replacement = "**更新** 更新 更新\n\n| 更新 | 数字 |\n|---|---|\n| 更新 | 2 |";
    for view in [View::Live, View::Source, View::Split] {
        for selection in [start..end, end..start] {
            let mut h = scoped(&source, selection, view);
            h.type_text("k");
            h.settle();
            h.get(Role::Label, "1/2");
            h.click(Role::Button, "区分大小写");
            h.settle();
            h.get(Role::Label, "1/5");
            h.click(Role::Button, "上一个");
            h.settle();
            h.get(Role::Label, "5/5");
            assert_eq!(
                h.app.tabs.current().editor.search.selection,
                Some(start..end)
            );
            h.click(Role::TextInput, "替换为");
            h.type_text("更新");
            h.click(Role::Button, "全部替换");
            h.settle();
            let tab = h.app.tabs.current();
            assert_eq!(tab.document.source, source.replace(block, replacement));
            assert!(tab.editor.search.selection_only);
            assert_eq!(
                tab.editor.search.selection,
                Some(start..start + replacement.len())
            );
            h.get(Role::Label, "0/0");
            h.key(Key::Undo);
            h.settle();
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
    h.type_text("月");
    h.settle();
    h.get(Role::Label, "1/2");
    for count in [1, 0] {
        h.click(Role::Button, "替换");
        h.settle();
        let tab = h.app.tabs.current();
        assert_eq!(tab.document.source, "月".repeat(2 + count));
        assert!(tab.editor.search.selection_only);
        assert_eq!(tab.editor.search.selection, Some(3..3 + count * 3));
    }
    h.get(Role::Label, "0/0");
    assert!(h.get(Role::Button, "全部替换").node.is_disabled());
    h.click(Role::Button, "仅在选区");
    h.settle();
    h.get(Role::Label, "1/2");
    assert_eq!(h.app.tabs.current().document.source, "月月");
}

#[test]
fn matches_must_fit_in_the_original_selection_even_if_they_overlap_its_edges() {
    let raw = "ababa\naba";
    let mut h = scoped(raw, 2..8, View::Source);
    h.type_text("aba");
    h.settle();
    h.get(Role::Label, "1/1");
    assert_eq!(h.app.tabs.current().editor.search.current(), Some(2..5));
    h.click(Role::Button, "关闭查找");
    h.settle();
    h.type_text("新");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "ab新\naba");
    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn case_insensitive_single_replace_expands_source_range_and_skips_inserted_match() {
    let text = "前 STRASSE Straße straße 后";
    let mut h = draft(text);
    h.shortcut(Shortcut::command('h'));
    h.settle();
    assert!(h.get(Role::Button, "仅在选区").node.is_disabled());
    h.type_text("straße");
    h.settle();
    h.get(Role::Label, "1/1");
    h.click(Role::Button, "区分大小写");
    h.settle();
    h.get(Role::Label, "1/3");
    h.click(Role::TextInput, "替换为");
    h.type_text("新Straße");
    h.click(Role::Button, "替换");
    h.settle();
    h.get(Role::Label, "2/3");
    assert_eq!(
        h.app.tabs.current().document.source,
        "前 新Straße Straße straße 后"
    );
    h.click(Role::Button, "替换");
    h.settle();
    assert_eq!(
        h.app.tabs.current().document.source,
        "前 新Straße 新Straße straße 后"
    );
}

#[test]
fn long_match_counts_leave_space_for_the_search_and_replacement_fields() {
    let raw = "文".repeat(12345);
    let mut h = draft(&raw);
    h.resize(440, 300);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    h.shortcut(Shortcut::command('h'));
    h.settle();
    h.type_text("文");
    h.settle();
    h.click(Role::Button, "上一个");
    h.settle();
    let query = h.get(Role::TextInput, "查找内容").rect();
    let replacement = h.get(Role::TextInput, "替换为").rect();
    let count = h.get(Role::Label, "12345/12345").rect();
    let close = h.get(Role::Button, "关闭查找").rect();
    let case = h.get(Role::Button, "区分大小写").rect();
    let scope = h.get(Role::Button, "仅在选区").rect();
    let previous = h.get(Role::Button, "上一个").rect();
    assert!(
        query.w >= 100.
            && query.right() <= close.x
            && query.bottom() + 6. <= case.y
            && case.bottom() + 6. <= replacement.y
            && scope.right() <= count.x
            && count.right() <= previous.x + 1.
            && close.right() <= 440.,
        "{query:?} {case:?} {scope:?} {count:?} {previous:?} {close:?}"
    );
    assert!(
        query.bottom() + 6. <= replacement.y,
        "{query:?} {replacement:?}"
    );
    assert_eq!(h.app.tabs.current().document.source, raw);
}
