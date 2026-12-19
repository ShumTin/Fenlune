use cpui::{App, Key, Shortcut, TextScale, Ui};
use cpui_test::{Harness, Role, Setup};

use crate::app::Fenlune;
use crate::style;
use crate::tests::{draft, select_view};
use crate::workflow::Flow;

use super::{View, paste::with_html};

fn open_menu(h: &mut Harness<Fenlune>, label: &str) {
    h.ctx.set_locale(style::locale());
    h.settle();
    let field = match h.app.tabs.current().editor.view {
        View::Live => "当前段落",
        _ => "Markdown 源码",
    };
    let rect = h.get(Role::MultilineTextInput, field).rect();
    h.secondary_click_at((rect.x + 11., rect.y + 7.));
    h.settle();
    h.click(Role::MenuItem, label);
    h.settle();
}

fn choose(h: &mut Harness<Fenlune>, menu: &str, label: &str) {
    open_menu(h, menu);
    h.click(Role::MenuItem, label);
    h.settle();
    assert!(h.find(Role::MenuItem, "段落").is_none(), "{label}");
}

fn text(h: &Harness<Fenlune>) -> &str {
    &h.app.tabs.current().document.source
}

#[test]
fn clipboard_commands_share_a_group_above_the_submenus() {
    let mut h = draft("前文\n\n尾段");
    h.ctx.set_locale(style::locale());
    h.secondary_click(Role::MultilineTextInput, "当前段落");
    h.settle();
    let items = h.all(Role::MenuItem);
    assert_eq!(
        items
            .iter()
            .filter_map(|item| item.name())
            .collect::<Vec<_>>(),
        [
            "剪切",
            "复制",
            "粘贴",
            "粘贴为纯文本",
            "全选",
            "段落",
            "插入",
            "格式"
        ]
    );
    let gap = |i: usize| items[i + 1].rect().y - items[i].rect().bottom();
    for i in [1, 2, 3, 5, 6] {
        assert_eq!(gap(i), gap(0));
    }
    assert!(gap(4) > gap(0));
    assert!(items[0].node.is_disabled() && items[1].node.is_disabled());
    assert!(!items[4].node.is_disabled());
    h.click(Role::MenuItem, "全选");
    h.settle();
    h.secondary_click(Role::Label, "前文");
    h.settle();
    assert_eq!(
        h.click(Role::MenuItem, "复制").clipboard.as_deref(),
        Some("前文\n\n尾段")
    );
    assert_eq!(text(&h), "前文\n\n尾段");
}

// 在离屏帧中提供剪贴板文字，避免读取本机剪贴板。
struct PasteSample {
    fenlune: Fenlune,
    clipboard: &'static str,
}

impl PasteSample {
    fn source(&self) -> &str {
        &self.fenlune.tabs.current().document.source
    }
}

impl App for PasteSample {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.copy_text(self.clipboard);
        self.fenlune.ui(ui);
    }
}

#[test]
fn paste_commands_choose_a_format_and_replace_the_selection_once_in_each_editor() {
    let before = "首段\n\n- 尾段";
    let inserted = "  **原文** 🌙\n\n\t下一行  \n";
    for view in [View::Live, View::Source, View::Split] {
        let mut fenlune = Fenlune::with_draft();
        fenlune.tabs.current_mut().editor.view = view;
        let mut h = Harness::new(PasteSample {
            fenlune,
            clipboard: "",
        });
        h.ctx.set_locale(style::locale());
        h.type_text(before);
        assert_eq!(h.app.source(), before, "初始输入 {view:?}");
        h.key(Key::SelectAll);
        h.settle();
        let paste = |h: &mut Harness<PasteSample>, label| {
            let row = if view == View::Live {
                h.get(Role::Label, "首段")
            } else {
                h.get(Role::MultilineTextInput, "Markdown 源码")
            };
            let rect = row.rect();
            h.secondary_click_at((rect.x + 6., rect.y + 8.));
            h.settle();
            h.click(Role::MenuItem, label);
            h.settle();
            assert!(h.all(Role::Menu).is_empty());
        };
        paste(&mut h, "粘贴");
        paste(&mut h, "粘贴为纯文本");
        assert_eq!(h.app.source(), before, "空剪贴板 {view:?}");
        h.app.clipboard = inserted;
        with_html(
            "<p><strong>原文</strong> 🌙</p><p>下一行</p>",
            || {
                for (label, expected) in [
                    ("粘贴", "**原文** 🌙\n\n下一行"),
                    ("粘贴为纯文本", inserted),
                ] {
                    paste(&mut h, label);
                    assert_eq!(h.app.source(), expected, "{label} {view:?}");
                    h.key(Key::Undo);
                    assert_eq!(h.app.source(), before);
                    h.key(Key::Redo);
                    assert_eq!(h.app.source(), expected);
                    h.key(Key::Undo);
                    h.settle();
                }
            },
        );
        assert_eq!(h.app.fenlune.tabs.current().editor.view, view);
    }
}

