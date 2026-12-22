use std::fs;

use cpui::{CursorIcon, Key, Rect, Shortcut, TextScale};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::reader::Reader;
use crate::tests::{SettledInput, select_view};
use crate::workflow::Flow;

use super::View;
use super::format::Mark;

#[test]
fn toolbar_highlight_and_link_preserve_the_selection_in_all_editors() {
    for view in View::EDITABLE {
        let mut h = Harness::new(Fenlune::with_draft_in(view));
        h.resize(960, 680);
        h.type_text("前文月光");
        let italic = h.get(Role::Button, "斜体").rect();
        let highlight = h.get(Role::Button, "高亮").rect();
        let bullet = h.get(Role::Button, "无序列表").rect();
        let ordered = h.get(Role::Button, "有序列表").rect();
        let quote = h.get(Role::Button, "引用").rect();
        assert!(italic.right() <= highlight.x && highlight.right() <= bullet.x);
        assert!(bullet.right() <= ordered.x && ordered.right() <= quote.x);
        h.shortcut(Shortcut::new(Key::Left).shift());
        h.shortcut(Shortcut::new(Key::Left).shift());
        h.click(Role::Button, "高亮");
        assert_eq!(h.app.source(), "前文==月光==");
        h.click(Role::Button, "高亮");
        assert_eq!(h.app.source(), "前文月光");
        h.click_and_settle(Role::Button, "插入链接");
        assert_eq!(
            h.get(Role::TextInput, "链接文字").node.value(),
            Some("月光")
        );
        h.type_text("https://example.org");
        h.key_and_settle(Key::Enter);
        assert_eq!(h.app.source(), "前文[月光](https://example.org)");
        h.key(Key::Undo);
        assert_eq!(h.app.source(), "前文月光");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
    }
}

#[test]
fn ordered_list_works_in_wide_and_compact_toolbars_and_undo_restores_markdown() {
    for width in [960, 440] {
        let mut h = Harness::new(Fenlune::with_draft_in(View::Source));
        h.resize(width, 480);
        let original = "**甲**\n- 乙\n> 丙";
        h.type_text(original);
        h.key(Key::SelectAll);
        if width == 440 {
            h.click(Role::Button, "更多格式");
            h.click(Role::MenuItem, "有序列表");
        } else {
            h.click(Role::Button, "有序列表");
        }
        assert_eq!(h.app.source(), "1. **甲**\n2. 乙\n3. 丙");
        h.key(Key::Undo);
        assert_eq!(h.app.source(), original);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(original));
    }
}

#[test]
fn compact_list_and_quote_actions_fit_the_shortest_window() {
    for scale in [1., 1.5, 2., 2.25] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 300);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.type_and_settle("笔记");
        h.click_and_settle(Role::Button, "更多格式");
        let bullet = h.get(Role::MenuItem, "无序列表").rect();
        let ordered = h.get(Role::MenuItem, "有序列表").rect();
        let quote = h.get(Role::MenuItem, "引用").rect();
        assert!(bullet.y >= 0. && bullet.bottom() <= ordered.y);
        assert!(
            ordered.bottom() <= quote.y && quote.bottom() <= 300. && quote.right() <= 440.,
            "缩放 {scale}，有序列表 {ordered:?}，引用 {quote:?}"
        );
        h.click_and_settle(Role::MenuItem, "引用");
        assert_eq!(h.app.source(), "> 笔记");
    }
}

#[test]
fn compact_heading_submenu_leaves_room_for_parent_shortcuts() {
    let mut overlaps = Vec::new();
    for scale in [1., 1.25, 1.5, 2., 2.25] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 300);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.type_and_settle("笔记");
        h.click_and_settle(Role::Button, "更多格式");
        h.click_and_settle(Role::MenuItem, "标题");
        let parent = h.get(Role::MenuItem, "加粗").rect();
        let child = h.get(Role::MenuItem, "一级标题").rect();
        let last = h.get(Role::MenuItem, "六级标题").rect();
        assert!(child.x >= 0. && child.y >= 0. && last.right() <= 440. && last.bottom() <= 300.);
        if parent.w + child.w + 32. <= 440. && parent.intersect(child).w > 0. {
            overlaps.push((scale, parent, child));
        }
        h.click_and_settle(Role::MenuItem, "六级标题");
        assert_eq!(h.app.source(), "###### 笔记");
    }
    assert!(overlaps.is_empty(), "子菜单遮挡上级快捷键 {overlaps:?}");
}

#[test]
fn toolbar_image_picker_inserts_a_relative_reference_once_and_cancel_keeps_selection() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("笔记.md");
    let folder = dir.path().join("插图");
    fs::create_dir(&folder).unwrap();
    let image = folder.join("月#1 (示意).PNG");
    fs::write(&image, b"image").unwrap();
    fs::write(&file, "月[相]").unwrap();
    for view in View::EDITABLE {
        let mut app = Fenlune::start(Some(file.clone()));
        app.tabs.current_mut().editor.view = view;
        let mut h = Harness::new(app);
        h.resize(960, 680);
        h.settle();
        h.key(Key::SelectAll);
        h.click(Role::Button, "插入图片");
        let picker = &h.output().file_dialog.as_ref().unwrap().1;
        assert_eq!(picker.title.as_deref(), Some("插入图片"));
        assert_eq!(picker.directory.as_deref(), Some(dir.path()));
        h.pick_and_settle(vec![]);
        assert!(!h.app.tabs.current().document.dirty());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月[相]"));
        h.click(Role::Button, "插入图片");
        h.pick_and_settle(vec![image.clone()]);
        let expected = r"![月\[相\]](<插图/月%231 (示意).PNG>)";
        assert_eq!(h.app.source(), expected, "{view:?}");
        h.key(Key::Undo);
        assert_eq!(h.app.source(), "月[相]");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月[相]"));
        h.key(Key::Redo);
        assert_eq!(h.app.source(), expected);
        h.type_text("尾");
        assert_eq!(h.app.source(), format!("{expected}尾"));
    }
    assert_eq!(fs::read(&image).unwrap(), b"image");
    assert_eq!(fs::read_to_string(&file).unwrap(), "月[相]");
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
}

#[test]
fn picking_an_image_rejects_missing_files_unknown_types_and_stale_targets() {
    let dir = tempdir().unwrap();
    let image = dir.path().join("相片.jpeg");
    let note = dir.path().join("别的文稿.md");
    fs::write(&image, b"image").unwrap();
    fs::write(&note, "另存").unwrap();
    let pending = || {
        let mut h = Harness::new(Fenlune::with_draft());
        h.type_text("保留正文");
        h.key(Key::SelectAll);
        h.click(Role::Button, "插入图片");
        h
    };
    for path in [dir.path().join("不存在.png"), note.clone()] {
        let mut h = pending();
        h.pick_and_settle(vec![path]);
        assert!(matches!(h.app.flow, Flow::Notice(_)));
        assert_eq!(h.app.source(), "保留正文");
    }
    let mut h = pending();
    let original = h.app.tabs.current().id;
    h.app.tabs.new_draft();
    h.pick_and_settle(vec![image.clone()]);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.source(), "");
    assert_eq!(
        h.app.tabs.get(original).unwrap().document.source,
        "保留正文"
    );
    let mut h = pending();
    // 模拟迟到的选择结果。先按实际编辑流程替换正文，使选区和语法树同步更新。
    let id = h.output().file_dialog.as_ref().unwrap().0;
    let picker = std::mem::take(&mut h.app.flow);
    h.app.tabs.current_mut().editor.activate();
    h.settle();
    h.key(Key::SelectAll);
    h.type_text("短");
    assert_eq!(h.app.source(), "短");
    h.app.flow = picker;
    h.ctx.input.file_dialog = Some((id, vec![image]));
    h.frame();
    h.settle();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.source(), "短");
    assert_eq!(fs::read_to_string(note).unwrap(), "另存");
}

#[test]
fn toolbar_image_in_draft_uses_file_stem_and_narrow_toolbar_keeps_insertions_visible() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("风景.jpg");
    fs::write(&path, b"image").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    h.ctx.set_text_scale(TextScale::Fixed(1.5));
    h.settle();
    h.type_text("甲乙");
    h.key(Key::Left);
    let mut right = h.get(Role::Button, "更多格式").rect().right();
    for name in [
        "高亮",
        "插入链接",
        "插入图片",
        "插入表格",
        "阅读视图",
        "更多操作",
    ] {
        let button = h.get(Role::Button, name).rect();
        assert!(button.x > right && button.right() <= 440. && button.bottom() <= 300.);
        right = button.right();
    }
    h.click(Role::Button, "插入图片");
    h.pick_and_settle(vec![path.clone()]);
    let target = super::link::address(&path.to_string_lossy().replace('\\', "/"));
    assert_eq!(h.app.source(), format!("甲![风景]({target})乙"));
    h.resize(960, 680);
    h.click_and_settle(Role::Button, "阅读视图");
    for name in [
        "高亮",
        "有序列表",
        "引用",
        "插入链接",
        "插入图片",
        "插入表格",
    ] {
        assert!(h.get(Role::Button, name).node.is_disabled());
    }
}

#[test]
fn toolbar_table_preserves_selected_text_and_places_the_caret_in_the_first_cell() {
    for view in View::EDITABLE {
        let mut h = Harness::new(Fenlune::with_draft_in(view));
        h.type_text("保留正文");
        h.key(Key::SelectAll);
        h.click_and_settle(Role::Button, "插入表格");
        let tab = h.app.tabs.current();
        assert_eq!(tab.editor.view, view);
        let inserted = tab.document.source.as_str().to_owned();
        assert!(inserted.starts_with("保留正文\n\n|"), "{view:?}");
        let reader = Reader::parse(&inserted);
        let rows: Vec<_> = reader.blocks.iter().filter_map(|b| b.table_row()).collect();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.cells.len() == 3));
        let mut expected = inserted.clone();
        expected.insert_str(rows[0].cells[0].content.start, "名称");
        h.type_text("名称");
        assert_eq!(h.app.source(), expected, "{view:?}");
        h.key(Key::Undo);
        assert_eq!(h.app.source(), inserted);
        h.key(Key::Undo);
        assert_eq!(h.app.source(), "保留正文");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("保留正文"));
        h.key(Key::Redo);
        assert_eq!(h.app.source(), inserted);
    }
}

