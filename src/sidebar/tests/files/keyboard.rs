use std::fs;

use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Element, Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::tests::{folder_link, select_view};
use crate::workflow::Flow;

use super::sidebar;

fn reach(h: &mut Harness<Fenlune>, link: &Element) {
    for _ in 0..48 {
        if h.focused().is_some_and(|item| item.id == link.id) {
            return;
        }
        h.key(Key::Tab);
        h.settle();
    }
    panic!("无法用 Tab 选中 {:?}", link.name());
}

fn open_actions(h: &mut Harness<Fenlune>) {
    h.shortcut(Shortcut::new(Key::F10).shift());
    h.settle();
}

fn key(h: &mut Harness<Fenlune>, value: Key) {
    h.key(value);
    h.settle();
}

#[test]
fn recent_actions_keep_the_original_focus_and_block_other_commands() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("仅键盘.md");
    fs::write(&note, "# 键盘").unwrap();
    let mut app = Fenlune::start(None);
    app.sidebar.opened(&note);
    let mut h = sidebar(app);
    let link = h.get(Role::Link, "仅键盘.md");
    reach(&mut h, &link);
    open_actions(&mut h);
    assert_eq!(h.focused().unwrap().name(), Some("打开"));
    h.get(Role::MenuItem, "从最近打开移除");
    h.shortcut(Shortcut::command('n'));
    h.settle();
    assert!(h.app.tabs.current().is_start());
    h.get(Role::MenuItem, "重命名");
    key(&mut h, Key::Escape);
    assert_eq!(h.focused().unwrap().id, link.id);
    open_actions(&mut h);
    key(&mut h, Key::Down);
    assert_eq!(h.focused().unwrap().name(), Some("重命名"));
    key(&mut h, Key::Enter);
    assert!(h.find(Role::Dialog, "重命名文件").is_none());
    h.get(Role::TextInput, "新文件名");
    h.type_text("取消");
    key(&mut h, Key::Escape);
    assert_eq!(h.focused().unwrap().id, link.id);
    open_actions(&mut h);
    key(&mut h, Key::Up);
    assert_eq!(h.focused().unwrap().name(), Some("删除"));
    key(&mut h, Key::Enter);
    h.get(Role::Dialog, "删除文件");
    key(&mut h, Key::Escape);
    assert_eq!(h.focused().unwrap().id, link.id);
    assert_eq!(fs::read_to_string(note).unwrap(), "# 键盘");
    assert!(h.app.tabs.current().is_start());
}

#[test]
fn binding_a_command_to_shift_f10_keeps_it_available() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{"new":"shift-f10"}}),
    );
    let mut app = Fenlune::start(None);
    app.restore_local(dir.path());
    app.sidebar.opened(&dir.path().join("文件.md"));
    let mut h = sidebar(app);
    let link = h.get(Role::Link, "文件.md");
    reach(&mut h, &link);
    open_actions(&mut h);
    assert!(!h.app.tabs.current().is_start());
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(h.all(Role::MenuItem).is_empty());
}

#[test]
fn folders_offer_creation_and_only_roots_offer_closing() {
    let dir = tempdir().unwrap();
    let project = dir.path().join("项目");
    let sub = project.join("小节");
    fs::create_dir_all(&sub).unwrap();
    let mut app = Fenlune::start(None);
    app.sidebar.add_folder(project.clone()).unwrap();
    let mut h = sidebar(app);
    let root = h.get(Role::Link, "项目");
    reach(&mut h, &root);
    open_actions(&mut h);
    h.get(Role::MenuItem, "关闭文件夹");
    assert!(h.find(Role::MenuItem, "删除").is_none());
    key(&mut h, Key::Escape);
    let child = h.get(Role::Link, "小节");
    reach(&mut h, &child);
    open_actions(&mut h);
    assert_eq!(h.all(Role::MenuItem).len(), 1);
    assert_eq!(h.focused().unwrap().name(), Some("新建文件"));
    key(&mut h, Key::Enter);
    let path = h.app.tabs.current().document.path.as_deref().unwrap();
    assert_eq!(path.parent(), Some(sub.as_path()));
    assert_eq!(fs::read(path).unwrap(), b"");
}

