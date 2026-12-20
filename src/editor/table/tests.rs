use std::fs;

use cpui::{Font, FontSystem, Key, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};
use pulldown_cmark::Alignment;
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::editor::View;
use crate::editor::paste::with_html;
use crate::reader::{Reader, html};
use crate::style;
use crate::tests::{SettledInput, draft, select_view};

mod navigation;

const SAMPLE: &str = "前文\n\n| 名称 | 日期 | 数量 |\n|:---|:--:|---:|\n| A\\|B | | 12 |\n| **星** | 今天 | 3 |\n\n后文";

fn cell(h: &Harness<Fenlune>) -> String {
    h.get(Role::MultilineTextInput, "当前单元格")
        .node
        .value()
        .unwrap_or_default()
        .to_owned()
}

fn open(h: &mut Harness<Fenlune>, label: &str) {
    h.ctx.set_locale(style::locale());
    h.secondary_click(Role::Label, label);
    h.settle();
}

fn command(h: &mut Harness<Fenlune>, label: &str, action: &str) {
    open(h, label);
    h.click_and_settle(Role::MenuItem, action);
    assert!(h.all(Role::Menu).is_empty());
}

#[test]
fn cell_menu_groups_table_actions_between_clipboard_and_format() {
    let mut h = draft(SAMPLE);
    h.ctx.set_locale(style::locale());
    h.click_and_settle(Role::Label, "今天");
    h.secondary_click(Role::MultilineTextInput, "当前单元格");
    h.settle();
    assert_eq!(h.all(Role::Menu).len(), 1);
    let items = h.all(Role::MenuItem);
    let names = items
        .iter()
        .filter_map(|item| item.name())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "剪切",
            "复制",
            "粘贴",
            "粘贴为纯文本",
            "全选",
            "上方插入行",
            "下方插入行",
            "左侧插入列",
            "右侧插入列",
            "删除行",
            "删除列",
            "列对齐",
            "格式",
        ]
    );
    let gap = |i: usize| items[i + 1].rect().y - items[i].rect().bottom();
    assert!(gap(4) > gap(5) && gap(11) > gap(5));
    for item in &items[5..12] {
        assert!(!item.node.is_disabled());
    }
    h.click_and_settle(Role::MenuItem, "下方插入行");
    h.type_text("明天");
    assert_eq!(
        h.app.source(),
        SAMPLE.replace("3 |\n", "3 |\n|     | 明天    |     |\n")
    );
}

#[test]
fn control_enter_inserts_one_row_below_in_the_same_column_in_all_editors() {
    for view in View::EDITABLE {
        let mut h = draft(SAMPLE);
        h.click_and_settle(Role::Label, "日期");
        match view {
            View::Source => select_view(&mut h, "源码视图"),
            View::Split => select_view(&mut h, "分栏模式"),
            _ => {}
        }
        h.shortcut_and_settle(Shortcut::command(Key::Enter));
        let added = SAMPLE.replace("| A", "|     |     |     |\n| A");
        assert_eq!(h.app.source(), added, "{view:?}");
        h.type_text("周一");
        assert_eq!(
            h.app.source(),
            added.replace("|     |     |     |", "|     | 周一    |     |"),
            "{view:?}"
        );
        h.key(Key::Undo);
        assert_eq!(h.app.source(), added);
        h.key(Key::Undo);
        assert_eq!(h.app.source(), SAMPLE);
        h.key(Key::Redo);
        assert_eq!(h.app.source(), added);
    }
}

#[test]
fn table_actions_target_the_clicked_cell_inside_a_larger_selection() {
    let mut h = draft(SAMPLE);
    h.key_and_settle(Key::SelectAll);
    open(&mut h, "今天");
    assert!(!h.get(Role::MenuItem, "复制").node.is_disabled());
    h.click_and_settle(Role::MenuItem, "删除行");
    assert_eq!(
        h.app.source(),
        SAMPLE.replace("| **星** | 今天 | 3 |\n", "")
    );
    h.key(Key::Undo);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(SAMPLE));
}

