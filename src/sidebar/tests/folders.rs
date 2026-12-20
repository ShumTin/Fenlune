use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::launch;
use crate::sidebar::EntryKind;
use crate::tests::folder_link;

fn start(data: &Path) -> Fenlune {
    launch(None, Some(data.to_owned()))
}

fn window(app: Fenlune) -> Harness<Fenlune> {
    Harness::with(Setup::new().size(1040, 880), app)
}

fn restored(data: &Path) -> Harness<Fenlune> {
    let mut h = window(start(data));
    h.advance(Duration::from_millis(40));
    settle_tree(&mut h);
    h
}

fn settle_tree(h: &mut Harness<Fenlune>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    h.settle();
    while h.app.sidebar.groups.folders_open
        && h.app
            .sidebar
            .entries
            .iter()
            .any(|entry| entry.kind == EntryKind::Loading)
    {
        assert!(Instant::now() < deadline, "目录恢复没有完成");
        h.frame();
    }
    h.settle();
}

fn toggle(h: &mut Harness<Fenlune>, name: &str) {
    h.click_at(folder_link(h, name).center());
    settle_tree(h);
}

#[test]
fn moving_branch_clips_children_and_keeps_actions_bound_to_the_right_file() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("手记");
    let nested = root.join("冬天");
    fs::create_dir_all(&nested).unwrap();
    for name in ["1.md", "2.md", "3.md"] {
        fs::write(nested.join(name), "已收起的文件").unwrap();
    }
    let sibling = root.join("目录外.md");
    fs::write(&sibling, "相邻文稿").unwrap();
    let mut app = Fenlune::default();
    app.sidebar.add_folder(root).unwrap();
    let mut h = Harness::with(Setup::new().size(960, 760).motion(true), app);
    let below = |h: &Harness<Fenlune>| folder_link(h, "目录外.md").center();
    let start = below(&h);
    let parent = folder_link(&h, "冬天").center();
    h.click_at(parent);
    h.advance(Duration::from_millis(40));
    let part = below(&h);
    h.settle();
    let end = below(&h);
    assert!(start.1 < part.1 && part.1 < end.1);
    assert_eq!(folder_link(&h, "冬天").center(), parent);
    h.click_at(parent);
    h.advance(Duration::from_millis(24));
    let child = folder_link(&h, "1.md");
    assert!(child.node.is_disabled());
    assert!(
        !h.app
            .sidebar
            .entries
            .iter()
            .any(|e| e.path.starts_with(&nested) && e.path != nested)
    );
    h.click_at(child.center());
    assert!(h.app.tabs.current().is_start());
    let moving = below(&h);
    h.click_at(parent);
    assert_eq!(below(&h), moving);
    h.advance(Duration::from_millis(18));
    assert!(below(&h).1 > moving.1);
    h.click_at(below(&h));
    h.settle();
    assert_eq!(
        h.app.tabs.current().document.path.as_deref(),
        Some(sibling.as_path())
    );
    assert_eq!(h.app.tabs.current().document.source, "相邻文稿");
    assert!(h.app.sidebar.fold.is_none());
}

#[test]
fn a_large_branch_reveals_rows_gradually_without_delaying_directory_state() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("日记");
    let nested = root.join("归档");
    fs::create_dir_all(&nested).unwrap();
    for i in 0..120 {
        fs::write(nested.join(format!("记录{i:03}.md")), "原稿").unwrap();
    }
    let mut app = Fenlune::default();
    app.sidebar.add_folder(root).unwrap();
    let mut h = Harness::with(Setup::new().size(960, 880).motion(true), app);
    let parent = folder_link(&h, "归档").center();
    h.click_at(parent);
    h.advance(Duration::from_millis(8));
    folder_link(&h, "记录000.md");
    assert!(h.find(Role::Link, "记录009.md").is_none());
    assert!(
        h.app
            .sidebar
            .entries
            .iter()
            .any(|e| e.path.ends_with("记录119.md"))
    );
    h.settle();
    folder_link(&h, "记录009.md");
    h.click_at(parent);
    h.advance(Duration::from_millis(64));
    assert!(folder_link(&h, "记录000.md").node.is_disabled());
    assert!(h.find(Role::Link, "记录009.md").is_none());
    assert_eq!(h.app.sidebar.entries.len(), 2);
    h.settle();
    assert!(h.find(Role::Link, "记录000.md").is_none());
}