#[test]
fn title_menu_keeps_edits_in_the_name_until_confirmation() {
    let mut h = Harness::new(PasteSample {
        fenlune: Fenlune::with_draft(),
        clipboard: "新\n名称",
    });
    h.ctx.set_locale(style::locale());
    h.type_text("保留正文");
    h.settle();
    let original = h.app.fenlune.tabs.current().title().to_owned();
    h.click(Role::TextInput, "文件名");
    h.key(Key::SelectAll);
    h.type_text("临时名称");
    let open = |h: &mut Harness<PasteSample>| {
        let field = h.get(Role::TextInput, "文件名").rect();
        h.secondary_click_at((field.x + 30., field.y + 12.));
        h.settle();
        assert_eq!(h.all(Role::MenuItem).len(), 5);
        h.get(Role::MenuItem, "复制");
        assert_eq!(h.app.fenlune.tabs.current().title(), original);
    };
    with_html("<h1>新</h1><p>名称</p>", || {
        for label in ["粘贴", "粘贴为纯文本"] {
            open(&mut h);
            h.click(Role::MenuItem, "全选");
            h.settle();
            open(&mut h);
            h.click(Role::MenuItem, label);
            h.settle();
            assert_eq!(
                h.get(Role::TextInput, "文件名").node.value(),
                Some("新 名称")
            );
            h.key(Key::Undo);
            h.settle();
            assert_eq!(
                h.get(Role::TextInput, "文件名").node.value(),
                Some("临时名称")
            );
        }
    });
    open(&mut h);
    h.key(Key::Escape);
    h.settle();
    assert!(h.all(Role::Menu).is_empty());
    assert_eq!(
        h.get(Role::TextInput, "文件名").node.value(),
        Some("临时名称")
    );
    h.key(Key::Escape);
    h.settle();
    assert_eq!(
        h.get(Role::TextInput, "文件名").node.value(),
        Some(original.as_str())
    );
    assert_eq!(h.app.source(), "保留正文");
}

#[test]
fn submenus_are_reachable_in_a_small_window() {
    for scale in [1., 1.5] {
        let setup = Setup::new()
            .size(440, 300)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_locale(style::locale());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        let before = "## 写作笔记";
        h.type_text(before);
        h.settle();
        for (group, item) in [("段落", "引用"), ("插入", "分隔线"), ("格式", "高亮")] {
            let rect = h.get(Role::MultilineTextInput, "当前段落").rect();
            h.secondary_click_at((rect.x + 76., rect.y + 8.));
            h.settle();
            h.click(Role::MenuItem, group);
            h.settle();
            assert!(h.find(Role::MenuItem, "插入链接").is_none());
            if h.get(Role::MenuItem, item).rect().bottom() > 300. {
                let first = match group {
                    "段落" => "任务列表",
                    "插入" => "插入表格",
                    _ => "粗体",
                };
                h.scroll_at(h.get(Role::MenuItem, first).center(), 0., 900.);
                h.settle();
            }
            let item = h.get(Role::MenuItem, item).rect();
            assert!(
                item.x >= 0. && item.right() <= 440. && item.y >= 0. && item.bottom() <= 300.,
                "{item:?}"
            );
            h.key(Key::Escape);
            h.settle();
            h.key(Key::Escape);
            h.settle();
            assert_eq!(text(&h), before);
            assert!(h.all(Role::Menu).is_empty());
        }
    }
}

