use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use cpui::{App, Bitmap, ClipboardImage, Key, Rect, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::app::config;
use crate::app::versions::{Settings, store};
use crate::editor::View;
use crate::file;
use crate::tests::{choose_path, folder_link};
use crate::workflow::Flow;

use super::{DAY, MINUTE, entry, versions};

fn editor(dir: &Path, path: &Path) -> Harness<Fenlune> {
    let mut app = Fenlune::start(Some(path.to_owned()));
    app.restore_local(dir);
    let mut h = Harness::new(app);
    h.settle();
    h
}

fn history(h: &mut Harness<Fenlune>) {
    h.click(Role::Button, "文件");
    h.settle();
    h.click(Role::MenuItem, "历史版本");
    h.settle();
}

fn wait_for(h: &mut Harness<Fenlune>, role: Role, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.find(role, label).is_none() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(3));
        h.frame();
    }
    h.settle();
    h.get(role, label);
}

fn prepared(dir: &Path, text: &str, old: &str) -> PathBuf {
    let path = dir.join("月光 🌙.md");
    fs::write(&path, text).unwrap();
    let target = file::resolve(&path).unwrap();
    store::save(
        &dir.join("history"),
        &target,
        old,
        Settings::default(),
        Utc::now().timestamp_millis() - DAY,
    )
    .unwrap();
    path
}

#[test]
fn preview_compares_with_unsaved_text_and_restoring_is_one_undoable_edit() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let old = "标题\n\n旧正文\n![插图](图.png)";
    let path = prepared(root, "现稿", old);
    let mut h = editor(root, &path);
    h.key(Key::End);
    h.type_text("尚未保存");
    let latest = h.app.tabs.current().document.source.clone();
    assert!(latest.contains("尚未保存"));
    history(&mut h);
    wait_for(&mut h, Role::Button, "恢复此版本");
    h.get(Role::Dialog, "历史版本");
    h.get(Role::Label, &latest);
    h.get(Role::Label, "旧正文");
    h.get(Role::Label, "+ 1 行");
    h.get(Role::Label, "− 4 行");
    assert_eq!(
        h.click(Role::Button, "复制旧版正文").clipboard.as_deref(),
        Some(old)
    );
    h.settle();
    h.type_text("预览只读");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, latest);
    h.click(Role::Button, "恢复此版本");
    h.settle();
    assert!(
        matches!(h.app.flow, Flow::Idle),
        "弹窗 {:?}, 按钮 {:?}",
        h.all(Role::Dialog)
            .iter()
            .map(|e| e.name().unwrap_or_default().to_owned())
            .collect::<Vec<_>>(),
        h.find(Role::Button, "恢复此版本").map(|e| e.rect())
    );
    assert_eq!(h.app.tabs.current().document.source, old);
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "现稿");
    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, latest);
    assert!(h.app.tabs.current().document.dirty());
    h.key(Key::Redo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, old);
    fs::write(&path, "其他程序改写").unwrap();
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(!matches!(h.app.flow, Flow::Idle));
    assert_eq!(fs::read_to_string(&path).unwrap(), "其他程序改写");
    assert_eq!(
        versions(&root.join("history"), &file::resolve(&path).unwrap()).len(),
        1
    );
}

