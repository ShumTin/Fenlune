use std::fs;
use std::path::PathBuf;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::workflow::Flow;

use super::draft;

fn drop_paths(h: &mut Harness<Fenlune>, paths: Vec<PathBuf>) {
    h.ctx.input.dropped = paths;
    h.frame();
    h.settle();
}

#[test]
fn dropping_markdown_opens_tabs_once_and_preserves_their_edits() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("初稿.md");
    let b = dir.path().join("复核.MARKDOWN");
    let c = dir.path().join("定稿.mdown");
    fs::write(&a, "甲").unwrap();
    fs::write(&b, "乙").unwrap();
    fs::write(&c, "丙").unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    drop_paths(&mut h, vec![a.clone(), b.clone(), c.clone()]);
    assert_eq!(h.app.tabs.pages.len(), 3);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&c));
    h.key(Key::End);
    h.type_text("续");
    h.settle();
    drop_paths(&mut h, vec![a, b, c.clone()]);
    assert_eq!(h.app.tabs.pages.len(), 3);
    assert_eq!(h.app.tabs.current().document.source, "丙续");
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(c).unwrap(), "丙");
}

#[test]
fn dropping_a_folder_in_a_narrow_window_reveals_files_without_opening_them() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("项目");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("目录里的笔记.md"), "正文").unwrap();
    fs::write(folder.join("无关.txt"), "其他").unwrap();
    let mut h = draft("未保存");
    h.resize(440, 580);
    drop_paths(&mut h, vec![folder.clone(), folder]);
    h.get(Role::Link, "项目");
    h.get(Role::Link, "目录里的笔记.md");
    assert!(h.find(Role::Link, "无关.txt").is_none());
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().document.source, "未保存");
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn drops_during_composition_or_a_close_prompt_cannot_switch_documents() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("第二篇.md");
    fs::write(&path, "第二篇").unwrap();
    let mut h = draft("一");
    h.compose("yue");
    drop_paths(&mut h, vec![path.clone()]);
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.ctx.input.preedit.clear();
    h.ctx.input.text.push('月');
    drop_paths(&mut h, vec![path.clone()]);
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.pages[0].document.source, "一月");
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    h.shortcut(Shortcut::command('w'));
    h.settle();
    drop_paths(&mut h, vec![path.clone()]);
    assert!(matches!(h.app.flow, Flow::Unsaved(_)));
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "一月");
    assert_eq!(fs::read_to_string(path).unwrap(), "第二篇");
}

#[test]
fn invalid_dropped_files_do_not_replace_the_draft_or_block_the_remaining_files() {
    let dir = tempdir().unwrap();
    let malformed = dir.path().join("损坏.md");
    let other = dir.path().join("其他.txt");
    let note = dir.path().join("正确.md");
    fs::write(&malformed, [0xff; 3]).unwrap();
    fs::write(&other, "忽略").unwrap();
    fs::write(&note, "新打开").unwrap();
    let mut h = draft("保留");
    drop_paths(&mut h, vec![malformed, other, note.clone()]);
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&note));
    assert!(
        matches!(&h.app.flow, Flow::Notice(text) if text.contains("损坏.md") && text.contains("UTF-8"))
    );
    h.click(Role::Button, "知道了");
    h.settle();
    assert_eq!(h.app.tabs.pages[0].document.source, "保留");
    assert_eq!(fs::read_to_string(note).unwrap(), "新打开");
}

#[test]
fn dropping_a_file_while_renaming_keeps_the_edit_local_to_the_name() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("原文.md");
    let other = dir.path().join("另一篇.md");
    fs::write(&note, "正文").unwrap();
    fs::write(&other, "其他").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(note.clone())));
    h.resize(1000, 700);
    h.settle();
    h.secondary_click(Role::Link, "原文.md");
    h.settle();
    h.click(Role::MenuItem, "重命名");
    h.settle();
    h.type_text("暂不改名");
    drop_paths(&mut h, vec![other]);
    assert_eq!(h.focused().unwrap().name(), Some("新文件名"));
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(fs::read_to_string(note).unwrap(), "正文");
}

#[test]
fn dropping_a_note_over_an_open_floating_sidebar_shows_the_new_document() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("正文.md");
    fs::write(&path, "刚拖入的内容").unwrap();
    let mut h = draft("草稿");
    h.resize(440, 530);
    h.click(Role::Button, "切换侧栏");
    h.settle();
    h.get(Role::Button, "最近打开");
    drop_paths(&mut h, vec![path]);
    assert_eq!(h.app.tabs.current().document.source, "刚拖入的内容");
    assert!(h.find(Role::Button, "最近打开").is_none());
    h.type_text("开头");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "开头刚拖入的内容");
}