#[test]
fn a_short_window_shows_the_six_cell_actions_together_and_still_scrolls() {
    let mut h = draft("");
    h.resize(440, 300);
    h.ctx.set_locale(style::locale());
    h.ctx.set_text_scale(TextScale::Fixed(1.5));
    h.settle();
    h.shortcut_and_settle(Shortcut::command('t'));
    h.key(Key::Tab);
    h.shortcut_and_settle(Shortcut::command(Key::Enter));
    h.type_and_settle("青石巷");
    let before = h.app.source().to_owned();
    h.secondary_click(Role::MultilineTextInput, "当前单元格");
    h.settle();
    let menu = h.only(Role::Menu);
    let top = h.get(Role::MenuItem, "上方插入行").rect();
    let bottom = h.get(Role::MenuItem, "删除列").rect();
    assert!(
        top.y >= menu.rect().y && bottom.bottom() <= menu.rect().bottom(),
        "{top:?} {bottom:?}"
    );
    assert!(menu.rect().x >= 0. && menu.rect().right() <= 440. && menu.rect().bottom() <= 300.);
    h.scroll_at(menu.center(), 0., -900.);
    h.settle();
    assert!(h.get(Role::MenuItem, "剪切").rect().y >= menu.rect().y);
    h.scroll_at(menu.center(), 0., 900.);
    h.settle();
    assert!(h.get(Role::MenuItem, "格式").rect().bottom() <= menu.rect().bottom());
    h.click_and_settle(Role::MenuItem, "删除列");
    assert!(!h.app.source().contains("青石巷"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), before);
}

#[test]
fn source_and_split_menus_target_the_clicked_column_within_selected_text() {
    for view in ["源码视图", "分栏模式"] {
        let mut h = draft(SAMPLE);
        select_view(&mut h, view);
        h.app
            .tabs
            .current_mut()
            .editor
            .jump(SAMPLE.find("今天").unwrap());
        h.settle();
        let caret = h.output().ime_area.unwrap();
        h.key_and_settle(Key::SelectAll);
        h.secondary_click_at((caret.x + 3., caret.y + 4.));
        h.settle();
        h.click_and_settle(Role::MenuItem, "删除列");
        assert_eq!(
            h.app.source(),
            "前文\n\n| 名称 | 数量 |\n|:---|---:|\n| A\\|B | 12 |\n| **星** | 3 |\n\n后文",
            "{view}"
        );
        h.key(Key::Undo);
        assert_eq!(h.app.source(), SAMPLE);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(SAMPLE));
    }
}

#[test]
fn control_enter_leaves_the_table_alone_while_composing_searching_or_reading() {
    for focus in ["组词", "查找", "阅读"] {
        let mut h = draft(SAMPLE);
        h.click_and_settle(Role::Label, "今天");
        match focus {
            "组词" => h.compose("yue"),
            "查找" => h.shortcut(Shortcut::command('f')),
            _ => h.shortcut(Shortcut::command('e')),
        };
        h.settle();
        h.shortcut_and_settle(Shortcut::command(Key::Enter));
        assert_eq!(h.app.source(), SAMPLE, "{focus}");
    }
}

