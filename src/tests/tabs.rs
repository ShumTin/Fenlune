use std::fs;
use std::path::Path;

use cpui::accesskit::Toggled;
use cpui::{App, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::editor::View;
use crate::style;
use crate::workflow::Flow;

use super::{change_body_size, choose_path, select_view};

fn open(h: &mut Harness<Fenlune>, path: &Path) {
    h.shortcut(Shortcut::command('o'));
    choose_path(h, vec![path.to_owned()]);
    h.settle();
}

fn close_all(h: &mut Harness<Fenlune>) {
    h.click(Role::Button, "所有文稿");
    h.settle();
    h.click(Role::MenuItem, "全部关闭");
    assert!(!h.output().close_window);
    h.settle();
}

#[test]
fn close_prompt_counts_only_affected_documents_and_groups_the_actions_in_order() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("甲");
    h.shortcut(Shortcut::command('n'));
    h.type_text("乙");
    h.shortcut(Shortcut::command('w'));
    h.settle();
    h.get(Role::Label, "未命名 2\n\n不保存将丢失以上 1 个文档的更改。");
    for save in ["保存", "全部保存"] {
        if save == "全部保存" {
            h.shortcut(Shortcut::command('n'));
            close_all(&mut h);
            h.get(
                Role::Label,
                "未命名\n未命名 2\n\n不保存将丢失以上 2 个文档的更改。",
            );
        }
        let cancel = h.get(Role::Button, "取消").rect();
        let discard = h.get(Role::Button, "不保存").rect();
        let confirm = h.get(Role::Button, save).rect();
        assert!(cancel.right() < discard.x && discard.right() < confirm.x);
        assert_eq!(cancel.y, confirm.y);
        h.click(Role::Button, "取消");
        h.settle();
    }
    assert_eq!(h.app.tabs.pages.len(), 3);
}

#[test]
fn close_prompt_lists_only_filenames_and_cancelling_does_not_write() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("粘贴测试.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.key(Key::End);
    h.type_text("修改");
    h.shortcut(Shortcut::command('w'));
    h.settle();
    h.get(
        Role::Label,
        "粘贴测试.md\n\n不保存将丢失以上 1 个文档的更改。",
    );
    h.click(Role::Button, "取消");
    h.shortcut(Shortcut::command('n'));
    h.type_text("另一篇");
    close_all(&mut h);
    h.get(
        Role::Label,
        "粘贴测试.md\n未命名\n\n不保存将丢失以上 2 个文档的更改。",
    );
    h.click(Role::Button, "取消");
    h.settle();
    assert_eq!(h.app.tabs.pages[0].document.source, "原文修改");
    assert_eq!(fs::read_to_string(&path).unwrap(), "原文");
}

fn tab_point(h: &Harness<Fenlune>, name: &str) -> (f32, f32) {
    let rect = h.get(Role::Tab, name).rect();
    (rect.x + 16., rect.y + rect.h * 0.5)
}

#[test]
fn drafts_keep_selections_undo_and_views_after_switching_and_collapsing() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    h.type_text("第一稿🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    let first = h.app.tabs.current().id;
    h.shortcut(Shortcut::command('n'));
    h.compose("diergao");
    h.type_text("第二稿");
    h.type_text("。");
    assert_eq!(h.app.tabs.current().document.source, "第二稿。");
    assert!(h.app.tabs.pages.iter().all(|tab| tab.document.dirty()));

    h.shortcut(Shortcut::command(Key::Tab));
    h.click(Role::Button, "切换侧栏");
    assert_eq!(h.app.tabs.current().id, first);
    assert_eq!(h.app.tabs.current().editor.view, View::Source);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    h.type_text("月");
    assert_eq!(h.app.tabs.current().document.source, "第一稿月");
    h.shortcut(Shortcut::command(Key::Tab).shift());
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "第二稿");
    h.click(Role::Tab, "未命名");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "第一稿🌙");
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, "第一稿月");
}