#[test]
fn every_paragraph_command_changes_the_target_once() {
    for (label, before, after) in [
        ("无序列表", "甲乙", "- 甲乙"),
        ("有序列表", "甲乙", "1. 甲乙"),
        ("任务列表", "甲乙", "- [ ] 甲乙"),
        ("1级标题", "甲乙", "# 甲乙"),
        ("2级标题", "甲乙", "## 甲乙"),
        ("3级标题", "甲乙", "### 甲乙"),
        ("4级标题", "甲乙", "#### 甲乙"),
        ("5级标题", "甲乙", "##### 甲乙"),
        ("6级标题", "甲乙", "###### 甲乙"),
        ("正文", "## 甲乙", "甲乙"),
        ("引用", "甲乙", "> 甲乙"),
    ] {
        let mut h = draft(before);
        choose(&mut h, "段落", label);
        assert_eq!(text(&h), after, "{label}");
        h.key(Key::Undo);
        assert_eq!(text(&h), before);
        h.key(Key::Redo);
        assert_eq!(text(&h), after);
    }
}

#[test]
fn paragraph_conversions_keep_markdown_and_exclude_the_next_line() {
    let source = "## **标题**\n+ [X] 任务\n> 引用\n末行";
    let end = source.find("末行").unwrap();
    for selection in [0..end, end..0] {
        let mut h = draft(source);
        select_view(&mut h, "源码视图");
        h.app.tabs.current_mut().editor.reveal(selection);
        h.settle();
        choose(&mut h, "段落", "有序列表");
        assert_eq!(text(&h), "1. **标题**\n2. 任务\n3. 引用\n末行");
        h.key(Key::Undo);
        assert_eq!(text(&h), source);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(&source[..end]));
        choose(&mut h, "段落", "任务列表");
        assert_eq!(text(&h), "- [ ] **标题**\n+ [X] 任务\n- [ ] 引用\n末行");
        h.key(Key::Undo);
        choose(&mut h, "段落", "正文");
        assert_eq!(text(&h), "**标题**\n任务\n引用\n末行");
    }
}

#[test]
fn right_click_on_another_paragraph_targets_only_that_paragraph() {
    let mut h = draft("首段\n\n末段");
    h.ctx.set_locale(style::locale());
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.settle();
    let point = h.get(Role::Label, "首段").center();
    h.secondary_click_at(point);
    h.settle();
    h.click(Role::MenuItem, "段落");
    h.settle();
    h.click(Role::MenuItem, "3级标题");
    h.settle();
    assert_eq!(text(&h), "### 首段\n\n末段");
    h.key(Key::Undo);
    assert_eq!(text(&h), "首段\n\n末段");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("段"));
}

#[test]
fn source_and_split_menus_follow_the_pointer_after_typing() {
    for view in ["源码视图", "分栏模式"] {
        let mut h = draft("");
        select_view(&mut h, view);
        h.type_text("上段\n\n下段");
        h.shortcut(Shortcut::new(Key::Left).shift());
        h.settle();
        choose(&mut h, "段落", "引用");
        assert_eq!(text(&h), "> 上段\n\n下段", "{view}");
        h.key(Key::Undo);
        assert_eq!(text(&h), "上段\n\n下段");
    }
}

#[test]
fn a_mixed_selection_can_format_prose_while_protecting_fenced_code() {
    let source = "正文\n\n```md\n# 原文\n```";
    let mut h = draft(source);
    select_view(&mut h, "源码视图");
    h.key(Key::SelectAll);
    choose(&mut h, "段落", "无序列表");
    assert_eq!(text(&h), format!("- {source}"));
    h.key(Key::Undo);
    assert_eq!(text(&h), source);
}