#[test]
fn click_an_empty_cell_and_compose_only_replaces_that_cell() {
    let mut h = draft(SAMPLE);
    let revision = h.app.tabs.current().revision;
    let x = h.get(Role::Label, "日期").center().0;
    let y = h.get(Role::Label, "12").center().1;
    h.click_at_and_settle((x, y));
    let cell = h.get(Role::MultilineTextInput, "当前单元格").rect();
    assert!(cell.contains(x, y));
    let area = h.compose("zuotian").ime_area.unwrap();
    assert!(cell.contains(area.x, area.y + 1.));
    assert_eq!(h.app.tabs.current().revision, revision);
    h.type_and_settle("昨天");
    let expected = SAMPLE.replace(" | | 12", " | 昨天| 12");
    assert_eq!(h.app.source(), expected);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), SAMPLE);
    h.key(Key::Redo);
    assert_eq!(h.app.source(), expected);
    h.key(Key::SelectAll);
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn row_commands_keep_header_alignment_and_neighboring_content_and_undo_in_one_step() {
    for (name, command_name, expected) in [
        (
            "今天",
            "上方插入行",
            SAMPLE.replace("| **星**", "|     |     |     |\n| **星**"),
        ),
        (
            "日期",
            "下方插入行",
            SAMPLE.replace("| A", "|     |     |     |\n| A"),
        ),
        ("12", "删除行", SAMPLE.replace("| A\\|B | | 12 |\n", "")),
    ] {
        let mut h = draft(SAMPLE);
        command(&mut h, name, command_name);
        assert_eq!(h.app.source(), expected);
        assert_eq!(h.app.tabs.current().editor.view, View::Live);
        h.key(Key::Undo);
        assert_eq!(h.app.source(), SAMPLE);
        h.key(Key::Redo);
        assert_eq!(h.app.source(), expected);
    }
}

#[test]
fn column_commands_preserve_other_cell_bytes_and_use_the_right_clicked_column() {
    let inserted = "前文\n\n| 名称 |     | 日期 | 数量 |\n|:---| --- |:--:|---:|\n| A\\|B |     | | 12 |\n| **星** |     | 今天 | 3 |\n\n后文";
    let removed = "前文\n\n| 名称 | 数量 |\n|:---|---:|\n| A\\|B | 12 |\n| **星** | 3 |\n\n后文";
    for (label, action, expected) in [
        ("日期", "左侧插入列", inserted),
        ("A|B", "右侧插入列", inserted),
        ("今天", "删除列", removed),
    ] {
        let mut h = draft(SAMPLE);
        h.click_and_settle(Role::Label, "数量");
        command(&mut h, label, action);
        assert_eq!(h.app.source(), expected);
        h.key(Key::Undo);
        assert_eq!(h.app.source(), SAMPLE);
        h.key(Key::Redo);
        assert_eq!(h.app.source(), expected);
    }
}

#[test]
fn header_and_only_column_are_protected_and_escape_does_not_edit() {
    let source = "| 名称 |\n| --- |\n| 甲 |\n\n后文";
    let mut h = draft(source);
    let revision = h.app.tabs.current().revision;
    open(&mut h, "名称");
    for label in ["上方插入行", "删除行", "删除列"] {
        assert!(h.get(Role::MenuItem, label).node.is_disabled(), "{label}");
    }
    h.key_and_settle(Key::Escape);
    assert_eq!(h.app.source(), source);
    assert_eq!(h.app.tabs.current().revision, revision);
}

#[test]
fn tab_skips_the_delimiter_wraps_adds_a_row_and_leaves_source_mode_unchanged() {
    let mut h = draft(SAMPLE);
    let revision = h.app.tabs.current().revision;
    h.click_and_settle(Role::Label, "数量");
    h.key_and_settle(Key::Tab);
    assert_eq!(cell(&h), "A\\|B");
    h.shortcut_and_settle(Shortcut::new(Key::Tab).shift());
    assert_eq!(cell(&h), "数量");
    assert_eq!(h.app.tabs.current().revision, revision);
    h.click_and_settle(Role::Label, "3");
    h.key_and_settle(Key::Tab);
    let added = SAMPLE.replace("3 |\n", "3 |\n|     |     |     |\n");
    assert_eq!(h.app.source(), added);
    h.type_text("新行");
    assert_eq!(
        h.app.source(),
        added.replace("|     |     |", "| 新行    |     |")
    );
    h.key(Key::Undo);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), SAMPLE);
    select_view(&mut h, "源码视图");
    h.key(Key::Tab);
    assert_eq!(h.app.source(), SAMPLE.replace("| **星**", "\t| **星**"));
}

