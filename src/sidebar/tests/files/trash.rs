use std::fs;
use std::path::Path;

use cpui::{Key, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::file::trash::DeleteMethod;
use crate::style;
use crate::tests::choose_path;
use crate::workflow::{Flow, Picker};

use super::{menu, sidebar, wait_for_files};

mod batch;

fn bin(h: &mut Harness<Fenlune>) {
    h.click(Role::Button, "Fenlune 回收站");
    wait_for_files(h);
    h.get(Role::Dialog, "Fenlune 回收站");
}

fn configured(data: &Path) -> Fenlune {
    let mut app = Fenlune::default();
    app.restore_local(data);
    app
}

#[test]
fn duplicate_documents_restore_to_their_own_locations_after_restart_without_rewriting_bytes() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let first = root.path().join("甲");
    let second = root.path().join("乙");
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    let mut app = configured(&data);
    crate::app::config::seed(&data, serde_json::json!({"delete_method":"fenlune"}));
    app.restore_local(&data);
    let mut h = sidebar(app);
    assert!(h.find(Role::Button, "切换到深色").is_none());
    assert!(h.app.tabs.trash.confirm);
    let bytes = b"\xef\xbb\xbf# Hello\r\n";
    for (dir, contents) in [(&first, &bytes[..]), (&second, &b"second\n"[..])] {
        let path = dir.join("同名.md");
        fs::write(&path, contents).unwrap();
        h.app.open(path.clone());
        h.settle();
        menu(&mut h, "同名.md", "删除");
        if dir == &first {
            h.click(Role::CheckBox, "不再询问");
            h.settle();
            assert!(h.app.tabs.trash.confirm);
            h.click(Role::Button, "删除");
        }
        wait_for_files(&mut h);
        assert!(matches!(h.app.flow, Flow::Idle));
        assert!(!path.exists());
        assert!(!h.app.tabs.trash.confirm);
    }
    let trash = data.join("trash");
    assert_eq!(fs::read(trash.join("同名.md")).unwrap(), bytes);
    assert_eq!(fs::read(trash.join("同名 (2).md")).unwrap(), b"second\n");
    let mut app = configured(&data);
    assert_eq!(app.tabs.trash.method, DeleteMethod::Fenlune);
    assert!(!app.tabs.trash.confirm);
    app.sidebar.add_folder(first.clone()).unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    let one = h.get(Role::Button, "恢复 同名.md").rect();
    let two = h.get(Role::Button, "恢复 同名 (2).md").rect();
    assert!(two.bottom() <= one.y);
    h.click(Role::Button, "恢复 同名 (2).md");
    wait_for_files(&mut h);
    assert_eq!(fs::read(second.join("同名.md")).unwrap(), b"second\n");
    assert!(!second.join("同名 (2).md").exists());
    assert!(!first.join("同名.md").exists());
    assert!(h.find(Role::Button, "恢复 同名 (2).md").is_none());
    h.click(Role::Button, "恢复 同名.md");
    wait_for_files(&mut h);
    assert_eq!(fs::read(first.join("同名.md")).unwrap(), bytes);
    assert_eq!(trash.read_dir().unwrap().count(), 0);
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(data.join("trash-index.json")).unwrap()).unwrap();
    assert_eq!(index["entries"], serde_json::json!([]));
    h.get(Role::Dialog, "Fenlune 回收站");
    h.click(Role::Button, "关闭回收站");
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.app.sidebar.recent.paths[0], first.join("同名.md"));
    assert!(h.app.tabs.current().is_start());
}

