use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::file::trash::DeleteMethod;
use crate::style;
use crate::tests::{folder_link, select_view};
use crate::workflow::Flow;

mod keyboard;
mod trash;

fn menu(h: &mut Harness<Fenlune>, label: &str, action: &str) {
    h.secondary_click(Role::Link, label);
    h.settle();
    h.click(Role::MenuItem, action);
    h.settle();
}

fn sidebar(app: Fenlune) -> Harness<Fenlune> {
    let setup = Setup::new()
        .size(1024, 760)
        .fonts(style::fonts())
        .theme(style::light());
    let mut h = Harness::with(setup, app);
    h.settle();
    h
}

fn wait_for_files(h: &mut Harness<Fenlune>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while matches!(h.app.flow, Flow::FileTask(_)) {
        assert!(Instant::now() < deadline, "文件操作未结束");
        h.frame();
    }
    // 文件选择器请求只在进入 Picking 的这一帧输出。
    if !matches!(h.app.flow, Flow::Picking(_)) {
        h.settle();
    }
}

#[test]
fn fenlune_trash_preserves_duplicate_names_bytes_and_unrelated_tabs() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let trash = data.join("trash");
    let old = root.path().join("日记.md");
    let other = root.path().join("正在写.md");
    let bytes = b"\xef\xbb\xbf# First\r\n";
    fs::write(&old, bytes).unwrap();
    fs::write(&other, "第二篇").unwrap();
    let mut app = Fenlune::start(Some(old.clone()));
    app.restore_local(&data);
    app.tabs.trash.method = DeleteMethod::Fenlune;
    app.open(other.clone());
    app.sidebar.add_folder(root.path().to_owned()).unwrap();
    fs::write(trash.join("日记.md"), "同名").unwrap();
    fs::write(trash.join("日记 (2).md"), "又一篇").unwrap();
    let mut h = sidebar(app);
    h.type_text("补充内容");
    h.settle();
    let source = h.app.tabs.current().document.source.clone();
    let link = folder_link(&h, "日记.md");
    h.secondary_click_at(link.center());
    h.settle();
    h.click(Role::MenuItem, "删除");
    h.settle();
    assert!(old.is_file());
    h.click(Role::Button, "删除");
    wait_for_files(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(!old.exists());
    assert_eq!(fs::read(trash.join("日记 (3).md")).unwrap(), bytes);
    assert_eq!(fs::read_to_string(trash.join("日记.md")).unwrap(), "同名");
    assert_eq!(
        fs::read_to_string(trash.join("日记 (2).md")).unwrap(),
        "又一篇"
    );
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().document.source, source);
    assert!(h.app.tabs.current().document.dirty());
    assert!(h.find(Role::Link, "日记.md").is_none());
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::Fenlune);
    let mut restored = Fenlune::default();
    restored.restore_local(&data);
    assert_eq!(restored.sidebar.recent.paths, [other]);
}

#[test]
fn permanent_delete_only_removes_the_confirmed_test_file() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let path = root.path().join("临时样本.md");
    let assets = root.path().join("临时样本.assets");
    fs::create_dir(&assets).unwrap();
    fs::write(assets.join("图片.png"), [1, 2, 3]).unwrap();
    fs::write(&path, "仅用于永久删除测试").unwrap();
    let mut app = Fenlune::start(Some(path.clone()));
    app.restore_local(&data);
    app.tabs.trash.method = DeleteMethod::Permanent;
    let mut h = sidebar(app);
    menu(&mut h, "临时样本.md", "删除");
    h.get(Role::Dialog, "永久删除文件");
    assert!(path.is_file());
    h.click(Role::Button, "确认永久删除");
    wait_for_files(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(!path.exists());
    assert!(h.app.tabs.current().is_start());
    assert!(h.app.sidebar.recent.paths.is_empty());
    assert!(data.join("trash").read_dir().unwrap().next().is_none());
    assert_eq!(fs::read(assets.join("图片.png")).unwrap(), [1, 2, 3]);
}