#[test]
fn floating_sidebar_keeps_keyboard_input_out_of_the_covered_document() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("小窗.md");
    fs::write(&path, "正文").unwrap();
    for view in [Some("源码视图"), None, Some("分栏模式")] {
        let mut h = sidebar(Fenlune::start(Some(path.clone())));
        if let Some(view) = view {
            select_view(&mut h, view);
        }
        h.resize(440, 300);
        h.settle();
        h.shortcut(Shortcut::command(Key::End));
        h.settle();
        h.click(Role::Button, "切换侧栏");
        h.move_to((360., 204.));
        h.settle();
        let link = h.get(Role::Link, "小窗.md");
        key(&mut h, Key::Tab);
        assert_eq!(h.app.tabs.current().document.source, "正文", "{view:?}");
        reach(&mut h, &link);
        key(&mut h, Key::F2);
        assert_eq!(h.focused().unwrap().name(), Some("新文件名"));
        key(&mut h, Key::Escape);
        assert_eq!(h.focused().unwrap().id, link.id);
        key(&mut h, Key::Escape);
        assert!(h.find(Role::Link, "小窗.md").is_none());
        h.type_text("继续");
        h.settle();
        assert_eq!(h.app.tabs.current().document.source, "正文继续", "{view:?}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "正文");
    }
}

#[test]
fn keyboard_in_a_narrow_sidebar_returns_to_the_same_link() {
    let dir = tempdir().unwrap();
    let name = "年末文稿 — 宽窄窗口和键盘操作验证.md";
    let path = dir.path().join(name);
    fs::write(&path, "未改动").unwrap();
    let mut app = Fenlune::start(None);
    app.sidebar.opened(&path);
    let mut h = sidebar(app);
    h.resize(440, 300);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    h.click(Role::Button, "切换侧栏");
    h.settle();
    let link = h.get(Role::Link, name);
    reach(&mut h, &link);
    open_actions(&mut h);
    key(&mut h, Key::Up);
    let last = h.get(Role::MenuItem, "删除");
    assert_eq!(h.focused().unwrap().id, last.id);
    assert!(last.rect().bottom() <= 300.);
    key(&mut h, Key::Enter);
    h.get(Role::Dialog, "删除文件");
    key(&mut h, Key::Escape);
    assert_eq!(h.focused().unwrap().id, link.id);
    assert_eq!(fs::read_to_string(path).unwrap(), "未改动");
}

#[test]
fn mouse_cancel_returns_to_text() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("稿件.md");
    fs::write(&note, "").unwrap();
    let mut h = sidebar(Fenlune::start(Some(note)));
    h.type_text("原文");
    super::menu(&mut h, "稿件.md", "重命名");
    key(&mut h, Key::Escape);
    h.type_text("继续");
    assert_eq!(h.app.tabs.current().document.source, "原文继续");
}

#[test]
fn same_named_folder_and_recent_files_keep_their_own_commands_and_paths() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("同名.md");
    let branch = dir.path().join("正文");
    fs::create_dir(&branch).unwrap();
    let second = branch.join("同名.md");
    fs::write(&first, "最近一篇").unwrap();
    fs::write(&second, "目录中的另一篇").unwrap();
    let mut app = Fenlune::start(None);
    app.sidebar.opened(&first);
    app.sidebar.add_folder(branch.clone()).unwrap();
    let mut h = sidebar(app);
    let link = folder_link(&h, "同名.md");
    reach(&mut h, &link);
    open_actions(&mut h);
    assert!(h.find(Role::MenuItem, "从最近打开移除").is_none());
    key(&mut h, Key::Down);
    key(&mut h, Key::Down);
    assert_eq!(h.key(Key::Enter).clipboard.as_deref(), second.to_str());
    h.settle();
    assert_eq!(h.focused().unwrap().id, link.id);
    open_actions(&mut h);
    key(&mut h, Key::Down);
    key(&mut h, Key::Enter);
    h.type_text("独立");
    key(&mut h, Key::Enter);
    assert_eq!(
        fs::read_to_string(branch.join("独立.md")).unwrap(),
        "目录中的另一篇"
    );
    assert_eq!(fs::read_to_string(&first).unwrap(), "最近一篇");
    assert_eq!(h.app.sidebar.recent.paths, [first]);
    assert!(h.app.tabs.current().is_start());
}