#[test]
fn same_filename_in_two_directories_keeps_distinct_targets_and_rejects_overwrite() {
    let dir = tempdir().unwrap();
    let sub = dir.path().join("另一篇");
    fs::create_dir(&sub).unwrap();
    let a = dir.path().join("日记.md");
    let b = sub.join("日记.md");
    fs::write(&a, "甲").unwrap();
    fs::write(&b, "乙").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    open(&mut h, &a);
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.key(Key::End);
    h.type_text("一");
    let first = h.app.tabs.current().id;
    open(&mut h, &b);
    h.key(Key::End);
    h.type_text("二");
    open(&mut h, &fs::canonicalize(&a).unwrap());
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().id, first);
    assert_eq!(h.app.tabs.current().document.source, "甲一");
    h.shortcut(Shortcut::command('s').shift());
    choose_path(&mut h, vec![fs::canonicalize(&b).unwrap()]);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(fs::read_to_string(&b).unwrap(), "乙");
    h.settle();
    h.click(Role::Button, "知道了");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(fs::read_to_string(&a).unwrap(), "甲一");
    assert!(!h.app.tabs.current().document.dirty());
    h.shortcut(Shortcut::command(Key::Tab));
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.current().document.source, "乙二");
}

#[test]
fn dragging_then_saving_and_middle_closing_a_background_tab_use_the_right_ids() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("甲.md");
    let b = dir.path().join("乙.md");
    fs::write(&a, "甲").unwrap();
    fs::write(&b, "乙").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(a.clone())));
    h.resize(1024, 680);
    h.key(Key::End);
    h.type_text("一");
    open(&mut h, &b);
    h.key(Key::End);
    h.type_text("二");
    let active = h.app.tabs.current().id;
    h.drag_at(tab_point(&h, "乙.md"), tab_point(&h, "甲.md"));
    h.settle();
    assert_eq!(h.app.tabs.pages[0].id, active);
    h.shortcut(Shortcut::command('s'));
    assert_eq!(fs::read_to_string(&b).unwrap(), "乙二");
    assert_eq!(fs::read_to_string(&a).unwrap(), "甲");
    h.middle_click_at(tab_point(&h, "甲.md"));
    h.settle();
    assert!(matches!(h.app.flow, Flow::Unsaved(_)));
    assert_eq!(h.app.tabs.current().id, active);
    h.click(Role::Button, "保存");
    h.settle();
    assert_eq!(fs::read_to_string(&a).unwrap(), "甲一");
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().id, active);
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "乙");
}

#[test]
fn background_close_uses_its_own_save_dialog_and_last_close_returns_to_start() {
    let dir = tempdir().unwrap();
    let copy = dir.path().join("后台草稿.md");
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("后台");
    h.click(Role::Button, "新建标签页");
    h.click(Role::Button, "新建文件");
    h.type_text("前台");
    h.click(Role::Button, "关闭 未命名");
    h.settle();
    h.click(Role::Button, "保存");
    choose_path(&mut h, vec![copy.clone()]);
    assert_eq!(fs::read_to_string(&copy).unwrap(), "后台");
    assert_eq!(h.app.tabs.current().document.source, "前台");
    assert!(h.app.tabs.current().document.path.is_none());
    h.shortcut(Shortcut::command('w'));
    h.settle();
    h.click(Role::Button, "不保存");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.get(Role::Tab, "新标签页");
    h.click(Role::Button, "新建文件");
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
    h.type_text("重新开始");
    assert_eq!(h.app.tabs.current().document.source, "重新开始");
}

#[test]
fn cancelling_the_second_save_on_quit_preserves_every_tab_and_the_first_write() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("第一篇.md");
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("甲");
    h.shortcut(Shortcut::command('n'));
    h.type_text("乙");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    choose_path(&mut h, vec![path.clone()]);
    choose_path(&mut h, vec![]);
    assert!(!h.output().close_window);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(fs::read_to_string(path).unwrap(), "甲");
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert!(!h.app.tabs.pages[0].document.dirty());
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.current().document.source, "乙");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "取消");
    h.type_text("继续");
    assert_eq!(h.app.tabs.current().document.source, "乙继续");
}

