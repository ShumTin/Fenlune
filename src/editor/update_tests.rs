use std::ops::Range;
use std::time::Duration;

use cpui::{App, Key, Shortcut, Ui};
use cpui_test::{Harness, Setup};
use unicode_segmentation::UnicodeSegmentation;

use crate::app::Fenlune;
use crate::style::{self, BodyWidth, LineSpacing, PageLayout};
use crate::tabs::Tab;

use super::{View, live};

struct Writing {
    app: Fenlune,
    selection: Range<usize>,
}

impl App for Writing {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.app.ui(ui);
        self.selection = self.app.tabs.current().editor.selection();
    }
}

fn editor(text: &str, view: View) -> Harness<Writing> {
    let mut app = Fenlune::with_draft();
    let tab = app.tabs.current_mut();
    tab.editor.view = view;
    tab.document.source = text.into();
    tab.edited();
    let setup = Setup::new()
        .size(960, 640)
        .fonts(style::fonts())
        .theme(style::light());
    let mut h = Harness::with(
        setup,
        Writing {
            app,
            selection: 0..0,
        },
    );
    h.settle();
    h
}

fn check_index(tab: &Tab, expected: &str, at: usize) {
    let prefix = &expected[..at];
    let line = prefix.matches('\n').count() + 1;
    let column = prefix.rsplit('\n').next().unwrap().chars().count() + 1;
    assert_eq!(tab.position(at), (line, column), "字节 {at}");
}

fn check(h: &Harness<Writing>, expected: &str, selection: Range<usize>) {
    let tab = h.app.app.tabs.current();
    assert!(tab.document.source == expected, "正文和预期编辑结果不一致");
    assert_eq!(tab.info().dirty, tab.document.dirty());
    assert_eq!(h.app.selection, selection);
    assert_eq!(
        tab.characters,
        expected.chars().filter(|c| !c.is_whitespace()).count()
    );
    for at in [0, selection.start, selection.end, expected.len()] {
        check_index(tab, expected, at);
    }
    if tab.editor.view != View::Source {
        let reader = tab.editor.reader.as_ref().expect("可见文稿已排版");
        reader.assert_same_as_full(expected);
        if tab.editor.view == View::Live {
            live::assert_rows(&tab.editor.live_rows, expected, reader);
        }
    }
}

#[test]
fn appending_after_spaces_or_a_soft_break_preserves_the_source_and_live_rows() {
    for (before, after) in [
        ("# 标题\n\n正文 ", ""),
        ("- 列表\n\n正文  ", "\n\n## 下一节\n\n[链接](a.md)"),
        ("# 标题\n\n**第一行**\n", ""),
        ("正文  \n第二行\n", ""),
    ] {
        let raw = &format!("{before}{after}");
        let end = before.len();
        for view in [View::Live, View::Split] {
            let mut h = editor(raw, view);
            h.app.app.tabs.current_mut().editor.jump(end);
            h.settle();
            check(&h, raw, end..end);
            h.type_text("月🌙");
            h.settle();
            let expected = format!("{before}月🌙{after}");
            let after = end + "月🌙".len();
            check(&h, &expected, after..after);
            h.key(Key::Undo);
            h.settle();
            check(&h, raw, end..end);
            h.key(Key::Redo);
            h.settle();
            check(&h, &expected, after..after);
        }
    }
}

#[test]
fn undoing_single_line_edits_keeps_exact_indexes_and_reverse_selection() {
    let raw = "标题\n\n前文 甲乙🌙，正文 **格式** [站点](test.md)\n\n尾段\n";
    let start = raw.find("甲乙").unwrap();
    let end = raw.find('，').unwrap();
    for view in [View::Source, View::Live, View::Split] {
        let mut h = editor(raw, view);
        h.app.app.tabs.current_mut().editor.reveal(end..start);
        h.settle();
        check(&h, raw, end..start);
        h.compose("yueguang");
        assert_eq!(h.app.app.tabs.current().document.source, raw);
        h.type_text("月光");
        h.settle();
        let mut expected = raw.to_owned();
        expected.replace_range(start..end, "月光");
        let after = start + "月光".len();
        check(&h, &expected, after..after);
        h.key(Key::Undo);
        h.settle();
        check(&h, raw, end..start);
        h.key(Key::Redo);
        h.settle();
        check(&h, &expected, after..after);
        for offset in [start + 3, start] {
            h.key(Key::Backspace);
            h.settle();
            expected.remove(offset);
            check(&h, &expected, offset..offset);
        }
        h.key(Key::Enter);
        h.settle();
        expected.insert(start, '\n');
        check(&h, &expected, start + 1..start + 1);
        h.key(Key::Undo);
        h.settle();
        expected.remove(start);
        check(&h, &expected, start..start);
        h.type_text("，");
        h.type_text("晴");
        h.settle();
        expected.insert_str(start, "，晴");
        check(&h, &expected, after..after);
        h.key(Key::Undo);
        h.settle();
        expected.replace_range(start..after, "");
        check(&h, &expected, start..start);
    }
}