fn roots(h: &Harness<Fenlune>) -> Vec<PathBuf> {
    h.app
        .sidebar
        .entries
        .iter()
        .filter(|entry| entry.depth == 0)
        .map(|entry| entry.path.clone())
        .collect()
}

#[test]
fn collapsing_parents_preserves_hidden_descendants_and_reloads_current_files() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("项目");
    let docs = root.join("docs");
    let nested = docs.join("子目录");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir_all(docs.join("收起")).unwrap();
    fs::write(nested.join("原稿.md"), "这个内容不应存入配置").unwrap();
    fs::write(docs.join("收起/隐藏.md"), "隐藏").unwrap();
    let mut app = start(temp.path());
    app.sidebar.add_folder(root.clone()).unwrap();
    let mut h = window(app);
    for folder in ["docs", "子目录", "收起", "收起"] {
        toggle(&mut h, folder);
    }
    folder_link(&h, "原稿.md");
    toggle(&mut h, "docs");
    toggle(&mut h, "项目");
    fs::write(nested.join("后来新增.md"), "新稿").unwrap();
    toggle(&mut h, "项目");
    assert!(h.find(Role::Link, "原稿.md").is_none());
    toggle(&mut h, "docs");
    folder_link(&h, "原稿.md");
    folder_link(&h, "后来新增.md");
    assert!(h.find(Role::Link, "隐藏.md").is_none());
    toggle(&mut h, "项目");
    drop(h);

    let record = crate::app::config::saved(&temp.path().join("Fenlune"))["folders"].to_string();
    assert!(!record.contains("原稿.md") && !record.contains("这个内容"));
    let mut h = restored(temp.path());
    assert_eq!(roots(&h), [root]);
    assert!(h.find(Role::Link, "docs").is_none());
    toggle(&mut h, "项目");
    folder_link(&h, "后来新增.md");
    assert!(h.find(Role::Link, "隐藏.md").is_none());
    assert!(h.app.tabs.current().is_start());
}

#[test]
fn restart_restores_order_and_independent_expansions_without_opening_documents() {
    let temp = tempdir().unwrap();
    let first = temp.path().join("乙 = 资料");
    let second = temp.path().join("甲");
    for (root, note) in [(&first, "第一篇.md"), (&second, "第二篇.md")] {
        fs::create_dir_all(root.join("同名")).unwrap();
        fs::write(root.join("同名").join(note), "内容").unwrap();
    }
    let mut app = start(temp.path());
    app.sidebar.add_folder(first.clone()).unwrap();
    app.sidebar.add_folder(second.clone()).unwrap();
    let mut h = window(app);
    toggle(&mut h, "同名");
    h.app.sidebar.add_folder(first.clone()).unwrap();
    drop(h);

    let mut h = restored(temp.path());
    assert_eq!(roots(&h), [first, second]);
    folder_link(&h, "第一篇.md");
    assert!(h.find(Role::Link, "第二篇.md").is_none());
    assert!(h.app.tabs.current().is_start());
    assert!(h.app.sidebar.recent.paths.is_empty());
    let other = h
        .all(Role::Link)
        .into_iter()
        .rfind(|n| n.name() == Some("同名"))
        .unwrap();
    h.click_at(other.center());
    settle_tree(&mut h);
    folder_link(&h, "第二篇.md");
}

#[test]
fn startup_defers_profile_until_after_first_frame_and_skips_hidden_group() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("项目");
    fs::create_dir(&root).unwrap();
    let mut app = start(temp.path());
    app.sidebar.add_folder(root.clone()).unwrap();
    let mut h = window(app);
    h.click(Role::Button, "文件夹");
    h.settle();
    drop(h);

    let app = start(temp.path());
    assert!(app.sidebar.entries.is_empty());
    let mut h = Harness::with(Setup::new().size(1040, 880).motion(true), app);
    let header = h.get(Role::Button, "文件夹").rect();
    assert!(h.app.sidebar.entries.is_empty());
    h.advance(Duration::from_millis(40));
    assert_eq!(h.get(Role::Button, "文件夹").rect(), header);
    h.settle();
    assert_eq!(h.get(Role::Button, "文件夹").rect(), header);
    assert_eq!(roots(&h), std::slice::from_ref(&root));
    assert!(!h.app.sidebar.groups.folders_open);
    assert!(h.find(Role::Link, "项目").is_none());
    fs::write(root.join("显示时才读取.md"), "内容").unwrap();
    h.click(Role::Button, "文件夹");
    settle_tree(&mut h);
    folder_link(&h, "显示时才读取.md");
}

