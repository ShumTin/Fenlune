use std::fs;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;

use super::View;
use super::format::Mark;

#[test]
fn source_toolbar_and_keyboard_share_history_and_backward_selection() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(960, 680);
    h.type_text("潮汐 🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.click(Role::Button, "加粗");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **🌙**");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "潮汐 🌙");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.click(Role::Button, "重做");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **🌙**");
    h.click(Role::Button, "斜体");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 ***🌙***");
    h.click(Role::Button, "撤销");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **🌙**");
    h.type_text("星");
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **星**");
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, "潮汐 **星**");
}

#[test]
fn heading_menu_changes_the_active_live_paragraph_without_losing_focus() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(960, 680);
    h.type_text("开头\n\n# 标题");
    h.click(Role::RadioButton, "即时");
    h.click(Role::Button, "标题");
    h.click(Role::MenuItem, "二级标题");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n## 标题");
    h.type_text("🌙");
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n## 标题🌙");
    h.click(Role::Button, "撤销");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n# 标题");
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, "开头\n\n## 标题");
}

#[test]
fn narrow_menu_keeps_inline_insertion_and_view_controls_available() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(440, 300);
    h.type_text("脚本 ");
    h.click(Role::Button, "更多格式");
    h.click(Role::MenuItem, "行内代码");
    h.type_text("cmd");
    assert_eq!(h.app.tabs.current().document.source, "脚本 `cmd`");
    h.click(Role::RadioButton, "阅读");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "脚本 `cmd`");
    h.click(Role::RadioButton, "源码");
    h.click(Role::Button, "撤销");
    assert_eq!(h.app.tabs.current().document.source, "脚本 ``");
}

#[test]
fn multiline_actions_exclude_a_line_ending_exactly_at_its_start() {
    let original = "🌙第一行\n第二行\n其余";
    let start = "🌙".len();
    let end = original.find("其余").unwrap();
    let mut source = original.to_owned();
    let action = Mark::Line("> ");
    let edit = action.apply(&source, start..end);
    source.replace_range(edit.target, &edit.text);
    assert_eq!(source, "> 🌙第一行\n> 第二行\n其余");
    assert_eq!(&source[edit.selection.clone()], "第一行\n> 第二行\n");
    let remove = action.apply(&source, edit.selection);
    source.replace_range(remove.target, &remove.text);
    assert_eq!(source, original);
    assert_eq!(remove.selection, start..end);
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
    assert_eq!(h.app.tabs.current().document.source, "潮汐");
    assert_eq!(fs::read_to_string(path).unwrap(), "潮汐");
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn switching_long_documents_preserves_the_source_caret_and_the_reading_viewport() {
    let mut h = Harness::new(Fenlune::default());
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
    h.click(Role::RadioButton, "阅读");
    h.scroll_at((480., 320.), 0., -1200.);
    h.settle();
    let (row, offset) = h.app.tabs.current().editor.page_scroll.unwrap();
    assert!(row > 0 && row < 225, "{row}");
    for _ in 0..3 {
        h.shortcut(Shortcut::command(Key::Tab));
        h.settle();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
        let y = h.output().ime_area.unwrap().y;
        assert!((source_y - y).abs() < 1., "{source_y} -> {y}");
        h.shortcut(Shortcut::command(Key::Tab));
        h.settle();
        let (new_row, new_offset) = h.app.tabs.current().editor.page_scroll.unwrap();
        assert_eq!(new_row, row);
        assert!((new_offset - offset).abs() < 1., "{offset} -> {new_offset}");
    }
}

#[test]
fn jumping_from_the_outline_reveals_and_selects_the_matching_utf8_position() {
    let mut h = Harness::new(Fenlune::default());
    let source = (0..120)
        .map(|i| format!("# 第 {i} 章\n\n正文🌙\n\n"))
        .collect::<String>();
    h.type_text(&source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.key(Key::End);
    h.type_text("✨");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .starts_with("# 第 0 章✨\n")
    );
    h.click(Role::RadioButton, "阅读");
    let last = h
        .app
        .tabs
        .current()
        .document
        .source
        .find("# 第 119")
        .unwrap();
    h.app.tabs.current_mut().editor.jump(last);
    h.settle();
    let title = h.get(Role::Label, "第 119 章").rect();
    assert!(title.y > 80. && title.y + title.h < 580., "{title:?}");
    h.click(Role::RadioButton, "即时");
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.type_text("A");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .starts_with("A# 第 0 章✨\n")
    );
    h.key(Key::Undo);
    h.app.tabs.current_mut().editor.jump(last);
    h.settle();
    h.key(Key::End);
    h.type_text("。");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .ends_with("# 第 119 章。\n\n正文🌙\n\n")
    );
}