#[test]
fn source_toolbar_and_keyboard_share_history_and_backward_selection() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    h.resize(960, 680);
    h.type_text("潮汐 🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.click(Role::Button, "加粗");
    assert_eq!(h.app.source(), "潮汐 **🌙**");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "潮汐 🌙");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.click(Role::Button, "重做");
    assert_eq!(h.app.source(), "潮汐 **🌙**");
    h.click(Role::Button, "斜体");
    assert_eq!(h.app.source(), "潮汐 ***🌙***");
    h.click(Role::Button, "撤销");
    assert_eq!(h.app.source(), "潮汐 **🌙**");
    h.type_text("星");
    assert_eq!(h.app.source(), "潮汐 **星**");
    h.key(Key::Redo);
    assert_eq!(h.app.source(), "潮汐 **星**");
}

#[test]
fn heading_menu_changes_the_active_live_paragraph_without_losing_focus() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    h.type_text("开头\n\n# 标题");
    h.click(Role::Button, "标题");
    h.click(Role::MenuItem, "二级标题");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.app.source(), "开头\n\n## 标题");
    h.type_text("🌙");
    assert_eq!(h.app.source(), "开头\n\n## 标题🌙");
    h.click(Role::Button, "撤销");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "开头\n\n# 标题");
    h.key(Key::Redo);
    assert_eq!(h.app.source(), "开头\n\n## 标题");
}

#[test]
fn narrow_menu_keeps_inline_insertion_and_view_controls_available() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    h.resize(440, 300);
    h.type_text("脚本 ");
    h.click(Role::Button, "更多格式");
    h.click(Role::MenuItem, "行内代码");
    h.type_text("cmd");
    assert_eq!(h.app.source(), "脚本 `cmd`");
    h.click(Role::Button, "阅读视图");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "脚本 `cmd`");
    select_view(&mut h, "源码视图");
    h.click(Role::Button, "撤销");
    assert_eq!(h.app.source(), "脚本 ``");
}

#[test]
fn multiline_actions_exclude_a_line_ending_exactly_at_its_start() {
    let original = "🌙第一行\n第二行\n其余";
    let start = "🌙".len();
    let end = original.find("其余").unwrap();
    let mut source = original.to_owned();
    let action = Mark::Quote;
    let edit = action
        .apply(&source, start..end, &Reader::parse(&source))
        .unwrap();
    source.replace_range(edit.target, &edit.text);
    assert_eq!(source, "> 🌙第一行\n> 第二行\n其余");
    assert_eq!(&source[edit.selection.clone()], "第一行\n> 第二行\n");
    let remove = action
        .apply(&source, edit.selection, &Reader::parse(&source))
        .unwrap();
    source.replace_range(remove.target, &remove.text);
    assert_eq!(source, original);
    assert_eq!(remove.selection, start..end);
}

#[test]
fn formatted_live_input_preserves_selection_history_and_saved_bytes() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("格式长文.md");
    let top = "# 章节\n\n散文 **月光** 和 [资料](note.md)。\n\n".repeat(120);
    let tail = "\n\n## 后记\n\n- [ ] 清单\n\n|示例|\n|---|\n|文字|\n";
    let initial = format!("{top}秋夜里**微风**拂过。{tail}");
    let encoded = |text: &str| format!("\u{feff}{}", text.replace('\n', "\r\n"));
    fs::write(&path, encoded(&initial)).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.resize(960, 600);
    h.settle();
    let at = top.len() + "秋夜里".len();
    h.app.tabs.current_mut().editor.jump(at);
    h.settle();
    let check = |h: &Harness<Fenlune>, text: &str| {
        let tab = h.app.tabs.current();
        assert_eq!(tab.editor.view, View::Live);
        assert_eq!(tab.document.source, text);
        assert_eq!(tab.editor.reader.as_ref(), Some(&Reader::parse(text)));
        let caret = h.output().ime_area.unwrap();
        assert!(caret.y > 0. && caret.bottom() < 600., "{caret:?}");
    };
    h.type_and_settle("，");
    let mut next = initial.clone();
    next.insert(at, '，');
    check(&h, &next);
    h.compose("yueguang");
    assert_eq!(h.app.source(), next);
    h.type_and_settle("月光");
    next.insert_str(at + "，".len(), "月光");
    check(&h, &next);
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.shortcut(Shortcut::new(Key::Left).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
    h.type_and_settle("星光");
    let changed = next.replace("，月光**", "，星光**");
    check(&h, &changed);
    h.key_and_settle(Key::Undo);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
    check(&h, &next);
    h.key_and_settle(Key::Redo);
    check(&h, &changed);
    h.shortcut_and_settle(Shortcut::command('s'));
    assert_eq!(fs::read_to_string(&path).unwrap(), encoded(&changed));
    assert!(!h.app.tabs.current().document.dirty());
    h.key(Key::Backspace);
    h.key_and_settle(Key::Backspace);
    check(&h, &changed.replace("，星光**", "，**"));
    h.key_and_settle(Key::Enter);
    check(&h, &changed.replace("，星光**", "，\n**"));
    assert_eq!(fs::read_to_string(path).unwrap(), encoded(&changed));
}

#[test]
fn saving_mid_sentence_keeps_the_saved_revision_reachable_by_undo() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("短句.md");
    fs::write(&path, "").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.type_text("潮汐");
    h.shortcut(Shortcut::command('s'));
    h.type_text("手记");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "潮汐");
    assert_eq!(fs::read_to_string(path).unwrap(), "潮汐");
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn switching_three_sources_keeps_only_the_previous_layout_and_each_selection() {
    let mut h = Harness::new(Fenlune::with_draft_in(View::Source));
    h.resize(960, 680);
    h.type_text("甲稿🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    let first = h.app.tabs.current().id;
    for text in ["乙稿", "丙稿"] {
        h.shortcut(Shortcut::command('n'));
        select_view(&mut h, "源码视图");
        h.type_and_settle(text);
        assert_eq!(h.all(Role::MultilineTextInput).len(), 1);
        assert_eq!(
            h.app
                .tabs
                .pages
                .iter()
                .filter(|tab| tab.editor.input_text.is_some())
                .count(),
            2
        );
    }
    let tabs = &h.app.tabs.pages;
    assert!(tabs[0].editor.input_text.is_none());
    assert_eq!(tabs[1].editor.input_text.as_deref(), Some("乙稿"));
    let third = tabs[2].id;
    h.app.tabs.activate(first);
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.compose("yue");
    h.type_text("月");
    assert_eq!(h.app.source(), "甲稿月");
    assert_eq!(h.app.tabs.get(third).unwrap().document.source, "丙稿");
    h.app.tabs.activate(third);
    h.settle();
    h.type_text("。");
    assert_eq!(h.app.source(), "丙稿。");
    h.app.tabs.activate(first);
    h.settle();
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "甲稿🌙");
    assert_eq!(h.app.tabs.get(third).unwrap().document.source, "丙稿。");
}

#[test]
fn returning_to_a_long_source_after_resizing_keeps_the_selection_in_view() {
    let path = tempdir().unwrap();
    let file = path.path().join("山路.md");
    let lines = format!("{}\n", "林间有一条蜿蜒的小径，前方是湖面。".repeat(7)).repeat(90);
    let text = format!("{lines}山顶🌙");
    fs::write(&file, &text).unwrap();
    for view in [View::Source, View::Split] {
        let mut app = Fenlune::start(Some(file.clone()));
        let first = app.tabs.current().id;
        app.tabs.current_mut().editor.view = view;
        let mut h = Harness::new(app);
        h.resize(1080, 680);
        h.settle();
        h.shortcut(Shortcut::command(Key::End));
        h.shortcut_and_settle(Shortcut::new(Key::Left).shift());
        let width = h.app.tabs.current().editor.input.unwrap().rect().w;
        h.shortcut(Shortcut::command('n'));
        h.type_text("校对");
        let other = h.app.tabs.current().id;
        h.resize(820, 570);
        h.settle();
        assert_eq!(h.app.tabs.get(first).unwrap().editor.inactive_width, width);
        assert_eq!(h.all(Role::MultilineTextInput).len(), 1);
        h.app.tabs.activate(first);
        h.settle();
        let field = h.app.tabs.current().editor.input.unwrap().rect();
        assert!(field.w < width, "{view:?}: {width} -> {field:?}");
        let caret = h.output().ime_area.unwrap();
        assert!(
            caret.y >= field.y && caret.y < field.bottom(),
            "{view:?}: {field:?}, {caret:?}"
        );
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
        h.type_text("晚霞");
        assert_eq!(h.app.source(), format!("{lines}山顶晚霞"));
        h.key(Key::Undo);
        assert!(h.app.source() == text);
        assert!(!h.app.tabs.current().document.dirty());
        assert_eq!(h.app.tabs.get(other).unwrap().document.source, "校对");
    }
}

#[test]
fn returning_to_a_source_keeps_the_viewport_scrolled_away_from_the_caret() {
    let app = Fenlune::with_draft_in(View::Source);
    let first = app.tabs.current().id;
    let mut h = Harness::new(app);
    h.resize(960, 680);
    h.type_text(&"抬头望见星星。\n".repeat(200));
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    assert!(h.output().ime_area.is_some());
    let area = h.app.tabs.current().editor.input.unwrap().rect();
    h.scroll_at((area.x + area.w / 2., area.y + area.h / 2.), 0., 1200.);
    h.settle();
    assert!(h.output().ime_area.is_none());
    h.shortcut(Shortcut::command('n'));
    h.type_text("随手记");
    let second = h.app.tabs.current().id;
    h.settle();
    let saved = h.app.tabs.get(first).unwrap().editor.scroll.unwrap();
    assert!(saved > area.h);
    h.app.tabs.activate(first);
    h.settle();
    assert!(h.output().ime_area.is_none());
    h.app.tabs.activate(second);
    h.settle();
    let offset = h.app.tabs.get(first).unwrap().editor.scroll.unwrap();
    assert!((offset - saved).abs() < 1., "{saved} -> {offset}");
}