#[test]
fn editing_changes_indices_exactly_across_line_starts_and_multiple_lines() {
    let mut content =
        "序言\n\n第一段 🌙\n正文**甲乙**\n\n|节|文|\n|---|---|\n|一|二|\n\n尾段".to_owned();
    let mut h = editor(&content, View::Source);
    let mut seed = 0xcafef00d_u32;
    let mut pick = |limit| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((u64::from(seed) * limit as u64) >> 32) as usize
    };
    let inserts = [
        "晴",
        "！",
        " ",
        "正 文",
        "\n",
        "🌙",
        "甲\n\n乙",
        "e\u{301}",
        "**格式**",
        "\t",
    ];
    for _ in 0..80 {
        let positions: Vec<_> = content
            .grapheme_indices(true)
            .map(|(p, _)| p)
            .chain([content.len()])
            .collect();
        let i = pick(positions.len());
        let start = positions[i];
        let end = positions[(i + pick(4)).min(positions.len() - 1)];
        let select = if pick(2) == 0 { start..end } else { end..start };
        h.app.app.tabs.current_mut().editor.reveal(select.clone());
        h.advance(Duration::from_millis(1150));
        h.settle();
        let inserted = inserts[pick(inserts.len())];
        let previous = content.clone();
        h.type_text(inserted);
        h.settle();
        content.replace_range(start..end, inserted);
        let caret = start + inserted.len();
        check(&h, &content, caret..caret);
        if previous != content {
            h.key(Key::Undo);
            h.settle();
            check(&h, &previous, select);
            h.key(Key::Redo);
            h.settle();
            check(&h, &content, caret..caret);
        }
        for (at, _) in content.match_indices('\n') {
            check_index(h.app.app.tabs.current(), &content, at + 1);
        }
    }
}

#[test]
fn long_paragraph_and_references_keep_the_caret_at_the_edit_after_undo_and_redo() {
    let repeated = "小径，远山。".repeat(100 * 1024 / "小径，远山。".len() + 1);
    let unit = "## 章节\n\n前文，**重要** [链接][资料]。\n\n~~~rust\nlet a = 1;\n~~~\n\n";
    let multi = format!(
        "{}[资料]: notes.md\n\n~~~\n未闭合",
        unit.repeat(1024 * 1024 / unit.len() + 1)
    );
    for (source, needle) in [(&repeated, "小径"), (&multi, "前文")] {
        let places: Vec<_> = source
            .match_indices(needle)
            .map(|(p, _)| p + needle.len())
            .collect();
        let mut h = editor(source, View::Live);
        for at in [places[0], places[places.len() / 2], *places.last().unwrap()] {
            h.app.app.tabs.current_mut().editor.jump(at);
            h.settle();
            h.type_text("，");
            h.settle();
            let mut edited = source.to_owned();
            edited.insert(at, '，');
            let caret = at + '，'.len_utf8();
            check(&h, &edited, caret..caret);
            let rect = h.output().ime_area.expect("插入后的光标应可见");
            assert!(rect.y > 0. && rect.bottom() <= 640., "{at} {rect:?}");
            h.key(Key::Undo);
            h.settle();
            check(&h, source, at..at);
            h.key(Key::Redo);
            h.settle();
            check(&h, &edited, caret..caret);
            h.key(Key::Undo);
            h.settle();
        }
    }
}

