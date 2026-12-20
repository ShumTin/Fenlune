use std::fs;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::tests::{SettledInput, draft, select_view};

use super::{SAMPLE, cell};

#[test]
fn enter_visits_the_same_column_without_edits_then_adds_one_row_and_stays_in_column() {
    let mut h = draft(SAMPLE);
    h.click_and_settle(Role::Label, "日期");
    let revision = h.app.tabs.current().revision;
    for expected in ["", "今天"] {
        h.key_and_settle(Key::Enter);
        assert_eq!(cell(&h), expected);
        assert_eq!(h.app.source(), SAMPLE);
        assert_eq!(h.app.tabs.current().revision, revision);
    }
    h.key_and_settle(Key::Enter);
    let added = SAMPLE.replace("3 |\n", "3 |\n|     |     |     |\n");
    assert_eq!(h.app.source(), added);
    h.type_and_settle("明天");
    assert_eq!(
        h.app.source(),
        added.replace("|     |     |     |", "|     | 明天    |     |")
    );
    h.key(Key::Undo);
    assert_eq!(h.app.source(), added);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), SAMPLE);
    h.key(Key::Redo);
    assert_eq!(h.app.source(), added);
}

#[test]
fn enter_on_a_header_only_table_appends_below_the_alignment_line() {
    for table in ["| 甲 | 乙 |\n|:---|---:|", "甲 | 乙\n:--- | ---:"] {
        let mut h = draft(table);
        h.click_and_settle(Role::Label, "乙");
        h.key(Key::Enter);
        h.type_and_settle("右列");
        assert_eq!(h.app.source(), format!("{table}\n|     | 右列    |"));
        h.shortcut(Shortcut::command(Key::Enter).shift());
        h.type_text("正文");
        assert_eq!(
            h.app.source(),
            format!("{table}\n|     | 右列    |\n\n正文")
        );
    }
}

#[test]
fn arrows_cross_rows_only_at_the_visual_edge_and_never_add_rows() {
    let source = SAMPLE.replace("今天", "今<br>天");
    let mut h = draft(&source);
    h.click_and_settle(Role::Label, "今\n天");
    let rect = h.get(Role::MultilineTextInput, "当前单元格").rect();
    h.click_at_and_settle((rect.x + 1., rect.y + 6.));
    let revision = h.app.tabs.current().revision;
    for (key, expected) in [
        (Key::Down, "今\n天"),
        (Key::Up, "今\n天"),
        (Key::Up, ""),
        (Key::Up, "日期"),
        (Key::Up, "日期"),
        (Key::Down, ""),
        (Key::Down, "今\n天"),
        (Key::Down, "今\n天"),
    ] {
        h.key_and_settle(key);
        assert_eq!(cell(&h), expected, "{key:?}");
        assert_eq!(h.app.source(), source);
        assert_eq!(h.app.tabs.current().revision, revision);
    }
}

#[test]
fn table_keys_do_not_change_the_cell_during_ime_composition() {
    for key in [
        Shortcut::new(Key::Enter),
        Shortcut::new(Key::Enter).shift(),
        Shortcut::command(Key::Enter).shift(),
    ] {
        let mut h = draft(SAMPLE);
        h.click_and_settle(Role::Label, "今天");
        h.compose("yue");
        h.settle();
        h.shortcut_and_settle(key);
        assert_eq!(h.app.source(), SAMPLE, "{key:?}");
        assert_eq!(cell(&h), "今天");
    }
}

#[test]
fn shift_enter_shows_a_real_line_break_in_the_field_and_deletes_it_as_one_character() {
    let mut h = draft(SAMPLE);
    h.click_and_settle(Role::Label, "今天");
    h.key(Key::Home);
    h.key(Key::Right);
    let one_line = h.get(Role::MultilineTextInput, "当前单元格").rect().h;
    h.shortcut_and_settle(Shortcut::new(Key::Enter).shift());
    assert_eq!(h.app.source(), SAMPLE.replace("今天", "今<br>天"));
    assert_eq!(cell(&h), "今\n天");
    assert!(h.get(Role::MultilineTextInput, "当前单元格").rect().h > one_line);
    h.type_and_settle("🌙");
    assert_eq!(h.app.source(), SAMPLE.replace("今天", "今<br>🌙天"));
    h.key(Key::Left);
    h.key_and_settle(Key::Backspace);
    assert_eq!(h.app.source(), SAMPLE.replace("今天", "今🌙天"));
    h.key_and_settle(Key::Undo);
    assert_eq!(cell(&h), "今\n🌙天");
    h.key(Key::Left);
    h.key_and_settle(Key::Delete);
    assert_eq!(h.app.source(), SAMPLE.replace("今天", "今🌙天"));
}