#[test]
fn leaving_a_shortened_document_keeps_the_layout_without_the_spare_capacity() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("保留正文");
    let first = h.app.tabs.current().id;
    // 模拟清除大段内容后仍持有的大容量工作副本，无须在单测中排版数兆字节。
    let buffer = h.app.tabs.current_mut().editor.input_text.as_mut().unwrap();
    buffer.reserve_exact(super::PREVIOUS_BUFFER_LIMIT);
    h.shortcut_and_settle(Shortcut::command('n'));
    let previous = h
        .app
        .tabs
        .get(first)
        .unwrap()
        .editor
        .input_text
        .as_ref()
        .unwrap();
    assert_eq!(previous, "保留正文");
    assert!(previous.capacity() <= super::PREVIOUS_BUFFER_LIMIT);
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    h.type_text("。");
    assert_eq!(h.app.source(), "保留正文。");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "保留正文");
}

#[test]
fn switching_away_from_a_large_source_releases_the_working_copy_only() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("长稿.md");
    let line = "远处山间的云雾逐渐散去，阳光照在湖边。\n";
    let text = line.repeat(super::PREVIOUS_BUFFER_LIMIT / line.len() + 1);
    fs::write(&path, &text).unwrap();
    let mut app = Fenlune::with_draft();
    app.tabs.open(&path, View::Source).unwrap();
    let first = app.tabs.current().id;
    let mut h = Harness::new(app);
    h.settle();
    let field = h.get(Role::MultilineTextInput, "Markdown 源码");
    let visible = field.node.value().unwrap();
    assert!(visible.starts_with(line) && visible.len() < text.len());
    h.shortcut_and_settle(Shortcut::command(Key::End));
    h.shortcut_and_settle(Shortcut::new(Key::Left).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("\n"));
    h.app.tabs.new_draft();
    h.frame();
    let previous = h.app.tabs.get(first).unwrap();
    assert!(previous.editor.input_text.is_none());
    assert!(!previous.document.dirty());
    assert!(previous.document.source == text);
    h.app.tabs.activate(first);
    h.settle();
    assert!(h.output().ime_area.is_some());
    h.type_and_settle("。");
    assert!(h.app.source() == format!("{}。", text.trim_end()));
    h.key_and_settle(Key::Undo);
    assert!(h.app.source() == text);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn wrapped_source_recovers_the_visible_caret_after_tab_and_view_switches() {
    let line = "山间的云雾逐渐散去，阳光照在湖边，远处传来几声鸟鸣。".repeat(6);
    let text = format!(
        "{}末段",
        format!("## 晨雾\n\n{line}\n\n- 湖面\n- 小舟\n\n").repeat(900)
    );
    let mut app = Fenlune::with_draft_in(View::Source);
    let tab = app.tabs.current_mut();
    tab.document.source = text.clone().into();
    tab.edited();
    let mut h = Harness::new(app);
    h.resize(1100, 780);
    h.settle();
    h.type_and_settle("开篇");
    h.shortcut_and_settle(Shortcut::command(Key::End));
    h.type_and_settle("江南");
    let y = h.output().ime_area.unwrap().y;
    h.shortcut_and_settle(Shortcut::command('n'));
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    let after = h.output().ime_area.expect("切回标签后应能看见文末光标");
    assert!((after.y - y).abs() < 1., "{y} -> {after:?}");
    select_view(&mut h, "源码视图");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    select_view(&mut h, "源码视图");
    assert!(h.output().ime_area.is_some(), "切回源码后应能看见文末光标");
    h.type_and_settle("🌙");
    assert!(h.app.source() == format!("开篇{text}江南🌙"));
    h.shortcut_and_settle(Shortcut::command('n'));
    h.resize(760, 480);
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    assert!(
        h.output().ime_area.is_some(),
        "切回较矮的窗口时也应能看见光标"
    );
}

#[test]
fn switching_tabs_preserves_a_large_source_scrolled_away_from_the_caret() {
    let line = "湖面升起了薄雾，渔船靠在岸边，前方的小路通往山脚。".repeat(5);
    let mut app = Fenlune::with_draft_in(View::Source);
    let tab = app.tabs.current_mut();
    tab.document.source = (0..960)
        .map(|i| format!("第 {i} 行 {line}\n"))
        .collect::<String>()
        .into();
    tab.edited();
    let mut h = Harness::new(app);
    h.resize(980, 700);
    h.settle();
    let position = |h: &Harness<Fenlune>| {
        let e = &h.app.tabs.current().editor;
        let input = e.input.unwrap();
        let area = e.viewport(input).rect();
        (
            e.window.as_ref().unwrap().range.start,
            input.rect().y - area.y,
        )
    };
    let point = (515., 415.);
    for _ in 0..4 {
        h.scroll_at(point, 0., 2800.);
        h.settle();
    }
    let at = position(&h);
    assert!(at.0 > 0 && h.output().ime_area.is_none());
    h.shortcut_and_settle(Shortcut::command('n'));
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    assert!(h.output().ime_area.is_none());
    assert_eq!(position(&h), at);
    h.click_at_and_settle(point);
    let y = h.output().ime_area.unwrap().y;
    let cursor = h.app.tabs.current().editor.caret();
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    assert_eq!(h.app.tabs.current().editor.caret(), cursor);
    assert!((h.output().ime_area.unwrap().y - y).abs() < 1.);
}

#[test]
fn opening_large_drafts_restores_a_caret_outside_the_first_screen() {
    let body = "夕阳落在小桥边，湖面泛起橙色的光。\n\n".repeat(6200);
    let text = format!("{body}末段🌙结尾");
    let at = body.len() + "末段".len();
    for view in [View::Source, View::Live, View::Split] {
        let mut app = Fenlune::with_draft_in(view);
        let tab = app.tabs.current_mut();
        tab.document.source = text.clone().into();
        tab.edited();
        tab.editor.jump(at);
        let mut h = Harness::new(app);
        h.resize(960, 640);
        h.settle();
        assert_eq!(h.app.tabs.current().editor.caret(), at, "{view:?}");
        assert!(h.output().ime_area.is_some(), "{view:?} 插入点应在视口内");
        h.type_and_settle("追记");
        assert!(
            h.app.source() == format!("{body}末段追记🌙结尾"),
            "{view:?}"
        );
    }
}

#[test]
fn large_document_keeps_the_same_selection_across_search_views_and_full_replacement() {
    let rows = "窗外的柳枝随风轻轻摇动，远处湖面泛起一片涟漪。\n\n".repeat(4600);
    let text = format!("开篇\n\n{rows}末段只有一轮明月🌙");
    let mut app = Fenlune::with_draft_in(View::Live);
    let tab = app.tabs.current_mut();
    tab.document.source = text.clone().into();
    tab.edited();
    let mut h = Harness::new(app);
    h.resize(960, 640);
    h.settle();
    h.shortcut_and_settle(Shortcut::command(Key::End));
    h.compose("yue");
    assert!(h.app.source() == text);
    h.type_and_settle("月");
    assert!(h.app.source() == format!("{text}月"));
    h.key_and_settle(Key::Undo);
    assert!(h.app.source() == text);
    select_view(&mut h, "源码视图");
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.shortcut_and_settle(Shortcut::command('f'));
    h.type_and_settle("明月");
    h.key_and_settle(Key::Escape);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("明月"));
    select_view(&mut h, "分栏模式");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("明月"));
    h.type_and_settle("满月");
    let changed = text.replace("明月", "满月");
    assert!(h.app.source() == changed);
    h.click_and_settle(Role::Button, "即时模式");
    h.shortcut_and_settle(Shortcut::command('a'));
    assert!(h.key(Key::Copy).clipboard.as_deref() == Some(&changed));
    h.type_and_settle("重写");
    assert_eq!(h.app.source(), "重写");
    h.key_and_settle(Key::Undo);
    assert!(h.app.source() == changed);
}

#[test]
fn switching_long_documents_preserves_the_source_caret_and_the_reading_viewport() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    h.resize(960, 680);
    let paragraphs = (0..240)
        .map(|i| format!("第 {i} 段 月光🌙\n\n"))
        .collect::<String>();
    h.type_text(&paragraphs);
    for _ in 0..6 {
        h.key(Key::Up);
    }
    h.key(Key::End);
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.scroll_at((480., 320.), 0., -38.);
    h.settle();
    let source_y = h.output().ime_area.unwrap().y;
    h.shortcut(Shortcut::command('n'));
    h.type_text(&paragraphs);
    h.click(Role::Button, "阅读视图");
    h.scroll_at((480., 320.), 0., -1200.);
    h.settle();
    let (row, offset) = h.app.tabs.current().editor.page_scroll.unwrap();
    assert!(row > 0 && row < 225, "{row}");
    for _ in 0..3 {
        h.shortcut_and_settle(Shortcut::command(Key::Tab));
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
        let y = h.output().ime_area.unwrap().y;
        assert!((source_y - y).abs() < 1., "{source_y} -> {y}");
        h.shortcut_and_settle(Shortcut::command(Key::Tab));
        let (new_row, new_offset) = h.app.tabs.current().editor.page_scroll.unwrap();
        assert_eq!(new_row, row);
        assert!((new_offset - offset).abs() < 1., "{offset} -> {new_offset}");
    }
    let first = h.app.tabs.pages[0].id;
    let reading = h.app.tabs.current().id;
    // 插入第三页，使源码页失去全文输入框。恢复时不能被测宽用的空值卷回文首。
    h.shortcut(Shortcut::command('n'));
    h.type_and_settle("临时页");
    assert!(h.app.tabs.get(first).unwrap().editor.input_text.is_none());
    h.app.tabs.activate(first);
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    let y = h.output().ime_area.unwrap().y;
    assert!((source_y - y).abs() < 1., "{source_y} -> {y}");
    h.app.tabs.activate(reading);
    h.settle();
    let (new_row, new_offset) = h.app.tabs.current().editor.page_scroll.unwrap();
    assert_eq!(new_row, row);
    assert!((new_offset - offset).abs() < 1., "{offset} -> {new_offset}");
}