#[test]
fn a_task_checkbox_accepts_the_keyboard_and_keeps_plain_text_intact() {
    let mut h = draft("- [ ] 计划\n\n正文");
    h.shortcut(Shortcut::new(Key::Tab).shift());
    h.settle();
    assert_eq!(
        h.focused().unwrap().id,
        h.get(Role::CheckBox, "标记为已完成").id
    );
    h.key(Key::Space);
    h.settle();
    assert_eq!(text(&h), "- [x] 计划\n\n正文");
    h.key(Key::Undo);
    assert_eq!(text(&h), "- [ ] 计划\n\n正文");
}

#[test]
fn checking_a_task_preserves_the_document_and_selection() {
    let before = "前言\n\n- 事项\n  * [X] **校对**\n\n> - [ ] 检查\n\n```\n- [x] 示例\n```\n\n结尾";
    let mut h = draft(before);
    h.key(Key::SelectAll);
    h.settle();
    assert_eq!(h.all(Role::CheckBox).len(), 2);
    h.click(Role::CheckBox, "标记为未完成");
    h.settle();
    let unchecked = before.replace("[X]", "[ ]");
    assert_eq!(text(&h), unchecked);
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some(unchecked.as_str())
    );
    h.key(Key::Undo);
    assert_eq!(text(&h), before);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(before));
    h.click(Role::CheckBox, "标记为已完成");
    assert_eq!(text(&h), before.replace("[ ]", "[x]"));
    h.key(Key::Undo);
    assert_eq!(text(&h), before);
    h.key(Key::Redo);
    assert_eq!(text(&h), before.replace("[ ]", "[x]"));
    select_view(&mut h, "分栏模式");
    assert!(h.all(Role::CheckBox).is_empty());
}

#[test]
fn tasks_continue_unchecked_and_exit_on_an_empty_item() {
    let mut h = draft("- [x] 完成");
    h.key(Key::Enter);
    assert_eq!(text(&h), "- [x] 完成\n- [ ] ");
    h.type_text("继续");
    h.key(Key::Enter);
    assert_eq!(text(&h), "- [x] 完成\n- [ ] 继续\n- [ ] ");
    h.key(Key::Enter);
    assert_eq!(text(&h), "- [x] 完成\n- [ ] 继续\n");
    h.key(Key::Undo);
    assert_eq!(text(&h), "- [x] 完成\n- [ ] 继续\n- [ ] ");
}

#[test]
fn inline_menu_and_shortcuts_share_selection_and_history_in_all_editors() {
    for view in [View::Live, View::Source, View::Split] {
        for (label, shortcut, expected) in [
            ("粗体", Shortcut::command('b'), "**甲🌙**"),
            ("斜体", Shortcut::command('i'), "*甲🌙*"),
            ("删除线", Shortcut::command('k').shift(), "~~甲🌙~~"),
            ("行内代码", Shortcut::command('`'), "`甲🌙`"),
            ("高亮", Shortcut::command('h').shift(), "==甲🌙=="),
        ] {
            let mut h = draft("甲🌙");
            if view != View::Live {
                select_view(
                    &mut h,
                    if view == View::Source {
                        "源码视图"
                    } else {
                        "分栏模式"
                    },
                );
            }
            h.key(Key::SelectAll);
            choose(&mut h, "格式", label);
            assert_eq!(text(&h), expected, "{view:?} {label}");
            assert_eq!(h.app.tabs.current().editor.view, view);
            h.shortcut(shortcut);
            assert_eq!(text(&h), "甲🌙", "{view:?} {label}");
            h.key(Key::Undo);
            assert_eq!(text(&h), expected);
            h.key(Key::Undo);
            assert_eq!(text(&h), "甲🌙");
            h.shortcut(shortcut);
            assert_eq!(text(&h), expected, "{view:?} {label}");
        }
    }
}