#[test]
fn literal_pipes_and_multiline_paste_do_not_create_cells_or_rows() {
    for key in [Shortcut::command('v'), Shortcut::command('v').shift()] {
        let mut h = draft(SAMPLE);
        h.click_and_settle(Role::Label, "今天");
        h.key(Key::End);
        h.type_text("|");
        h.type_text("夜");
        h.ctx.input.text.push_str("a|b\r\nc\\|d");
        with_html("<b>不要转换</b>", || {
            h.shortcut(key);
        });
        h.settle();
        assert_eq!(
            h.app.source(),
            SAMPLE.replace("今天", "今天\\|夜a\\|b c\\|d")
        );
        h.key(Key::Undo);
        assert_eq!(h.app.source(), SAMPLE.replace("今天", "今天\\|夜"));
        let reader = Reader::parse(h.app.source());
        assert_eq!(reader.blocks[3].table_row().unwrap().cells.len(), 3);
    }
}

#[test]
fn backspace_delete_and_leave_table_keep_neighbors_and_table_structure_intact() {
    let mut h = draft(SAMPLE);
    h.click_and_settle(Role::Label, "今天");
    h.key(Key::Home);
    h.key(Key::Backspace);
    h.key(Key::End);
    h.key(Key::Delete);
    assert_eq!(h.app.source(), SAMPLE);
    h.shortcut(Shortcut::command(Key::Enter).shift());
    h.type_text("尾声");
    assert_eq!(h.app.source(), SAMPLE.replace("后文", "尾声后文"));
    let reader = Reader::parse(h.app.source());
    assert_eq!(reader.blocks[3].table_row().unwrap().cells.len(), 3);
}

#[test]
fn bare_columns_stay_parseable_when_the_first_value_is_cleared_or_a_column_is_removed() {
    let raw = "名称 | 价格\n:--- | ---:\n雪 | 20\n\n尾段";
    let mut h = draft(raw);
    h.click(Role::Label, "雪");
    h.key(Key::End);
    h.key_and_settle(Key::Backspace);
    assert_eq!(h.app.source(), raw.replace("雪", "|"));
    assert!(
        Reader::parse(h.app.source()).blocks[1]
            .table_row()
            .is_some()
    );
    h.key_and_settle(Key::Undo);
    command(&mut h, "价格", "删除列");
    assert_eq!(h.app.source(), "|名称 |\n|:--- |\n|雪 |\n\n尾段");
    assert_eq!(
        Reader::parse(h.app.source()).blocks[1]
            .table_row()
            .unwrap()
            .cells
            .len(),
        1
    );
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
}

#[test]
fn table_view_changes_preserve_bom_crlf_source_and_dirty_state_after_save_and_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("观测记录.md");
    let encoded = |s: &str| format!("\u{feff}{}", s.replace('\n', "\r\n")).into_bytes();
    fs::write(&path, encoded(SAMPLE)).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    let revision = h.app.tabs.current().revision;
    h.click(Role::Label, "日期");
    h.key(Key::Tab);
    for view in [View::Read, View::Split, View::Live] {
        h.shortcut_and_settle(Shortcut::command('e'));
        assert_eq!(h.app.tabs.current().editor.view, view);
        assert_eq!(h.app.tabs.current().revision, revision);
        assert!(!h.app.tabs.current().document.dirty());
        assert_eq!(fs::read(&path).unwrap(), encoded(SAMPLE));
    }
    h.click(Role::Label, "今天");
    h.key(Key::End);
    h.type_text("🌙");
    h.shortcut_and_settle(Shortcut::command('s'));
    let updated = SAMPLE.replace("今天", "今天🌙");
    assert_eq!(fs::read(&path).unwrap(), encoded(&updated));
    assert!(!h.app.tabs.current().document.dirty());
    let mut reopened = Harness::new(Fenlune::start(Some(path)));
    reopened.settle();
    reopened.get(Role::Label, "今天🌙");
    assert_eq!(reopened.app.source(), updated);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), SAMPLE);
    assert!(h.app.tabs.current().document.dirty());
    h.key(Key::Redo);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn long_table_only_lays_out_visible_rows_and_tabs_follow_the_caret() {
    let setup = Setup::new().size(540, 360).theme(style::dark());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let mut source = "|名称|数量|\n|---|---:|".to_owned();
    for i in 0..300 {
        source.push_str(&format!("\n|第{i}项|{i}|"));
    }
    h.type_text(&source);
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.click_and_settle(Role::Label, "数量");
    for i in 0..18 {
        h.key_and_settle(Key::Tab);
        let cell = h.get(Role::MultilineTextInput, "当前单元格");
        let expected = if i % 2 == 0 {
            format!("第{}项", i / 2)
        } else {
            (i / 2).to_string()
        };
        assert_eq!(cell.node.value(), Some(expected.as_str()));
        assert!(
            cell.rect().y >= 80. && cell.rect().bottom() <= 330.,
            "{i} {:?}",
            cell.rect()
        );
        assert!(h.all(Role::Label).len() < 60);
    }
    assert_eq!(h.app.source(), source);
}