#[test]
fn jumping_from_the_outline_reveals_and_selects_the_matching_utf8_position() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = (0..120)
        .map(|i| format!("# 第 {i} 章\n\n正文🌙\n\n"))
        .collect::<String>();
    h.type_text(&source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.key(Key::End);
    h.type_text("✨");
    assert!(h.app.source().starts_with("# 第 0 章✨\n"));
    h.click(Role::Button, "阅读视图");
    let last = h.app.source().find("# 第 119").unwrap();
    h.app.tabs.current_mut().editor.jump(last);
    h.settle();
    let title = h.get(Role::Label, "第 119 章").rect();
    assert!(title.y > 80. && title.y + title.h < 580., "{title:?}");
    select_view(&mut h, "阅读视图");
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.type_text("A");
    assert!(h.app.source().starts_with("A# 第 0 章✨\n"));
    h.key(Key::Undo);
    h.app.tabs.current_mut().editor.jump(last);
    h.settle();
    h.key(Key::End);
    h.type_text("。");
    assert!(h.app.source().ends_with("# 第 119 章。\n\n正文🌙\n\n"));
}

#[test]
fn document_ends_reveal_the_caret_and_shift_keeps_the_original_anchor() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    let text = format!("月光🌙\n\n{}末尾", "段落\n\n".repeat(120));
    h.type_text(&text);
    h.shortcut(Shortcut::command(Key::Home));
    h.key(Key::End);
    h.shortcut(Shortcut::command(Key::End).shift());
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some(&text["月光🌙".len()..])
    );
    h.shortcut(Shortcut::command(Key::Home).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光🌙"));
    h.shortcut(Shortcut::command(Key::End));
    h.scroll_at((450., 280.), 0., -6000.);
    h.settle();
    h.shortcut_and_settle(Shortcut::command(Key::End));
    let caret = h.output().ime_area.expect("文末光标可见");
    let field = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    assert!(field.contains(caret.x, caret.y), "{field:?} {caret:?}");
    h.type_text("。");
    assert_eq!(h.app.source(), format!("{text}。"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), text);
}

#[test]
fn live_document_navigation_reveals_the_last_editable_block_and_selects_across_blocks() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = format!("# 起点\n\n{}末段🌙", "正文\n\n".repeat(120));
    h.type_text(&source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.shortcut_and_settle(Shortcut::command(Key::End));
    let caret = h.output().ime_area.expect("即时视图应能看见文末光标");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(field.contains(caret.x, caret.y), "{field:?} {caret:?}");
    h.type_text("。");
    let edited = format!("{source}。");
    assert_eq!(h.app.source(), edited);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.shortcut(Shortcut::command(Key::Home).shift());
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(edited.as_str()));
}

fn active_paragraph(h: &mut Harness<Fenlune>, start: usize, text: &str) -> Rect {
    h.settle();
    let editor = &h.app.tabs.current().editor;
    assert_eq!(editor.view, View::Live);
    let field = h.get(Role::MultilineTextInput, "当前段落");
    assert_eq!(field.node.value(), Some(text));
    assert_eq!(editor.active.unwrap().start, start);
    let caret = h.output().ime_area.expect("当前段落应有输入焦点");
    assert!(field.rect().contains(caret.x, caret.y));
    field.rect()
}

#[test]
fn rendered_math_clicks_reveal_the_source_then_reflow_after_edit_and_undo() {
    for (raw, insert) in [("$x^2$", 1), ("$$\n\\frac{a}{b}\n$$", 3)] {
        let before = format!("{raw}\n\n后文");
        let mut h = crate::tests::draft(&before);
        let center = h.get(Role::Label, raw).rect();
        let x = if insert == 1 {
            center.x + 8.
        } else {
            center.x + center.w * 0.5
        };
        h.click_at_and_settle((x, center.y + center.h * 0.5));
        let field = active_paragraph(&mut h, 0, raw);
        let preview = h.get(Role::Label, raw).rect();
        assert!(preview.y >= field.bottom(), "{preview:?} {field:?}");
        h.type_and_settle("k");
        let mut expected = before.clone();
        expected.insert(insert, 'k');
        assert_eq!(h.app.source(), expected);
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), before);
        let other = h.get(Role::Label, "后文").rect();
        h.click_at_and_settle((other.x + 5., other.y + 5.));
        assert_eq!(h.get(Role::Label, raw).rect(), center);
    }
}

#[test]
fn live_mixed_math_preserves_chinese_insertions_and_ime_after_a_fraction() {
    let raw = r"甲 $\frac{x}{y}$ 乙 $z^2$ 末尾";
    let mut h = crate::tests::draft(raw);
    let before = h.output().ime_area.unwrap();
    h.key(Key::Left);
    h.key_and_settle(Key::Left);
    let caret = h.output().ime_area.unwrap();
    assert!(caret.x < before.x);
    h.click_at_and_settle((caret.x, caret.y + 5.));
    assert!(h.compose("han").ime_area.is_some());
    h.type_and_settle("汉");
    assert_eq!(h.app.source(), raw.replace("末尾", "汉末尾"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
}

#[test]
fn hovering_short_live_paragraphs_keeps_both_edges_clear() {
    let mut h = Harness::new(Fenlune::with_draft());
    for (addition, text) in [("", ""), ("请问", "请问"), ("\n第二行", "请问\n第二行")] {
        if !addition.is_empty() {
            h.type_text(addition);
        }
        let field = active_paragraph(&mut h, 0, text);
        h.hover(Role::MultilineTextInput, "当前段落");
        h.settle();
        let image = h.snapshot();
        let left = field.x as usize;
        let right = field.right() as usize;
        for y in field.y.ceil() as usize..field.bottom() as usize {
            let row = y * image.width as usize;
            let blank = image.pixels[row + right - 24];
            assert!(
                image.pixels[row + left - 22..row + left - 1]
                    .iter()
                    .all(|pixel| *pixel == blank),
                "当前段落左侧不应有标记 {text:?} {field:?}"
            );
            assert!(
                image.pixels[row + right - 14..row + right]
                    .iter()
                    .all(|pixel| *pixel == blank),
                "段落右边缘出现滚动条 {text:?} {field:?}"
            );
        }
    }
}

#[test]
fn live_text_cursor_covers_empty_drafts_paragraphs_and_page_margins() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(1920, 720);
    let empty = active_paragraph(&mut h, 0, "");
    let center = empty.x + empty.w / 2.;
    let below = (center, empty.bottom() + 3. * empty.h);
    assert_eq!(
        h.hover(Role::MultilineTextInput, "当前段落").cursor,
        CursorIcon::Text
    );
    assert_eq!(h.move_to(below).cursor, CursorIcon::Text);
    assert!(!h.app.tabs.current().document.dirty());

    h.type_text("上一段\n\n正在编辑");
    let current = active_paragraph(&mut h, "上一段\n\n".len(), "正在编辑");
    let previous = h.get(Role::Label, "上一段").rect();
    let margin = (1920. - current.right()) / 2.;
    let y = current.y + current.h / 2.;
    for point in [
        (current.x + 5., y),
        (previous.x + 5., previous.y + previous.h / 2.),
        (center, previous.y - previous.h / 2.),
        (center, previous.bottom() + 1.),
        (center, (previous.bottom() + current.y) / 2.),
        (current.x - margin, y),
        (current.right() + margin, y),
        (center, current.bottom() + 3. * current.h),
    ] {
        assert_eq!(h.move_to(point).cursor, CursorIcon::Text, "{point:?}");
    }
    assert_ne!(h.hover(Role::Button, "更多操作").cursor, CursorIcon::Text);
    assert_ne!(h.hover(Role::Tab, "大纲").cursor, CursorIcon::Text);
    assert_ne!(h.hover(Role::Label, "未保存").cursor, CursorIcon::Text);
    select_view(&mut h, "阅读视图");
    assert_ne!(h.hover(Role::Label, "上一段").cursor, CursorIcon::Text);
}

#[test]
fn source_text_cursor_includes_padding_and_stops_at_the_split_preview() {
    for view in ["源码视图", "分栏模式"] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(960, 680);
        h.type_text("正文");
        select_view(&mut h, view);
        let input = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
        let x = input.x + input.w / 2.;
        let y = input.y + input.h / 2.;
        for point in [
            (x, y),
            (x, input.y - 8.),
            (x, input.bottom() + 8.),
            (input.x - 12., y),
            (input.right() + 12., y),
        ] {
            assert_eq!(
                h.move_to(point).cursor,
                CursorIcon::Text,
                "{view} {point:?}"
            );
        }
        assert_ne!(h.hover(Role::Button, "更多操作").cursor, CursorIcon::Text);
        if view == "分栏模式" {
            assert_ne!(h.hover(Role::Label, "正文").cursor, CursorIcon::Text);
        }
    }
}

#[test]
fn live_margin_click_below_an_empty_draft_keeps_typing_on_the_first_line() {
    let mut h = Harness::new(Fenlune::with_draft());
    let field = active_paragraph(&mut h, 0, "");
    h.click_at((field.x + field.w / 2., field.bottom() + 3. * field.h));
    active_paragraph(&mut h, 0, "");
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("新稿🌙");
    assert_eq!(h.app.source(), "新稿🌙");
}

#[test]
fn live_margin_click_below_the_last_paragraph_respects_the_final_newline() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("多段.md");
    for ending in ["", "\n"] {
        let source = format!("首段\n\n中间段\n\n尾段🌙{ending}");
        fs::write(&path, &source).unwrap();
        let mut h = Harness::new(Fenlune::start(Some(path.clone())));
        active_paragraph(&mut h, 0, "首段");
        let last = h.get(Role::Label, "尾段🌙").rect();
        h.click_at((last.x + last.w / 2., last.bottom() + 3. * last.h));
        let line = source.rsplit('\n').next().unwrap();
        active_paragraph(&mut h, source.len() - line.len(), line);
        assert!(!h.app.tabs.current().document.dirty());
        h.type_text("续写");
        assert_eq!(h.app.source(), format!("{source}续写"));
    }
}

#[test]
fn live_margin_clicks_reposition_the_caret_within_the_same_paragraph() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("独段🌙");
    let field = active_paragraph(&mut h, 0, "独段🌙");
    let toolbar = h.get(Role::Button, "阅读视图").rect();
    h.click_at((field.x + field.w / 2., (toolbar.bottom() + field.y) / 2.));
    active_paragraph(&mut h, 0, "独段🌙");
    h.type_text("开头");
    let field = active_paragraph(&mut h, 0, "开头独段🌙");
    h.click_at((field.x + field.w / 2., field.bottom() + 3. * field.h));
    active_paragraph(&mut h, 0, "开头独段🌙");
    h.type_text("结尾");
    assert_eq!(h.app.source(), "开头独段🌙结尾");
}