#[test]
fn unsaved_indicator_tracks_equal_length_edits_and_the_latest_save() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("笔记.md");
    fs::write(&path, "甲").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.get(Role::Label, "已保存");
    assert!(!h.app.tabs.current().info().dirty);
    h.shortcut(Shortcut::command('a'));
    h.type_text("乙");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "乙");
    assert!(h.app.tabs.current().info().dirty);
    h.get(Role::Label, "未保存");

    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "甲");
    assert!(!h.app.tabs.current().info().dirty);
    h.get(Role::Label, "已保存");
    h.key(Key::Redo);
    h.settle();
    assert!(h.app.tabs.current().info().dirty);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(fs::read_to_string(&path).unwrap(), "乙");
    assert!(!h.app.tabs.current().info().dirty);
    h.get(Role::Label, "已保存");

    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "甲");
    assert!(h.app.tabs.current().info().dirty);
    h.get(Role::Label, "未保存");
    h.key(Key::Redo);
    h.settle();
    assert!(!h.app.tabs.current().info().dirty);
    h.get(Role::Label, "已保存");
}

#[test]
fn save_all_handles_separate_mixed_endings_and_stops_at_an_external_conflict() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("甲.md");
    let b = dir.path().join("乙.md");
    fs::write(&a, "甲\r\n\n").unwrap();
    fs::write(&b, "乙\r\n").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(a.clone())));
    h.settle();
    h.click(Role::Button, "知道了");
    h.key(Key::End);
    h.type_text("一");
    open(&mut h, &b);
    h.key(Key::End);
    h.type_text("二");
    fs::write(&b, "外部修改").unwrap();
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    h.settle();
    h.click(Role::Button, "统一并保存");
    h.settle();
    assert!(!h.output().close_window);
    assert_eq!(fs::read_to_string(&a).unwrap(), "甲一\n\n");
    assert_eq!(fs::read_to_string(&b).unwrap(), "外部修改");
    assert!(matches!(h.app.flow, Flow::Conflict(..)));
    assert!(!h.app.tabs.pages[0].info().dirty);
    assert!(h.app.tabs.current().info().dirty);
    h.click(Role::Button, "取消");
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.current().document.source, "乙二\n");
}

#[test]
fn composition_blocks_every_document_switch_and_close() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("旧稿");
    h.shortcut(Shortcut::command('n'));
    let second = h.app.tabs.current().id;
    h.compose("yueguang");
    for key in [
        Shortcut::command(Key::Tab),
        Shortcut::command('n'),
        Shortcut::command('t'),
        Shortcut::command('w'),
        Shortcut::command('o'),
    ] {
        h.shortcut(key);
        assert!(matches!(h.app.flow, Flow::Idle));
        assert_eq!(h.app.tabs.current().id, second);
    }
    assert!(!h.app.close_requested(Window::MAIN));
    h.type_text("月光");
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.source, "月光");
}

fn commit_with_shortcut(h: &mut Harness<Fenlune>, shortcut: Shortcut) {
    h.compose("yueguang");
    // Windows 可能在下一次重绘前连续送达上屏文字和快捷键。
    h.ctx.input.preedit.clear();
    h.ctx.input.text.push_str("月光");
    h.shortcut(shortcut);
}

#[test]
fn live_commit_and_save_in_one_frame_write_the_new_text_once() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("同时保存.md");
    fs::write(&path, "# 夜色\r\n\r\n正文🌙").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.key(Key::End);
    commit_with_shortcut(&mut h, Shortcut::command('s'));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "# 夜色月光\r\n\r\n正文🌙"
    );
    assert_eq!(h.app.tabs.current().document.source, "# 夜色月光\n\n正文🌙");
    assert!(!h.app.tabs.current().document.dirty());
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "# 夜色\n\n正文🌙");
}

#[test]
fn live_commit_and_close_in_one_frame_keep_the_draft_until_confirmed() {
    let mut h = Harness::new(Fenlune::with_draft());
    let id = h.app.tabs.current().id;
    commit_with_shortcut(&mut h, Shortcut::command('w'));
    h.settle();
    assert!(matches!(h.app.flow, Flow::Unsaved(_)));
    h.click(Role::Button, "取消");
    h.type_text("🌙");
    assert_eq!(h.app.tabs.current().id, id);
    assert_eq!(h.app.tabs.current().document.source, "月光🌙");
}