#[test]
fn closing_a_root_only_forgets_that_tree_even_with_a_dirty_tab() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("文章");
    let other = temp.path().join("备忘");
    let note = root.join("笔记.md");
    fs::create_dir_all(root.join("子目录")).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(&note, "保留").unwrap();
    let mut app = start(temp.path());
    app.sidebar.add_folder(root.clone()).unwrap();
    app.sidebar.add_folder(other.clone()).unwrap();
    app.open(note.clone());
    let mut h = window(app);
    h.type_text("编辑");
    h.settle();
    let before = h.app.tabs.current().document.source.clone();
    assert!(h.app.tabs.current().document.dirty());
    h.secondary_click(Role::Link, "子目录");
    h.settle();
    assert_eq!(h.all(Role::MenuItem).len(), 1);
    h.get(Role::MenuItem, "新建文件");
    assert!(h.find(Role::MenuItem, "关闭文件夹").is_none());
    h.key(cpui::Key::Escape);
    h.settle();
    h.secondary_click(Role::Link, "文章");
    h.settle();
    assert_eq!(h.all(Role::MenuItem).len(), 2);
    h.get(Role::MenuItem, "新建文件");
    h.click(Role::MenuItem, "关闭文件夹");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, before);
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(&note).unwrap(), "保留");
    assert!(root.join("子目录").is_dir());
    assert_eq!(roots(&h), std::slice::from_ref(&other));
    drop(h);
    let h = restored(temp.path());
    assert_eq!(roots(&h), [other]);
    assert_eq!(h.app.sidebar.recent.paths, [note]);
}

#[test]
fn missing_and_invalid_roots_do_not_hide_available_folders_or_traverse_outside_them() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("本地");
    let missing = temp.path().join("暂不可用");
    let data = temp.path().join("Fenlune");
    fs::create_dir(&data).unwrap();
    fs::create_dir_all(root.join("子目录")).unwrap();
    fs::write(root.join("稿件.md"), "保留").unwrap();
    fs::write(root.join("子目录/不展开.md"), "保留").unwrap();
    let state = serde_json::json!({"folders":{"roots":[
        {"path":missing,"expanded":["."]},
        {"path":"相对路径","expanded":["."]},
        {"path":root,"expanded":[".","../子目录",root.join("子目录")]},
        {"path":root,"expanded":["子目录"]}
    ]}});
    crate::app::config::seed(&data, state.clone());
    let mut h = restored(temp.path());
    assert_eq!(roots(&h), [missing.clone(), root]);
    folder_link(&h, "稿件.md");
    assert!(h.find(Role::Link, "不展开.md").is_none());
    assert_eq!(crate::app::config::saved(&data), state);
    fs::create_dir(&missing).unwrap();
    fs::write(missing.join("恢复.md"), "内容").unwrap();
    toggle(&mut h, "暂不可用");
    folder_link(&h, "恢复.md");
}

#[test]
fn an_explicit_open_before_the_first_frame_keeps_previously_saved_roots() {
    let temp = tempdir().unwrap();
    let first = temp.path().join("先打开");
    let second = temp.path().join("后打开");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    start(temp.path())
        .sidebar
        .add_folder(first.clone())
        .unwrap();
    let mut app = start(temp.path());
    assert!(app.sidebar.add_folder(temp.path().join("不存在")).is_err());
    app.sidebar.add_folder(second.clone()).unwrap();
    drop(app);
    let h = restored(temp.path());
    assert_eq!(roots(&h), [first, second]);
}

#[test]
fn broken_folder_state_is_not_replaced_by_an_incomplete_session() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("项目");
    let data = temp.path().join("Fenlune");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&data).unwrap();
    let file = data.join("settings.json");
    fs::write(&file, [0xff, 0xfe, 0x80]).unwrap();
    let mut h = restored(temp.path());
    h.app.sidebar.add_folder(root.clone()).unwrap();
    h.settle();
    toggle(&mut h, "项目");
    assert_eq!(roots(&h), [root]);
    assert_eq!(fs::read(file).unwrap(), [0xff, 0xfe, 0x80]);
}

