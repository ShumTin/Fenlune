use std::fs;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::workflow::Flow;

use super::{choose_path, draft, folder_link, select_view};

fn edit_name(h: &mut Harness<Fenlune>, text: &str) {
    h.click(Role::TextInput, "文件名");
    h.key(Key::SelectAll);
    h.type_text(text);
    assert_eq!(h.get(Role::TextInput, "文件名").node.value(), Some(text));
}

#[test]
fn draft_name_commits_on_blur_and_survives_cancelling_the_save_picker() {
    let mut h = draft("正文");
    h.resize(960, 600);
    let field = h.get(Role::TextInput, "文件名").rect();
    let body = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(field.bottom() < body.y && (field.x - body.x).abs() < 1.);
    edit_name(&mut h, "六月.笔记");
    h.get(Role::Tab, "未命名");
    h.click(Role::MultilineTextInput, "当前段落");
    h.settle();
    h.get(Role::Tab, "六月.笔记");
    assert!(h.find(Role::Link, "六月.笔记").is_none());
    assert_eq!(h.app.tabs.current().document.source, "正文");
    assert!(h.app.tabs.current().document.path.is_none());
    assert!(h.output().file_dialog.is_none());
    h.shortcut(Shortcut::command('s'));
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(dialog.file_name.as_deref(), Some("六月.笔记.md"));
    choose_path(&mut h, vec![]);
    h.settle();
    assert_eq!(h.app.tabs.current().name(), "六月.笔记");
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "导出为 PDF");
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(dialog.file_name.as_deref(), Some("六月.笔记.pdf"));
    choose_path(&mut h, vec![]);
    h.settle();
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn opening_a_file_keeps_a_named_draft_without_body_text() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("已有.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 600);
    edit_name(&mut h, "待写的文章");
    h.shortcut(Shortcut::command('o'));
    choose_path(&mut h, vec![path]);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "原文");
    assert!(h.find(Role::Link, "待写的文章").is_none());
    h.click(Role::Tab, "待写的文章");
    h.settle();
    assert!(h.app.tabs.current().document.source.is_empty());
    assert!(h.app.tabs.current().document.path.is_none());
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[test]
fn renaming_a_saved_file_preserves_its_bytes_and_unsaved_edits() {
    let dir = tempdir().unwrap();
    let original = dir.path().join("旧名.一.MARKDOWN");
    let new = dir.path().join("新名.二.MARKDOWN");
    let bytes = "\u{feff}正文\r\n";
    fs::write(&original, bytes).unwrap();
    fs::write(dir.path().join("新稿.md"), "其他文件").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(original.clone())));
    h.resize(960, 600);
    h.shortcut(Shortcut::command('o').shift());
    choose_path(&mut h, vec![dir.path().to_owned()]);
    h.settle();
    assert!(folder_link(&h, "旧名.一.MARKDOWN").rect().y > folder_link(&h, "新稿.md").rect().y);
    h.key(Key::End);
    h.type_text("补充");
    assert_eq!(
        h.get(Role::TextInput, "文件名").node.value(),
        Some("旧名.一")
    );
    edit_name(&mut h, "新名.二");
    h.click(Role::MultilineTextInput, "当前段落");
    h.settle();
    assert!(!original.exists());
    assert_eq!(fs::read_to_string(&new).unwrap(), bytes);
    assert_eq!(h.app.tabs.current().document.source, "正文补充\n");
    assert!(h.app.tabs.current().document.dirty());
    assert!(h.find(Role::Link, "旧名.一.MARKDOWN").is_none());
    assert!(folder_link(&h, "新名.二.MARKDOWN").rect().y < folder_link(&h, "新稿.md").rect().y);
    assert_eq!(
        h.all(Role::Link)
            .iter()
            .filter(|link| link.name() == Some("新名.二.MARKDOWN"))
            .count(),
        2
    );
    h.get(Role::Tab, "新名.二.MARKDOWN");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(fs::read_to_string(&new).unwrap(), "\u{feff}正文补充\r\n");
    assert!(!original.exists());
}

