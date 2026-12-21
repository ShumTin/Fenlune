use std::ops::Range;
use std::time::Duration;

use cpui::{App, Key, Shortcut, Ui};
use cpui_test::{Harness, Setup};
use unicode_segmentation::UnicodeSegmentation;

use crate::app::Fenlune;
use crate::style::{self, BodyWidth, LineSpacing, PageLayout};
use crate::tabs::Tab;
use crate::tests::SettledInput;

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
fn large_paragraphs_preserve_soft_wraps_and_real_line_breaks() {
    let unit = "清晨湖边有一棵柳树，晚风吹过水面。👩‍🚀e\u{301}";
    for (view, separator) in [(View::Source, ""), (View::Live, "\n")] {
        let line = format!("{unit}{separator}");
        let text = format!("{}结尾", line.repeat(5600));
        let mut h = editor(&text, view);
        let at = line.len() * 3100;
        h.app.app.tabs.current_mut().editor.jump(at);
        h.settle();
        check(&h, &text, at..at);
        h.shortcut_and_settle(Shortcut::new(Key::Left).shift());
        let expected = if separator.is_empty() {
            "e\u{301}"
        } else {
            "\n"
        };
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(expected));
        h.type_and_settle("天");
        let mut next = text.clone();
        next.replace_range(at - expected.len()..at, "天");
        let caret = at - expected.len() + "天".len();
        check(&h, &next, caret..caret);
        h.key_and_settle(Key::Undo);
        check(&h, &text, at..at - expected.len());
        h.shortcut_and_settle(Shortcut::command(Key::End));
        h.type_and_settle("🌙");
        let end = text.len() + "🌙".len();
        check(&h, &format!("{text}🌙"), end..end);
    }
}

#[test]
fn large_source_distinguishes_scrolling_from_moving_the_insertion_point() {
    let text = (0..6500)
        .map(|i| format!("{i:04} 柳树下的石凳上放着一本书，湖面上有一只小船。\n"))
        .collect::<String>();
    let mut h = editor(&text, View::Source);
    let viewport = |h: &Harness<Writing>| {
        let editor = &h.app.app.tabs.current().editor;
        editor.viewport(editor.input.unwrap()).rect()
    };
    let area = viewport(&h);
    let point = (area.x + 2., area.y + area.h * 0.5);
    h.scroll_at(point, 0., 36_000.);
    h.settle();
    check(&h, &text, 0..0);
    assert!(h.output().ime_area.is_none(), "滚动不应带走插入点");
    h.compose("shou");
    h.settle();
    assert!(h.output().ime_area.is_some(), "开始输入时应回到原插入点");
    h.type_and_settle("首");
    let changed = format!("首{text}");
    check(&h, &changed, 3..3);

    h.scroll_at(point, 0., 36_000.);
    h.settle();
    h.click_at_and_settle(point);
    let at = h.app.selection.end;
    assert!(at > 15_000 && at < text.len() / 2, "点击位置 {at}");
    let caret = h.output().ime_area.expect("新插入点应位于点击行");
    assert!((caret.y - point.1).abs() < 32., "{caret:?} {point:?}");
    h.resize(560, 420);
    h.settle();
    let caret = h.output().ime_area.expect("缩放后仍可看见光标");
    assert!(viewport(&h).intersect(caret).h > 0., "{caret:?}");
    h.type_and_settle("中");
    let mut expected = changed.clone();
    expected.insert(at, '中');
    check(&h, &expected, at + 3..at + 3);
    h.key_and_settle(Key::Undo);
    check(&h, &changed, at..at);
}

#[test]
fn large_source_keeps_the_visible_edit_after_enter_and_wrapping_changes() {
    let line = "微风掠过湖面，岸边几片落叶飘起，船桨轻轻推开清晨的雾。".repeat(4);
    let text = format!("{}最后一行", format!("{line}\n").repeat(1250));
    let mut h = editor(&text, View::Source);
    h.shortcut_and_settle(Shortcut::command(Key::End));
    let visible = |h: &Harness<Writing>| {
        let e = &h.app.app.tabs.current().editor;
        let area = e.viewport(e.input.unwrap()).rect();
        let field = e.input.unwrap();
        let window = e.window.as_ref().unwrap();
        let caret = h.output().ime_area.unwrap_or_else(|| {
            panic!(
                "编辑位置 {:?} 应可见，片段 {:?}，焦点 {}，范围 {:?}，视口 {area:?}，组词 {}",
                h.app.selection,
                window.range,
                field.focused(),
                field.rect(),
                h.ctx.input.preedit
            )
        });
        assert!(area.intersect(caret).h > 0., "{caret:?} {area:?}");
    };
    visible(&h);
    h.key_and_settle(Key::Enter);
    visible(&h);
    h.resize(530, 387);
    h.settle();
    visible(&h);
    h.type_and_settle("🌙");
    let tail = format!("{text}\n🌙");
    check(&h, &tail, tail.len()..tail.len());
    h.key_and_settle(Key::PageUp);
    visible(&h);
    assert!(h.app.selection.end < text.len());
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.shortcut_and_settle(Shortcut::command(Key::End).shift());
    let input = h.app.app.tabs.current().editor.window.as_ref().unwrap();
    assert!(input.range.len() < text.len() / 2, "全选时不应排版整篇文稿");
    assert!(h.key(Key::Copy).clipboard.as_deref() == Some(&tail));
    h.key_and_settle(Key::Left);
    check(&h, &tail, 0..0);
    h.shortcut_and_settle(Shortcut::command('a'));
    h.compose("zhong");
    h.settle();
    assert!(h.app.app.tabs.current().document.source == tail);
    visible(&h);
    h.type_and_settle("重写");
    check(&h, "重写", 6..6);
    h.key_and_settle(Key::Undo);
    check(&h, &tail, 0..tail.len());
}

