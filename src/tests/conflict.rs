use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use cpui::{App, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;
use crate::workflow::Flow;

use super::choose_path;

fn inspect(h: &mut Harness<Fenlune>) {
    h.settle();
    h.click(Role::Button, "查看磁盘内容");
    let deadline = Instant::now() + Duration::from_secs(5);
    while matches!(h.app.flow, Flow::FileTask(_)) {
        assert!(Instant::now() < deadline, "读取磁盘内容超时");
        h.frame();
    }
    h.settle();
    h.get(Role::Dialog, "磁盘内容（只读）");
}

fn disk_text(h: &Harness<Fenlune>) -> String {
    let field = h.get(Role::MultilineTextInput, "磁盘上的文稿");
    assert!(field.node.is_read_only());
    field.node.value().unwrap_or_default().to_owned()
}

fn editing(path: &Path) -> Harness<Fenlune> {
    let mut h = Harness::new(Fenlune::start(Some(path.to_owned())));
    h.key(Key::End);
    h.type_text("新");
    h.settle();
    h
}

#[test]
fn another_instance_can_save_and_inspection_does_not_adopt_its_baseline() {
    let root = tempdir().unwrap();
    let original = root.path().join("旧名 稿件.md");
    let copy = root.path().join("本地副本.md");
    fs::write(&original, "\u{feff}原文\r\n正文").unwrap();
    let mut h = editing(&original);
    let mut other = editing(&original);
    let id = h.app.tabs.current().id;
    let revision = h.app.tabs.current().revision;
    other.type_text("版");
    other.shortcut(Shortcut::command('s'));
    other.settle();
    let saved = fs::read(&original).unwrap();
    assert_eq!(saved, "\u{feff}原文新版\r\n正文".as_bytes());
    h.shortcut(Shortcut::command('s'));
    inspect(&mut h);
    h.get(Role::Label, "UTF-8 BOM · CRLF");
    assert_eq!(disk_text(&h), "原文新版\n正文");
    h.click(Role::MultilineTextInput, "磁盘上的文稿");
    h.key(Key::SelectAll);
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("原文新版\n正文")
    );
    h.type_text("不得写入");
    h.key(Key::Backspace);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(disk_text(&h), "原文新版\n正文");
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().id, id);
    assert_eq!(h.app.tabs.current().revision, revision);
    assert_eq!(h.app.tabs.current().document.source, "原文新\n正文");
    assert!(h.app.tabs.current().document.dirty());
    h.click(Role::Button, "取消");
    h.settle();
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "原文\n正文");
    h.key(Key::Redo);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    h.get(Role::Dialog, "文件已被修改");
    assert_eq!(fs::read(&original).unwrap(), saved);
    inspect(&mut h);
    h.click(Role::Button, "另存为…");
    choose_path(&mut h, vec![copy.clone()]);
    assert_eq!(
        fs::read(&copy).unwrap(),
        "\u{feff}原文新\r\n正文".as_bytes()
    );
    assert_eq!(fs::read(&original).unwrap(), saved);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&copy));
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn conflict_suggests_an_unused_sibling_without_changing_normal_save_as() {
    let root = tempdir().unwrap();
    let path = root.path().join("随记.二稿.MDOWN");
    fs::write(&path, "\u{feff}正文\r\n结尾").unwrap();
    let mut h = editing(&path);
    h.shortcut(Shortcut::command('s').shift());
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(dialog.file_name.as_deref(), Some("随记.二稿.MDOWN"));
    choose_path(&mut h, vec![]);
    h.settle();
    fs::write(&path, "磁盘上的新版").unwrap();
    h.shortcut(Shortcut::command('s'));
    h.settle();
    h.click(Role::Button, "另存为…");
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(dialog.directory.as_deref(), Some(root.path()));
    let first = root.path().join(dialog.file_name.as_deref().unwrap());
    assert!(!first.exists());
    choose_path(&mut h, vec![]);
    h.settle();
    assert!(h.app.tabs.current().document.dirty());
    fs::write(&first, "已有副本").unwrap();
    h.shortcut(Shortcut::command('s'));
    inspect(&mut h);
    h.click(Role::Button, "另存为…");
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    let next = root.path().join(dialog.file_name.as_deref().unwrap());
    assert!(!next.exists());
    assert_eq!(next.parent(), path.parent());
    assert_eq!(next.extension(), path.extension());
    assert!(
        next.file_stem()
            .unwrap()
            .to_string_lossy()
            .starts_with("随记.二稿")
    );
    choose_path(&mut h, vec![next.clone()]);
    h.settle();
    assert_eq!(fs::read_to_string(next).unwrap(), "\u{feff}正文新\r\n结尾");
    assert_eq!(fs::read_to_string(first).unwrap(), "已有副本");
    assert_eq!(fs::read_to_string(path).unwrap(), "磁盘上的新版");
}