#[test]
fn unavailable_trash_and_changed_files_leave_the_original_tab_and_record() {
    let root = tempdir().unwrap();
    let path = root.path().join("外部修改.md");
    fs::write(&path, "原文").unwrap();
    let mut app = Fenlune::start(Some(path.clone()));
    app.restore_local(root.path());
    app.tabs.trash.method = DeleteMethod::Fenlune;
    app.tabs.trash.directory = Some(root.path().join("已移动的目录"));
    let mut h = sidebar(app);
    menu(&mut h, "外部修改.md", "删除");
    h.click(Role::CheckBox, "不再询问");
    h.settle();
    h.click(Role::Button, "删除");
    wait_for_files(&mut h);
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("目录不可用")));
    assert_eq!(fs::read_to_string(&path).unwrap(), "原文");
    assert!(h.app.tabs.trash.confirm);
    h.click(Role::Button, "知道了");
    h.settle();
    h.app.tabs.trash.method = DeleteMethod::Permanent;
    menu(&mut h, "外部修改.md", "删除");
    h.get(Role::Dialog, "永久删除文件");
    fs::write(&path, "修改版").unwrap();
    h.click(Role::Button, "确认永久删除");
    wait_for_files(&mut h);
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("已更改")));
    assert_eq!(fs::read_to_string(&path).unwrap(), "修改版");
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&path));
    assert_eq!(h.app.sidebar.recent.paths, [path]);
}

#[test]
fn recent_menu_targets_the_clicked_path_and_forget_only_removes_the_record() {
    let root = tempdir().unwrap();
    let path = root.path().join("侧栏.md");
    let note = root.path().join("正文.md");
    fs::write(&path, "保留").unwrap();
    fs::write(&note, "正在编辑").unwrap();
    let mut app = Fenlune::start(Some(path.clone()));
    app.restore_local(root.path());
    app.open(note.clone());
    let mut h = sidebar(app);
    h.secondary_click(Role::Link, "侧栏.md");
    h.settle();
    for action in [
        "打开",
        "重命名",
        "复制路径",
        "在资源管理器中显示",
        "从最近打开移除",
        "删除",
    ] {
        h.get(Role::MenuItem, action);
    }
    let copy = h.click(Role::MenuItem, "复制路径");
    assert_eq!(copy.clipboard.as_deref(), path.to_str());
    h.settle();
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&note));
    menu(&mut h, "侧栏.md", "从最近打开移除");
    assert!(h.find(Role::Link, "侧栏.md").is_none());
    h.get(Role::Tab, "侧栏.md");
    assert_eq!(fs::read_to_string(&path).unwrap(), "保留");
    let mut next = Fenlune::default();
    next.restore_local(root.path());
    assert_eq!(next.sidebar.recent.paths, [note]);
}

#[test]
fn rename_in_folder_preserves_suffix_and_does_not_open_or_remember_the_file() {
    let root = tempdir().unwrap();
    let dir = root.path().join("文章");
    fs::create_dir(&dir).unwrap();
    let path = dir.join("前言.MARKDOWN");
    let bytes = b"\xef\xbb\xbf# Note\r\n";
    fs::write(&path, bytes).unwrap();
    fs::write(dir.join("冲突.MARKDOWN"), "其他").unwrap();
    let mut app = Fenlune::default();
    app.sidebar.add_folder(dir.clone()).unwrap();
    let mut h = sidebar(app);
    h.secondary_click(Role::Link, "文章");
    h.settle();
    assert_eq!(h.all(Role::MenuItem).len(), 2);
    h.get(Role::MenuItem, "新建文件");
    h.get(Role::MenuItem, "关闭文件夹");
    h.key(Key::Escape);
    h.settle();
    h.secondary_click(Role::Link, "前言.MARKDOWN");
    h.settle();
    assert!(h.find(Role::MenuItem, "从最近打开移除").is_none());
    h.click(Role::MenuItem, "重命名");
    h.settle();
    assert_eq!(
        h.get(Role::TextInput, "新文件名").node.value(),
        Some("前言")
    );
    for invalid in ["../越界", "冲突"] {
        h.key(Key::SelectAll);
        h.type_text(invalid);
        h.key(Key::Enter);
        h.settle();
        assert!(h.find(Role::Dialog, "重命名文件").is_none());
        h.get(Role::TextInput, "新文件名");
        assert_eq!(fs::read(&path).unwrap(), bytes);
        assert_eq!(
            fs::read_to_string(dir.join("冲突.MARKDOWN")).unwrap(),
            "其他"
        );
    }
    h.key(Key::SelectAll);
    h.type_text("后记.markdown");
    h.key(Key::Enter);
    h.settle();
    folder_link(&h, "后记.MARKDOWN");
    assert_eq!(fs::read(dir.join("后记.MARKDOWN")).unwrap(), bytes);
    assert!(!path.exists());
    assert!(h.app.tabs.current().is_start());
    assert!(h.app.sidebar.recent.paths.is_empty());
}