#[test]
fn multiple_breaks_keep_their_byte_offsets_and_survive_a_save_and_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("表格.md");
    let raw = SAMPLE.replace("今天", "春<br />夏<BR/>秋");
    let encoded = |s: &str| format!("\u{feff}{}", s.replace('\n', "\r\n")).into_bytes();
    fs::write(&path, encoded(&raw)).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.click_and_settle(Role::Label, "春\n夏\n秋");
    assert_eq!(cell(&h), "春\n夏\n秋");
    let rect = h.get(Role::MultilineTextInput, "当前单元格").rect();
    h.click_at_and_settle((rect.x + 1., rect.bottom() - 8.));
    h.type_and_settle("初");
    let expected = raw.replace("秋", "初秋");
    assert_eq!(h.app.source(), expected);
    h.shortcut_and_settle(Shortcut::command('s'));
    assert_eq!(fs::read(&path).unwrap(), encoded(&expected));
    let mut h = Harness::new(Fenlune::start(Some(path)));
    h.settle();
    assert_eq!(h.app.source(), expected);
    select_view(&mut h, "阅读视图");
    h.get(Role::Label, "春\n夏\n初秋");
}

#[test]
fn shift_enter_keeps_empty_cells_and_repeated_breaks_in_the_same_row() {
    let mut h = draft(SAMPLE);
    h.click_and_settle(Role::Label, "日期");
    h.key_and_settle(Key::Enter);
    for _ in 0..2 {
        h.shortcut_and_settle(Shortcut::new(Key::Enter).shift());
    }
    assert_eq!(cell(&h), "\n\n");
    h.type_and_settle("第三行");
    assert_eq!(
        h.app.source(),
        SAMPLE.replace(" | | 12", " | <br><br>第三行| 12")
    );
    h.key_and_settle(Key::Tab);
    assert_eq!(cell(&h), "12");
    h.shortcut_and_settle(Shortcut::new(Key::Tab).shift());
    assert_eq!(cell(&h), "\n\n第三行");
}

#[test]
fn replacing_a_selection_across_breaks_preserves_surrounding_text_in_both_directions() {
    let source = SAMPLE.replace("今天", "春<br/>暑<BR />秋");
    for (start, end) in [(0, 1), (1, 0)] {
        let mut h = draft(&source);
        h.click_and_settle(Role::Label, "春\n暑\n秋");
        let rect = h.get(Role::MultilineTextInput, "当前单元格").rect();
        let points = [
            (rect.right() - 4., rect.y + 8.),
            (rect.x + 1., rect.bottom() - 8.),
        ];
        h.drag_at(points[start], points[end]);
        h.settle();
        h.type_and_settle("夏");
        assert_eq!(h.app.source(), SAMPLE.replace("今天", "春夏秋"));
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), source);
    }
}

#[test]
fn escaped_and_code_breaks_remain_literal_next_to_a_real_break() {
    let literal = r"`<br>` 和 \<br>";
    let source = SAMPLE.replace("今天", literal);
    let mut h = draft(&source);
    h.click_and_settle(Role::Label, "3");
    h.shortcut_and_settle(Shortcut::new(Key::Tab).shift());
    assert_eq!(cell(&h), literal);
    h.shortcut(Shortcut::new(Key::Enter).shift());
    h.type_and_settle("下一行");
    assert_eq!(cell(&h), format!("{literal}\n下一行"));
    assert_eq!(
        h.app.source(),
        source.replace(literal, &format!("{literal}<br>下一行"))
    );
}

#[test]
fn link_hit_testing_accounts_for_all_breaks_before_the_link() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("列表.md");
    let target = dir.path().join("目标.md");
    let source = SAMPLE.replace("今天", "春<br>夏<br />秋<br/>[冬](目标.md)");
    fs::write(&note, &source).unwrap();
    fs::write(&target, "冬至").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(note)));
    h.settle();
    h.click_and_settle(Role::Label, "3");
    h.shortcut_and_settle(Shortcut::new(Key::Tab).shift());
    let rect = h.get(Role::MultilineTextInput, "当前单元格").rect();
    h.hold_command(true);
    h.click_at((rect.x + 12., rect.bottom() - 10.));
    h.hold_command(false);
    h.settle();
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&target));
    assert_eq!(h.app.tabs.pages[0].document.source, source);
}