#[test]
fn pasting_across_formatting_and_references_keeps_the_original_undo_selection() {
    let source = "# 开篇\n\n前文 **替换** 与 [链接][资料] 尾段。\n\n[资料]: 文档.md\n\n~~~\n示例";
    let start = source.find("**").unwrap();
    let end = source.find(" 尾段").unwrap();
    for view in [View::Live, View::Source, View::Split] {
        for body in [
            "，新词🌙",
            "中文**粗体**和 `示例`",
            "🌙\n\n|列|值|\n|--|--|\n|甲|乙|\n\n[链接][资料]",
        ] {
            for selection in [start..end, end..start] {
                let mut h = editor(source, view);
                h.app
                    .app
                    .tabs
                    .current_mut()
                    .editor
                    .reveal(selection.clone());
                h.settle();
                h.ctx.input.text.push_str(body);
                h.shortcut(Shortcut::command('v').shift());
                h.settle();
                let mut pasted = source.to_owned();
                pasted.replace_range(start..end, body);
                let after = start + body.len();
                check(&h, &pasted, after..after);
                h.key(Key::Undo);
                h.settle();
                check(&h, source, selection);
                h.key(Key::Redo);
                h.settle();
                check(&h, &pasted, after..after);
            }
        }
    }
}

#[test]
fn changing_page_layout_keeps_reverse_selection_and_undo_in_each_editable_view() {
    let prefix = "段落文字，宽度变化时会自动折行。".repeat(45);
    let raw = format!("开篇\n\n{prefix}选择的文字\n\n下一节\n");
    let start = raw.find("选择").unwrap();
    let end = start + "选择的文字".len();
    for view in [View::Source, View::Live, View::Split] {
        let mut h = editor(&raw, view);
        h.resize(1460, 580);
        h.app.app.tabs.current_mut().editor.reveal(end..start);
        h.settle();
        let version = h.app.app.tabs.current().revision;
        for (width, spacing) in [
            (BodyWidth::Narrow, LineSpacing::Compact),
            (BodyWidth::Standard, LineSpacing::Standard),
            (BodyWidth::Wide, LineSpacing::Loose),
            (BodyWidth::Window, LineSpacing::Standard),
        ] {
            h.app.app.tabs.editing.layout = PageLayout { width, spacing };
            h.settle();
            check(&h, &raw, end..start);
            assert_eq!(h.app.app.tabs.current().revision, version);
            let caret = h.output().ime_area.expect("正文选区仍有输入焦点");
            assert!(
                caret.y > 42. && caret.bottom() <= 558.,
                "{view:?} {width:?} {caret:?}"
            );
        }
        h.type_text("新");
        h.settle();
        let mut expected = raw.clone();
        expected.replace_range(start..end, "新");
        check(&h, &expected, start + 3..start + 3);
        h.key(Key::Undo);
        h.settle();
        check(&h, &raw, end..start);
    }
}

#[test]
fn line_edits_and_replay_keep_split_lists_and_images_in_their_source_rows() {
    let mut source = concat!(
        "# 初春\n\n山谷里的清晨。\n\n",
        "- [x] 第一项\n顶格续行 **文字**\n\n",
        "中间的**粗体**段落。\n\n",
        "说明\n![月亮](moon.png)\n[图后链接](other.md)\n\n",
        "| 甲 | 乙 |\n| --- | --- |\n| 一 | 二 |\n\n末段。\n",
    )
    .to_owned();
    let mut h = editor(&source, View::Live);
    for (find, insert) in [
        ("初春", "雨季"),
        ("山谷", "🌙"),
        ("中间", "中间，"),
        ("清晨", ""),
        ("末段", "末尾的段落"),
    ] {
        let start = source.find(find).unwrap();
        let selection = start + find.len()..start;
        h.app
            .app
            .tabs
            .current_mut()
            .editor
            .reveal(selection.clone());
        h.settle();
        check(&h, &source, selection.clone());
        let before = source.clone();
        if insert.is_empty() {
            h.key(Key::Backspace);
        } else {
            h.type_text(insert);
        }
        h.settle();
        source.replace_range(start..selection.start, insert);
        let at = start + insert.len();
        check(&h, &source, at..at);
        h.key(Key::Undo);
        h.settle();
        check(&h, &before, selection);
        h.key(Key::Redo);
        h.settle();
        check(&h, &source, at..at);
    }
}
