use std::fs;

use cpui::{Key, Rect, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::tests::select_view;

use super::View;
use super::format::Mark;

#[test]
fn source_toolbar_and_keyboard_share_history_and_backward_selection() {
    let mut h = Harness::new(Fenlune::default());
    select_view(&mut h, "源码视图");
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
    select_view(&mut h, "源码视图");
    h.resize(440, 300);
    h.type_text("脚本 ");
    h.click(Role::Button, "更多格式");
    h.click(Role::MenuItem, "行内代码");
    h.type_text("cmd");
    assert_eq!(h.app.tabs.current().document.source, "脚本 `cmd`");
    h.click(Role::Button, "阅读视图");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "脚本 `cmd`");
    select_view(&mut h, "源码视图");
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
    h.click(Role::Button, "阅读视图");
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
    select_view(&mut h, "阅读视图");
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
fn live_margin_click_below_an_empty_draft_keeps_typing_on_the_first_line() {
    let mut h = Harness::new(Fenlune::default());
    let field = active_paragraph(&mut h, 0, "");
    h.click_at((field.x + field.w / 2., field.bottom() + 3. * field.h));
    active_paragraph(&mut h, 0, "");
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("新稿🌙");
    assert_eq!(h.app.tabs.current().document.source, "新稿🌙");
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
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("{source}续写")
        );
    }
}

#[test]
fn live_margin_clicks_reposition_the_caret_within_the_same_paragraph() {
    let mut h = Harness::new(Fenlune::default());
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
    assert_eq!(h.app.tabs.current().document.source, "开头独段🌙结尾");
}

#[test]
fn live_side_margins_and_space_after_text_return_focus_to_the_clicked_paragraph() {
    for width in [440, 1920] {
        let mut h = Harness::new(Fenlune::default());
        h.resize(width, 720);
        h.type_text("上段🌙\n\n下段");
        let field = active_paragraph(&mut h, "上段🌙\n\n".len(), "下段");
        h.click_at((field.x - 12., field.y + 5.));
        h.type_text("左");
        h.click_at((field.right() + 10., field.y + 5.));
        h.type_text("右");
        assert_eq!(h.app.tabs.current().document.source, "上段🌙\n\n左下段右");
        let above = h.get(Role::Label, "上段🌙").rect();
        h.click_at((above.right() - 24., above.y + 5.));
        h.type_text("续");
        assert_eq!(h.app.tabs.current().document.source, "上段🌙续\n\n左下段右");
    }
}

#[test]
fn clicking_source_padding_restores_editing_in_the_source_and_split_views() {
    for view in ["源码视图", "分栏模式"] {
        let mut h = Harness::new(Fenlune::default());
        h.resize(960, 680);
        h.type_text("正文");
        select_view(&mut h, view);
        let input = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
        h.click_at((input.x + 12., input.y - 10.));
        h.type_text("首");
        h.click_at((input.x + 12., input.bottom() + 8.));
        h.type_text("尾");
        assert_eq!(h.app.tabs.current().document.source, "首正文尾", "{view}");
        h.click(Role::Label, "未保存");
        h.ctx.input.pointer = Some((input.x - 6., input.y + 4.));
        h.ctx.input.pressed = true;
        h.ctx.input.released = true;
        h.frame();
        assert!(h.output().ime, "{view}");
    }
}

#[test]
fn live_margin_click_on_a_multiline_paragraph_appends_to_the_clicked_line() {
    let mut h = Harness::new(Fenlune::default());
    h.type_text("期待无期\n去\n\n末段");
    let first = h.get(Role::Label, "期待无期\n去").rect();
    h.click_at((first.right() - 20., first.bottom() - 5.));
    h.type_text("海边");
    assert_eq!(
        h.app.tabs.current().document.source,
        "期待无期\n去海边\n\n末段"
    );
}

#[test]
fn live_blank_lines_between_paragraphs_are_independent_and_keep_neighbours_in_place() {
    let mut h = Harness::new(Fenlune::default());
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
    assert_eq!(
        h.app.tabs.current().document.source,
        "上文🌙\n\n  新行\n\n下文"
    );
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, source);
    assert_eq!(
        active_paragraph(&mut h, "上文🌙\n\n".len(), "  ").y,
        middle.y
    );
}

#[test]
fn live_blank_lines_at_both_ends_preserve_whitespace_and_the_final_newline() {
    let mut h = Harness::new(Fenlune::default());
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
    assert_eq!(h.app.tabs.current().document.source, "  \n\n正文\n尾 \n");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, source);
}

