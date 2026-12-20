use std::fs;
use std::path::{Path, PathBuf};

use cpui::{Key, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;
use crate::tests::choose_path;
use crate::workflow::{Flow, Picker};

use super::{bin, configured, sidebar, wait_for_files};

fn stored(app: &Fenlune, name: &str, original: &Path) -> PathBuf {
    let path = app.tabs.trash.directory.as_ref().unwrap().join(name);
    fs::write(&path, format!("\u{feff}{name}\r\n")).unwrap();
    app.tabs.trash.remember(&path, original).unwrap();
    path
}

#[test]
fn clear_confirm_is_bound_to_the_list_and_only_removes_unchanged_closed_documents() {
    let dir = tempdir().unwrap();
    let mut app = configured(dir.path());
    app.tabs.trash.confirm = false;
    let folder = dir.path().join("trash");
    let ok = stored(&app, "删除.md", &dir.path().join("删除.md"));
    let busy = stored(&app, "编辑中.md", &dir.path().join("编辑中.md"));
    let changed = stored(&app, "已更改.md", &dir.path().join("已更改.md"));
    let image = folder.join("图片.png");
    fs::write(&image, [0, 1, 2]).unwrap();
    let nested = folder.join("子目录");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("保留.md"), "保留").unwrap();
    app.open(busy.clone());
    let mut h = sidebar(app);
    h.type_text("尚未保存");
    h.settle();
    bin(&mut h);
    h.click(Role::Button, "全部删除");
    h.settle();
    h.get(Role::Dialog, "全部删除");
    assert!(
        h.all(Role::Label)
            .iter()
            .any(|n| n.name().is_some_and(|s| s.contains("3 篇")))
    );
    h.key(Key::Escape);
    h.settle();
    h.get(Role::Dialog, "Fenlune 回收站");
    h.click(Role::Button, "全部删除");
    h.settle();
    h.click(Role::Button, "取消");
    h.settle();
    assert!(ok.is_file() && busy.is_file() && changed.is_file());
    h.click(Role::Button, "全部删除");
    h.settle();
    fs::write(&changed, "后来改写的文稿").unwrap();
    let later = folder.join("新移入.md");
    fs::write(&later, "不在列表中").unwrap();
    h.click(Role::Button, "确认永久删除");
    wait_for_files(&mut h);
    h.get(Role::Dialog, "Fenlune 回收站");
    assert!(!ok.exists());
    assert!(busy.is_file() && h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(changed).unwrap(), "后来改写的文稿");
    assert_eq!(fs::read_to_string(later).unwrap(), "不在列表中");
    assert_eq!(fs::read_to_string(nested.join("保留.md")).unwrap(), "保留");
    assert_eq!(fs::read(image).unwrap(), [0, 1, 2]);
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.path().join("trash-index.json")).unwrap()).unwrap();
    assert_eq!(index["entries"].as_array().unwrap().len(), 2);
}

#[test]
fn restore_all_keeps_occupied_files_and_asks_for_missing_and_unknown_destinations() {
    let dir = tempdir().unwrap();
    let app = configured(dir.path());
    let destination = dir.path().join("已恢复.md");
    let occupied = dir.path().join("已有.md");
    fs::write(&occupied, "已有的内容").unwrap();
    let first = stored(&app, "已恢复.md", &destination);
    let second = stored(&app, "已有 (2).md", &occupied);
    let missing = stored(
        &app,
        "原位置丢失.md",
        &dir.path().join("不存在/原位置丢失.md"),
    );
    let unknown = dir.path().join("trash/手动移入.md");
    fs::write(&unknown, "手动移入").unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    h.click(Role::Button, "全部恢复");
    wait_for_files(&mut h);
    assert_eq!(
        fs::read_to_string(destination).unwrap(),
        "\u{feff}已恢复.md\r\n"
    );
    assert!(!first.exists());
    assert!(second.exists() && missing.exists() && unknown.exists());
    for _ in 0..3 {
        assert!(matches!(h.app.flow, Flow::Picking(Picker::Restore(_))));
        let name = h
            .output()
            .file_dialog
            .as_ref()
            .unwrap()
            .1
            .file_name
            .clone()
            .unwrap();
        let to = dir.path().join(format!("恢复-{name}"));
        choose_path(&mut h, vec![to]);
        wait_for_files(&mut h);
    }
    assert_eq!(fs::read_to_string(&occupied).unwrap(), "已有的内容");
    assert_eq!(
        fs::read_to_string(dir.path().join("恢复-已有.md")).unwrap(),
        "\u{feff}已有 (2).md\r\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("恢复-原位置丢失.md")).unwrap(),
        "\u{feff}原位置丢失.md\r\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("恢复-手动移入.md")).unwrap(),
        "手动移入"
    );
    assert!(h.app.tabs.trash.list().unwrap().is_empty());
    assert!(h.get(Role::Button, "全部恢复").node.is_disabled());
    assert!(h.get(Role::Button, "全部删除").node.is_disabled());
}

