use std::fs;
use std::path::PathBuf;

use cpui::{App, Key, Shortcut, Window};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use super::Fenlune;
use crate::workflow::Flow;

#[test]
fn composition_stays_in_source_until_committed() {
    let mut harness = Harness::new(Fenlune::default());
    let composing = harness.compose("yueguang");
    assert!(composing.ime && composing.ime_area.is_some());
    harness.shortcut(Shortcut::command('e'));
    assert!(!harness.app.read_only);
    assert!(harness.app.document.source.is_empty());

    harness.type_text("月光");
    harness.key(Key::Enter);
    harness.type_text("Moon 🌙");
    assert_eq!(harness.app.document.source, "月光\nMoon 🌙");
}

#[test]
fn read_only_round_trip_keeps_unicode_selection_and_undo_history() {
    let mut harness = Harness::new(Fenlune::default());
    harness.type_text("Moon 月光🌙");
    harness.shortcut(Shortcut::new(Key::Left).shift());
    harness.shortcut(Shortcut::new(Key::Left).shift());
    harness.shortcut(Shortcut::command('e'));
    harness.type_text("禁止写入");
    harness.key(Key::Backspace);
    assert_eq!(harness.app.document.source, "Moon 月光🌙");

    harness.shortcut(Shortcut::command('e'));
    assert_eq!(harness.key(Key::Copy).clipboard.as_deref(), Some("光🌙"));
    harness.key(Key::Undo);
    assert!(harness.app.document.source.is_empty());
    harness.key(Key::Redo);
    assert_eq!(harness.app.document.source, "Moon 月光🌙");
}

#[test]
fn resizing_and_clicking_back_to_source_restore_typing() {
    let mut harness = Harness::new(Fenlune::default());
    harness.type_text("第一行");
    let role = Role::MultilineTextInput;
    let before = harness.get(role, "Markdown 源码").rect();
    harness.click(Role::RadioButton, "只读");
    assert!(harness.app.read_only);
    harness.resize(400, 280);
    let after = harness.get(role, "Markdown 源码").rect();
    assert!(after.w < before.w && after.h < before.h);
    harness.click(Role::RadioButton, "源码");
    harness.key(Key::Enter);
    harness.type_text("第二行");
    assert_eq!(harness.app.document.source, "第一行\n第二行");
}

fn choose_path(h: &mut Harness<Fenlune>, paths: Vec<PathBuf>) {
    let id = h
        .output()
        .file_dialog
        .as_ref()
        .expect("应等待用户选择路径")
        .0;
    h.ctx.input.file_dialog = Some((id, paths));
    h.frame();
}

#[test]
fn cancelling_close_or_its_save_picker_keeps_the_draft() {
    let mut h = Harness::new(Fenlune::default());
    h.type_text("未命名草稿");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "取消");
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "保存");
    choose_path(&mut h, vec![]);
    assert!(!h.output().close_window);
    assert_eq!(h.app.document.source, "未命名草稿");
    assert!(h.app.document.dirty());
    assert!(h.app.document.path.is_none());
}

#[test]
fn bad_open_preserves_the_draft_even_after_choosing_discard() {
    let dir = tempdir().unwrap();
    let bad = dir.path().join("无效.md");
    fs::write(&bad, [0xff]).unwrap();
    let mut h = Harness::new(Fenlune::default());
    h.type_text("保留原文");
    h.shortcut(Shortcut::command('o'));
    choose_path(&mut h, vec![bad]);
    h.settle();
    h.click(Role::Button, "不保存");
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.document.source, "保留原文");
    assert!(h.app.document.dirty());
}

#[test]
fn save_then_new_writes_once_and_does_not_carry_undo_across_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("月光 草稿.md");
    let mut h = Harness::new(Fenlune::default());
    h.type_text("旧稿");
    h.shortcut(Shortcut::command('n'));
    h.settle();
    h.click(Role::Button, "保存");
    choose_path(&mut h, vec![path.clone()]);
    h.key(Key::Undo);
    assert_eq!(fs::read_to_string(path).unwrap(), "旧稿");
    assert!(h.app.document.source.is_empty());
    assert!(!h.app.document.dirty());
    assert!(h.app.document.path.is_none());
}

#[test]
fn external_change_blocks_save_before_close_until_a_copy_succeeds() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("已有文件.md");
    let copy = dir.path().join("副本.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.type_text("编辑");
    let local = h.app.document.source.clone();
    fs::write(&path, "外部更新").unwrap();
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "保存");
    h.settle();
    assert!(!h.output().close_window);
    assert!(h.app.document.dirty());
    h.click(Role::Button, "另存为…");
    choose_path(&mut h, vec![copy.clone()]);
    assert!(h.output().close_window);
    assert_eq!(fs::read_to_string(path).unwrap(), "外部更新");
    assert_eq!(fs::read_to_string(copy).unwrap(), local);
}

#[test]
fn mixed_endings_need_explicit_confirmation_and_undo_clears_dirty() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("混合.md");
    fs::write(&path, "甲\r\n乙\n").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.click(Role::Button, "知道了");
    h.settle();
    h.type_text("丙");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    h.key(Key::Escape);
    assert_eq!(fs::read_to_string(&path).unwrap(), "甲\r\n乙\n");
    h.settle();
    h.key(Key::Undo);
    assert!(!h.app.document.dirty());
    h.key(Key::Redo);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    h.click(Role::Button, "统一并保存");
    let saved = fs::read_to_string(path).unwrap();
    assert!(!saved.contains('\r') && saved.contains('丙'));
    assert_eq!(saved, h.app.document.source);
    assert!(h.app.close_requested(Window::MAIN));
}