#[test]
fn editing_across_source_windows_preserves_direction_and_untouched_text() {
    let middle = "风吹过院子，石阶上满是落叶。\n".repeat(7600);
    let text = format!("起点🌙{middle}终点");
    let a = "起点🌙".len();
    let b = a + middle.len();
    let mut h = editor(&text, View::Source);
    for selected in [a..b, b..a] {
        h.app.app.tabs.current_mut().editor.reveal(selected.clone());
        h.settle();
        check(&h, &text, selected.clone());
        assert!(h.key(Key::Copy).clipboard.as_deref() == Some(&middle));
        h.type_and_settle("和");
        check(&h, "起点🌙和终点", a + 3..a + 3);
        h.key_and_settle(Key::Undo);
        check(&h, &text, selected.clone());
        let clipboard = h.key(Key::Cut).clipboard.unwrap();
        h.settle();
        assert!(clipboard == middle);
        check(&h, "起点🌙终点", a..a);
        h.key_and_settle(Key::Undo);
        check(&h, &text, selected);
    }
    let editor = &h.app.app.tabs.current().editor;
    let area = editor.viewport(editor.input.unwrap()).rect();
    h.move_to((area.x + 2., area.y + area.h * 0.5));
    h.ctx.input.dropped_text = Some("🌱".into());
    h.frame();
    h.settle();
    let inserted = h.app.selection.end;
    let mut expected = text.clone();
    expected.insert(inserted - '🌱'.len_utf8(), '🌱');
    check(&h, &expected, inserted..inserted);
}

#[test]
fn large_source_dragging_beyond_the_viewport_extends_the_same_selection() {
    let text = format!("开始\n{}", "湖边的柳树\n".repeat(18000));
    let mut h = editor(&text, View::Source);
    let editor = &h.app.app.tabs.current().editor;
    let area = editor.viewport(editor.input.unwrap()).rect();
    h.press_at((area.x + 1., area.y + 6.));
    let edge = (area.x + 24., area.bottom() + 30.);
    h.move_to(edge);
    let initial = h.app.selection.end;
    for _ in 0..140 {
        h.frame();
    }
    h.release_at(edge);
    h.settle();
    let selected = h.key(Key::Copy).clipboard.unwrap();
    assert!(text.starts_with(&selected));
    assert!(
        selected.len() > initial + 128 * "湖边的柳树\n".len(),
        "拖选 {initial} → {}",
        selected.len()
    );
}

#[test]
fn crossing_the_large_document_boundary_preserves_typing_and_history() {
    for (view, separator) in [(View::Source, "\n\n"), (View::Live, "\n")] {
        let row = format!("在水面上投下一片月光，水波轻轻摇动。{separator}");
        let size = super::window::THRESHOLD - 1;
        let body = row.repeat((size - 1) / row.len());
        let text = format!("{body}{}", "a".repeat(size - body.len()));
        let mut h = editor(&text, view);
        h.shortcut_and_settle(Shortcut::command(Key::End));
        h.type_and_settle("月");
        h.type_and_settle("光");
        let changed = format!("{text}月光");
        check(&h, &changed, changed.len()..changed.len());
        h.key_and_settle(Key::Backspace);
        h.key_and_settle(Key::Backspace);
        check(&h, &text, text.len()..text.len());
        h.type_and_settle("🌙");
        h.key_and_settle(Key::Undo);
        check(&h, &text, text.len()..text.len());
    }
}