#[test]
fn title_uses_its_own_ime_and_commits_before_switching_tabs_or_saving() {
    let mut h = draft("甲");
    h.shortcut(Shortcut::command('n'));
    h.type_text("乙");
    h.click(Role::TextInput, "文件名");
    h.key(Key::SelectAll);
    h.compose("yueguang");
    assert!(h.output().ime);
    h.type_text("月光");
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "甲");
    h.click(Role::Tab, "月光");
    assert_eq!(h.app.tabs.current().document.source, "乙");
    edit_name(&mut h, "新名字.md");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(
        h.output()
            .file_dialog
            .as_ref()
            .unwrap()
            .1
            .file_name
            .as_deref(),
        Some("新名字.md")
    );
    choose_path(&mut h, vec![]);
    assert_eq!(h.app.tabs.current().name(), "新名字");
}

#[test]
fn invalid_or_conflicting_names_never_replace_files() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("原稿.md");
    let existing = dir.path().join("已存在.md");
    fs::write(&file, "甲").unwrap();
    fs::write(&existing, "乙").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(file.clone())));
    for bad in ["已存在", "../目录", "CON", "   "] {
        edit_name(&mut h, bad);
        h.key(Key::Enter);
        h.settle();
        assert!(matches!(h.app.flow, Flow::Notice(_)), "{bad}");
        h.click(Role::Button, "知道了");
        h.settle();
        assert_eq!(h.app.tabs.current().name(), "原稿.md");
        assert_eq!(h.get(Role::TextInput, "文件名").node.value(), Some("原稿"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "甲");
        assert_eq!(fs::read_to_string(&existing).unwrap(), "乙");
    }
    fs::write(&file, "外部修改").unwrap();
    edit_name(&mut h, "新名称");
    h.key(Key::Enter);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(fs::read_to_string(file).unwrap(), "外部修改");
    assert!(!dir.path().join("新名称.md").exists());
}

#[test]
fn title_escapes_or_commits_without_inserting_text_in_any_view() {
    let mut h = draft("原文");
    for mode in ["即时", "阅读视图", "源码视图", "分栏模式"] {
        if mode != "即时" {
            select_view(&mut h, mode);
        }
        let before = h.app.tabs.current().name().to_owned();
        edit_name(&mut h, "放弃");
        h.key(Key::Escape);
        h.settle();
        assert_eq!(h.app.tabs.current().name(), before);
        edit_name(&mut h, mode);
        h.key(Key::Enter);
        h.settle();
        assert_eq!(h.app.tabs.current().name(), mode);
        assert_eq!(h.app.tabs.current().document.source, "原文");
    }
}

#[test]
fn escape_cancels_the_title_before_closing_find() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原件.md");
    fs::write(&path, "只读样本").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.resize(1000, 680);
    h.shortcut(Shortcut::command('f'));
    h.settle();
    h.type_text("查找词");
    h.settle();
    edit_name(&mut h, "取消这次改名");
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&path));
    assert_eq!(h.get(Role::TextInput, "文件名").node.value(), Some("原件"));
    assert_eq!(
        h.get(Role::TextInput, "查找内容").node.value(),
        Some("查找词")
    );
    h.key(Key::Escape);
    h.settle();
    assert!(h.find(Role::TextInput, "查找内容").is_none());
    assert_eq!(fs::read_to_string(path).unwrap(), "只读样本");
}

#[test]
fn editing_the_title_after_a_find_hit_leaves_the_body_untouched() {
    for mode in ["即时", "源码视图", "分栏模式"] {
        let mut h = draft("首段\n\n原文");
        h.resize(1000, 680);
        if mode != "即时" {
            select_view(&mut h, mode);
        }
        h.shortcut(Shortcut::command('f'));
        h.settle();
        h.type_text("原文");
        h.settle();
        h.get(Role::Label, "1/1");
        h.click(Role::TextInput, "文件名");
        h.settle();
        assert_eq!(h.focused().unwrap().name(), Some("文件名"), "{mode}");
        h.key(Key::SelectAll);
        h.type_text("新标题");
        h.key(Key::Enter);
        h.settle();
        assert_eq!(h.app.tabs.current().name(), "新标题", "{mode}");
        assert_eq!(
            h.app.tabs.current().document.source,
            "首段\n\n原文",
            "{mode}"
        );
        h.get(Role::Label, "1/1");
    }
}