#[test]
fn drag_from_active_cell_to_neighbor_keeps_exact_source_and_reverses() {
    for (first, second) in [("起点", "终点"), ("终点", "起点")] {
        let source = "| 标题 | 内容 |\n| --- | --- |\n| 起点 | 终点 |\n\n结尾";
        let mut h = draft(source);
        h.click_and_settle(Role::Label, first);
        let active = h.get(Role::MultilineTextInput, "当前单元格").rect();
        let neighbor = h.get(Role::Label, second).rect();
        let left = active.x.min(neighbor.x) + 1.;
        let right = active.right().max(neighbor.right()) - 3.;
        let (a, b) = if first == "起点" {
            (left, right)
        } else {
            (right, left)
        };
        h.press_at((a, active.y + 8.));
        h.move_to((b, neighbor.y + 8.));
        h.release_at((b, neighbor.y + 8.));
        h.settle();
        assert_eq!(
            h.key(Key::Copy).clipboard.as_deref(),
            Some("起点 | 终点"),
            "{first}"
        );
        assert_eq!(h.app.source(), source);
    }
}

const WIDE: &str = "| 一 | 二 | 三 | 四 | 五 | 六 | 七 | 八 | 九 | 十 | 十一 | 十二 | 十三 | 十四 | 十五 | 十六 |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| 壹 | 贰 | 叁 | 肆 | 伍 | 陆 | 柒 | 捌 | 玖 | 拾 | a | b | c | d | e | 末 |\n\n尾段";

#[test]
fn removing_the_only_data_row_keeps_a_usable_header_and_allows_tab_to_add_a_row() {
    let head = "| 任务 | 完成 |\n|:---|---:|";
    let source = format!("{head}\n| 甲 | |\n\n尾段");
    let mut h = draft(&source);
    command(&mut h, "甲", "删除行");
    assert_eq!(h.app.source(), format!("{head}\n\n尾段"));
    h.click_and_settle(Role::Label, "完成");
    h.key_and_settle(Key::Tab);
    h.type_text("乙");
    h.key(Key::Tab);
    h.type_text("是");
    assert_eq!(h.app.source(), format!("{head}\n| 乙    | 是    |\n\n尾段"));
    for _ in 0..4 {
        h.key(Key::Undo);
    }
    assert_eq!(h.app.source(), source);
}

#[test]
fn a_narrow_scrolled_table_applies_the_context_menu_to_the_visible_column() {
    let mut h = draft(WIDE);
    h.resize(440, 440);
    h.settle();
    let point = h.get(Role::Label, "壹").center();
    h.scroll_at(point, 200., 0.);
    h.settle();
    command(&mut h, "肆", "删除列");
    let expected = WIDE
        .replace(" 四 |", "")
        .replace(" 肆 |", "")
        .replacen("---|", "", 1);
    assert_eq!(h.app.source(), expected);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), WIDE);
}