#[test]
fn large_source_keeps_global_positions_when_editing_distant_pages() {
    let lines = "窗外有清风，路边是树林🌙。\n".repeat(4600);
    let text = format!("{lines}中间\n分界\n{lines}末尾");
    let mut h = editor(&text, View::Source);
    check(&h, &text, 0..0);
    h.shortcut_and_settle(Shortcut::command(Key::End));
    check(&h, &text, text.len()..text.len());
    assert!(h.output().ime_area.is_some());
    h.type_and_settle("🌙");
    let tail = format!("{text}🌙");
    check(&h, &tail, tail.len()..tail.len());
    h.key_and_settle(Key::Undo);
    check(&h, &text, text.len()..text.len());
    let at = lines.len() + "中间\n".len();
    h.app.app.tabs.current_mut().editor.jump(at);
    h.settle();
    assert!(h.output().ime_area.is_some());
    h.key_and_settle(Key::Backspace);
    check(&h, &text.replace("中间\n分界", "中间分界"), at - 1..at - 1);
    h.key_and_settle(Key::Undo);
    check(&h, &text, at..at);
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.type_and_settle("首");
    check(&h, &format!("首{text}"), 3..3);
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
            h.type_and_settle("月🌙");
            let expected = format!("{before}月🌙{after}");
            let after = end + "月🌙".len();
            check(&h, &expected, after..after);
            h.key_and_settle(Key::Undo);
            check(&h, raw, end..end);
            h.key_and_settle(Key::Redo);
            check(&h, &expected, after..after);
        }
    }
}

#[test]
fn undoing_single_line_edits_keeps_exact_indexes_and_reverse_selection() {
    let raw = "标题\n\n前文 甲乙🌙，正文 **格式** [站点](test.md)\n\n尾段\n";
    let start = raw.find("甲乙").unwrap();
    let end = raw.find('，').unwrap();
    for view in View::EDITABLE {
        let mut h = editor(raw, view);
        h.app.app.tabs.current_mut().editor.reveal(end..start);
        h.settle();
        check(&h, raw, end..start);
        h.compose("yueguang");
        assert_eq!(h.app.app.source(), raw);
        h.type_and_settle("月光");
        let mut expected = raw.to_owned();
        expected.replace_range(start..end, "月光");
        let after = start + "月光".len();
        check(&h, &expected, after..after);
        h.key_and_settle(Key::Undo);
        check(&h, raw, end..start);
        h.key_and_settle(Key::Redo);
        check(&h, &expected, after..after);
        for offset in [start + 3, start] {
            h.key_and_settle(Key::Backspace);
            expected.remove(offset);
            check(&h, &expected, offset..offset);
        }
        h.key_and_settle(Key::Enter);
        expected.insert(start, '\n');
        check(&h, &expected, start + 1..start + 1);
        h.key_and_settle(Key::Undo);
        expected.remove(start);
        check(&h, &expected, start..start);
        h.type_text("，");
        h.type_and_settle("晴");
        expected.insert_str(start, "，晴");
        check(&h, &expected, after..after);
        h.key_and_settle(Key::Undo);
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
        h.type_and_settle(inserted);
        content.replace_range(start..end, inserted);
        let caret = start + inserted.len();
        check(&h, &content, caret..caret);
        if previous != content {
            h.key_and_settle(Key::Undo);
            check(&h, &previous, select);
            h.key_and_settle(Key::Redo);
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
            h.type_and_settle("，");
            let mut edited = source.to_owned();
            edited.insert(at, '，');
            let caret = at + '，'.len_utf8();
            check(&h, &edited, caret..caret);
            let rect = h.output().ime_area.expect("插入后的光标应可见");
            assert!(rect.y > 0. && rect.bottom() <= 640., "{at} {rect:?}");
            h.key_and_settle(Key::Undo);
            check(&h, source, at..at);
            h.key_and_settle(Key::Redo);
            check(&h, &edited, caret..caret);
            h.key_and_settle(Key::Undo);
        }
    }
}

#[test]
fn pasting_across_formatting_and_references_keeps_the_original_undo_selection() {
    let source = "# 开篇\n\n前文 **替换** 与 [链接][资料] 尾段。\n\n[资料]: 文档.md\n\n~~~\n示例";
    let start = source.find("**").unwrap();
    let end = source.find(" 尾段").unwrap();
    for view in View::EDITABLE {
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
                h.shortcut_and_settle(Shortcut::command('v').shift());
                let mut pasted = source.to_owned();
                pasted.replace_range(start..end, body);
                let after = start + body.len();
                check(&h, &pasted, after..after);
                h.key_and_settle(Key::Undo);
                check(&h, source, selection);
                h.key_and_settle(Key::Redo);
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
    for view in View::EDITABLE {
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
        h.type_and_settle("新");
        let mut expected = raw.clone();
        expected.replace_range(start..end, "新");
        check(&h, &expected, start + 3..start + 3);
        h.key_and_settle(Key::Undo);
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
        h.key_and_settle(Key::Undo);
        check(&h, &before, selection);
        h.key_and_settle(Key::Redo);
        check(&h, &source, at..at);
    }
}