#[test]
fn f2_only_edits_the_focused_occurrence_and_esc_restores_its_focus() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("同一篇.md");
    fs::write(&path, "稿件").unwrap();
    let mut app = Fenlune::start(None);
    app.sidebar.opened(&path);
    app.sidebar.add_folder(dir.path().to_owned()).unwrap();
    let mut h = sidebar(app);
    let link = folder_link(&h, "同一篇.md");
    reach(&mut h, &link);
    h.shortcut(Shortcut::new(Key::F2));
    h.settle();
    let input = h.get(Role::TextInput, "新文件名");
    assert!((input.rect().y - link.rect().y).abs() < 3.);
    assert_eq!(h.focused().unwrap().id, input.id);
    assert!(h.get(Role::Link, "同一篇.md").rect().y < input.rect().y);
    h.shortcut(Shortcut::command('n'));
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.type_text("仅测试");
    key(&mut h, Key::Escape);
    assert_eq!(h.focused().unwrap().id, link.id);
    assert!(path.is_file());
    assert!(!dir.path().join("仅测试.md").exists());
    h.shortcut(Shortcut::new(Key::F2));
    h.settle();
    assert!(h.compose("xinmingcheng").ime);
    assert!(path.is_file());
    h.type_text("新名称");
    key(&mut h, Key::Enter);
    assert_eq!(h.focused().unwrap().id, folder_link(&h, "新名称.md").id);
    assert!(h.app.tabs.current().is_start());
    assert_eq!(
        fs::read_to_string(dir.path().join("新名称.md")).unwrap(),
        "稿件"
    );
}

#[test]
fn editing_and_composition_cannot_open_the_file_menu() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("组词.md");
    fs::write(&note, "原文").unwrap();
    let mut h = sidebar(Fenlune::start(Some(note.clone())));
    open_actions(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    h.compose("yue");
    open_actions(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.app.tabs.current().document.source, "原文");
    assert_eq!(fs::read_to_string(note).unwrap(), "原文");
}

#[test]
fn reordering_the_recent_list_cannot_retarget_an_open_menu() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("原位置.md");
    let other = dir.path().join("新位置.md");
    fs::write(&first, "保留").unwrap();
    fs::write(&other, "另一篇").unwrap();
    let mut app = Fenlune::start(None);
    app.sidebar.opened(&first);
    let mut h = sidebar(app);
    let link = h.get(Role::Link, "原位置.md");
    reach(&mut h, &link);
    open_actions(&mut h);
    h.app.sidebar.opened(&other);
    h.settle();
    key(&mut h, Key::Up);
    key(&mut h, Key::Up);
    assert_eq!(h.focused().unwrap().name(), Some("从最近打开移除"));
    key(&mut h, Key::Enter);
    assert_eq!(h.app.sidebar.recent.paths, [other]);
    assert_eq!(fs::read_to_string(first).unwrap(), "保留");
    assert!(h.app.tabs.current().is_start());
}

#[test]
fn escape_in_a_delete_confirmation_preserves_the_search() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("保留文稿.md");
    fs::write(&path, "保留内容").unwrap();
    let mut h = sidebar(Fenlune::start(Some(path.clone())));
    h.shortcut(Shortcut::command('f'));
    h.settle();
    super::menu(&mut h, "保留文稿.md", "删除");
    h.get(Role::Dialog, "删除文件");
    key(&mut h, Key::Escape);
    assert!(matches!(h.app.flow, Flow::Idle));
    h.get(Role::TextInput, "查找内容");
    assert_eq!(fs::read_to_string(path).unwrap(), "保留内容");
}

#[test]
fn escape_in_a_floating_sidebar_dismisses_innermost_control_first() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("窄窗.md");
    fs::write(&path, "正文").unwrap();
    let mut h = sidebar(Fenlune::start(Some(path.clone())));
    h.resize(520, 620);
    h.shortcut(Shortcut::command('f'));
    h.settle();
    h.type_text("正文");
    h.click(Role::Button, "切换侧栏");
    h.settle();
    super::menu(&mut h, "窄窗.md", "重命名");
    h.type_text("保留原件");
    key(&mut h, Key::Escape);
    assert!(h.find(Role::TextInput, "新文件名").is_none());
    h.get(Role::Link, "窄窗.md");
    key(&mut h, Key::Escape);
    assert!(h.find(Role::Link, "窄窗.md").is_none());
    assert_eq!(
        h.get(Role::TextInput, "查找内容").node.value(),
        Some("正文")
    );
    key(&mut h, Key::Escape);
    assert!(h.find(Role::TextInput, "查找内容").is_none());
    assert_eq!(fs::read_to_string(path).unwrap(), "正文");
}

#[test]
fn editing_a_sidebar_name_keeps_view_shortcuts_out_of_the_document() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("保留视图.md");
    fs::write(&path, "文章").unwrap();
    let mut h = sidebar(Fenlune::start(Some(path.clone())));
    let view = h.app.tabs.current().editor.view;
    super::menu(&mut h, "保留视图.md", "重命名");
    h.type_text("编辑中");
    h.shortcut(Shortcut::command('e'));
    h.settle();
    assert_eq!(h.app.tabs.current().editor.view, view);
    assert_eq!(h.focused().unwrap().name(), Some("新文件名"));
    key(&mut h, Key::Escape);
    assert_eq!(fs::read_to_string(path).unwrap(), "文章");
}