#[test]
fn bin_permanent_delete_is_explicit_even_when_move_confirmation_is_off() {
    let root = tempdir().unwrap();
    let mut app = configured(root.path());
    app.tabs.trash.confirm = false;
    let trash = root.path().join("trash");
    let source = trash.join("临时文稿.md");
    let other = trash.join("保留.txt");
    fs::write(&source, "仅测试").unwrap();
    fs::write(&other, "保留").unwrap();
    fs::write(trash.join("无关.png"), [123]).unwrap();
    fs::create_dir(trash.join("文件夹.md")).unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    assert!(h.find(Role::Button, "恢复 文件夹.md").is_none());
    assert!(h.find(Role::Button, "恢复 无关.png").is_none());
    h.get(Role::Button, "恢复 保留.txt");
    h.click(Role::Button, "永久删除 临时文稿.md");
    h.settle();
    h.get(Role::Dialog, "永久删除文件");
    assert!(source.exists());
    assert!(h.find(Role::CheckBox, "不再询问").is_none());
    h.key(Key::Escape);
    wait_for_files(&mut h);
    assert_eq!(fs::read_to_string(&source).unwrap(), "仅测试");
    h.click(Role::Button, "永久删除 临时文稿.md");
    h.settle();
    h.click(Role::Button, "确认永久删除");
    wait_for_files(&mut h);
    h.get(Role::Dialog, "Fenlune 回收站");
    assert!(h.find(Role::Button, "恢复 临时文稿.md").is_none());
    assert!(!source.exists());
    assert_eq!(fs::read_to_string(&other).unwrap(), "保留");
    assert!(trash.join("文件夹.md").is_dir());
    assert_eq!(fs::read(trash.join("无关.png")).unwrap(), [123]);
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::System);
    assert!(!h.app.tabs.trash.confirm);
    h.key(Key::Escape);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
}

#[test]
fn older_files_need_a_destination_and_never_overwrite_the_chosen_target() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let app = configured(&data);
    let source = data.join("trash").join("旧文.md");
    fs::write(&source, "旧文稿").unwrap();
    let existing = root.path().join("新文.md");
    fs::write(&existing, "新内容").unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    h.click(Role::Button, "恢复 旧文.md");
    assert!(matches!(h.app.flow, Flow::Picking(Picker::Restore(_))));
    choose_path(&mut h, vec![]);
    wait_for_files(&mut h);
    assert!(source.is_file());
    h.click(Role::Button, "恢复 旧文.md");
    choose_path(&mut h, vec![existing.clone()]);
    wait_for_files(&mut h);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(fs::read_to_string(&existing).unwrap(), "新内容");
    assert_eq!(fs::read_to_string(&source).unwrap(), "旧文稿");
    h.click(Role::Button, "知道了");
    h.settle();
    bin(&mut h);
    h.click(Role::Button, "恢复 旧文.md");
    let restored = root.path().join("另存.md");
    choose_path(&mut h, vec![restored.clone()]);
    wait_for_files(&mut h);
    assert_eq!(fs::read_to_string(restored).unwrap(), "旧文稿");
    assert!(!source.exists());
    assert!(matches!(h.app.flow, Flow::Trash(_)));
}

#[test]
fn restore_conflicts_select_a_new_name_and_recheck_the_source_while_the_picker_is_open() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let path = root.path().join("文稿.md");
    fs::write(&path, "第一份").unwrap();
    let mut app = configured(&data);
    app.tabs.trash.method = DeleteMethod::Fenlune;
    app.open(path.clone());
    let mut h = sidebar(app);
    menu(&mut h, "文稿.md", "删除");
    h.click(Role::Button, "删除");
    wait_for_files(&mut h);
    let stored = data.join("trash/文稿.md");
    fs::write(&path, "原位置已被占用").unwrap();
    bin(&mut h);
    h.click(Role::Button, "恢复 文稿.md");
    assert!(matches!(h.app.flow, Flow::Picking(Picker::Restore(_))));
    assert_eq!(fs::read_to_string(&path).unwrap(), "原位置已被占用");
    let to = root.path().join("其他名称.md");
    fs::write(&stored, "被外部程序修改").unwrap();
    choose_path(&mut h, vec![to.clone()]);
    wait_for_files(&mut h);
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("已改变")));
    assert!(!to.exists());
    assert_eq!(fs::read_to_string(&stored).unwrap(), "被外部程序修改");
    assert_eq!(fs::read_to_string(&path).unwrap(), "原位置已被占用");
    assert_eq!(h.app.tabs.trash.list().unwrap()[0].original, None);
}