#[test]
fn selecting_an_older_empty_snapshot_works_while_disabled_and_undo_returns_to_clean() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = prepared(root, "磁盘原稿", "昨日");
    let earlier = Utc::now().timestamp_millis() - DAY;
    let target = file::resolve(&path).unwrap();
    let latest = earlier + 60 * MINUTE;
    store::save(
        &root.join("history"),
        &target,
        "",
        Settings::default(),
        latest,
    )
    .unwrap();
    store::save(
        &root.join("history"),
        &target,
        "最近一份",
        Settings::default(),
        latest + 60 * MINUTE,
    )
    .unwrap();
    config::seed(root, serde_json::json!({"history":{"enabled":false}}));
    let mut h = editor(root, &path);
    h.resize(1120., 740.);
    h.app.tabs.current_mut().editor.view = View::Read;
    h.settle();
    history(&mut h);
    wait_for(&mut h, Role::Button, "恢复此版本");
    h.get(Role::Label, "最近一份");
    h.click(Role::Button, &entry(latest).label());
    wait_for(&mut h, Role::Label, "− 0 行");
    h.click(Role::Button, "恢复此版本");
    h.settle();
    assert!(h.app.tabs.current().document.source.is_empty());
    assert!(h.app.tabs.current().document.dirty());
    assert!(h.app.tabs.current().info().dirty);
    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "磁盘原稿");
    assert!(!h.app.tabs.current().document.dirty());
    assert!(!h.app.tabs.current().info().dirty);
    h.key(Key::Redo);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(fs::read(&path).unwrap().is_empty());
    assert!(h.app.finish_versions().is_none());
    assert_eq!(versions(&root.join("history"), &target).len(), 3);
}

#[test]
fn noops_and_cancelled_saves_make_no_history_but_actual_save_as_has_its_own_history() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let original = root.join("旧名.md");
    let copy = root.join("新名.md");
    let folder = root.join("history");
    fs::write(&original, "正文").unwrap();
    let mut h = editor(root, &original);
    h.shortcut(Shortcut::command('s'));
    h.shortcut(Shortcut::command('s').shift());
    choose_path(&mut h, vec![]);
    h.settle();
    assert!(h.app.finish_versions().is_none());
    assert!(!folder.exists());
    h.key(Key::End);
    h.type_text("第一版");
    h.shortcut(Shortcut::command('s'));
    let one = h.app.tabs.current().document.source.clone();
    h.type_text("第二版");
    h.shortcut(Shortcut::command('s').shift());
    choose_path(&mut h, vec![copy.clone()]);
    h.settle();
    assert!(h.app.finish_versions().is_none());
    let first = versions(&folder, &file::resolve(&original).unwrap());
    let second = versions(&folder, &file::resolve(&copy).unwrap());
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].1, one);
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].1, fs::read_to_string(copy).unwrap());
    assert_ne!(first[0].1, second[0].1);
}

#[test]
fn unsaved_draft_and_empty_history_explain_when_recording_starts() {
    let dir = tempdir().unwrap();
    let mut app = Fenlune::with_draft();
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    history(&mut h);
    h.get(Role::Label, "首次保存后才能记录历史版本");
    h.key(Key::Escape);
    h.settle();
    let file = dir.path().join("空白.md");
    fs::write(&file, "").unwrap();
    let mut h = editor(dir.path(), &file);
    history(&mut h);
    wait_for(
        &mut h,
        Role::Label,
        "暂无历史版本。有更改并成功保存后，会在本机记录快照。",
    );
    h.key(Key::Escape);
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(!dir.path().join("history").exists());
}