#[test]
fn inline_shortcuts_accept_empty_carets_and_entire_marked_selections() {
    for (shortcut, expected) in [
        (Shortcut::command('b'), "**甲**"),
        (Shortcut::command('i'), "*甲*"),
        (Shortcut::command('k').shift(), "~~甲~~"),
        (Shortcut::command('`'), "`甲`"),
        (Shortcut::command('h').shift(), "==甲=="),
    ] {
        let mut h = draft("");
        h.shortcut(shortcut);
        h.type_text("甲");
        assert_eq!(text(&h), expected);
        h.key(Key::SelectAll);
        h.shortcut(shortcut);
        assert_eq!(text(&h), "甲", "{expected}");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("甲"));
        h.key(Key::Undo);
        assert_eq!(text(&h), expected);
    }
}

#[test]
fn block_insertions_keep_the_next_paragraph_and_protect_literal_fences() {
    let source = "甲\n乙\n丙";
    let end = source.find('丙').unwrap();
    for selection in [0..end, end..0] {
        let mut h = draft(source);
        h.app.tabs.current_mut().editor.reveal(selection);
        h.settle();
        h.shortcut(Shortcut::command('-').shift());
        assert_eq!(text(&h), "甲\n乙\n\n---\n\n\n丙");
        h.type_text("新");
        assert_eq!(text(&h), "甲\n乙\n\n---\n\n新\n丙");
        h.key(Key::Undo);
        h.key(Key::Undo);
        assert_eq!(text(&h), source);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("甲\n乙\n"));
        h.shortcut(Shortcut::command('t'));
        h.type_text("列");
        assert!(text(&h).starts_with("甲\n乙\n\n| 列"));
        assert!(text(&h).ends_with("|\n\n丙"));
    }
    let mut h = draft("```md\n示例\n```");
    h.key(Key::SelectAll);
    let result = h.shortcut(Shortcut::command('c').shift());
    assert!(result.clipboard.is_none());
    assert_eq!(text(&h), "````\n```md\n示例\n```\n````");
}

#[test]
fn inserted_table_accepts_text_across_cells_without_rewriting_other_columns() {
    let mut h = draft("");
    h.shortcut(Shortcut::command('t'));
    h.settle();
    let blank = text(&h).to_owned();
    h.type_text("标题");
    h.key(Key::Tab);
    h.type_text("乙");
    h.shortcut(Shortcut::new(Key::Tab).shift());
    h.type_text("甲");
    assert_eq!(
        text(&h),
        blank.replacen("|     |     |", "| 标题甲    | 乙    |", 1)
    );
    h.key(Key::Undo);
    assert_eq!(
        text(&h),
        blank.replacen("|     |     |", "| 标题    | 乙    |", 1)
    );
}

#[test]
fn inline_formula_menu_and_shortcut_wrap_edit_and_unwrap_without_changing_other_text() {
    let mut h = draft("x^2");
    h.key(Key::SelectAll);
    choose(&mut h, "插入", "插入行内公式");
    assert_eq!(text(&h), "$x^2$");
    h.shortcut(Shortcut::command('m'));
    assert_eq!(text(&h), "x^2");
    h.key(Key::End);
    h.shortcut(Shortcut::command('m'));
    h.type_text("y_1");
    assert_eq!(text(&h), "x^2$y_1$");
    h.key(Key::Undo);
    h.key(Key::Undo);
    assert_eq!(text(&h), "x^2");
}

#[test]
fn block_menu_wraps_selections_and_inserts_editable_blocks() {
    for (label, shortcut, expected) in [
        (
            "插入代码块",
            Shortcut::command('c').shift(),
            "```\n示例\n```",
        ),
        ("插入公式块", Shortcut::command('m').shift(), "$$\n示例\n$$"),
    ] {
        let mut h = draft("示例");
        h.key(Key::SelectAll);
        choose(&mut h, "插入", label);
        assert_eq!(text(&h), expected);
        h.key(Key::Undo);
        assert_eq!(text(&h), "示例");
        h.shortcut(shortcut);
        assert_eq!(text(&h), expected);
        h.key(Key::Undo);
        h.key(Key::End);
        h.shortcut(shortcut);
        h.type_text("新文本");
        assert!(text(&h).contains("\n新文本\n"), "{}", text(&h));
    }
    let mut h = draft("示例");
    open_menu(&mut h, "插入");
    assert!(
        !h.all(Role::MenuItem)
            .iter()
            .any(|item| item.name().is_some_and(|n| n.contains("图片")))
    );
    h.click(Role::MenuItem, "插入表格");
    h.settle();
    h.type_text("列名");
    assert!(text(&h).starts_with("示例\n\n| 列名"), "{}", text(&h));
    assert_eq!(text(&h).matches('|').count(), 16);
    h.key(Key::Undo);
    h.key(Key::Undo);
    assert_eq!(text(&h), "示例");
    choose(&mut h, "插入", "分隔线");
    h.type_text("后文");
    assert_eq!(text(&h), "示例\n\n---\n\n后文");
}