#[test]
fn live_side_margins_and_space_after_text_return_focus_to_the_clicked_paragraph() {
    for width in [440, 1920] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(width, 720);
        h.type_text("上段🌙\n\n下段");
        let field = active_paragraph(&mut h, "上段🌙\n\n".len(), "下段");
        h.click_at((field.x - 12., field.y + 5.));
        h.type_text("左");
        h.click_at((field.right() + 10., field.y + 5.));
        h.type_text("右");
        assert_eq!(h.app.source(), "上段🌙\n\n左下段右");
        let above = h.get(Role::Label, "上段🌙").rect();
        h.click_at((above.right() - 24., above.y + 5.));
        h.type_text("续");
        assert_eq!(h.app.source(), "上段🌙续\n\n左下段右");
    }
}

#[test]
fn clicking_source_padding_restores_editing_in_the_source_and_split_views() {
    for view in ["源码视图", "分栏模式"] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(960, 680);
        h.type_text("正文");
        select_view(&mut h, view);
        let input = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
        h.click_at((input.x + 12., input.y - 10.));
        h.type_text("首");
        h.click_at((input.x + 12., input.bottom() + 8.));
        h.type_text("尾");
        assert_eq!(h.app.source(), "首正文尾", "{view}");
        h.click(Role::Label, "未保存");
        h.ctx.input.pointer = Some((input.x - 6., input.y + 4.));
        h.ctx.input.pressed = true;
        h.ctx.input.released = true;
        h.frame();
        assert!(h.output().ime, "{view}");
    }
}

#[test]
fn clicking_live_preview_uses_the_same_wrapped_positions_as_typing() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 640);
    let prefix = "中文🌙 Fenlune 走过海边。".repeat(5);
    let source = format!("{prefix}停下\n\n下一段");
    h.type_text(&source);
    h.app.tabs.current_mut().editor.jump(prefix.len());
    h.settle();
    let expected = h.output().ime_area.unwrap();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(expected.y > field.y);
    h.shortcut_and_settle(Shortcut::command(Key::End));
    h.click_at((expected.x, expected.y + 5.));
    h.type_text("请");
    assert_eq!(h.app.source(), format!("{prefix}请停下\n\n下一段"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
}

#[test]
fn clicking_inside_a_styled_preview_preserves_markdown_and_utf8() {
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    for (source, label, left, expected) in [
        (
            "甲&amp;乙",
            "甲&乙",
            fonts.measure(cpui::Font::ui(16.), "甲&") - 1.,
            "甲&amp;色乙",
        ),
        (
            "## 月光",
            "月光",
            fonts.measure(cpui::Font::ui(22.).bold(), "月"),
            "## 月色光",
        ),
        (
            "- **海风**",
            "海风",
            fonts.measure(cpui::Font::ui(16.).bold(), "海"),
            "- **海色风**",
        ),
        (
            "前🌙**夜空**",
            "前🌙夜空",
            fonts.measure(cpui::Font::ui(16.), "前🌙")
                + fonts.measure(cpui::Font::ui(16.).bold(), "夜"),
            "前🌙**夜色空**",
        ),
    ] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.type_text(&format!("首段\n\n{source}\n\n末段"));
        let text = h.get(Role::Label, label).rect();
        h.click_at((text.x + left, text.y + 5.));
        h.type_text("色");
        assert_eq!(h.app.source(), format!("首段\n\n{expected}\n\n末段"));
    }
}

#[test]
fn live_margin_click_on_a_multiline_paragraph_appends_to_the_clicked_line() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("期待无期\n去\n\n末段");
    let first = h.get(Role::Label, "期待无期\n去").rect();
    h.click_at((first.right() - 20., first.bottom() - 5.));
    h.type_text("海边");
    assert_eq!(h.app.source(), "期待无期\n去海边\n\n末段");
}

#[test]
fn clearing_a_visible_line_keeps_the_caret_at_its_screen_position() {
    for (separator, index) in [("\n", 7), ("\n", 37), ("\n\n", 25)] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(960, 680);
        let source = (0..100)
            .map(|i| {
                if i == index {
                    "删".into()
                } else {
                    format!("第{i}行")
                }
            })
            .collect::<Vec<_>>()
            .join(separator);
        h.type_text(&source);
        h.shortcut(Shortcut::command(Key::Home));
        for _ in 0..index * separator.len() {
            h.key(Key::Down);
        }
        h.key_and_settle(Key::End);
        let y = h.output().ime_area.unwrap().y;
        h.key_and_settle(Key::Backspace);
        assert_eq!(h.app.source(), source.replace('删', ""));
        let now = h.output().ime_area.unwrap().y;
        assert!(
            (now - y).abs() < 2.,
            "{separator:?} 第 {index} 行清空后从 {y} 移到了 {now}"
        );
        h.type_and_settle("续");
        assert_eq!(h.app.source(), source.replace('删', "续"));
        let typed = h.output().ime_area.unwrap().y;
        assert!(
            (typed - y).abs() < 2.,
            "{separator:?} 第 {index} 行重新输入后从 {y} 移到了 {typed}"
        );
    }
}

#[test]
fn live_blank_lines_between_paragraphs_are_independent_and_keep_neighbours_in_place() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "上文🌙\n\n  \n\n下文";
    h.type_text(source);
    h.shortcut(Shortcut::command(Key::Home));
    h.key(Key::Down);
    let first = active_paragraph(&mut h, "上文🌙\n".len(), "");
    let above = h.get(Role::Label, "上文🌙").rect();
    let below = h.get(Role::Label, "下文").rect();
    h.key(Key::Down);
    let middle = active_paragraph(&mut h, "上文🌙\n\n".len(), "  ");
    h.key(Key::Down);
    let last = active_paragraph(&mut h, "上文🌙\n\n  \n".len(), "");
    assert!(above.y < first.y && first.y < middle.y && middle.y < last.y && last.y < below.y);
    assert_eq!(middle.y - first.y, last.y - middle.y);
    assert_eq!(h.get(Role::Label, "上文🌙").rect().y, above.y);
    assert_eq!(h.get(Role::Label, "下文").rect().y, below.y);
    h.key(Key::Up);
    h.key(Key::End);
    h.type_text("新行");
    assert_eq!(h.app.source(), "上文🌙\n\n  新行\n\n下文");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
    assert_eq!(
        active_paragraph(&mut h, "上文🌙\n\n".len(), "  ").y,
        middle.y
    );
}

#[test]
fn clicking_past_spaces_on_an_inactive_blank_line_keeps_the_indent() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("甲\n\n  \n\n乙");
    let first = h.get(Role::Label, "甲").rect();
    let last = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.click_at((first.right() - 8., (first.bottom() + last.y) / 2.));
    h.type_text("中");
    assert_eq!(h.app.source(), "甲\n\n  中\n\n乙");
}

#[test]
fn repeated_backspace_in_one_frame_crosses_the_paragraph_boundary() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("甲\n\n乙");
    h.ctx.input.push_key(Key::Backspace);
    h.ctx.input.push_key(Key::Backspace);
    h.settle();
    assert_eq!(h.app.source(), "甲\n");
    active_paragraph(&mut h, "甲\n".len(), "");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "甲\n\n乙");
}

#[test]
fn live_blank_lines_at_both_ends_preserve_whitespace_and_the_final_newline() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "  \n\n正文\n \n";
    h.type_text(source);
    h.shortcut(Shortcut::command(Key::Home));
    active_paragraph(&mut h, 0, "  ");
    h.key(Key::Down);
    active_paragraph(&mut h, "  \n".len(), "");
    h.shortcut(Shortcut::command(Key::End));
    active_paragraph(&mut h, source.len(), "");
    h.key(Key::Up);
    active_paragraph(&mut h, "  \n\n正文\n".len(), " ");
    h.type_text("尾");
    assert_eq!(h.app.source(), "  \n\n正文\n尾 \n");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
}

#[test]
fn live_blank_spacing_is_stable_when_clicking_a_multiline_paragraph() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "前段\n\n第一行\n第二行\n\n后段\n\n末段";
    h.type_and_settle(source);
    let previous = h.get(Role::Label, "前段").rect();
    let next = h.get(Role::Label, "后段").rect();
    h.click(Role::Label, "第一行\n第二行");
    active_paragraph(&mut h, "前段\n\n".len(), "第一行\n第二行");
    assert_eq!(h.get(Role::Label, "前段").rect().y, previous.y);
    assert_eq!(h.get(Role::Label, "后段").rect().y, next.y);
    assert_eq!(h.app.source(), source);
}

#[test]
fn clicking_a_blank_line_edits_only_that_line_and_keeps_the_text_in_place() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "开头\n\n\n\n下一段\n\n结尾";
    h.type_and_settle(source);
    let above = h.get(Role::Label, "开头").rect();
    let below = h.get(Role::Label, "下一段").rect();
    let center = (above.bottom() + below.y) / 2.;
    h.click_at((above.x + 100., center));
    let field = active_paragraph(&mut h, "开头\n\n".len(), "");
    assert!(field.contains(field.x, center));
    assert_eq!(h.get(Role::Label, "下一段").rect().y, below.y);
    h.type_text("插入");
    assert_eq!(h.app.source(), "开头\n\n插入\n\n下一段\n\n结尾");
    assert_eq!(h.get(Role::Label, "下一段").rect().y, below.y);
}

#[test]
fn live_blank_document_keeps_each_line_after_enter_and_backspace() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.key(Key::Enter);
    h.key(Key::Enter);
    let last = active_paragraph(&mut h, 2, "");
    h.key(Key::Up);
    let middle = active_paragraph(&mut h, 1, "");
    h.key(Key::Up);
    let first = active_paragraph(&mut h, 0, "");
    assert_eq!(middle.y - first.y, last.y - middle.y);
    h.key(Key::Down);
    h.key(Key::Backspace);
    active_paragraph(&mut h, 0, "");
    h.type_text("甲乙");
    h.key(Key::Left);
    h.ctx.input.push_key(Key::Enter);
    h.ctx.input.text.push('新');
    h.settle();
    assert_eq!(h.app.source(), "甲\n新乙\n");
}

#[test]
fn live_editing_only_folds_delimiters_still_recognized_by_markdown() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "*月光🌙*和**世界**";
    h.type_text(source);
    let blocks = crate::reader::Reader::parse(source).blocks;
    assert_eq!(blocks[0].inline.len(), 1, "{:?}", blocks[0].inline);
    active_paragraph(&mut h, 0, "*月光🌙*和世界");
    assert_eq!(h.app.source(), source);
}