#[test]
fn live_blank_spacing_is_stable_when_clicking_a_multiline_paragraph() {
    let mut h = Harness::new(Fenlune::default());
    let source = "前段\n\n第一行\n第二行\n\n后段\n\n末段";
    h.type_text(source);
    h.settle();
    let previous = h.get(Role::Label, "前段").rect();
    let next = h.get(Role::Label, "后段").rect();
    h.click(Role::Label, "第一行\n第二行");
    active_paragraph(&mut h, "前段\n\n".len(), "第一行\n第二行");
    assert_eq!(h.get(Role::Label, "前段").rect().y, previous.y);
    assert_eq!(h.get(Role::Label, "后段").rect().y, next.y);
    assert_eq!(h.app.tabs.current().document.source, source);
}

#[test]
fn clicking_a_blank_line_edits_only_that_line_and_keeps_the_text_in_place() {
    let mut h = Harness::new(Fenlune::default());
    let source = "开头\n\n\n\n下一段\n\n结尾";
    h.type_text(source);
    h.settle();
    let above = h.get(Role::Label, "开头").rect();
    let below = h.get(Role::Label, "下一段").rect();
    let center = (above.bottom() + below.y) / 2.;
    h.click_at((above.x + 100., center));
    let field = active_paragraph(&mut h, "开头\n\n".len(), "");
    assert!(field.contains(field.x, center));
    assert_eq!(h.get(Role::Label, "下一段").rect().y, below.y);
    h.type_text("插入");
    assert_eq!(
        h.app.tabs.current().document.source,
        "开头\n\n插入\n\n下一段\n\n结尾"
    );
    assert_eq!(h.get(Role::Label, "下一段").rect().y, below.y);
}

#[test]
fn live_blank_document_keeps_each_line_after_enter_and_backspace() {
    let mut h = Harness::new(Fenlune::default());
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
    assert_eq!(h.app.tabs.current().document.source, "甲\n新乙\n");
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
        let mut h = Harness::new(Fenlune::default());
        h.resize(440, 600);
        let source = format!("段前\n\n{raw}\n\n段后\n\n尾段");
        h.type_text(&source);
        h.settle();
        let next = h.get(Role::Label, "段后").rect();
        let original = h.get(Role::Label, rendered).rect();
        h.click(Role::Label, rendered);
        let field = active_paragraph(&mut h, "段前\n\n".len(), raw);
        assert_eq!(field.y, original.y, "{raw}");
        assert_eq!(h.get(Role::Label, "段后").rect().y, next.y, "{raw}");
        h.click(Role::Label, "段前");
        h.settle();
        assert_eq!(h.get(Role::Label, "段后").rect().y, next.y, "{raw}");
    }
}

#[test]
fn composing_or_unfocused_editor_does_not_navigate_to_the_document_end() {
    let mut h = Harness::new(Fenlune::default());
    select_view(&mut h, "源码视图");
    h.type_text("上行\n\n下行");
    h.app.tabs.current_mut().editor.jump("上".len());
    h.settle();
    h.compose("yue");
    h.shortcut(Shortcut::command(Key::End));
    h.type_text("月");
    assert_eq!(h.app.tabs.current().document.source, "上月行\n\n下行");
    select_view(&mut h, "源码视图");
    h.compose("guang");
    h.shortcut(Shortcut::command(Key::Home).shift());
    h.type_text("光");
    assert_eq!(h.app.tabs.current().document.source, "上月光行\n\n下行");
    h.click(Role::Label, "未保存");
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
    h.shortcut(Shortcut::command(Key::End));
    h.settle();
    let caret = h.output().ime_area.expect("窄窗文末仍能输入");
    let top = h.get(Role::Button, "阅读视图").rect().bottom();
    let bottom = h.get(Role::Label, "未保存").rect().y;
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    h.type_text("🌙");
    assert!(h.app.tabs.current().document.source.ends_with("结尾🌙"));
    let caret = h.output().ime_area.expect("输入后光标仍可见");
    assert!(caret.y > top && caret.bottom() <= bottom, "{caret:?}");
    for _ in 0..12 {
        h.key(Key::Up);
    }
    h.settle();
    let caret = h.output().ime_area.expect("段内移动后光标仍可见");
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
    assert_eq!(h.app.tabs.current().document.source, "新第一段\n\n末段");
}