#[test]
fn side_by_side_history_aligns_wrapped_lines_and_scrolls_as_one_view() {
    let dir = tempdir().unwrap();
    let tail = (1..=90).map(|n| format!("第 {n} 段\n")).collect::<String>();
    let long = "沿着石板路走过一座小桥。".repeat(8);
    let old = format!("开头\n旧行\n共同正文\n{tail}");
    let current = format!("开头\n{long}\n仅新稿有这一行\n共同正文\n{tail}");
    let path = prepared(dir.path(), &current, &old);
    let mut h = editor(dir.path(), &path);
    h.resize(1120., 620.);
    h.settle();
    history(&mut h);
    wait_for(&mut h, Role::Button, "恢复此版本");
    let date = h
        .all(Role::Button)
        .into_iter()
        .find(|b| {
            b.name()
                .is_some_and(|s| s.starts_with("20") && s.contains(':'))
        })
        .unwrap()
        .rect();
    let left = h.get(Role::Label, "历史快照").rect();
    let right = h.get(Role::Label, "当前正文").rect();
    assert!(date.w < 175. && date.right() < left.x && left.x < right.x);
    let a = h.get(Role::Label, "旧行").rect();
    let b = h.get(Role::Label, &long).rect();
    assert!(a.right() < b.x && (a.y - b.y).abs() < 1. && b.h > a.h);
    let aligned = |h: &Harness<Fenlune>, label: &str| -> [Rect; 2] {
        let pair: Vec<_> = h
            .all(Role::Label)
            .into_iter()
            .filter(|item| item.name() == Some(label))
            .map(|item| item.rect())
            .collect();
        assert_eq!(pair.len(), 2, "{label}");
        assert!(pair[0].right() < pair[1].x && (pair[0].y - pair[1].y).abs() < 1.);
        [pair[0], pair[1]]
    };
    let common = aligned(&h, "共同正文");
    assert!(common[0].y >= h.get(Role::Label, "仅新稿有这一行").rect().bottom());
    h.scroll_at((common[1].x + 8., common[1].y + 5.), 0., 20_000.);
    h.settle();
    let end = aligned(&h, "第 90 段");
    assert!(end[1].bottom() <= h.get(Role::Button, "恢复此版本").rect().y);
    h.scroll_at((end[0].x + 8., end[0].y + 5.), 0., -20_000.);
    h.settle();
    aligned(&h, "开头");
    assert_eq!(
        h.click(Role::Button, "复制旧版正文").clipboard.as_deref(),
        Some(old.as_str())
    );
    h.key(Key::Escape);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, current);
    assert_eq!(fs::read_to_string(path).unwrap(), current);
}

#[test]
fn narrow_preview_keeps_the_actions_reachable() {
    let dir = tempdir().unwrap();
    let path = prepared(dir.path(), "最新", "旧稿\n中文");
    let mut h = editor(dir.path(), &path);
    for scale in [1., 2.] {
        h.resize(440., 300.);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        h.click(Role::Button, "切换侧栏");
        h.settle();
        history(&mut h);
        wait_for(&mut h, Role::Button, "恢复此版本");
        for (role, label) in [
            (Role::Button, "关闭历史版本"),
            (Role::ComboBox, "选择历史版本"),
            (Role::Button, "复制旧版正文"),
            (Role::Button, "恢复此版本"),
        ] {
            let r = h.get(role, label).rect();
            assert!(
                r.x >= 0. && r.y >= 0. && r.right() <= 440. && r.bottom() <= 300.,
                "{scale} {label} {r:?}"
            );
        }
        h.click(Role::Button, "关闭历史版本");
        h.settle();
        assert!(matches!(h.app.flow, Flow::Idle));
    }
}

#[test]
fn a_history_failure_never_marks_a_successful_document_save_as_failed() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("稿.md");
    fs::write(&path, "正文").unwrap();
    fs::write(root.join("history"), "非目录").unwrap();
    let mut h = editor(root, &path);
    h.type_text("已更改");
    h.shortcut(Shortcut::command('s'));
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(!h.app.tabs.current().document.dirty());
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        h.app.tabs.current().document.source
    );
    let queued = h.app.finish_versions();
    assert!(queued.is_some() || h.find(Role::Status, "历史版本").is_some());
    assert_eq!(fs::read_to_string(root.join("history")).unwrap(), "非目录");
}