#[test]
fn clicking_away_commits_a_valid_name_and_never_renames_a_replaced_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原件.mdown");
    let new = dir.path().join("行内改名.mdown");
    let other = dir.path().join("另一篇.md");
    fs::write(&path, "原始内容").unwrap();
    fs::write(&other, "第二篇").unwrap();
    let mut app = Fenlune::start(Some(path.clone()));
    app.sidebar.opened(&other);
    let mut h = sidebar(app);
    menu(&mut h, "原件.mdown", "重命名");
    h.type_text("行内改名");
    h.click(Role::Link, "另一篇.md");
    h.settle();
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&other));
    assert_eq!(fs::read_to_string(&new).unwrap(), "原始内容");
    assert!(!path.exists());
    menu(&mut h, "行内改名.mdown", "重命名");
    fs::write(&new, "外部修改").unwrap();
    h.type_text("不应改名");
    h.key(Key::Enter);
    h.settle();
    h.get(Role::TextInput, "新文件名");
    assert_eq!(fs::read_to_string(&new).unwrap(), "外部修改");
    assert!(!dir.path().join("不应改名.mdown").exists());
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "第二篇");
}

#[test]
fn recent_rename_keeps_the_background_tab_undo_and_recent_order() {
    let dir = tempdir().unwrap();
    let old = dir.path().join("初稿.md");
    let new = dir.path().join("终稿.md");
    let current = dir.path().join("别页.md");
    fs::write(&old, "").unwrap();
    fs::write(&current, "前台").unwrap();
    let mut app = Fenlune::start(Some(old.clone()));
    app.restore_local(dir.path());
    let mut h = sidebar(app);
    select_view(&mut h, "源码视图");
    h.type_text("保留改动");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.app.open(current.clone());
    h.settle();
    menu(&mut h, "初稿.md", "重命名");
    h.type_text("终稿");
    h.key(Key::Enter);
    h.settle();
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&current));
    assert_eq!(h.app.sidebar.recent.paths, [current, new.clone()]);
    assert!(!old.exists());
    assert_eq!(fs::read_to_string(&new).unwrap(), "");
    h.click(Role::Tab, "终稿.md");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "保留改动");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("动"));
    h.key(Key::Undo);
    h.settle();
    assert!(h.app.tabs.current().document.source.is_empty());
    h.key(Key::Redo);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(fs::read_to_string(new).unwrap(), "保留改动");
}

#[test]
fn confirmation_uses_settings_and_cancelling_keeps_the_preference_and_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("保留.md");
    fs::write(&path, "不能误删").unwrap();
    let mut app = Fenlune::start(Some(path.clone()));
    app.restore_local(dir.path());
    let mut h = sidebar(app);
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::System);
    for (method, _) in DeleteMethod::OPTIONS {
        h.app.tabs.trash.method = method;
        menu(&mut h, "保留.md", "删除");
        assert!(h.all(Role::RadioButton).is_empty());
        assert!(h.all(Role::ComboBox).is_empty());
        if method == DeleteMethod::Permanent {
            h.get(Role::Dialog, "永久删除文件");
            h.get(Role::Button, "确认永久删除");
            assert!(h.find(Role::CheckBox, "不再询问").is_none());
            h.click(Role::Button, "取消");
        } else {
            h.get(Role::Dialog, "删除文件");
            h.get(Role::Button, "删除");
            h.click(Role::CheckBox, "不再询问");
            h.settle();
            if method == DeleteMethod::System {
                h.key(Key::Escape);
            } else {
                h.click(Role::Button, "关闭删除确认");
            }
        }
        h.settle();
        assert!(matches!(h.app.flow, Flow::Idle));
        assert!(h.app.tabs.trash.confirm);
        assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&path));
        assert_eq!(h.app.tabs.trash.method, method);
        assert_eq!(fs::read_to_string(&path).unwrap(), "不能误删");
    }
}