#[test]
#[cfg(windows)]
fn conflict_copy_preserves_the_suffix_with_a_maximum_length_unicode_name() {
    let dir = tempdir().unwrap();
    let path = dir.path().join(format!("{}.md", "🌙".repeat(126)));
    fs::write(&path, "原文").unwrap();
    let mut h = editing(&path);
    fs::write(&path, "外部").unwrap();
    h.shortcut(Shortcut::command('s'));
    h.settle();
    h.click(Role::Button, "另存为…");
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    let copy = dir.path().join(dialog.file_name.as_deref().unwrap());
    assert_ne!(copy, path);
    assert_eq!(copy.extension(), path.extension());
    choose_path(&mut h, vec![copy.clone()]);
    h.settle();
    assert_eq!(fs::read_to_string(copy).unwrap(), "原文新");
    assert_eq!(fs::read_to_string(path).unwrap(), "外部");
}

#[test]
fn overwrite_requires_the_exact_version_confirmed_and_resets_the_baseline() {
    let root = tempdir().unwrap();
    let path = root.path().join("保留格式.md");
    fs::write(&path, "\u{feff}正文\r\n第二行").unwrap();
    let mut h = editing(&path);
    fs::write(&path, "外部内容").unwrap();
    h.shortcut(Shortcut::command('s'));
    h.settle();
    h.get(Role::Button, "覆盖");
    fs::write(&path, "再次修改").unwrap();
    h.click(Role::Button, "覆盖");
    h.settle();
    assert_eq!(fs::read_to_string(&path).unwrap(), "再次修改");
    assert!(h.app.tabs.current().document.dirty());
    h.get(Role::Dialog, "文件再次变动，未覆盖");
    h.click(Role::Button, "覆盖");
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "\u{feff}正文新\r\n第二行"
    );
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("续");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "\u{feff}正文新续\r\n第二行"
    );
}

#[test]
fn overwrite_after_inspection_preserves_later_edits_and_missing_files() {
    let root = tempdir().unwrap();
    let path = root.path().join("查看后覆盖.md");
    fs::write(&path, "原文").unwrap();
    let mut h = editing(&path);
    fs::write(&path, "变化").unwrap();
    h.shortcut(Shortcut::command('s'));
    inspect(&mut h);
    assert_eq!(disk_text(&h), "变化");
    fs::write(&path, "尚未看到的版本").unwrap();
    h.click(Role::Button, "覆盖");
    h.settle();
    assert_eq!(fs::read_to_string(&path).unwrap(), "尚未看到的版本");
    inspect(&mut h);
    assert_eq!(disk_text(&h), "尚未看到的版本");
    fs::rename(&path, root.path().join("已移走.md")).unwrap();
    h.click(Role::Button, "覆盖");
    h.settle();
    assert!(!path.exists());
    assert!(h.find(Role::Button, "覆盖").is_none());
    assert!(h.app.tabs.current().document.dirty());
    h.click(Role::Button, "取消");
    h.settle();
    fs::write(&path, "再次修改").unwrap();
    h.shortcut(Shortcut::command('s'));
    inspect(&mut h);
    h.click(Role::Button, "覆盖");
    h.settle();
    assert_eq!(fs::read_to_string(path).unwrap(), "原文新");
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn missing_or_unreadable_disk_file_still_allows_saving_a_copy() {
    let root = tempdir().unwrap();
    let path = root.path().join("外部移动.md");
    let moved = root.path().join("改名.md");
    let copy = root.path().join("保留.md");
    fs::write(&path, "开始").unwrap();
    let mut h = editing(&path);
    fs::rename(&path, &moved).unwrap();
    h.shortcut(Shortcut::command('s'));
    inspect(&mut h);
    assert!(h.find(Role::MultilineTextInput, "磁盘上的文稿").is_none());
    assert!(
        h.all(Role::Label)
            .iter()
            .any(|n| n.name().is_some_and(|s| s.contains("已移动或删除")))
    );
    assert!(!path.exists());
    assert!(h.find(Role::Button, "覆盖").is_none());
    h.click(Role::Button, "返回");
    fs::write(&path, [0xff, 0xfe]).unwrap();
    inspect(&mut h);
    assert!(
        h.all(Role::Label)
            .iter()
            .any(|n| n.name().is_some_and(|s| s.contains("UTF-8")))
    );
    h.click(Role::Button, "另存为…");
    choose_path(&mut h, vec![copy.clone()]);
    assert_eq!(fs::read_to_string(copy).unwrap(), "开始新");
    assert_eq!(fs::read_to_string(moved).unwrap(), "开始");
    assert_eq!(fs::read(path).unwrap(), [0xff, 0xfe]);
}

#[test]
fn inspecting_an_inactive_conflict_keeps_the_active_tab_and_stops_bulk_close() {
    let root = tempdir().unwrap();
    let path = root.path().join("后台.md");
    let second = root.path().join("前台.md");
    fs::write(&path, "一").unwrap();
    fs::write(&second, "二").unwrap();
    let mut h = editing(&path);
    h.app.open(second.clone());
    h.settle();
    h.key(Key::End);
    h.type_text("前台");
    fs::write(&path, "第一次外部修改").unwrap();
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    inspect(&mut h);
    assert_eq!(disk_text(&h), "第一次外部修改");
    fs::write(&path, "第二次外部修改").unwrap();
    assert_eq!(disk_text(&h), "第一次外部修改");
    h.click(Role::Button, "返回");
    inspect(&mut h);
    assert_eq!(disk_text(&h), "第二次外部修改");
    h.click(Role::Button, "另存为…");
    choose_path(&mut h, Vec::new());
    h.settle();
    assert!(!h.output().close_window);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&second));
    assert_eq!(h.app.tabs.current().document.source, "二前台");
    assert_eq!(h.app.tabs.pages[0].document.source, "一新");
    assert!(h.app.tabs.pages.iter().all(|tab| tab.document.dirty()));
    assert_eq!(fs::read_to_string(path).unwrap(), "第二次外部修改");
    assert_eq!(fs::read_to_string(second).unwrap(), "二");
}

