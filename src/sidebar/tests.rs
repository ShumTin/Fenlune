use std::fs;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;
use crate::tests::choose_path;

#[test]
fn docked_separator_meets_the_top_edge_and_disappears_with_the_sidebar() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(960, 540).scale(1.).theme(theme);
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.settle();
        let image = h.snapshot();
        let width = image.width as usize;
        let row = &image.pixels[200 * width..201 * width];
        let edge = row.iter().position(|&color| color != row[0]).unwrap();
        let line = row[edge];
        assert_ne!(line, row[edge + 1]);
        assert!((0..200).all(|y| image.pixels[y * width + edge] == line));
        h.click(Role::Button, "切换侧栏");
        h.settle();
        assert_ne!(h.snapshot().pixels[edge], line);
    }
}

#[test]
fn folder_contents_appear_only_after_selection_and_subfolders_load_on_demand() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("沿海笔记");
    let subfolder = folder.join("随手记");
    fs::create_dir_all(&subfolder).unwrap();
    let first = folder.join("潮汐.md");
    fs::write(&first, "旧稿").unwrap();
    fs::write(folder.join("岛屿.MD"), "来信").unwrap();
    fs::write(folder.join("图.png"), []).unwrap();

    let mut h = Harness::new(Fenlune::start(Some(first)));
    h.resize(960, 680);
    let original = h.app.tabs.current().id;
    h.type_text("改动");
    assert!(h.find(Role::Link, "岛屿.MD").is_none());
    assert!(h.find(Role::Button, "添加文件夹").is_none());
    h.click(Role::Button, "文件");
    h.click(Role::MenuItem, "打开文件夹…");
    let id = h.output().file_dialog.as_ref().unwrap().0;
    h.ctx.input.file_dialog = Some((id, vec![folder]));
    h.frame();
    h.settle();
    assert!(h.find(Role::Link, "图.png").is_none());
    h.click(Role::Link, "岛屿.MD");
    assert_eq!(h.app.tabs.current().document.source, "来信");

    fs::write(subfolder.join("新稿.markdown"), "内容").unwrap();
    assert!(h.find(Role::Link, "新稿.markdown").is_none());
    h.click(Role::Link, "随手记");
    h.settle();
    h.click(Role::Link, "新稿.markdown");
    assert_eq!(h.app.tabs.current().document.source, "内容");
    h.click(Role::Link, "潮汐.md");
    assert_eq!(h.app.tabs.current().id, original);
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.pages.len(), 3);
    h.click(Role::Link, "沿海笔记");
    h.settle();
    assert!(h.find(Role::Link, "随手记").is_none());
    h.get(Role::Link, "潮汐.md");
}

#[test]
fn hovered_folders_create_distinct_files_without_toggling_or_overwriting() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("笔记");
    let child = root.join("随记");
    fs::create_dir_all(&child).unwrap();
    fs::write(child.join("未命名.md"), "已有文件").unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.resize(960, 600);
    h.app.sidebar.add_folder(root.clone()).unwrap();
    h.settle();
    let create = "在随记中新建文件";
    assert!(h.find(Role::Button, create).is_none());
    h.hover(Role::Link, "随记");
    h.settle();
    let button = h.get(Role::Button, create).rect();
    assert!(button.x > h.get(Role::Link, "随记").center().0);
    h.click(Role::Button, create);
    h.settle();
    let path = child.join("未命名 2.md");
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&path));
    assert!(fs::read(&path).unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(child.join("未命名.md")).unwrap(),
        "已有文件"
    );
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.get(Role::Link, "未命名 2.md");
    h.type_text("新文档");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(fs::read_to_string(&path).unwrap(), "新文档");
    h.hover(Role::Link, "未命名 2.md");
    h.settle();
    assert!(h.find(Role::Button, create).is_none());
    h.hover(Role::Link, "笔记");
    h.settle();
    h.click(Role::Button, "在笔记中新建文件");
    h.settle();
    assert!(root.join("未命名.md").is_file());
    assert_eq!(h.app.tabs.pages.len(), 2);
    h.get(Role::Link, "未命名 2.md");
}

#[test]
fn outline_follows_document_and_edits_and_jumps_by_utf8_byte_offset() {
    let first = "# 夜航🌙\n\n正文\n\n## 港口";
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    h.type_text(first);
    h.shortcut(Shortcut::command('n'));
    h.type_text("# 第二稿");
    h.click(Role::Tab, "大纲");
    h.get(Role::Link, "第二稿");
    h.click(Role::Link, "第二稿");
    h.type_text("新");
    h.settle();
    assert!(h.find(Role::Link, "第二稿").is_none());
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    h.click(Role::Link, "港口");
    h.settle();
    h.type_text("定位");
    assert_eq!(
        h.app.tabs.current().document.source,
        first.replace("##", "定位##")
    );
}

#[test]
fn composing_prevents_sidebar_navigation() {
    let dir = tempdir().unwrap();
    let original = dir.path().join("原稿.md");
    fs::write(&original, "旧稿").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(original)));
    h.resize(960, 680);
    h.type_text("草稿");
    h.shortcut(Shortcut::command('n'));
    let id = h.app.tabs.current().id;
    h.compose("mingyue");
    h.click(Role::Tab, "大纲");
    h.click(Role::Link, "原稿.md");
    assert_eq!(h.app.tabs.current().id, id);
    h.type_text("明月");
    assert_eq!(h.app.tabs.current().document.source, "明月");
}

#[test]
fn drafts_stay_in_the_file_list_before_during_and_after_first_save() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.resize(960, 600);
    assert!(h.all(Role::Link).is_empty());
    h.click(Role::Button, "新建文件");
    h.get(Role::Link, "未命名");
    h.type_text("随手记");
    h.get(Role::Tab, "未命名");
    h.get(Role::Link, "未命名");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![]);
    h.settle();
    h.get(Role::Link, "未命名");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![dir.path().join("不存在").join("笔记.md")]);
    h.settle();
    h.click(Role::Button, "知道了");
    h.settle();
    h.get(Role::Link, "未命名");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![dir.path().join("笔记.md")]);
    h.settle();
    assert!(h.find(Role::Link, "未命名").is_none());
    assert_eq!(h.all(Role::Link).len(), 1);
    h.type_text("。");
    h.shortcut(Shortcut::command('n'));
    h.settle();
    assert_eq!(h.all(Role::Link).len(), 2);
    h.get(Role::Link, "未命名");
    h.click(Role::Link, "笔记.md");
    assert_eq!(h.app.tabs.current().document.source, "随手记。");
}