#[test]
fn changed_or_dirty_bin_documents_cannot_be_silently_removed() {
    let root = tempdir().unwrap();
    let app = configured(root.path());
    let path = root.path().join("trash/正在编辑.md");
    fs::write(&path, "原文").unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    fs::write(&path, "另一个文稿").unwrap();
    h.click(Role::Button, "永久删除 正在编辑.md");
    h.settle();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    h.click(Role::Button, "知道了");
    h.app.open(path.clone());
    h.settle();
    h.type_text("未保存");
    h.settle();
    for action in ["永久删除 正在编辑.md", "恢复 正在编辑.md"] {
        bin(&mut h);
        h.click(Role::Button, action);
        h.settle();
        assert!(matches!(h.app.flow, Flow::Notice(_)));
        h.click(Role::Button, "知道了");
        h.settle();
        assert_eq!(fs::read_to_string(&path).unwrap(), "另一个文稿");
        assert!(h.app.tabs.current().document.source.contains("未保存"));
    }
}

#[test]
fn switching_trash_folders_preserves_the_old_records_and_invalidates_a_pending_delete() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let other = root.path().join("新目录");
    fs::create_dir(&other).unwrap();
    let note = root.path().join("目录切换.md");
    fs::write(&note, "原稿").unwrap();
    let mut app = configured(&data);
    app.tabs.trash.method = DeleteMethod::Fenlune;
    app.open(note.clone());
    let mut h = sidebar(app);
    menu(&mut h, "目录切换.md", "删除");
    h.click(Role::Button, "删除");
    wait_for_files(&mut h);
    let stored = data.join("trash/目录切换.md");
    assert_eq!(fs::read_to_string(&stored).unwrap(), "原稿");
    bin(&mut h);
    h.click(Role::Button, "永久删除 目录切换.md");
    h.settle();
    h.app.tabs.trash.choose_directory(other.clone()).unwrap();
    h.click(Role::Button, "确认永久删除");
    wait_for_files(&mut h);
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("目录已更改")));
    assert!(stored.is_file());
    h.click(Role::Button, "知道了");
    h.settle();
    bin(&mut h);
    assert!(h.find(Role::Button, "恢复 目录切换.md").is_none());
    fs::write(other.join("目录切换.md"), "新目录同名文稿").unwrap();
    h.app.tabs.trash.reset_directory(&data).unwrap();
    h.frame();
    wait_for_files(&mut h);
    h.click(Role::Button, "恢复 目录切换.md");
    wait_for_files(&mut h);
    assert_eq!(fs::read_to_string(note).unwrap(), "原稿");
    assert_eq!(
        fs::read_to_string(other.join("目录切换.md")).unwrap(),
        "新目录同名文稿"
    );
    assert!(!stored.exists());
}

#[test]
fn missing_parent_prompts_for_a_new_location_and_the_trash_itself_is_not_a_restore_target() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let folder = root.path().join("文档");
    fs::create_dir(&folder).unwrap();
    let note = folder.join("原稿.md");
    fs::write(&note, "正文").unwrap();
    let mut app = configured(&data);
    app.tabs.trash.method = DeleteMethod::Fenlune;
    app.open(note);
    let mut h = sidebar(app);
    menu(&mut h, "原稿.md", "删除");
    h.click(Role::Button, "删除");
    wait_for_files(&mut h);
    fs::rename(&folder, root.path().join("已改名")).unwrap();
    bin(&mut h);
    h.click(Role::Button, "恢复 原稿.md");
    let same_dir = data.join("trash/错误位置.md");
    choose_path(&mut h, vec![same_dir.clone()]);
    wait_for_files(&mut h);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert!(!same_dir.exists());
    let stored = data.join("trash/原稿.md");
    assert_eq!(fs::read_to_string(&stored).unwrap(), "正文");
    h.click(Role::Button, "知道了");
    h.settle();
    bin(&mut h);
    h.click(Role::Button, "恢复 原稿.md");
    let chosen = root.path().join("已改名/原稿.md");
    choose_path(&mut h, vec![chosen.clone()]);
    wait_for_files(&mut h);
    assert!(!stored.exists());
    assert_eq!(fs::read_to_string(chosen).unwrap(), "正文");
}