#[test]
fn inline_code_keeps_its_glyphs_and_surrounding_text_when_a_row_gets_focus() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_and_settle("按 `Ctrl+E` 切换，`Wiiill` 后面是普通文字。\n\n末段");
    let label = "按 Ctrl+E 切换，Wiiill 后面是普通文字。";
    let area = h.get(Role::Label, label).rect();
    // 对比正文墨迹，排除浅灰代码底色、抗锯齿边缘和行尾光标。
    let ink = |h: &mut Harness<Fenlune>| {
        let frame = h.snapshot();
        let mut pixels = Vec::new();
        for y in area.y as usize..area.bottom() as usize {
            for x in area.x as usize..area.x as usize + 188 {
                let pixel = frame.pixels[y * frame.width as usize + x];
                pixels.push(pixel & 255 < 128);
            }
        }
        pixels
    };
    let before = ink(&mut h);
    assert!(before.iter().any(|p| *p));
    h.click_at((area.right() - 1., area.y + 5.));
    active_paragraph(&mut h, 0, label);
    let after = ink(&mut h);
    let changed = before.iter().zip(after).filter(|(a, b)| **a != *b).count();
    assert_eq!(changed, 0, "激活段落改变了行内代码或后续文字的字形位置");
}

#[test]
fn clicking_inline_code_in_a_preview_uses_the_same_character_widths_as_the_editor() {
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    for part in ["Ctrl", "Wiilliii"] {
        let mut h = Harness::new(Fenlune::with_draft());
        let raw = format!("按 `{part}+E` 切换\n\n末段");
        h.type_text(&raw);
        let area = h.get(Role::Label, &format!("按 {part}+E 切换")).rect();
        let code = 13.6 * 0.4 + fonts.measure(cpui::Font::mono(13.6), part);
        let x = area.x + fonts.measure(cpui::Font::ui(16.), "按 ") + code;
        h.click_at((x, area.y + 6.));
        active_paragraph(&mut h, 0, &format!("按 `{part}+E` 切换"));
        let expected = area.x + fonts.measure(cpui::Font::ui(16.), "按 `") + code;
        assert!((h.output().ime_area.unwrap().x - expected).abs() < 1.);
        h.type_text("键");
        assert_eq!(h.app.source(), raw.replace("+E", "键+E"));
        h.key(Key::Undo);
        assert_eq!(h.app.source(), raw);
    }
}

#[test]
fn bullet_rows_keep_their_marker_and_text_position_while_editing() {
    for prefix in ["- ", "+ ", "* ", "  - ", "-   ", "-\t", "> - "] {
        let mut h = Harness::new(Fenlune::with_draft());
        let raw = format!("{prefix}**源码**显示完整的 Markdown。\n\n末段");
        h.type_and_settle(&raw);
        let label = "源码显示完整的 Markdown。";
        let original = h.get(Role::Label, label).rect();
        let dot = h.get(Role::Label, "•").rect();
        h.click_at((original.right() - 2., original.y + 5.));
        let field = active_paragraph(&mut h, 0, label);
        assert_eq!(
            (original.x, original.y, original.w),
            (field.x, field.y, field.w),
            "{prefix:?}"
        );
        assert_eq!(h.get(Role::Label, "•").rect(), dot);
        h.shortcut(Shortcut::new(Key::Left).shift());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("。"));
        assert_eq!(h.get(Role::Label, "•").rect(), dot);
        h.type_text("！");
        assert_eq!(h.app.source(), raw.replace('。', "！"));
        h.key(Key::Undo);
        assert_eq!(h.app.source(), raw);
    }
}

#[test]
fn bullet_prefix_is_one_step_for_navigation_backspace_and_undo() {
    let mut h = Harness::new(Fenlune::with_draft());
    let raw = "- 上一项\n- 下一项";
    h.type_text(raw);
    h.key(Key::Home);
    h.key(Key::Left);
    h.key(Key::Left);
    h.type_text("末");
    assert_eq!(h.app.source(), "- 上一项末\n- 下一项");
    h.key(Key::Undo);
    h.key(Key::Right);
    h.key(Key::Right);
    h.type_text("首");
    assert_eq!(h.app.source(), "- 上一项\n- 首下一项");
    h.key(Key::Undo);
    h.key(Key::Home);
    h.key(Key::Backspace);
    assert_eq!(h.app.source(), "- 上一项\n下一项");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
    h.shortcut(Shortcut::command(Key::Home));
    h.key(Key::Right);
    h.type_text("首");
    assert_eq!(h.app.source(), "- 首上一项\n- 下一项");
}

#[test]
fn typing_a_list_marker_keeps_focus_and_an_empty_item_can_be_removed() {
    for (marker, label) in [
        ("-", "•"),
        ("*", "•"),
        ("+", "•"),
        ("1.", "1."),
        ("9)", "9."),
    ] {
        let mut h = Harness::new(Fenlune::with_draft());
        for ch in marker.chars() {
            h.type_text(&ch.to_string());
        }
        active_paragraph(&mut h, 0, if marker == "*" { "**" } else { marker });
        h.type_text(" ");
        let empty = active_paragraph(&mut h, 0, "");
        h.get(Role::Label, label);
        let ime = h.compose("xiang").ime_area.unwrap();
        assert!((ime.x - empty.x).abs() < 1.);
        assert_eq!(h.app.source(), format!("{marker} "));
        h.type_text("项");
        active_paragraph(&mut h, 0, "项");
        assert_eq!(h.app.source(), format!("{marker} 项"));
        h.key(Key::Backspace);
        h.key(Key::Backspace);
        active_paragraph(&mut h, 0, "");
        assert_eq!(h.app.source(), "");
        h.key(Key::Undo);
        assert_eq!(h.app.source(), format!("{marker} "));
    }
}

#[test]
fn ordered_list_markers_do_not_consume_decimal_numbers() {
    let mut h = Harness::new(Fenlune::with_draft());
    for part in ["1", ".", "25", " 元"] {
        h.type_text(part);
    }
    active_paragraph(&mut h, 0, "1.25 元");
    h.key(Key::Enter);
    h.type_text("2)文字");
    assert_eq!(h.app.source(), "1.25 元\n2)文字");
    h.settle();
    assert!(h.find(Role::Label, "1.").is_none());
    assert!(h.find(Role::Label, "2.").is_none());
}

#[test]
fn dragging_code_in_a_nested_item_keeps_its_indent_and_saves_the_original_marker() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("快捷键.md");
    let original = "- 上级\r\n  + 按 `Ctrl+E` 切换视图。\r\n\r\n后文";
    fs::write(&path, original).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.resize(440, 610);
    h.settle();
    let label = h.get(Role::Label, "按 Ctrl+E 切换视图。").rect();
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    let from = label.x + fonts.measure(cpui::Font::ui(16.), "按 ") + 13.6 * 0.4;
    let to = from + fonts.measure(cpui::Font::mono(13.6), "Ctrl+E");
    h.press_at((from, label.y + 6.));
    h.move_to((to, label.y + 6.));
    h.release_at((to, label.y + 6.));
    let field = active_paragraph(&mut h, "- 上级\n".len(), "按 `Ctrl+E` 切换视图。");
    assert_eq!((field.x, field.w), (label.x, label.w));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("Ctrl+E"));
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("Ctrl+K");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        original.replace("Ctrl+E", "Ctrl+K")
    );
}

#[test]
fn clicking_inside_italic_text_reveals_its_stars_without_selecting_a_word() {
    let mut h = Harness::new(Fenlune::with_draft());
    let prefix = "# 测试标题\n\n";
    let source = format!("{prefix}*请问七千万* 还有 **正文**");
    h.type_text(&source);
    let field = active_paragraph(&mut h, prefix.len(), "请问七千万 还有 正文");
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    let x = field.x + fonts.measure(cpui::Font::ui(16.), "请问七");
    h.click_at((x, field.y + 6.));
    active_paragraph(&mut h, prefix.len(), "*请问七千万* 还有 正文");
    let caret = h.output().ime_area.unwrap();
    let expected_x = field.x + fonts.measure(cpui::Font::ui(16.), "*请问七");
    assert!((caret.x - expected_x).abs() < 1., "{caret:?}");
    h.type_text("月");
    assert_eq!(
        h.app.source(),
        format!("{prefix}*请问七月千万* 还有 **正文**")
    );
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
    h.key(Key::End);
    active_paragraph(&mut h, prefix.len(), "请问七千万 还有 正文");
}

#[test]
fn clicking_either_text_boundary_inserts_inside_the_marks_in_live_and_preview_rows() {
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    let width = fonts.measure(cpui::Font::ui(16.), "你好");
    for (x, edit, leave) in [
        (1., "*新你好*", Key::Left),
        (width + 1., "*你好新*", Key::Right),
    ] {
        for after in ["", "\n\n第二段"] {
            let mut h = Harness::new(Fenlune::with_draft());
            h.type_text(&format!("*你好*{after}"));
            let area = if after.is_empty() {
                active_paragraph(&mut h, 0, "你好")
            } else {
                h.get(Role::Label, "你好").rect()
            };
            h.click_at((area.x + x, area.y + 6.));
            active_paragraph(&mut h, 0, "*你好*");
            h.type_text("新");
            assert_eq!(h.app.source(), format!("{edit}{after}"));
            h.key(Key::Undo);
            active_paragraph(&mut h, 0, "*你好*");
            h.key(leave);
            active_paragraph(&mut h, 0, "你好");
            h.type_text("外");
            let outside = if leave == Key::Left {
                "外*你好*"
            } else {
                "*你好*外"
            };
            assert_eq!(h.app.source(), format!("{outside}{after}"));
        }
    }
}

#[test]
fn a_single_formatted_character_can_be_edited_from_either_edge() {
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    let width = fonts.measure(cpui::Font::ui(16.), "甲");
    for (x, expected) in [(1., "星甲"), (width - 1., "甲星")] {
        for raw in ["*甲*", "**甲**", "***甲***", "`甲`", "[甲](a.md)"] {
            let mut h = Harness::new(Fenlune::with_draft());
            h.type_text(raw);
            let field = active_paragraph(&mut h, 0, "甲");
            h.click_at((field.x + x, field.y + 6.));
            active_paragraph(&mut h, 0, raw);
            h.type_text("星");
            assert_eq!(h.app.source(), raw.replace('甲', expected));
        }
    }
}