#[test]
fn live_commit_and_switch_in_one_frame_keep_history_in_the_original_tab() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("另一篇");
    h.shortcut(Shortcut::command('n'));
    commit_with_shortcut(&mut h, Shortcut::command(Key::Tab));
    assert_eq!(h.app.tabs.current().document.source, "另一篇");
    h.shortcut(Shortcut::command(Key::Tab));
    assert_eq!(h.app.tabs.current().document.source, "月光");
    assert_eq!(h.app.tabs.current().characters, 2);
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn live_commit_and_read_in_one_frame_render_the_new_text() {
    let mut h = Harness::new(Fenlune::with_draft());
    commit_with_shortcut(&mut h, Shortcut::command('e'));
    assert_eq!(h.app.tabs.current().editor.view, View::Read);
    assert_eq!(h.app.tabs.current().document.source, "月光");
    h.get(Role::Label, "月光");
}

#[test]
fn live_commit_and_mouse_press_in_one_frame_keep_text_in_the_original_tab() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("另一篇");
    h.shortcut(Shortcut::command('n'));
    let id = h.app.tabs.current().id;
    h.compose("yueguang");
    h.ctx.input.preedit.clear();
    h.ctx.input.text.push_str("月光");
    h.click(Role::Tab, "未命名");
    assert_eq!(h.app.tabs.get(id).unwrap().document.source, "月光");
    assert_eq!(h.app.tabs.pages[0].document.source, "另一篇");
}

#[test]
fn live_commit_and_read_button_in_one_frame_render_the_new_text() {
    let mut h = Harness::new(Fenlune::with_draft());
    let target = h.get(Role::Button, "阅读视图").center();
    h.ctx.input.text.push_str("月光");
    h.ctx.input.pointer = Some(target);
    h.ctx.input.pressed = true;
    h.ctx.input.released = true;
    h.frame();
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "月光");
    assert_eq!(h.app.tabs.current().editor.view, View::Read);
    h.get(Role::Label, "月光");
}

#[test]
fn live_commit_and_save_as_in_one_frame_keep_text_after_cancelling() {
    let mut h = Harness::new(Fenlune::with_draft());
    commit_with_shortcut(&mut h, Shortcut::command('s').shift());
    assert!(matches!(h.app.flow, Flow::Picking(_)));
    choose_path(&mut h, vec![]);
    h.settle();
    assert!(h.app.tabs.current().document.path.is_none());
    assert!(h.app.tabs.current().document.dirty());
    h.type_text("🌙");
    assert_eq!(h.app.tabs.current().document.source, "月光🌙");
}

#[test]
fn window_close_checks_the_text_still_waiting_for_the_next_redraw() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.ctx.input.text.push_str("月光");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    assert!(!h.output().close_window);
    assert!(matches!(h.app.flow, Flow::Unsaved(_)));
    h.click(Role::Button, "取消");
    assert_eq!(h.app.tabs.current().document.source, "月光");
}

#[test]
fn backspace_before_the_read_shortcut_is_applied_to_the_draft() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("月光");
    h.ctx.input.push_key(Key::Backspace);
    h.shortcut(Shortcut::command('e'));
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "月");
    h.get(Role::Label, "月");
}

#[test]
fn live_save_waits_for_text_after_a_line_break() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("换行.md");
    fs::write(&path, "前文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.key(Key::End);
    h.ctx.input.push_key(Key::Enter);
    h.ctx.input.text.push_str("月光");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "前文\n月光");
    assert_eq!(fs::read_to_string(path).unwrap(), "前文\n月光");
}

#[test]
fn f11_keeps_the_document_controls_visible_and_the_editor_active() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("正文");
    assert!(h.find(Role::Button, "专注模式").is_none());
    h.shortcut(Shortcut::new(Key::F11));
    h.settle();
    h.get(Role::Button, "所有文稿");
    h.get(Role::Tab, "大纲");
    h.get(Role::Button, "阅读视图");
    h.get(Role::Label, "未保存");
    h.type_text("。");
    assert_eq!(h.app.tabs.current().document.source, "正文。");
}