#[test]
fn link_dialog_respects_selection_cancel_and_undo() {
    let mut h = draft("地址");
    h.key(Key::SelectAll);
    h.click(Role::Button, "插入链接");
    h.settle();
    h.get(Role::Dialog, "插入链接");
    assert_eq!(
        h.focused()
            .and_then(|f| f.name().map(str::to_owned))
            .as_deref(),
        Some("链接地址")
    );
    h.type_text("https://example.org");
    assert_eq!(
        h.get(Role::TextInput, "链接文字").node.value(),
        Some("地址")
    );
    assert_eq!(
        h.get(Role::TextInput, "链接地址").node.value(),
        Some("https://example.org")
    );
    h.key(Key::Escape);
    h.settle();
    assert_eq!(text(&h), "地址");
    assert!(matches!(h.app.flow, Flow::Idle));
    h.shortcut(Shortcut::command('k'));
    h.settle();
    h.get(Role::Dialog, "插入链接");
    h.type_text("https://example.org");
    assert_eq!(
        h.get(Role::TextInput, "链接文字").node.value(),
        Some("地址")
    );
    assert_eq!(
        h.get(Role::TextInput, "链接地址").node.value(),
        Some("https://example.org")
    );
    h.click(Role::Button, "插入");
    h.settle();
    assert_eq!(text(&h), "[地址](https://example.org)");
    h.key(Key::Undo);
    assert_eq!(text(&h), "地址");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("地址"));
}

#[test]
fn editor_table_shortcut_is_distinct_from_opening_a_new_tab() {
    let mut h = Harness::new(Fenlune::default());
    h.shortcut(Shortcut::command('t'));
    assert_eq!(h.app.tabs.pages.len(), 2);
    h.shortcut(Shortcut::command('n'));
    h.type_text("前文");
    h.shortcut(Shortcut::command('t'));
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert!(text(&h).contains("| --- | --- | --- |"));
    h.key(Key::Undo);
    assert_eq!(text(&h), "前文");
    h.shortcut(Shortcut::command('-').shift());
    assert_eq!(text(&h), "前文\n\n---\n\n");
    h.shortcut(Shortcut::command('t').shift());
    assert!(h.app.tabs.current().is_start());
    assert_eq!(h.app.tabs.pages.len(), 3);
}

#[test]
fn link_input_handles_composition_spaces_and_existing_titles() {
    let mut h = draft("正文");
    h.shortcut(Shortcut::command('k'));
    h.settle();
    h.key(Key::Enter);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Link(_)));
    h.click(Role::TextInput, "链接文字");
    h.compose("yue");
    h.type_text("月[光]");
    assert_eq!(text(&h), "正文");
    assert_eq!(
        h.get(Role::TextInput, "链接文字").node.value(),
        Some("月[光]")
    );
    h.key(Key::Enter);
    h.settle();
    h.type_text("笔记 (1).md");
    h.key(Key::Enter);
    h.settle();
    assert_eq!(text(&h), r"正文[月\[光\]](<笔记 (1).md>)");
    h.key(Key::Undo);
    assert_eq!(text(&h), "正文");

    let original = r#"[月\[光\]](<旧 地址.md> "保留标题")。"#;
    let mut h = draft(original);
    h.app.tabs.current_mut().editor.jump(1);
    h.settle();
    h.shortcut(Shortcut::command('k'));
    h.settle();
    assert_eq!(
        h.get(Role::TextInput, "链接文字").node.value(),
        Some("月[光]")
    );
    assert_eq!(
        h.get(Role::TextInput, "链接地址").node.value(),
        Some("旧 地址.md")
    );
    h.key(Key::SelectAll);
    h.type_text("新.md");
    h.key(Key::Enter);
    h.settle();
    assert_eq!(text(&h), r#"[月\[光\]](新.md "保留标题")。"#);
    h.key(Key::Undo);
    assert_eq!(text(&h), original);
}