#[test]
fn dirty_and_externally_changed_files_cannot_be_deleted() {
    let root = tempdir().unwrap();
    let path = root.path().join("原文.md");
    fs::write(&path, "第一版").unwrap();
    let mut h = sidebar(Fenlune::start(Some(path.clone())));
    h.type_text("补充");
    h.settle();
    menu(&mut h, "原文.md", "删除");
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("未保存")));
    h.click(Role::Button, "知道了");
    h.settle();
    assert!(h.app.tabs.current().document.source.contains("补充"));
    h.key(Key::Undo);
    h.settle();
    fs::write(&path, "外部第二版").unwrap();
    menu(&mut h, "原文.md", "删除");
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("已更改")));
    assert_eq!(fs::read_to_string(path).unwrap(), "外部第二版");
}

#[test]
fn stale_recent_path_can_be_forgotten_without_opening() {
    let mut app = Fenlune::default();
    app.sidebar.opened(Path::new("missing/失效.md"));
    let mut h = sidebar(app);
    menu(&mut h, "失效.md", "从最近打开移除");
    assert!(h.app.tabs.current().is_start());
    assert!(h.app.sidebar.recent.paths.is_empty());
}

#[test]
fn scrolling_and_matching_names_keep_the_original_target_and_directory() {
    let root = tempdir().unwrap();
    let dir = root.path().join("草稿");
    fs::create_dir(&dir).unwrap();
    let first = root.path().join("同名.md");
    let second = dir.join("同名.md");
    fs::write(&first, "打开的版本").unwrap();
    fs::write(&second, "另一份").unwrap();
    let mut app = Fenlune::start(Some(first.clone()));
    app.sidebar.add_folder(root.path().to_owned()).unwrap();
    let mut h = sidebar(app);
    h.click(Role::Link, "草稿");
    h.settle();
    let row = h
        .all(Role::Link)
        .into_iter()
        .find(|item| item.node.description() == second.to_str())
        .unwrap();
    h.secondary_click_at(row.center());
    h.settle();
    assert_eq!(
        h.click(Role::MenuItem, "复制路径").clipboard.as_deref(),
        second.to_str()
    );
    h.settle();
    h.secondary_click_at(row.center());
    h.settle();
    h.click(Role::MenuItem, "重命名");
    h.settle();
    h.type_text("独立");
    h.key(Key::Enter);
    h.settle();
    folder_link(&h, "独立.md");
    assert_eq!(fs::read_to_string(dir.join("独立.md")).unwrap(), "另一份");
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&first));
    assert_eq!(h.app.sidebar.recent.paths, std::slice::from_ref(&first));
    for i in 1..=12 {
        h.app
            .sidebar
            .opened(&root.path().join(format!("其他记录{i}.md")));
    }
    h.settle();
    h.scroll_at((100., 165.), 0., 800.);
    h.settle();
    let header = h.get(Role::Button, "文件夹").rect();
    let recent = h
        .all(Role::Link)
        .into_iter()
        .find(|item| item.node.description() == first.to_str() && item.rect().bottom() <= header.y)
        .unwrap();
    h.secondary_click_at(recent.center());
    h.settle();
    h.click(Role::MenuItem, "重命名");
    h.settle();
    h.type_text("取消");
    h.key(Key::Escape);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(fs::read_to_string(&first).unwrap(), "打开的版本");
    assert!(!root.path().join("取消.md").exists());
}