#[test]
fn narrow_navigation_preserves_the_selection_and_document_history() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("甲\n🌙乙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.resize(440, 300);
    h.click(Role::Button, "切换侧栏");
    h.settle();
    h.get(Role::Tab, "大纲");
    h.key(Key::Escape);
    h.settle();
    assert!(h.find(Role::Tab, "大纲").is_none());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("乙"));
    assert_eq!(h.app.tabs.current().characters, 3);
    assert_eq!(h.app.tabs.current().position("甲\n🌙".len()), (2, 2));
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn narrow_dropdown_reveals_an_offscreen_tab_and_close_works_independently() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    let first = h.app.tabs.current().id;
    for _ in 0..10 {
        h.shortcut(Shortcut::command('n'));
    }
    h.settle();
    let left = h.get(Role::Button, "切换侧栏").rect().right();
    let right = h.get(Role::Button, "新建标签页").rect().x;
    let last = h.get(Role::Tab, "未命名 11").rect();
    assert!(last.x > left && last.right() < right, "{last:?}");
    h.click(Role::Button, "所有文稿");
    h.settle();
    h.click(Role::MenuItemRadio, "未命名");
    h.settle();
    assert_eq!(h.app.tabs.current().id, first);
    assert!(h.find(Role::MenuItemRadio, "未命名").is_none());
    let rect = h.get(Role::Tab, "未命名").rect();
    assert!(rect.x > left && rect.right() < right, "{rect:?}");
    h.click(Role::Button, "关闭 未命名");
    assert!(h.app.tabs.get(first).is_none());
    assert_eq!(h.app.tabs.pages.len(), 10);
    h.click(Role::Button, "所有文稿");
    h.settle();
    let header = h.get(Role::MenuItem, "全部关闭").rect();
    let point = h.get(Role::MenuItemRadio, "未命名 2").center();
    h.scroll_at(point, 0., 400.);
    h.settle();
    assert!(h.get(Role::MenuItemRadio, "未命名 11").rect().bottom() <= 300.);
    assert_eq!(h.get(Role::MenuItem, "全部关闭").rect(), header);
    h.click(Role::MenuItem, "全部关闭");
    assert!(!h.output().close_window);
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert!(matches!(h.app.flow, Flow::Idle));
    h.click(Role::Button, "新建文件");
    h.type_text("新页");
    assert_eq!(h.app.tabs.current().document.source, "新页");
}

#[test]
fn tab_menu_checks_only_the_current_document_and_switches_with_the_keyboard() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.shortcut(Shortcut::command('n'));
    for current in ["未命名 2", "未命名"] {
        h.click(Role::Button, "所有文稿");
        h.settle();
        let close = h.get(Role::MenuItem, "全部关闭").rect();
        let items = h.all(Role::MenuItemRadio);
        assert_eq!(items.len(), 2);
        for item in items {
            assert!(item.rect().y > close.bottom());
            assert_eq!(
                item.node.toggled(),
                Some(Toggled::from(item.name() == Some(current)))
            );
        }
        h.key(Key::Down);
        h.key(Key::Down);
        h.key(Key::Enter);
        h.settle();
        assert!(h.all(Role::MenuItemRadio).is_empty());
        assert_eq!(h.app.tabs.pages.len(), 2);
        assert_eq!(h.app.tabs.current().name(), "未命名");
    }
}

#[test]
fn close_all_can_cancel_or_discard_without_changing_the_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原稿.md");
    fs::write(&path, "原稿").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.type_text("修改");
    h.shortcut(Shortcut::command('n'));
    let active = h.app.tabs.current().id;
    close_all(&mut h);
    h.click(Role::Button, "取消");
    h.settle();
    assert_eq!(h.app.tabs.current().id, active);
    assert_eq!(h.app.tabs.pages[0].document.source, "修改原稿");
    close_all(&mut h);
    h.click(Role::Button, "不保存");
    assert!(!h.output().close_window);
    h.settle();
    assert_eq!(fs::read_to_string(path).unwrap(), "原稿");
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert!(h.app.tabs.get(active).is_none());
    h.click(Role::Button, "新建文件");
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn close_all_keeps_every_tab_until_the_last_save_finishes() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("甲.md");
    let second = dir.path().join("乙.md");
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("甲稿");
    h.shortcut(Shortcut::command('n'));
    h.type_text("乙稿");
    close_all(&mut h);
    h.click(Role::Button, "全部保存");
    choose_path(&mut h, vec![first.clone()]);
    choose_path(&mut h, vec![]);
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(fs::read_to_string(&first).unwrap(), "甲稿");
    assert_eq!(h.app.tabs.current().document.source, "乙稿");
    h.type_text("续");
    h.shortcut(Shortcut::command(Key::Tab));
    h.key(Key::End);
    h.type_text("改");
    close_all(&mut h);
    h.click(Role::Button, "全部保存");
    assert_eq!(fs::read_to_string(first).unwrap(), "甲稿改");
    choose_path(&mut h, vec![second.clone()]);
    assert!(!h.output().close_window);
    h.settle();
    assert_eq!(fs::read_to_string(second).unwrap(), "乙稿续");
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert!(h.app.tabs.current().document.path.is_none());
    assert!(h.app.tabs.current().document.source.is_empty());
    h.click(Role::Button, "新建文件");
    h.type_text("再写");
    assert_eq!(h.app.tabs.current().document.source, "再写");
}