#[test]
fn a_wide_table_keeps_the_active_column_and_header_visible_in_a_narrow_window() {
    let mut h = draft(WIDE);
    h.resize(440, 450);
    h.settle();
    h.click_and_settle(Role::Label, "壹");
    for i in 0..15 {
        h.key_and_settle(Key::Tab);
        let field = h.get(Role::MultilineTextInput, "当前单元格").rect();
        assert!(
            field.w >= 32. && field.x >= 20. && field.right() < 420.,
            "{i} {field:?}"
        );
    }
    let last = h.get(Role::MultilineTextInput, "当前单元格").rect();
    let heading = h.get(Role::Label, "十六").rect();
    assert!((last.x - heading.x).abs() < 1.);
    h.type_text("月");
    assert!(h.app.source().contains("末月"));
}

#[test]
fn home_and_end_follow_the_visible_edges_of_a_wide_table() {
    let raw = WIDE.trim_end_matches("\n\n尾段");
    let mut h = draft(raw);
    h.resize(440, 350);
    h.settle();
    for (key, label) in [(Key::Home, "一"), (Key::End, "末"), (Key::Home, "壹")] {
        h.shortcut_and_settle(Shortcut::command(key));
        let rect = h.get(Role::Label, label).rect();
        assert!(rect.x > 20. && rect.right() < 420., "{label} {rect:?}");
    }
    assert_eq!(h.app.source(), raw);
}

#[test]
fn horizontally_scrolling_a_wide_table_moves_only_its_own_rows_in_all_views() {
    let other = WIDE
        .replace("壹", "另一")
        .replace("肆", "乙")
        .replace("四", "甲");
    let source = format!("{WIDE}\n\n{other}");
    for view in [View::Read, View::Split, View::Live] {
        let mut h = draft(&source);
        h.resize(440, 720);
        if view != View::Live {
            select_view(
                &mut h,
                if view == View::Read {
                    "阅读视图"
                } else {
                    "分栏模式"
                },
            );
        }
        h.settle();
        let pos = h.get(Role::Label, "壹").center();
        h.scroll_at(pos, 200., 0.);
        h.settle();
        let head = h.get(Role::Label, "四").rect();
        let cell = h.get(Role::Label, "肆").rect();
        assert!((head.x - cell.x).abs() < 1., "{view:?} {head:?} {cell:?}");
        assert!((cell.x - pos.0).abs() < 64., "{view:?} {pos:?} {cell:?}");
        assert!((h.get(Role::Label, "另一").center().0 - pos.0).abs() < 1.);
        h.scroll_at((head.x + 6., head.y + 6.), -200., 0.);
        h.settle();
        assert!((h.get(Role::Label, "壹").center().0 - pos.0).abs() < 1.);
        assert_eq!(h.app.source(), source);
    }
}

#[test]
fn aligned_inline_code_uses_the_visible_monospace_columns_for_a_click() {
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let code = Font::mono(style::code_size(16.));
    let text_width = fonts.measure(code, "iiiiiiiiiiiiWWWW") + 0.8 * code.size;
    for (marker, fraction) in [(":---:", 0.5), ("---:", 1.)] {
        let setup = Setup::new()
            .size(960, 560)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        let raw = format!("|代号|代码|\n|---|{marker}|\n|甲|`iiiiiiiiiiiiWWWW`|\n\n尾段");
        h.type_and_settle(&raw);
        let label = h.get(Role::Label, "iiiiiiiiiiiiWWWW").rect();
        let left = label.x + fraction * (label.w - text_width);
        let x = left + code.size * 0.4 + fonts.measure(code, "iiiiiiii");
        h.click_at_and_settle((x, label.y + 7.));
        h.type_text("新");
        assert_eq!(
            h.app.source(),
            raw.replacen("iiiiWWWW", "新iiiiWWWW", 1),
            "{marker}"
        );
        h.key(Key::Undo);
        assert_eq!(h.app.source(), raw);
    }
}