#[test]
fn opening_the_sidebar_late_reads_only_the_visible_directory_chain() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("迟打开");
    fs::create_dir_all(root.join("不展开/更深")).unwrap();
    fs::write(root.join("不展开/更深/内文.md"), "保持隐藏").unwrap();
    fs::create_dir(temp.path().join("Fenlune")).unwrap();
    crate::app::config::seed(
        &temp.path().join("Fenlune"),
        serde_json::json!({"folders":{"roots":[{"path":root,"expanded":[".","不展开/更深"]}]}}),
    );
    let app = start(temp.path());
    let mut h = Harness::with(Setup::new().size(440, 660), app);
    h.advance(Duration::from_secs(1));
    assert!(h.app.sidebar.entries.is_empty());
    h.click(Role::Button, "切换侧栏");
    h.advance(Duration::from_millis(40));
    settle_tree(&mut h);
    folder_link(&h, "不展开");
    assert!(h.find(Role::Link, "更深").is_none());
    assert!(h.find(Role::Link, "内文.md").is_none());
    toggle(&mut h, "不展开");
    folder_link(&h, "内文.md");
}

#[test]
fn a_bad_configuration_directory_does_not_block_folder_browsing() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("笔记");
    fs::create_dir_all(root.join("子目录")).unwrap();
    fs::write(temp.path().join("Fenlune"), "占用目录").unwrap();
    fs::write(root.join("子目录/正文.md"), "内容").unwrap();
    let mut app = start(temp.path());
    app.sidebar.add_folder(root).unwrap();
    let mut h = window(app);
    toggle(&mut h, "子目录");
    folder_link(&h, "正文.md");
    assert_eq!(
        fs::read_to_string(temp.path().join("Fenlune")).unwrap(),
        "占用目录"
    );
}

#[test]
fn creating_and_renaming_refresh_every_expanded_copy_of_a_folder() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("手记");
    let nested = root.join("冬天");
    fs::create_dir_all(&nested).unwrap();
    let mut app = Fenlune::default();
    let tree = &mut app.sidebar;
    tree.add_folder(nested.clone()).unwrap();
    tree.add_folder(root.clone()).unwrap();
    tree.expand(2).unwrap();
    let from = nested.join("雪.md");
    let to = nested.join("初雪.md");
    let depths = |tree: &crate::sidebar::Sidebar, path: &Path| {
        tree.entries
            .iter()
            .filter(|e| e.path == path)
            .map(|e| e.depth)
            .collect::<Vec<_>>()
    };
    fs::write(&from, "冬天").unwrap();
    tree.created(&from, 1).unwrap();
    tree.saved_as(&from);
    assert_eq!(depths(tree, &from), [1, 2]);
    fs::rename(&from, &to).unwrap();
    tree.renamed(&from, &to);
    assert!(depths(tree, &from).is_empty());
    assert_eq!(depths(tree, &to), [1, 2]);
    tree.deleted(&to, None);
    assert!(depths(tree, &to).is_empty());
    assert_eq!(depths(tree, &nested), [0, 1]);
}

#[test]
fn new_file_opens_only_the_clicked_branch_when_roots_overlap() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("手记");
    let nested = root.join("冬天");
    fs::create_dir_all(&nested).unwrap();
    let mut app = Fenlune::default();
    app.sidebar.add_folder(nested.clone()).unwrap();
    app.sidebar.add_folder(root).unwrap();
    drop(app.sidebar.collapse(0));
    let mut h = window(app);
    h.settle();
    let winter = h
        .all(Role::Link)
        .into_iter()
        .filter(|row| row.name() == Some("冬天"))
        .collect::<Vec<_>>();
    assert_eq!(winter.len(), 2);
    h.secondary_click_at(winter[1].center());
    h.settle();
    assert!(h.find(Role::MenuItem, "关闭文件夹").is_none());
    h.click(Role::MenuItem, "新建文件");
    settle_tree(&mut h);
    let path = h.app.tabs.current().document.path.as_ref().unwrap();
    assert_eq!(path.parent(), Some(nested.as_path()));
    assert!(path.is_file());
    let entries = &h.app.sidebar.entries;
    assert!(entries[0].kind == EntryKind::Collapsed);
    assert!(entries.iter().any(|e| e.path == *path && e.depth == 2));
}