#[test]
fn inline_syntax_follows_the_selection_instead_of_the_active_paragraph() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "开头 *你好* 中间 **世界** 结尾";
    let folded = "开头 你好 中间 世界 结尾";
    h.type_text(source);
    active_paragraph(&mut h, 0, folded);
    h.app.tabs.current_mut().editor.jump("开头 *你".len());
    let expanded = "开头 *你好* 中间 世界 结尾";
    active_paragraph(&mut h, 0, expanded);
    h.key(Key::Left);
    active_paragraph(&mut h, 0, expanded);
    h.shortcut(Shortcut::new(Key::Right).shift());
    active_paragraph(&mut h, 0, expanded);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("你"));
    h.shortcut(Shortcut::new(Key::Right).shift());
    active_paragraph(&mut h, 0, "开头 *你好* 中间 世界 结尾");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("你好"));
    h.key(Key::Right);
    active_paragraph(&mut h, 0, expanded);
    h.key(Key::Right);
    active_paragraph(&mut h, 0, folded);
    h.key(Key::End);
    h.shortcut(Shortcut::new(Key::Left).shift());
    active_paragraph(&mut h, 0, folded);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("尾"));
    assert_eq!(h.app.source(), source);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "");
}

#[test]
fn dragging_live_text_reveals_only_the_selected_markup_and_preserves_ime_edits() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "*你好*和**世界**";
    h.type_text(source);
    let field = active_paragraph(&mut h, 0, "你好和世界");
    let width = cpui::FontSystem::new(&cpui_test::fonts())
        .unwrap()
        .measure(cpui::Font::ui(16.), "你好");
    let y = field.y + 6.;
    h.press_at((field.x + width, y));
    h.move_to((field.x + 1., y));
    h.release_at((field.x + 1., y));
    active_paragraph(&mut h, 0, "*你好*和世界");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("你好"));
    h.compose("yue");
    assert_eq!(h.app.source(), source);
    h.type_text("月🌙光");
    active_paragraph(&mut h, 0, "*月🌙光*和世界");
    assert_eq!(h.app.source(), "*月🌙光*和**世界**");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("你好"));
    h.key(Key::Redo);
    assert_eq!(h.app.source(), "*月🌙光*和**世界**");
}

#[test]
fn drag_from_a_preview_paragraph_selects_the_text_without_a_first_click() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("*你好* **世界**\n\n别段");
    let label = h.get(Role::Label, "你好 世界").rect();
    let width = cpui::FontSystem::new(&cpui_test::fonts())
        .unwrap()
        .measure(cpui::Font::ui(16.), "你好");
    let y = label.y + 6.;
    h.press_at((label.x + 1., y));
    h.move_to((label.x + width - 1., y));
    h.release_at((label.x + width - 1., y));
    active_paragraph(&mut h, 0, "*你好* 世界");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("你好"));
    h.click(Role::Button, "斜体");
    active_paragraph(&mut h, 0, "你好 世界");
    assert_eq!(h.app.source(), "你好 **世界**\n\n别段");
}

#[test]
fn editing_repeated_characters_keeps_the_correct_hidden_delimiters() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("*甲*甲");
    active_paragraph(&mut h, 0, "甲甲");
    h.key(Key::Left);
    h.key(Key::Backspace);
    assert_eq!(h.app.source(), "甲");
    h.key(Key::Undo);
    h.key(Key::Delete);
    assert_eq!(h.app.source(), "*甲*");
    h.key(Key::End);
    h.type_text("乙");
    assert_eq!(h.app.source(), "*甲*乙");
}

#[test]
fn inline_selection_does_not_rewrite_saved_markdown_or_dirty_the_document() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("行内标记.md");
    let original = "*你好* 与 [日记](note.md) 和 `代码`\r\n";
    fs::write(&path, original).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    active_paragraph(&mut h, 0, "你好 与 日记 和 代码");
    h.shortcut(Shortcut::new(Key::Right).shift());
    h.shortcut(Shortcut::new(Key::Right).shift());
    active_paragraph(&mut h, 0, "*你好* 与 日记 和 代码");
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("早安");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace("你好", "早安")
    );
    select_view(&mut h, "源码视图");
    assert_eq!(
        h.get(Role::MultilineTextInput, "Markdown 源码")
            .node
            .value(),
        Some("*早安* 与 [日记](note.md) 和 `代码`\n")
    );
    h.key(Key::Undo);
    assert_eq!(h.app.source(), original.replace("\r\n", "\n"));
}

#[test]
fn replacing_across_styles_keeps_the_unselected_words_formatted() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("*甲乙* 与 **丙丁**");
    h.key(Key::Home);
    h.key(Key::Right);
    for _ in 0..5 {
        h.shortcut(Shortcut::new(Key::Right).shift());
    }
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("乙 与 丙"));
    h.type_text("换");
    assert_eq!(h.app.source(), "*甲*换**丁**");
    h.type_text("字");
    assert_eq!(h.app.source(), "*甲*换字**丁**");
}

#[test]
fn live_inline_typing_collapses_the_pair_and_keeps_the_caret_outside() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("*");
    h.type_text("你好");
    active_paragraph(&mut h, 0, "*你好*");
    h.type_text("*");
    active_paragraph(&mut h, 0, "你好");
    h.type_text("，世界");
    assert_eq!(h.app.source(), "*你好*，世界");
    h.key(Key::Home);
    h.key(Key::Right);
    h.type_text("真");
    assert_eq!(h.app.source(), "*你真好*，世界");
    active_paragraph(&mut h, 0, "*你真好*，世界");
}

#[test]
fn selecting_nested_markup_code_and_link_labels_reveals_only_their_source() {
    for raw in [
        "***你好***",
        "__你好__",
        "`你好`",
        "[你好](./note.md)",
        "![你好](a.png)",
    ] {
        let mut h = Harness::new(Fenlune::with_draft());
        let source = format!("{raw} 和 **后文**");
        h.type_text(&source);
        active_paragraph(&mut h, 0, "你好 和 后文");
        h.key(Key::Home);
        h.shortcut(Shortcut::new(Key::Right).shift());
        h.shortcut(Shortcut::new(Key::Right).shift());
        active_paragraph(&mut h, 0, &format!("{raw} 和 后文"));
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("你好"));
        h.type_text("早安");
        assert_eq!(h.app.source(), source.replace("你好", "早安"));
        active_paragraph(
            &mut h,
            0,
            &format!("{} 和 后文", raw.replace("你好", "早安")),
        );
        h.key(Key::End);
        active_paragraph(&mut h, 0, "早安 和 后文");
    }
}

#[test]
fn live_formatted_paragraphs_keep_their_height_when_switching_at_narrow_widths() {
    for (raw, rendered) in [
        ("## 标题", "标题"),
        ("> 摘录", "摘录"),
        ("- 项目", "项目"),
        (
            "**第一句**，**第二句**，**第三句**，**第四句**，**第五句**。",
            "第一句，第二句，第三句，第四句，第五句。",
        ),
    ] {
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 600);
        let source = format!("段前\n\n{raw}\n\n段后\n\n尾段");
        h.type_and_settle(&source);
        let next = h.get(Role::Label, "段后").rect();
        let original = h.get(Role::Label, rendered).rect();
        h.click_at((original.x + 1., original.y + 6.));
        let visible = if raw.starts_with("**") {
            "**第一句**，第二句，第三句，第四句，第五句。"
        } else if raw.starts_with("- ") {
            rendered
        } else {
            raw
        };
        let field = active_paragraph(&mut h, "段前\n\n".len(), visible);
        assert_eq!(field.y, original.y, "{raw}");
        assert_eq!(h.get(Role::Label, "段后").rect().y, next.y, "{raw}");
        h.click_and_settle(Role::Label, "段前");
        assert_eq!(h.get(Role::Label, "段后").rect().y, next.y, "{raw}");
    }
}

#[test]
fn composing_or_unfocused_editor_does_not_navigate_to_the_document_end() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    h.type_text("上行\n\n下行");
    h.app.tabs.current_mut().editor.jump("上".len());
    h.settle();
    h.compose("yue");
    h.shortcut(Shortcut::command(Key::End));
    h.type_text("月");
    assert_eq!(h.app.source(), "上月行\n\n下行");
    select_view(&mut h, "源码视图");
    h.compose("guang");
    h.shortcut(Shortcut::command(Key::Home).shift());
    h.type_text("光");
    assert_eq!(h.app.source(), "上月光行\n\n下行");
    h.click(Role::Label, "未保存");
    assert!(!h.output().ime);
    h.shortcut(Shortcut::command(Key::End));
    assert!(!h.output().ime);
    h.type_text("禁止写入");
    assert_eq!(h.app.source(), "上月光行\n\n下行");
}

#[test]
fn clicking_the_bottom_of_a_live_blank_line_never_selects_the_next_section() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "# Fenlune\n\nMarkdown 编辑器。\n\n## 写作与阅读\n\n- **即时**模式";
    h.type_text(source);
    let at = source.find("\n##").unwrap();
    h.app.tabs.current_mut().editor.jump(at);
    let blank = active_paragraph(&mut h, at, "");
    let p = (blank.x + 6., blank.bottom() - 0.5);
    h.press_at(p);
    h.release_at(p);
    active_paragraph(&mut h, at, "");
    h.get(Role::Label, "写作与阅读");
    h.type_text("空行");
    assert_eq!(h.app.source(), source.replace("\n##", "空行\n##"));
}