#[test]
fn a_cell_link_opens_from_the_preview_and_the_active_input() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("首页.md");
    let target = dir.path().join("目标.md");
    let raw = "| 分类 | 文件 |\n|---|:---:|\n| 笔记 | [文稿](目标.md) |\n\n正文";
    fs::write(&note, raw).unwrap();
    fs::write(&target, "内容").unwrap();
    for mode in ["即时", "输入", "阅读视图", "分栏模式"] {
        let mut h = Harness::new(Fenlune::start(Some(note.clone())));
        h.settle();
        if matches!(mode, "阅读视图" | "分栏模式") {
            select_view(&mut h, mode);
            h.click(Role::Link, "文稿");
        } else {
            let mut point = h.get(Role::Label, "文稿").center();
            if mode == "输入" {
                h.click_at_and_settle(point);
                let field = h.get(Role::MultilineTextInput, "当前单元格").rect();
                point = (field.x + 12., field.y + 7.);
            }
            h.hold_command(true);
            h.click_at(point);
            h.hold_command(false);
        }
        h.settle();
        assert_eq!(
            h.app.tabs.current().document.path.as_ref(),
            Some(&target),
            "{mode}"
        );
        assert_eq!(h.app.tabs.pages[0].document.source, raw);
    }
}

#[test]
fn document_edges_allow_typing_on_either_side_without_breaking_a_table() {
    let raw = "| 甲 | 乙 |\n|---|---|\n| 1 | 2 |";
    let mut h = draft(raw);
    h.key(Key::Backspace);
    assert_eq!(h.app.source(), raw);
    h.key(Key::Enter);
    h.type_text("结尾");
    assert_eq!(h.app.source(), format!("{raw}\n\n结尾"));
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.key(Key::Delete);
    h.key(Key::Enter);
    h.type_text("开头");
    assert_eq!(h.app.source(), format!("开头\n\n{raw}\n\n结尾"));
    h.settle();
    h.get(Role::Label, "乙");
}

#[test]
fn block_shortcuts_leave_an_intact_table_and_insert_below_it() {
    for (shortcut, body) in [
        (Shortcut::command('c').shift(), "```\n\n```"),
        (Shortcut::command('m').shift(), "$$\n\n$$"),
        (Shortcut::command('t'), "|     |     |     |"),
    ] {
        let mut h = draft(SAMPLE);
        h.click_and_settle(Role::Label, "日期");
        h.shortcut_and_settle(shortcut);
        assert!(
            h.app.source().starts_with(&format!(
                "{}\n\n{body}",
                SAMPLE.trim_end_matches("\n\n后文")
            )),
            "{}",
            h.app.source()
        );
        assert!(h.app.source().ends_with("\n\n后文"));
        h.key(Key::Undo);
        assert_eq!(h.app.source(), SAMPLE);
    }
}

#[test]
fn cell_formatting_is_inline_only_and_link_labels_remain_in_one_cell() {
    let mut h = draft(SAMPLE);
    let start = SAMPLE.find("今天").unwrap();
    let selected = start..start + "今天".len();
    h.app.tabs.current_mut().editor.reveal(selected.clone());
    h.settle();
    h.click_and_settle(Role::Button, "引用");
    assert_eq!(h.app.source(), SAMPLE);
    h.shortcut(Shortcut::command('b'));
    assert_eq!(h.app.source(), SAMPLE.replace("今天", "**今天**"));
    h.key_and_settle(Key::Undo);
    h.app.tabs.current_mut().editor.reveal(selected);
    h.settle();
    h.shortcut_and_settle(Shortcut::command('k'));
    h.type_text("记录.md");
    h.click(Role::TextInput, "链接文字");
    h.key(Key::SelectAll);
    h.type_text("日|月");
    h.click_and_settle(Role::Button, "插入");
    assert_eq!(h.app.source(), SAMPLE.replace("今天", "[日\\|月](记录.md)"));
    h.get(Role::Label, "日期");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), SAMPLE);
}