#[test]
fn a_cancelled_batch_records_only_the_written_tab_with_its_final_image_link() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    config::seed(root, serde_json::json!({"image_location":"assets"}));
    let mut app = Fenlune::with_draft();
    app.restore_local(root);
    let pixels = Bitmap::from_rgba(1, 1, vec![0, 22, 99, 255]).unwrap();
    let image = ClipboardImage::from_bitmap(&pixels).unwrap();
    let name = app.tabs.images.paste(None, image).unwrap();
    let mut h = Harness::new(app);
    h.type_text(&format!("![截图]({name})"));
    h.shortcut(Shortcut::command('n'));
    h.type_text("未保存的第二篇");
    let first = root.join("第一篇.md");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    choose_path(&mut h, vec![first.clone()]);
    choose_path(&mut h, vec![]);
    h.settle();
    assert!(h.app.finish_versions().is_none());
    let saved = fs::read_to_string(&first).unwrap();
    assert!(saved.contains("assets/shot-"), "{saved}");
    assert!(!saved.contains("draft-images"));
    let snapshots = versions(&root.join("history"), &file::resolve(&first).unwrap());
    assert_eq!(snapshots.len(), 1);
    assert_eq!(snapshots[0].1, saved);
    assert_eq!(root.join("history").read_dir().unwrap().count(), 1);
    assert!(
        h.app
            .tabs
            .pages
            .iter()
            .any(|t| t.document.source == "未保存的第二篇" && t.document.dirty())
    );
}

#[test]
fn sidebar_preview_does_not_open_the_file_until_restoring_and_preserves_other_edits() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = prepared(root, "已保存的原稿", "一份旧稿");
    let other = root.join("写作中.md");
    fs::write(&other, "写作中").unwrap();
    let mut app = Fenlune::start(Some(other.clone()));
    app.restore_local(root);
    app.sidebar.add_folder(root.to_owned()).unwrap();
    let mut h = Harness::new(app);
    h.resize(1150., 720.);
    h.settle();
    h.type_text("新内容");
    h.settle();
    let unsaved = h.app.tabs.current().document.source.clone();
    let link = folder_link(&h, "月光 🌙.md");
    h.secondary_click_at(link.center());
    h.settle();
    h.click(Role::MenuItem, "历史版本");
    wait_for(&mut h, Role::Button, "恢复此版本");
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&other));
    h.click(Role::Button, "恢复此版本");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&path));
    assert_eq!(h.app.tabs.current().document.source, "一份旧稿");
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "已保存的原稿");
    assert_eq!(h.app.tabs.pages[0].document.source, unsaved);
    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "已保存的原稿");
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn successful_save_is_visible_immediately_without_waiting_for_the_worker() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("新稿.md");
    let mut app = Fenlune::with_draft();
    app.restore_local(root);
    let mut h = Harness::new(app);
    h.type_text("有变动");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![path.clone()]);
    history(&mut h);
    wait_for(&mut h, Role::Label, "与当前正文相同");
    assert_eq!(
        h.click(Role::Button, "复制旧版正文").clipboard.as_deref(),
        Some("有变动")
    );
    h.key(Key::Escape);
    h.settle();
    assert!(!h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "有变动");
}

#[test]
fn disabling_the_recorder_does_not_backfill_on_reopening_or_on_a_clean_save() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("暂不记录.md");
    fs::write(&path, "正文").unwrap();
    config::seed(root, serde_json::json!({"history":{"enabled":false}}));
    let mut h = editor(root, &path);
    h.type_text("关闭时更新");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    history(&mut h);
    wait_for(
        &mut h,
        Role::Label,
        "暂无历史版本。当前选择了「不保留」，保存时不会新增快照。",
    );
    drop(h);
    config::update(root, |c| c.history.enabled = true).unwrap();
    let mut h = editor(root, &path);
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(!root.join("history").exists());
    h.type_text("重新开启后");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(h.app.finish_versions().is_none());
    let kept = versions(&root.join("history"), &file::resolve(&path).unwrap());
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].1, fs::read_to_string(path).unwrap());
}