#[test]
fn editor_shortcuts_are_inactive_outside_body_input() {
    let original = "停留在正文";
    for field in ["文件名", "查找", "组词", "只读"] {
        let mut h = draft(original);
        match field {
            "文件名" => {
                h.click(Role::TextInput, "文件名");
            }
            "查找" => {
                h.shortcut(Shortcut::command('f'));
            }
            "组词" => {
                h.compose("yue");
            }
            _ => {
                h.shortcut(Shortcut::command('e'));
            }
        }
        h.settle();
        for key in [
            Shortcut::command('b'),
            Shortcut::command('k'),
            Shortcut::command('c').shift(),
            Shortcut::command('m').shift(),
        ] {
            h.shortcut(key);
            h.settle();
            assert_eq!(text(&h), original, "{field} {key}");
            assert!(matches!(h.app.flow, Flow::Idle), "{field} {key}");
        }
    }
}

#[test]
fn copying_code_keeps_whitespace_without_fences_or_language_in_each_view() {
    let code = "  first()\n\n\treturn \"星光\"\n\n";
    let source = format!("段首\n\n~~~python extra\n{code}~~~\n\n末段");
    for view in ["即时视图", "阅读视图", "源码视图", "分栏模式"] {
        let mut h = draft(&source);
        h.ctx.set_locale(style::locale());
        if view != "即时视图" {
            select_view(&mut h, view);
        }
        let revision = h.app.tabs.current().revision;
        if matches!(view, "源码视图" | "分栏模式") {
            h.app
                .tabs
                .current_mut()
                .editor
                .jump(source.find("first").unwrap());
            h.settle();
            let caret = h.output().ime_area.unwrap();
            h.key(Key::SelectAll);
            h.settle();
            h.secondary_click_at((caret.x + 4., caret.y + 4.));
        } else {
            h.secondary_click(Role::Label, code.strip_suffix('\n').unwrap());
        }
        h.settle();
        assert!(
            h.find(Role::MenuItem, "复制代码内容").is_some(),
            "代码块菜单未打开 {view}"
        );
        assert_eq!(
            h.click(Role::MenuItem, "复制代码内容").clipboard.as_deref(),
            Some(code),
            "{view}"
        );
        h.settle();
        assert!(h.all(Role::Menu).is_empty());
        assert_eq!(text(&h), source);
        assert_eq!(h.app.tabs.current().revision, revision);
        if matches!(view, "源码视图" | "分栏模式") {
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source.as_str()));
        }
    }
}

#[test]
fn copying_code_targets_the_clicked_block_including_an_unclosed_fence() {
    let source = "普通段落\n\n~~~\n~~~\n\n~~~ts\n  const f = 42";
    let mut h = draft(source);
    select_view(&mut h, "源码视图");
    for (label, expected) in [
        ("普通", None),
        ("~~~\n", Some("")),
        ("const", Some("  const f = 42")),
    ] {
        h.app
            .tabs
            .current_mut()
            .editor
            .jump(source.find(label).unwrap());
        h.settle();
        let caret = h.output().ime_area.unwrap();
        h.secondary_click_at((caret.x + 3., caret.y + 3.));
        h.settle();
        match expected {
            None => assert!(h.find(Role::MenuItem, "复制代码内容").is_none()),
            Some("") => assert!(h.get(Role::MenuItem, "复制代码内容").node.is_disabled()),
            Some(value) => assert_eq!(
                h.click(Role::MenuItem, "复制代码内容").clipboard.as_deref(),
                Some(value)
            ),
        }
        h.key(Key::Escape);
        h.settle();
        assert_eq!(text(&h), source);
    }
}