#[test]
fn successful_save_all_closes_only_after_both_paths_are_written() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("甲.md");
    let second = dir.path().join("乙.md");
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("第一份🌙");
    h.shortcut(Shortcut::command('n'));
    h.type_text("第二份");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    choose_path(&mut h, vec![first.clone()]);
    assert!(!h.output().close_window);
    choose_path(&mut h, vec![second.clone()]);
    assert!(h.output().close_window);
    assert_eq!(fs::read_to_string(first).unwrap(), "第一份🌙");
    assert_eq!(fs::read_to_string(second).unwrap(), "第二份");
}

#[test]
fn failed_save_all_keeps_unsaved_tabs_without_writing_later_files() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("未保存草稿");
    let original = dir.path().join("原稿.md");
    fs::write(&original, "原文").unwrap();
    open(&mut h, &original);
    h.type_text("新");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    choose_path(&mut h, vec![dir.path().join("不存在").join("草稿.md")]);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert!(!h.output().close_window);
    assert!(h.app.tabs.pages.iter().all(|t| t.document.dirty()));
    assert_eq!(fs::read_to_string(original).unwrap(), "原文");
    assert_eq!(h.app.tabs.current().document.source, "新原文");
}

#[test]
fn opening_after_undo_does_not_destroy_the_redo_history_of_a_blank_page() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("书稿.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("可以重做");
    h.key(Key::Undo);
    open(&mut h, &path);
    h.shortcut(Shortcut::command(Key::Tab));
    h.key(Key::Redo);
    assert_eq!(h.app.tabs.current().document.source, "可以重做");
}

#[test]
fn settings_and_theme_preserve_the_selected_text_and_resume_typing() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.ctx
        .set_themes(crate::style::light(), crate::style::dark());
    h.type_text("第一稿🌙");
    h.shortcut(Shortcut::new(Key::Left).shift());
    change_body_size(&mut h, 1);
    h.click(Role::Button, "切换侧栏");
    h.settle();
    h.ctx.set_appearance(cpui::Appearance::Dark);
    h.settle();
    assert!(h.ctx.theme().is_dark());
    h.type_text("。");
    assert_eq!(h.app.tabs.current().document.source, "第一稿。");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "第一稿🌙");
}