#[test]
fn unreadable_records_are_left_intact_and_the_document_can_still_be_restored() {
    let root = tempdir().unwrap();
    let data = root.path().join("数据");
    let mut app = configured(&data);
    let index = data.join("trash-index.json");
    fs::write(&index, [255, 254]).unwrap();
    let note = root.path().join("记录损坏.md");
    fs::write(&note, "可恢复").unwrap();
    app.tabs.trash.method = DeleteMethod::Fenlune;
    app.open(note.clone());
    let mut h = sidebar(app);
    menu(&mut h, "记录损坏.md", "删除");
    h.click(Role::Button, "删除");
    wait_for_files(&mut h);
    assert_eq!(fs::read(&index).unwrap(), [255, 254]);
    assert!(!note.exists());
    bin(&mut h);
    h.click(Role::Button, "恢复 记录损坏.md");
    assert!(matches!(h.app.flow, Flow::Picking(Picker::Restore(_))));
    choose_path(&mut h, vec![note.clone()]);
    wait_for_files(&mut h);
    assert_eq!(fs::read_to_string(note).unwrap(), "可恢复");
    assert_eq!(fs::read(index).unwrap(), [255, 254]);
}

#[test]
fn bin_handles_empty_large_and_scaled_lists_inside_the_window() {
    let root = tempdir().unwrap();
    let modified = root.path().join("更改后");
    fs::create_dir(&modified).unwrap();
    let mut app = configured(root.path());
    app.tabs.trash.choose_directory(modified.clone()).unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    assert!(h.app.tabs.trash.list().unwrap().is_empty());
    h.click(Role::Button, "关闭回收站");
    h.settle();
    for i in 0..60 {
        fs::write(modified.join(format!("文稿{i:02}.md")), "文稿").unwrap();
    }
    for theme in [style::light(), style::dark()] {
        for scale in [1., 1.5, 2.] {
            let mut app = configured(root.path());
            app.tabs.trash.choose_directory(modified.clone()).unwrap();
            let setup = Setup::new()
                .size(440, 300)
                .theme(theme)
                .fonts(style::fonts());
            let mut h = Harness::with(setup, app);
            h.ctx.set_text_scale(TextScale::Fixed(scale));
            h.settle();
            h.click(Role::Button, "切换侧栏");
            h.settle();
            bin(&mut h);
            let dialog = h.get(Role::Dialog, "Fenlune 回收站").rect();
            let restore = h.get(Role::Button, "恢复 文稿00.md").rect();
            let delete = h.get(Role::Button, "永久删除 文稿00.md").rect();
            let name = h.get(Role::Label, "文稿00.md").rect();
            assert!(
                name.x < dialog.x + 32. && name.w > 110. && name.right() <= restore.x,
                "文件名未能使用左侧空间 {scale} {dialog:?} {name:?} {restore:?}"
            );
            assert!(restore.right() < delete.x && delete.right() < dialog.right());
            assert!(
                dialog.y >= 0. && dialog.bottom() <= 300. && delete.bottom() < dialog.bottom(),
                "缩放 {scale} {dialog:?} {restore:?} {delete:?}"
            );
            assert!(h.find(Role::Button, "永久删除 文稿59.md").is_none());
            h.scroll_at((restore.x + 5., restore.y + 5.), 0., 20000.);
            h.settle();
            h.get(Role::Button, "恢复 文稿59.md");
            h.key(Key::Escape);
            h.settle();
            assert!(matches!(h.app.flow, Flow::Idle));
        }
    }
}