#[test]
fn inactive_documents_expire_after_the_first_frame_even_when_recording_is_off() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("不再访问.md");
    let folder = root.join("history");
    let time = Utc::now().timestamp_millis() - 31 * DAY;
    store::save(&folder, &path, "未打开", Settings::default(), time).unwrap();
    config::seed(
        root,
        serde_json::json!({"history":{"enabled":false, "policy":"fixed"}}),
    );
    let mut app = Fenlune::default();
    app.restore_local(root);
    let mut h = Harness::new(app);
    h.frame();
    assert!(h.app.versions.worker.is_none());
    assert_eq!(versions(&folder, &path).len(), 1);
    h.advance(Duration::from_secs(3));
    assert!(h.app.versions.worker.is_some());
    assert!(h.app.finish_versions().is_none());
    assert!(versions(&folder, &path).is_empty());
    assert!(h.app.tabs.current().is_start());
}

#[test]
fn malformed_settings_prevent_both_maintenance_and_new_snapshots() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("文稿.md");
    fs::write(&path, "现稿").unwrap();
    let target = file::resolve(&path).unwrap();
    let folder = root.join("history");
    let old = Utc::now().timestamp_millis() - 91 * DAY;
    store::save(&folder, &target, "旧版", Settings::default(), old).unwrap();
    config::seed(root, serde_json::json!({"history":{"interval_minutes":0}}));
    let mut h = editor(root, &path);
    h.advance(Duration::from_secs(3));
    h.type_text("今日");
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(h.app.versions.worker.is_none());
    assert!(!h.app.tabs.current().document.dirty());
    assert_eq!(versions(&folder, &target), [(old, "旧版".into())]);
    assert_eq!(config::saved(root)["history"]["interval_minutes"], 0);
}

#[test]
fn restoring_the_saved_version_over_unsaved_text_stays_dirty_and_can_be_undone() {
    let dir = tempdir().unwrap();
    let path = prepared(dir.path(), "初稿", "初稿");
    let mut h = editor(dir.path(), &path);
    h.key(Key::End);
    h.type_text("下一句");
    h.settle();
    let draft = h.app.tabs.current().document.source.clone();
    history(&mut h);
    wait_for(&mut h, Role::Button, "恢复此版本");
    h.click(Role::Button, "恢复此版本");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "初稿");
    assert!(h.app.tabs.current().document.dirty());
    h.key(Key::Undo);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, draft);
    h.key(Key::Redo);
    h.settle();
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(!h.app.tabs.current().document.dirty());
    assert!(h.app.finish_versions().is_none());
    assert_eq!(
        versions(&dir.path().join("history"), &file::resolve(&path).unwrap()).len(),
        1
    );
}

#[test]
fn corrupted_latest_snapshot_shows_an_error_and_older_versions_are_still_selectable() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = prepared(root, "保留原件", "可恢复");
    let folder = root.join("history");
    let target = file::resolve(&path).unwrap();
    let first = super::archive(&folder, &target).list().unwrap()[0];
    let now = Utc::now().timestamp_millis();
    store::save(&folder, &target, "将损坏", Settings::default(), now).unwrap();
    let directory = folder.read_dir().unwrap().next().unwrap().unwrap().path();
    fs::write(
        directory.join(format!("snapshot-{now}-{now}.md.gz")),
        [1, 2, 3],
    )
    .unwrap();
    let mut h = editor(root, &path);
    history(&mut h);
    wait_for(&mut h, Role::ComboBox, "选择历史版本");
    assert!(h.find(Role::Button, "恢复此版本").is_none());
    assert!(h.all(Role::Label).iter().any(|e| {
        e.name()
            .is_some_and(|name| name.contains("无法预览这份快照"))
    }));
    h.click(Role::ComboBox, "选择历史版本");
    h.settle();
    h.click(Role::ListBoxOption, &first.label());
    wait_for(&mut h, Role::Button, "恢复此版本");
    assert_eq!(
        h.click(Role::Button, "复制旧版正文").clipboard.as_deref(),
        Some("可恢复")
    );
    h.click(Role::Button, "恢复此版本");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "可恢复");
    assert_eq!(fs::read_to_string(&path).unwrap(), "保留原件");
}