#[test]
fn conflict_copy_during_bulk_save_stops_before_the_next_write() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("首篇.md");
    let second = dir.path().join("后篇.md");
    let copy = dir.path().join("首篇副本.md");
    fs::write(&first, "甲").unwrap();
    fs::write(&second, "乙").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(first.clone())));
    h.type_text("新");
    open(&mut h, &second);
    h.type_text("改");
    fs::write(&first, "外部修改").unwrap();
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    h.settle();
    h.click(Role::Button, "另存为…");
    choose_path(&mut h, vec![copy.clone()]);
    assert!(!h.output().close_window);
    assert_eq!(fs::read_to_string(first).unwrap(), "外部修改");
    assert_eq!(fs::read_to_string(copy).unwrap(), "新甲");
    assert_eq!(fs::read_to_string(second).unwrap(), "乙");
    assert_eq!(h.app.tabs.current().document.source, "改乙");
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn caption_new_document_starts_writing_and_keeps_the_previous_draft() {
    let mut h = Harness::new(Fenlune::default());
    h.resize(960, 680);
    h.settle();
    let new = h.get(Role::Button, "新建文稿");
    assert_eq!(new.node.description(), Some("新建  Ctrl+N"));
    assert!(h.get(Role::Button, "保存当前文稿").node.is_disabled());
    h.click(Role::Button, "新建文稿");
    h.type_text("第一篇");
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert!(!h.get(Role::Button, "保存当前文稿").node.is_disabled());
    h.click(Role::Button, "新建文稿");
    h.type_text("第二篇");
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.source, "第二篇");
    assert!(h.app.tabs.current().document.path.is_none());
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "第一篇");
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn hidden_sidebar_leaves_only_the_toggle_and_settings_and_reclaims_tab_space() {
    for width in [960, 600, 440] {
        for app in [Fenlune::default(), Fenlune::with_draft()] {
            let mut h = Harness::with(Setup::new().size(width, 540), app);
            let name = h.app.tabs.current().name().to_string();
            if width == 960 {
                h.click(Role::Button, "切换侧栏");
                h.settle();
            }
            for label in [
                "文件",
                "新建文稿",
                "打开文稿",
                "保存当前文稿",
                "Fenlune 回收站",
                "切换到深色",
                "切换到浅色",
            ] {
                assert!(h.find(Role::Button, label).is_none(), "{width} {label}");
            }
            assert!(h.find(Role::Tab, "文件").is_none());
            let toggle = h.get(Role::Button, "切换侧栏").rect();
            let tab = h.get(Role::Tab, &name).rect();
            let settings = h.get(Role::Button, "设置").rect();
            assert!(toggle.w >= 30. && toggle.h >= 30.);
            assert!(
                (0.0..=toggle.w / 2.).contains(&(tab.x - toggle.right())),
                "{width} {toggle:?} {tab:?}"
            );
            assert!(settings.x < 20. && settings.y > 480.);
            h.click(Role::Button, "切换侧栏");
            h.settle();
            h.get(Role::Button, "文件");
            h.get(Role::Tab, "文件");
            h.get(Role::Button, "Fenlune 回收站");
            h.click(Role::Button, "切换侧栏");
            h.settle();
            assert!(h.find(Role::Button, "文件").is_none());
        }
    }
}

#[test]
fn caption_places_new_before_open_and_keeps_file_actions_inside_the_sidebar() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(960, 540).theme(theme);
        let mut h = Harness::with(setup, Fenlune::with_draft());
        let divider = h.get(Role::Splitter, "侧栏宽度").center();
        h.drag_at(divider, (110., divider.1));
        h.settle();
        let edge = h.get(Role::Splitter, "侧栏宽度").center().0;
        for (width, limit) in [(960, edge), (600, 194.)] {
            h.resize(width, 540);
            if width == 600 {
                h.click(Role::Button, "切换侧栏");
            }
            for scale in [1., 1.5, 2.] {
                h.ctx.set_text_scale(TextScale::Fixed(scale));
                h.settle();
                let mut right = 0.;
                for label in ["文件", "新建文稿", "打开文稿", "保存当前文稿", "切换侧栏"]
                {
                    let rect = h.get(Role::Button, label).rect();
                    assert!(
                        rect.x >= right && rect.right() <= limit && rect.w >= 24.,
                        "{label} {scale} {rect:?} {limit}"
                    );
                    right = rect.right();
                }
                for label in ["设置", "Fenlune 回收站"] {
                    let rect = h.get(Role::Button, label).rect();
                    assert!(
                        rect.bottom() <= 540. && rect.h >= 24.,
                        "{label} {scale} {rect:?}"
                    );
                }
            }
        }
        h.resize(440, 300);
        h.settle();
        assert!(h.find(Role::Button, "打开文稿").is_none());
        assert!(h.find(Role::Button, "新建文稿").is_none());
        h.click(Role::Button, "文件");
        h.settle();
        h.click(Role::MenuItem, "新建");
        h.settle();
        assert_eq!(h.app.tabs.pages.len(), 2);
        assert!(h.find(Role::Tab, "文件").is_none());
    }
}