#[test]
fn cancelling_remaining_restores_and_switching_bins_during_confirmation_are_safe() {
    let dir = tempdir().unwrap();
    let app = configured(dir.path());
    let one = stored(&app, "一.md", &dir.path().join("一.md"));
    let two = dir.path().join("trash/二.md");
    fs::write(&two, "未知位置").unwrap();
    let mut h = sidebar(app);
    bin(&mut h);
    h.click(Role::Button, "全部恢复");
    wait_for_files(&mut h);
    choose_path(&mut h, vec![]);
    wait_for_files(&mut h);
    assert!(!one.exists());
    assert_eq!(fs::read_to_string(&two).unwrap(), "未知位置");
    h.click(Role::Button, "全部删除");
    h.settle();
    let next = dir.path().join("其他目录");
    fs::create_dir(&next).unwrap();
    fs::write(next.join("三.md"), "其他目录的文件").unwrap();
    h.app.tabs.trash.choose_directory(next.clone()).unwrap();
    h.click(Role::Button, "确认永久删除");
    wait_for_files(&mut h);
    assert!(two.exists());
    assert_eq!(
        fs::read_to_string(next.join("三.md")).unwrap(),
        "其他目录的文件"
    );
}

#[test]
fn bulk_controls_and_confirmation_fit_small_windows_at_either_text_scale() {
    let dir = tempdir().unwrap();
    let app = configured(dir.path());
    let file = stored(&app, "文稿.md", &dir.path().join("文稿.md"));
    for theme in [style::light(), style::dark()] {
        for scale in [1., 1.5, 2.] {
            let mut h = Harness::with(
                Setup::new()
                    .size(440, 300)
                    .theme(theme)
                    .fonts(style::fonts()),
                configured(dir.path()),
            );
            h.ctx.set_text_scale(TextScale::Fixed(scale));
            h.settle();
            h.click(Role::Button, "切换侧栏");
            h.settle();
            bin(&mut h);
            let dialog = h.get(Role::Dialog, "Fenlune 回收站").rect();
            let open = h.get(Role::Button, "打开回收站文件夹").rect();
            let clear = h.get(Role::Button, "全部删除").rect();
            let restore = h.get(Role::Button, "全部恢复").rect();
            assert!(
                open.x >= dialog.x
                    && open.right() < clear.x
                    && clear.right() < restore.x
                    && restore.right() < dialog.right(),
                "{scale} {dialog:?} {open:?} {clear:?} {restore:?}"
            );
            assert!(restore.bottom() < dialog.bottom() && dialog.bottom() <= 300.);
            h.click(Role::Button, "全部删除");
            h.settle();
            let dialog = h.get(Role::Dialog, "全部删除").rect();
            let cancel = h.get(Role::Button, "取消").rect();
            let confirm = h.get(Role::Button, "确认永久删除").rect();
            assert!(
                dialog.y >= 0.
                    && dialog.bottom() <= 300.
                    && cancel.right() < confirm.x
                    && confirm.bottom() < dialog.bottom()
                    && confirm.right() < dialog.right(),
                "{scale} {dialog:?} {cancel:?} {confirm:?}"
            );
            h.click(Role::Button, "取消");
            h.settle();
            assert!(file.is_file());
        }
    }
}