#[test]
fn select_all_and_clicking_a_blank_row_keep_the_surrounding_markdown_rendered() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "# Fenlune\n\nMarkdown 编辑器。\n\n## 写作与阅读\n\n- **即时**模式";
    h.type_text(source);
    let at = source.find("\n##").unwrap();
    h.app.tabs.current_mut().editor.jump(at);
    let blank = active_paragraph(&mut h, at, "");
    let title = h.get(Role::Label, "Fenlune").rect();
    let ink = |h: &Harness<Fenlune>| {
        let frame = h.snapshot();
        let mut pixels = Vec::new();
        for y in title.y.ceil() as usize..title.bottom() as usize {
            let x = y * frame.width as usize + title.x as usize;
            pixels.extend_from_slice(&frame.pixels[x..x + 55]);
        }
        pixels
    };
    let original = ink(&h);
    h.key_and_settle(Key::SelectAll);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.get(Role::Label, "Fenlune");
    h.get(Role::Label, "写作与阅读");
    h.get(Role::Label, "即时模式");
    assert_ne!(ink(&h), original, "全选时标题也要有选区底色");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    h.click_at((blank.x + 6., blank.y + 5.));
    active_paragraph(&mut h, at, "");
    assert_eq!(ink(&h), original, "选区收起后恢复标题");
    h.type_text("插入");
    assert_eq!(h.app.source(), source.replace("\n##", "插入\n##"));
}

#[test]
fn cross_paragraph_composition_replace_cut_and_undo_keep_the_source_selection() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "# 中文标题\n\n**加粗**、`Ctrl+E` 与 🌙\n\n- 列表";
    h.type_text(source);
    h.key_and_settle(Key::SelectAll);
    let before = h.compose("yue");
    let caret = before.ime_area.expect("预编辑候选窗应跟随可见选区");
    assert!(caret.x >= 0. && caret.y >= 0., "{caret:?}");
    assert_eq!(h.app.source(), source);
    h.type_text("月光");
    active_paragraph(&mut h, 0, "月光");
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    assert_eq!(h.key(Key::Cut).clipboard.as_deref(), Some(source));
    active_paragraph(&mut h, 0, "");
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), source);
    h.key(Key::Left);
    active_paragraph(&mut h, 0, "# 中文标题");
}

#[test]
fn editing_a_fenced_block_in_place_preserves_its_fence_and_other_paragraphs() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("运行.md");
    let fonts = cpui::FontSystem::new(&cpui_test::fonts()).unwrap();
    for fence in ["```", "~~~", "````"] {
        let original = format!("# 使用说明\n\n{fence}sh\ncargo run\n{fence}\n\n**结束**");
        fs::write(&path, &original).unwrap();
        let mut h = Harness::new(Fenlune::start(Some(path.clone())));
        h.settle();
        let area = h.get(Role::Label, "cargo run").rect();
        let x = area.x + fonts.measure(cpui::Font::mono(13.6), "cargo ");
        h.click_at((x, area.y + 6.));
        active_paragraph(
            &mut h,
            "# 使用说明\n\n".len(),
            &format!("{fence}sh\ncargo run\n{fence}"),
        );
        h.get(Role::Label, "使用说明");
        h.get(Role::Label, "结束");
        h.type_text("test ");
        h.shortcut(Shortcut::command('s'));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            original.replace("cargo run", "cargo test run")
        );
        h.click_and_settle(Role::Label, "使用说明");
        h.get(Role::Label, "cargo test run");
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
    }
}

#[test]
fn live_find_replace_scrolls_to_the_match_and_only_explicit_source_stays_in_source() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = format!("# 文章\n\n{}末段 **目标**。", "普通段落\n\n".repeat(70));
    h.type_text(&source);
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.shortcut_and_settle(Shortcut::command('h'));
    h.type_and_settle("目标");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.get(Role::Label, "1/1");
    let found = h.get(Role::MultilineTextInput, "当前段落");
    assert_eq!(found.node.value(), Some("末段 **目标**。"));
    h.click(Role::TextInput, "替换为");
    h.type_text("完成");
    h.click(Role::Button, "替换");
    h.key_and_settle(Key::Escape);
    assert_eq!(h.app.source(), source.replace("目标", "完成"));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), source);
    select_view(&mut h, "源码视图");
    h.key(Key::SelectAll);
    h.key_and_settle(Key::Left);
    assert_eq!(h.app.tabs.current().editor.view, View::Source);
    assert_eq!(
        h.get(Role::MultilineTextInput, "Markdown 源码")
            .node
            .value(),
        Some(source.as_str())
    );
}

#[test]
fn short_drag_released_in_the_next_paragraph_padding_selects_only_that_paragraph() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "# 标题\n\n相邻段🌙\n\n不选本段";
    h.type_text(source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let target = h.get(Role::Label, "相邻段🌙").rect();
    h.press_at((field.x + 1., field.bottom() - 1.));
    h.release_at((target.x + 1., target.y - 2.));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("# 标题\n\n相邻段🌙")
    );
    assert_eq!(h.app.source(), source);
}

#[test]
fn live_arrow_keys_follow_the_visible_heading_wraps() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 600);
    let heading = format!("# {}", "正文".repeat(32));
    h.type_text(&format!("{heading}\n\n末段"));
    h.shortcut(Shortcut::command(Key::Home));
    active_paragraph(&mut h, 0, &heading);
    let first = h.output().ime_area.unwrap();
    h.key_and_settle(Key::Down);
    let next = h.output().ime_area.unwrap();
    assert!(
        (next.y - first.y - first.h).abs() < 2.,
        "{first:?} {next:?}"
    );
    h.key_and_settle(Key::Up);
    assert_eq!(h.output().ime_area.unwrap(), first);
    h.key(Key::Right);
    h.key(Key::Right);
    h.key(Key::Right);
    h.key(Key::Backspace);
    h.type_text("插入");
    assert_eq!(
        h.app.source(),
        format!("# 插入{}\n\n末段", &heading["# 正".len()..])
    );
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn live_end_of_a_wrapped_paragraph_is_visible_in_a_short_window() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    let source = format!("开头\n\n{}结尾", "这一段需要多次换行。".repeat(100));
    h.type_text(&source);
    h.shortcut(Shortcut::command(Key::Home));
    h.shortcut_and_settle(Shortcut::command(Key::End));
    let caret = h.output().ime_area.expect("窄窗文末仍能输入");
    let top = h.get(Role::Button, "阅读视图").rect().bottom();
    let bottom = h.get(Role::Label, "未保存").rect().y;
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.type_text("🌙");
    assert!(h.app.source().ends_with("结尾🌙"));
    let caret = h.output().ime_area.expect("输入后光标仍可见");
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.type_and_settle(&"继续输入。".repeat(12));
    let caret = h.output().ime_area.expect("段末输入新增折行后仍可见");
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    for width in [640, 440] {
        h.resize(width, 300);
        h.settle();
        let caret = h.output().ime_area.expect("窗口缩放后光标仍可见");
        assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    }
    h.compose("yueguang");
    h.settle();
    let caret = h.output().ime_area.expect("组词时输入法仍可见");
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.type_text("月光");
    assert!(h.app.source().ends_with("继续输入。月光"));
    for _ in 0..12 {
        h.key(Key::Up);
    }
    h.settle();
    let caret = h.output().ime_area.expect("段内移动后光标仍可见");
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.type_text("首");
    assert!(h.app.source().starts_with("首开头"));
}

#[test]
fn cancelled_drag_and_a_single_frame_click_do_not_extend_the_selection() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "第一段\n\n末段";
    h.type_text(source);
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let first = h.get(Role::Label, "第一段").rect();
    let target = (first.x + 1., first.y + first.h / 2.);
    h.press_at((field.x + 1., field.y + 1.));
    h.ctx.input.cancel = true;
    h.release_at(target);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.ctx.input.pointer = Some(target);
    h.ctx.input.pressed = true;
    h.ctx.input.released = true;
    h.frame();
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.type_text("新");
    assert_eq!(h.app.source(), "新第一段\n\n末段");
}

#[test]
fn page_keys_move_by_the_current_viewport_and_keep_the_shift_anchor() {
    let raw = (0..100)
        .map(|i| format!("{i:02} 正文\n\n"))
        .collect::<String>();
    for view in [None, Some("源码视图"), Some("分栏模式")] {
        let mut h = crate::tests::draft(&raw);
        if let Some(label) = view {
            select_view(&mut h, label);
        }
        let revision = h.app.tabs.current().revision;
        let mut previous = 0;
        for height in [300, 660] {
            h.resize(960, height);
            h.shortcut_and_settle(Shortcut::command(Key::Home));
            h.key_and_settle(Key::PageDown);
            let caret = h.output().ime_area.expect("翻页后光标可见");
            assert!(caret.y > 0. && caret.bottom() <= height as f32, "{caret:?}");
            h.shortcut_and_settle(Shortcut::new(Key::PageUp).shift());
            let copied = h.key(Key::Copy).clipboard.unwrap_or_default();
            assert!(
                raw.starts_with(&copied) && copied.len() > previous && copied.len() < raw.len(),
                "{view:?} 高度 {height} 上次 {previous} 当前 {copied:?}"
            );
            previous = copied.len();
        }
        assert_eq!(h.app.tabs.current().revision, revision);
        assert_eq!(h.app.source(), raw);
    }
}

#[test]
fn live_horizontal_keys_move_and_extend_by_grapheme() {
    for cluster in ["e\u{301}", "👨‍👩‍👧‍👦", "🇨🇳", "👍🏽"] {
        let raw = format!("**甲{cluster}乙**");
        let mut h = crate::tests::draft(&raw);
        h.app.tabs.current_mut().editor.jump("**甲".len());
        h.settle();
        h.key(Key::Right);
        h.shortcut(Shortcut::new(Key::Left).shift());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(cluster));
        h.key(Key::Left);
        h.shortcut(Shortcut::new(Key::Right).shift());
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(cluster));
        h.type_text("新");
        assert_eq!(h.app.source(), "**甲新乙**");
    }
}

#[test]
fn live_end_and_home_stay_on_the_same_wrapped_line() {
    let raw = "春夏秋冬".repeat(32);
    let mut h = crate::tests::draft(&raw);
    h.resize(440, 600);
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.key_and_settle(Key::Down);
    let start = h.output().ime_area.unwrap();
    h.shortcut(Shortcut::new(Key::Down).shift());
    let row = h.key(Key::Copy).clipboard.unwrap();
    assert!(!row.is_empty() && row.len() < raw.len());
    h.key(Key::Left);
    for _ in 0..2 {
        h.key_and_settle(Key::End);
        let end = h.output().ime_area.unwrap();
        assert!(
            end.x > start.x && (end.y - start.y).abs() < 1.,
            "{start:?} → {end:?}"
        );
    }
    h.key_and_settle(Key::Home);
    assert_eq!(h.output().ime_area.unwrap(), start);
    h.shortcut(Shortcut::new(Key::End).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(row.as_str()));
}