#[test]
fn file_shortcuts_leave_room_inside_the_hovered_row() {
    for scale in [1., 1.25, 1.5] {
        let setup = Setup::new().size(440, 540).scale(1.).theme(style::light());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.click(Role::Button, "切换侧栏");
        h.settle();
        h.click(Role::Button, "文件");
        h.settle();
        for label in ["打开文件夹…", "另存为…"] {
            h.hover(Role::MenuItem, label);
            h.settle();
            let row = h.get(Role::MenuItem, label).rect();
            let frame = h.snapshot();
            let width = frame.width as usize;
            let right = row.right() as usize;
            assert!(right < width && row.bottom() <= frame.height as f32);
            // 快捷键应可见，最后一个字母和悬停底色右边缘之间仍有留白。
            let end = (right - 32..right)
                .rev()
                .find(|x| {
                    (row.y as usize..row.bottom() as usize)
                        .any(|y| frame.pixels[y * width + x] & 255 < 195)
                })
                .unwrap();
            assert!(
                right - end >= 6,
                "{label} × {scale}，右边距为 {}",
                right - end
            );
        }
    }
}

#[test]
fn file_menu_opens_a_document_at_minimum_width_and_keeps_the_draft() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("外出笔记.md");
    fs::write(&path, "带伞").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    h.type_text("随手记");
    h.click(Role::Button, "切换侧栏");
    h.settle();
    h.click(Role::Button, "文件");
    h.settle();
    let open_item = h.get(Role::MenuItem, "打开…").rect();
    assert!(open_item.bottom() <= 300.);
    h.click(Role::MenuItem, "打开…");
    choose_path(&mut h, vec![path]);
    assert_eq!(h.app.tabs.current().document.source, "带伞");
    h.shortcut(Shortcut::command(Key::Tab));
    assert_eq!(h.app.tabs.current().document.source, "随手记");
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn the_save_prompt_keeps_every_choice_visible_with_large_text() {
    let mut h = Harness::with(
        Setup::new()
            .size(440, 300)
            .fonts(style::fonts())
            .theme(style::light()),
        Fenlune::with_draft(),
    );
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    for _ in 0..5 {
        h.type_text("待保存的内容");
        h.shortcut(Shortcut::command('n'));
    }
    h.settle();
    close_all(&mut h);
    h.settle();
    let dialog = h.get(Role::Dialog, "关闭所有标签页前保存？").rect();
    for action in ["取消", "不保存", "全部保存"] {
        let button = h.get(Role::Button, action).rect();
        assert_eq!(dialog.intersect(button), button, "{dialog:?} {action}");
        assert!(button.bottom() < 300.);
    }
    h.click(Role::Button, "取消");
    h.settle();
    assert_eq!(
        h.app
            .tabs
            .pages
            .iter()
            .filter(|t| t.document.dirty())
            .count(),
        5
    );
}

#[test]
fn duplicate_names_are_distinguishable_in_the_tab_list_and_before_discarding() {
    let dir = tempdir().unwrap();
    let base = dir.path();
    let a = Path::new("一月").join("草稿").join("日记.md");
    let b = Path::new("二月").join("草稿").join("日记.md");
    let mut h = Harness::new(Fenlune::with_draft());
    for name in [&a, &b] {
        let path = base.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "原文").unwrap();
        open(&mut h, &path);
        h.type_text("补充");
        h.settle();
    }
    h.click(Role::Button, "所有文稿");
    h.settle();
    for name in [&a, &b] {
        let choice = h.get(Role::MenuItemRadio, name.to_str().unwrap());
        assert_eq!(choice.node.description(), base.join(name).to_str());
    }
    h.click(Role::MenuItemRadio, a.to_str().unwrap());
    h.settle();
    assert_eq!(h.app.tabs.current().document.path, Some(base.join(&a)));
    h.shortcut(Shortcut::command('w'));
    h.settle();
    h.get(
        Role::Label,
        &format!("{}\n\n不保存将丢失以上 1 个文档的更改。", a.display()),
    );
    h.click(Role::Button, "取消");
    h.settle();
    close_all(&mut h);
    h.settle();
    h.get(
        Role::Label,
        &format!(
            "{}\n{}\n\n不保存将丢失以上 2 个文档的更改。",
            a.display(),
            b.display()
        ),
    );
    h.click(Role::Button, "取消");
    h.settle();
    for name in [&a, &b] {
        assert_eq!(fs::read_to_string(base.join(name)).unwrap(), "原文");
    }
    assert!(h.app.tabs.pages.iter().all(|tab| tab.document.dirty()));
}