#[test]
fn narrow_file_dialog_actions_stay_inside_the_viewport_in_both_themes() {
    let root = tempdir().unwrap();
    let label = "编辑区设计与验收以及变更记录的长文稿名.md";
    let file = root.path().join(label);
    fs::write(&file, "原稿").unwrap();
    for theme in [style::light(), style::dark()] {
        for scale in [1., 1.5, 2.] {
            let setup = Setup::new()
                .size(440, 300)
                .theme(theme)
                .fonts(style::fonts());
            let mut app = Fenlune::start(Some(file.clone()));
            app.restore_local(root.path());
            app.tabs.trash.method = DeleteMethod::Fenlune;
            let mut h = Harness::with(setup, app);
            h.ctx.set_text_scale(TextScale::Fixed(scale));
            h.click(Role::Button, "切换侧栏");
            h.settle();
            for action in ["重命名", "删除"] {
                h.secondary_click(Role::Link, label);
                h.settle();
                if h.get(Role::MenuItem, action).rect().bottom() > 298. {
                    h.scroll_at(h.get(Role::MenuItem, "打开").center(), 0., 900.);
                    h.settle();
                }
                h.click(Role::MenuItem, action);
                h.settle();
                if action == "重命名" {
                    let input = h.get(Role::TextInput, "新文件名").rect();
                    assert!(
                        input.x >= 0. && input.right() <= 210. && input.bottom() < 300.,
                        "{scale} {input:?}"
                    );
                    h.type_text("放弃");
                    h.key(Key::Escape);
                    h.settle();
                    assert!(h.find(Role::TextInput, "新文件名").is_none());
                    assert!(h.find(Role::Link, label).is_some());
                    continue;
                }
                let rect = h.get(Role::Dialog, "删除文件").rect();
                assert!(
                    rect.x >= 0. && rect.y >= 0. && rect.right() <= 440. && rect.bottom() <= 300.,
                    "{rect:?}"
                );
                let cancel = h.get(Role::Button, "取消").rect();
                let submit = h.get(Role::Button, "删除").rect();
                assert!(
                    cancel.x >= rect.x
                        && cancel.right() < submit.x
                        && submit.right() < rect.right()
                        && submit.bottom() < rect.bottom()
                        && cancel.bottom() < rect.bottom(),
                    "{scale} {rect:?} {submit:?} {cancel:?}"
                );
                h.scroll_at((190., 126.), 0., 900.);
                h.settle();
                assert_eq!(h.get(Role::Button, "取消").rect(), cancel);
                h.click(Role::Button, "取消");
                h.settle();
            }
        }
    }
    assert_eq!(fs::read_to_string(file).unwrap(), "原稿");
}

#[test]
fn the_bottom_recent_file_keeps_the_entire_inline_rename_border() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原名.md");
    fs::write(&path, "文稿").unwrap();
    for scale in [1., 1.5, 2.] {
        let mut app = Fenlune::start(Some(path.clone()));
        for i in 1..=8 {
            app.sidebar.opened(&dir.path().join(format!("其他{i}.md")));
        }
        let mut h = sidebar(app);
        h.resize(440, 300);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.click(Role::Button, "切换侧栏");
        h.settle();
        h.scroll_at((100., 138.), 0., 800.);
        h.settle();
        let row = h.get(Role::Link, "原名.md").rect();
        menu(&mut h, "原名.md", "重命名");
        let input = h.get(Role::TextInput, "新文件名").rect();
        // 字形的最小内边距可以占用上下各一像素的行间空白。
        assert_eq!((input.x, input.w), (row.x, row.w));
        assert!(
            input.y >= row.y - 1. && input.bottom() <= row.bottom() + 1.,
            "{scale} {row:?} {input:?}"
        );
        // 文件名右侧留白处应当同时看得到输入框的上下边框。
        let frame = h.snapshot();
        let x = (input.right() - 18.) as usize;
        for y in [input.y, input.bottom() - 1.] {
            let pixel = frame.pixels[y as usize * frame.width as usize + x];
            assert!(pixel & 255 < 150, "{scale} {input:?} {y} {pixel:x}");
        }
        h.key(Key::Escape);
        h.settle();
        assert!(path.is_file());
    }
}

#[test]
fn recent_names_shorten_again_when_a_duplicate_is_renamed_or_forgotten() {
    let dir = tempdir().unwrap();
    let a = dir.path().join("一月").join("日记.md");
    let b = dir.path().join("二月").join("日记.md");
    for path in [&a, &b] {
        fs::create_dir(path.parent().unwrap()).unwrap();
        fs::write(path, "记录").unwrap();
    }
    let mut app = Fenlune::start(Some(a.clone()));
    app.sidebar.opened(&b);
    let mut h = sidebar(app);
    let second = Path::new("二月").join("日记.md");
    let label = second.to_str().unwrap();
    menu(&mut h, label, "重命名");
    assert_eq!(
        h.get(Role::TextInput, "新文件名").node.value(),
        Some("日记")
    );
    h.type_text("手记");
    h.key(Key::Enter);
    h.settle();
    h.get(Role::Link, "手记.md");
    h.get(Role::Link, "日记.md");
    let renamed = b.with_file_name("手记.md");
    assert!(renamed.is_file());
    fs::write(&b, "第二篇").unwrap();
    h.app.sidebar.opened(&b);
    h.settle();
    menu(&mut h, label, "从最近打开移除");
    h.get(Role::Link, "日记.md");
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&a));
    assert_eq!(fs::read_to_string(b).unwrap(), "第二篇");
}