fn dialog_fits(h: &Harness<Fenlune>, title: &str, first: &str) {
    let rect = h.get(Role::Dialog, title).rect();
    assert!(
        rect.x >= 0. && rect.y >= 0. && rect.right() <= 440. && rect.bottom() <= 300.,
        "{rect:?}"
    );
    let mut end = rect.x;
    for button in [first, "取消", "覆盖", "另存为…"] {
        let pos = h.get(Role::Button, button).rect();
        assert!(
            pos.x > end && pos.right() < rect.right() && pos.bottom() < rect.bottom(),
            "{title} {button} {rect:?} {pos:?}"
        );
        end = pos.right();
    }
}

#[test]
fn long_names_and_read_only_preview_fit_the_smallest_window_and_escape_is_safe() {
    let root = tempdir().unwrap();
    let path = root.path().join(format!("{}.md", "外部文稿".repeat(10)));
    for theme in [style::light(), style::dark()] {
        for scale in [1., 1.5, 2.] {
            fs::write(&path, "原文").unwrap();
            let mut h = Harness::with(
                Setup::new()
                    .size(440, 300)
                    .theme(theme)
                    .fonts(style::fonts()),
                Fenlune::start(Some(path.clone())),
            );
            h.ctx.set_text_scale(TextScale::Fixed(scale));
            h.settle();
            h.type_text("追加");
            let content = "滚动文本 **加粗** [说明](note.md)\n".repeat(120);
            fs::write(&path, &content).unwrap();
            h.shortcut(Shortcut::command('s'));
            h.settle();
            dialog_fits(&h, "文件已被修改", "查看磁盘内容");
            inspect(&mut h);
            let field = h.get(Role::MultilineTextInput, "磁盘上的文稿");
            assert!(field.rect().h >= 36.);
            assert_eq!(disk_text(&h), content);
            h.scroll_at(field.center(), 0., -360.);
            h.settle();
            dialog_fits(&h, "磁盘内容（只读）", "返回");
            h.key(Key::Escape);
            h.settle();
            assert!(matches!(h.app.flow, Flow::Idle));
            assert!(h.app.tabs.current().document.dirty());
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
    }
}

#[test]
fn new_and_changed_destinations_are_protected_while_waiting_for_normalization() {
    let root = tempdir().unwrap();
    let original = root.path().join("混合.md");
    let other = root.path().join("另存为.md");
    let bytes = "\u{feff}原稿\r\n正文\n";
    fs::write(&original, bytes).unwrap();
    for external in ["刚创建的文件", "另一程序修改的文件"] {
        let mut h = Harness::new(Fenlune::start(Some(original.clone())));
        h.settle();
        h.click(Role::Button, "知道了");
        h.settle();
        h.type_text("本地修改");
        let draft = h.app.tabs.current().document.source.clone();
        h.shortcut(Shortcut::command('s').shift());
        choose_path(&mut h, vec![other.clone()]);
        h.settle();
        fs::write(&other, external).unwrap();
        h.click(Role::Button, "统一并保存");
        inspect(&mut h);
        assert_eq!(disk_text(&h), external);
        assert!(h.find(Role::Button, "覆盖").is_none());
        h.click(Role::Button, "取消");
        h.settle();
        let doc = &h.app.tabs.current().document;
        assert_eq!(doc.path.as_ref(), Some(&original));
        assert_eq!(doc.source, draft);
        assert!(doc.mixed() && doc.dirty());
        assert_eq!(fs::read(&other).unwrap(), external.as_bytes());
        assert_eq!(fs::read(&original).unwrap(), bytes.as_bytes());
        h.key(Key::Undo);
        assert!(!h.app.tabs.current().document.dirty());
    }
}