#[test]
fn document_ends_reveal_the_caret_and_shift_keeps_the_original_anchor() {
    let mut h = Harness::new(Fenlune::default());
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
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    let caret = h.output().ime_area.expect("文末光标可见");
    let field = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    assert!(field.contains(caret.x, caret.y), "{field:?} {caret:?}");
    h.type_text("。");
    assert_eq!(h.app.tabs.current().document.source, format!("{text}。"));
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, text);
}

#[test]
fn live_document_navigation_reveals_the_last_editable_block_and_selects_across_blocks() {
    let mut h = Harness::new(Fenlune::default());
    let source = format!("# 起点\n\n{}末段🌙", "正文\n\n".repeat(120));
    h.type_text(&source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.click(Role::RadioButton, "即时");
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    let caret = h.output().ime_area.expect("即时视图应能看见文末光标");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(field.contains(caret.x, caret.y), "{field:?} {caret:?}");
    h.type_text("。");
    let edited = format!("{source}。");
    assert_eq!(h.app.tabs.current().document.source, edited);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.shortcut(Shortcut::command(Key::Home).shift());
    assert_eq!(h.app.tabs.current().editor.view, View::Source);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(edited.as_str()));
}

#[test]
fn composing_or_unfocused_editor_does_not_navigate_to_the_document_end() {
    let mut h = Harness::new(Fenlune::default());
    h.type_text("上行\n\n下行");
    h.app.tabs.current_mut().editor.jump("上".len());
    h.settle();
    h.compose("yue");
    h.shortcut(Shortcut::command(Key::End));
    h.type_text("月");
    assert_eq!(h.app.tabs.current().document.source, "上月行\n\n下行");
    h.click(Role::RadioButton, "即时");
    h.compose("guang");
    h.shortcut(Shortcut::command(Key::Home).shift());
    h.type_text("光");
    assert_eq!(h.app.tabs.current().document.source, "上月光行\n\n下行");
    h.click_at((420., 350.));
    assert!(!h.output().ime);
    h.shortcut(Shortcut::command(Key::End));
    assert!(!h.output().ime);
    h.type_text("禁止写入");
    assert_eq!(h.app.tabs.current().document.source, "上月光行\n\n下行");
}

#[test]
fn short_drag_released_in_the_next_paragraph_padding_selects_only_that_paragraph() {
    let mut h = Harness::new(Fenlune::default());
    let source = "# 标题\n\n相邻段🌙\n\n不选本段";
    h.type_text(source);
    h.app.tabs.current_mut().editor.jump(0);
    h.settle();
    h.click(Role::RadioButton, "即时");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let target = h.get(Role::Label, "相邻段🌙").rect();
    h.press_at((field.x + 1., field.bottom() - 1.));
    h.release_at((target.x + 1., target.y - 2.));
    assert_eq!(h.app.tabs.current().editor.view, View::Source);
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("# 标题\n\n相邻段🌙")
    );
    assert_eq!(h.app.tabs.current().document.source, source);
}

#[test]
fn live_end_of_a_wrapped_paragraph_is_visible_in_a_short_window() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(440, 300);
    let source = format!("开头\n\n{}结尾", "这一段需要多次换行。".repeat(100));
    h.type_text(&source);
    h.shortcut(Shortcut::command(Key::Home));
    h.click(Role::RadioButton, "即时");
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    let caret = h.output().ime_area.expect("窄窗文末仍能输入");
    let top = h.get(Role::RadioButton, "即时").rect().bottom();
    let bottom = h.get(Role::Label, "未保存").rect().y;
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.type_text("🌙");
    assert!(h.app.tabs.current().document.source.ends_with("结尾🌙"));
    let caret = h.output().ime_area.expect("输入后光标仍可见");
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.type_text("首");
    assert!(h.app.tabs.current().document.source.starts_with("首开头"));
}

#[test]
fn cancelled_drag_and_a_single_frame_click_do_not_extend_the_selection() {
    let mut h = Harness::new(Fenlune::default());
    let source = "第一段\n\n末段";
    h.type_text(source);
    h.click(Role::RadioButton, "即时");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let target = h.get(Role::Label, "第一段").center();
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
    assert_eq!(h.app.tabs.current().document.source, "新第一段\n\n末段");
}