#[test]
fn changing_bare_outer_columns_handles_trailing_backslashes() {
    let raw = "代号|路径\n---|---\n一|c:\\\n二|d:\\\n\n尾段";
    let mut h = draft(raw);
    command(&mut h, "路径", "右侧插入列");
    assert!(
        h.app.source().contains("一|c:\\ |     |\n二|d:\\ |     |"),
        "{}",
        h.app.source()
    );
    let reader = Reader::parse(h.app.source());
    assert_eq!(reader.blocks[2].table_row().unwrap().cells.len(), 3);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
    h.settle();
    command(&mut h, "代号", "删除列");
    assert_eq!(h.app.source(), "|路径|\n|---|\n|c:\\ |\n|d:\\ |\n\n尾段");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
}

#[test]
fn column_alignment_only_changes_the_requested_marker_and_round_trips() {
    let source = "前言\n\n| 列一 | 列二 | 列三 |\n|:---|   :-----:  |---:|\n| A\\|B | **今天** | 3<br>4 |\n\n后文";
    let mut h = draft(source);
    let mut before = source.to_owned();
    for (item, token, alignment) in [
        ("左对齐", ":-----", Alignment::Left),
        ("右对齐", "-----:", Alignment::Right),
        ("恢复默认", "-----", Alignment::None),
        ("居中", ":-----:", Alignment::Center),
    ] {
        open(&mut h, "今天");
        h.click_and_settle(Role::MenuItem, "列对齐");
        h.click_and_settle(Role::MenuItem, item);
        let after = source.replace(":-----:", token);
        assert_eq!(h.app.source(), after);
        assert!(h.all(Role::Menu).is_empty());
        let reader = Reader::parse(&after);
        let row = reader.blocks[reader.block_at(after.find("今天").unwrap())]
            .table_row()
            .unwrap();
        assert_eq!(
            &*row.columns,
            &[Alignment::Left, alignment, Alignment::Right]
        );
        h.key(Key::Undo);
        assert_eq!(h.app.source(), before);
        h.key(Key::Redo);
        assert_eq!(h.app.source(), after);
        before = after;
        h.shortcut_and_settle(Shortcut::command(Key::End));
    }
    for (label, item) in [("列一", "右对齐"), ("列三", "左对齐")] {
        open(&mut h, label);
        h.click_and_settle(Role::MenuItem, "列对齐");
        h.click_and_settle(Role::MenuItem, item);
    }
    let expected = source
        .replace("|:---|", "|---:|")
        .replace("  |---:|", "  |:---|");
    assert_eq!(h.app.source(), expected);
    let folder = tempdir().unwrap();
    let file = folder.path().join("表格.html");
    html::export(h.app.source(), "校对", None, &file).unwrap();
    let page = fs::read_to_string(file).unwrap();
    assert!(page.contains("text-align: right\">列一"));
    assert!(page.contains("text-align: center\">列二"));
    assert!(page.contains("text-align: left\">列三"));
}

#[test]
fn column_alignment_preserves_a_reverse_selection_in_source_and_split_views() {
    let source = "名称|价格\n---|----\n商品|十二\n\n尾段";
    for view in ["源码视图", "分栏模式"] {
        let mut h = draft(source);
        select_view(&mut h, view);
        let at = source.find("十二").unwrap();
        h.app
            .tabs
            .current_mut()
            .editor
            .reveal(at + "十二".len()..at);
        h.settle();
        let caret = h.output().ime_area.unwrap();
        h.secondary_click_at((caret.x + 3., caret.y + 4.));
        h.settle();
        h.click_and_settle(Role::MenuItem, "列对齐");
        h.click_and_settle(Role::MenuItem, "居中");
        let adjusted = source.replace("|----", "|:----:");
        assert_eq!(h.app.source(), adjusted);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("十二"));
        h.type_text("十三");
        assert_eq!(h.app.source(), adjusted.replace("十二", "十三"));
        h.key(Key::Undo);
        assert_eq!(h.app.source(), adjusted);
        h.key(Key::Undo);
        assert_eq!(h.app.source(), source);
    }
}
