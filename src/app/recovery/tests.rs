use std::fs;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[cfg(windows)]
use cpui::FileDialog;
use cpui::{App, Bitmap, ClipboardImage, Key, Shortcut, TextScale, Waker, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::{Edition, Fenlune};
use crate::data::DataRoot;
use crate::document::Document;
use crate::style;
use crate::tests::choose_path;
use crate::workflow::Flow;
#[cfg(windows)]
use crate::workflow::Picker;
use crate::{launch, launch_with_data};

use super::{State, store};

fn start(root: &Path) -> Harness<Fenlune> {
    let mut h = Harness::new(launch(None, Some(root.to_owned())));
    h.resize(960, 680);
    h.settle();
    h
}

fn directory(root: &Path) -> PathBuf {
    root.join("Fenlune/recovery")
}

fn first_copy(root: &Path) -> PathBuf {
    directory(root)
        .read_dir()
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.extension().is_some_and(|ext| ext == "draft"))
        .unwrap()
}

fn checkpoint(h: &mut Harness<Fenlune>) {
    h.settle();
    let recovery = h.app.recovery.as_mut().unwrap();
    assert!(recovery.scheduled);
    recovery.checkpoint(&h.app.tabs);
}

fn leave_draft(root: &Path, text: &str) {
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text(text);
    checkpoint(&mut h);
    // 不发送正常关闭请求，释放窗口和文件锁，模拟下次启动时的磁盘状态。
}

#[test]
fn each_edition_offers_only_its_own_drafts_even_when_both_are_open() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let data = root.join("中文 安装/data");
    let installed = || {
        let mut h = Harness::new(launch_with_data(
            None,
            Ok(DataRoot {
                edition: Edition::Installed,
                path: data.clone(),
            }),
        ));
        h.resize(960, 680);
        h.settle();
        h
    };
    leave_draft(root, "便携版的未保存内容");
    let mut a = installed();
    assert!(matches!(a.app.flow, Flow::Idle));
    a.shortcut(Shortcut::command('n'));
    a.type_text("安装版的未保存内容");
    checkpoint(&mut a);
    drop(a);
    let mut portable = start(root);
    let mut installed = installed();
    for (h, expected) in [
        (&mut portable, "便携版的未保存内容"),
        (&mut installed, "安装版的未保存内容"),
    ] {
        h.click(Role::Button, "恢复");
        h.settle();
        h.shortcut(Shortcut::command(Key::Tab));
        h.settle();
        assert_eq!(h.app.tabs.current().document.source, expected);
        assert!(h.app.tabs.current().document.dirty());
    }
    let saved = root.join("手动保存.md");
    installed.shortcut(Shortcut::command('s'));
    choose_path(&mut installed, vec![saved.clone()]);
    installed.settle();
    drop(installed);
    drop(portable);
    assert_eq!(fs::read_to_string(saved).unwrap(), "安装版的未保存内容");
    assert!(store::scan(&data.join("recovery")).is_empty());
    let drafts = store::scan(&directory(root));
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].draft.source, "便携版的未保存内容");
}

#[test]
fn saving_a_recovered_file_suggests_a_separate_copy_next_to_its_source() {
    for suffix in ["md", "mdown", "MARKDOWN"] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let folder = root.join("文稿 资料");
        fs::create_dir(&folder).unwrap();
        let source = folder.join(format!("夜读.二稿.{suffix}"));
        let original = "\u{feff}第一行\r\n第二行";
        fs::write(&source, original).unwrap();
        let mut h = Harness::new(launch(Some(source.clone()), Some(root.to_owned())));
        h.settle();
        h.shortcut(Shortcut::command(Key::End));
        h.type_text("，月亮🌙");
        checkpoint(&mut h);
        drop(h);

        let mut h = start(root);
        h.click(Role::Button, "恢复");
        h.settle();
        h.shortcut(Shortcut::command('s'));
        let dialog = &h.output().file_dialog.as_ref().unwrap().1;
        assert_eq!(dialog.directory.as_deref(), Some(folder.as_path()));
        let copy = folder.join(dialog.file_name.as_deref().unwrap());
        assert_eq!(copy.parent(), Some(folder.as_path()));
        assert_eq!(copy.extension(), source.extension());
        assert!(
            copy.file_stem()
                .unwrap()
                .to_string_lossy()
                .starts_with("夜读.二稿")
        );
        assert!(!copy.exists());
        choose_path(&mut h, vec![]);
        h.settle();
        assert!(h.app.tabs.current().document.path.is_none());
        assert!(h.app.tabs.current().document.dirty());
        assert!(!copy.exists());
        fs::write(&copy, "已有副本").unwrap();
        h.shortcut(Shortcut::command('s'));
        let dialog = &h.output().file_dialog.as_ref().unwrap().1;
        let other = folder.join(dialog.file_name.as_deref().unwrap());
        assert!(!other.exists());
        choose_path(&mut h, vec![other.clone()]);
        h.settle();
        assert_eq!(
            fs::read_to_string(other).unwrap(),
            format!("{original}，月亮🌙")
        );
        assert_eq!(fs::read_to_string(copy).unwrap(), "已有副本");
        assert_eq!(fs::read_to_string(source).unwrap(), original);
    }
}

#[test]
fn a_renamed_recovery_keeps_its_new_title_and_image_directory_across_another_exit() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("旧稿.mdown");
    let original = "![月](assets/插图.png)";
    fs::write(&path, original).unwrap();
    let mut h = Harness::new(launch(Some(path.clone()), Some(root.to_owned())));
    h.settle();
    h.type_text("前言\n\n");
    checkpoint(&mut h);
    drop(h);

    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    h.click(Role::TextInput, "文件名");
    h.key(Key::SelectAll);
    h.type_text("改名.二稿");
    h.key(Key::Enter);
    checkpoint(&mut h);
    assert_eq!(h.app.tabs.current().name(), "改名.二稿");
    drop(h);

    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    let tab = h.app.tabs.current();
    assert_eq!(tab.name(), "改名.二稿");
    assert!(tab.document.path.is_none());
    assert_eq!(tab.document.image_base().and_then(Path::parent), Some(root));
    assert_eq!(tab.document.source, format!("前言\n\n{original}"));
    h.shortcut(Shortcut::command('s'));
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    let copy = root.join(dialog.file_name.as_deref().unwrap());
    assert_eq!(copy.extension(), path.extension());
    assert!(
        copy.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("改名.二稿")
    );
    assert!(!root.join("改名.二稿.mdown").exists());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn recovering_outside_an_available_folder_does_not_recreate_it_or_offer_other_file_types() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("已移动");
    for (suffix, expected) in [("mdown", "mdown"), ("exe", "md")] {
        let origin = missing.join(format!("湖心.{suffix}"));
        let draft = Document::recovered("原始正文".into(), Default::default(), Some(origin));
        let mut h = start(dir.path());
        h.app.tabs.recover("湖心", draft, 0);
        h.settle();
        h.shortcut(Shortcut::command('s'));
        let dialog = &h.output().file_dialog.as_ref().unwrap().1;
        assert!(dialog.directory.is_none());
        let name = Path::new(dialog.file_name.as_deref().unwrap());
        assert_eq!(name.extension().unwrap(), expected);
        choose_path(&mut h, vec![]);
        h.settle();
        assert!(!missing.exists());
        assert_eq!(h.app.tabs.current().document.source, "原始正文");
    }
}

#[test]
fn recovering_relative_images_keeps_the_original_base_without_reopening_it_for_writes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let assets = root.join("assets");
    fs::create_dir(&assets).unwrap();
    let image = Bitmap::from_rgba(50, 30, vec![180; 50 * 30 * 4]).unwrap();
    let png = ClipboardImage::from_bitmap(&image).unwrap();
    fs::write(assets.join("预览.png"), png.png()).unwrap();
    let note = root.join("笔记.md");
    let original = "![示例|40](assets/预览.png \"标题\")";
    fs::write(&note, original).unwrap();
    let mut h = Harness::new(launch(Some(note.clone()), Some(root.to_owned())));
    h.settle();
    h.type_text("开头\n\n");
    checkpoint(&mut h);
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    assert!(h.app.tabs.current().document.path.is_none());
    assert_eq!(
        h.app.tabs.current().document.image_base(),
        Some(note.as_path())
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.find(Role::Image, "示例").is_none() {
        h.frame();
        assert!(Instant::now() < deadline, "恢复稿未显示原图");
        std::thread::yield_now();
    }
    h.settle();
    assert_eq!(h.get(Role::Image, "示例").rect().w, 40.);
    assert!(h.app.tabs.current().info().dirty);
    let dst = root.join("新目录");
    fs::create_dir(&dst).unwrap();
    let copy = dst.join("副本.md");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![copy.clone()]);
    h.settle();
    assert_eq!(
        fs::read_to_string(copy).unwrap(),
        "开头\n\n![示例|40](../assets/预览.png \"标题\")"
    );
    assert_eq!(fs::read_to_string(&note).unwrap(), original);
    assert_eq!(fs::read(assets.join("预览.png")).unwrap(), png.png());
    assert!(!h.app.tabs.current().info().dirty);
}

fn wait_for_writer(h: &mut Harness<Fenlune>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while h
        .app
        .recovery
        .as_ref()
        .unwrap()
        .copies
        .values()
        .any(|copy| matches!(copy.state, State::Writing))
    {
        assert!(Instant::now() < deadline, "后台写入没有结束");
        h.frame();
    }
}

#[test]
fn three_drafts_reopen_independently_without_replacing_an_externally_changed_file() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let original = root.join("原始 文稿.md");
    fs::write(&original, "\u{feff}正文\r\n").unwrap();
    let mut h = Harness::new(launch(Some(original.clone()), Some(root.to_owned())));
    h.type_text("补充");
    h.shortcut(Shortcut::command('n'));
    h.type_text("甲🌙乙");
    h.key(Key::Left);
    h.shortcut(Shortcut::command('n'));
    h.type_text("第二篇\n\n结尾\n");
    checkpoint(&mut h);
    drop(h);
    assert_eq!(fs::read_to_string(&original).unwrap(), "\u{feff}正文\r\n");
    fs::write(&original, "来自另一编辑器").unwrap();
    let recent = root.join("Fenlune/settings.json");
    let paths = fs::read(&recent).unwrap();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.click(Role::Button, "全部恢复");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 3);
    for tab in &h.app.tabs.pages {
        assert!(tab.document.dirty());
        assert!(tab.document.path.is_none());
        assert!(!tab.is_start());
    }
    assert_eq!(fs::read(&recent).unwrap(), paths);
    h.click(Role::Tab, "未命名 2");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "第二篇\n\n结尾\n");
    h.click(Role::Tab, "未命名");
    h.settle();
    h.type_text("新");
    assert_eq!(h.app.tabs.current().document.source, "甲🌙新乙");
    h.click(Role::Tab, "原始 文稿");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "补充正文\n");
    h.shortcut(Shortcut::command('s'));
    let copy = root.join("保存副本.md");
    choose_path(&mut h, vec![copy.clone()]);
    assert_eq!(fs::read_to_string(copy).unwrap(), "\u{feff}补充正文\r\n");
    assert_eq!(fs::read_to_string(original).unwrap(), "来自另一编辑器");
    checkpoint(&mut h);
    drop(h);
    let pending = store::scan(&directory(root));
    assert_eq!(pending.len(), 2);
    assert!(pending.iter().any(|p| p.draft.source == "甲🌙新乙"));
}

#[test]
fn normal_start_clean_documents_and_preedit_do_not_create_backups() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.advance(Duration::from_secs(6));
    h.get(Role::Button, "新建文件");
    h.shortcut(Shortcut::command('n'));
    h.compose("yueguang");
    h.advance(Duration::from_secs(5));
    assert!(!directory(root).exists());
    h.type_text("月光");
    h.advance(Duration::from_secs(1));
    assert!(!directory(root).exists());
    h.compose("shouji");
    checkpoint(&mut h);
    drop(h);
    let pending = store::scan(&directory(root));
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].draft.source, "月光");
}

#[cfg(windows)]
#[test]
fn opening_a_system_dialog_checkpoints_edits_even_if_the_owner_disappears() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("刚输入的正文");
    h.settle();
    assert!(h.app.recovery.as_ref().unwrap().scheduled);
    assert!(!directory(root).exists());
    // 离屏窗口没有原生句柄，模拟已排队的选择器在显示前失去所属窗口。
    h.app.flow = Flow::SystemDialog(Picker::Open, FileDialog::open_file());
    h.frame();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert!(h.app.tabs.current().document.dirty());
    drop(h);
    let pending = store::scan(&directory(root));
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].draft.source, "刚输入的正文");
}

#[test]
fn later_escape_and_a_second_interruption_keep_a_single_copy_until_save() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    leave_draft(root, "稍后处理");
    let mut h = start(root);
    h.click(Role::Button, "稍后");
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(h.app.tabs.current().is_start());
    assert!(!h.app.close_requested(Window::MAIN));
    h.frame();
    assert!(h.output().close_window);
    drop(h);
    let mut h = start(root);
    h.key(Key::Escape);
    h.settle();
    h.get(Role::Button, "新建文件");
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![]);
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    let copy = root.join("恢复.md");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![copy.clone()]);
    drop(h);
    assert_eq!(fs::read_to_string(copy).unwrap(), "稍后处理");
    assert_eq!(directory(root).read_dir().unwrap().count(), 0);
    assert!(matches!(start(root).app.flow, Flow::Idle));
}

#[test]
fn two_live_instances_and_a_pending_offer_hold_separate_claims() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut a = start(root);
    a.shortcut(Shortcut::command('n'));
    a.type_text("第一个窗口");
    checkpoint(&mut a);
    wait_for_writer(&mut a);
    assert_eq!(directory(root).read_dir().unwrap().count(), 2);
    let mut b = start(root);
    assert!(matches!(b.app.flow, Flow::Idle));
    b.shortcut(Shortcut::command('n'));
    b.type_text("第二个窗口");
    checkpoint(&mut b);
    wait_for_writer(&mut b);
    drop(a);
    let mut c = start(root);
    c.get(Role::Button, "恢复");
    assert!(matches!(start(root).app.flow, Flow::Idle));
    c.click(Role::Button, "恢复");
    c.settle();
    assert_eq!(c.app.tabs.current().document.source, "第一个窗口");
    drop(c);
    drop(b);
    let mut h = start(root);
    h.click(Role::Button, "全部恢复");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_ne!(h.app.tabs.pages[0].name(), h.app.tabs.pages[1].name());
    assert_ne!(
        h.app.tabs.pages[0].document.source,
        h.app.tabs.pages[1].document.source
    );
}

#[test]
fn discarding_requires_confirmation_and_leaves_other_files_alone() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    leave_draft(root, "明确放弃");
    let other = directory(root).join("other.draft");
    fs::write(&other, "无关文件").unwrap();
    let mut h = start(root);
    h.click(Role::Button, "丢弃…");
    h.settle();
    h.click(Role::Button, "取消");
    h.settle();
    h.get(Role::Button, "恢复");
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "丢弃…");
    h.settle();
    h.click(Role::Button, "确认丢弃");
    h.settle();
    h.get(Role::Button, "新建文件");
    assert!(matches!(start(root).app.flow, Flow::Idle));
    assert_eq!(fs::read_to_string(other).unwrap(), "无关文件");
    assert_eq!(directory(root).read_dir().unwrap().count(), 1);
}

#[test]
fn normal_exit_with_discard_waits_for_queued_writes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("不保存");
    checkpoint(&mut h);
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "不保存");
    assert!(h.output().close_window);
    assert_eq!(directory(root).read_dir().unwrap().count(), 0);
    assert!(matches!(start(root).app.flow, Flow::Idle));
}

#[test]
fn worker_wakes_the_app_without_frames_and_does_not_reschedule_unchanged_text() {
    let dir = tempdir().unwrap();
    let mut h = start(dir.path());
    let (signal, wakes) = mpsc::channel();
    h.ctx.set_waker(Waker::new(move || {
        let _ = signal.send(());
    }));
    h.shortcut(Shortcut::command('n'));
    h.type_text("初稿");
    h.type_text("，定稿");
    h.settle();
    // 模拟最小化后不再绘制，只处理计时和写入完成两次唤醒。
    for _ in 0..2 {
        wakes.recv_timeout(Duration::from_secs(8)).unwrap();
        h.app.recovery.as_mut().unwrap().poll(&h.app.tabs);
    }
    h.key(Key::Left);
    h.settle();
    assert!(!h.app.recovery.as_ref().unwrap().scheduled);
    drop(h);
    let pending = store::scan(&directory(dir.path()));
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].draft.source, "初稿，定稿");
}

#[test]
fn cancelled_bulk_save_only_retires_the_copy_that_was_saved() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("第一份已保存");
    h.shortcut(Shortcut::command('n'));
    h.type_text("第二份仍需保护");
    checkpoint(&mut h);
    let file = root.join("第一份.md");
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    h.click(Role::Button, "全部保存");
    choose_path(&mut h, vec![file.clone()]);
    choose_path(&mut h, vec![]);
    assert!(!h.output().close_window);
    assert_eq!(h.app.tabs.pages.len(), 2);
    drop(h);
    assert_eq!(fs::read_to_string(file).unwrap(), "第一份已保存");
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "第二份仍需保护");
    h.shortcut(Shortcut::command('w'));
    h.click(Role::Button, "不保存");
    drop(h);
    assert_eq!(directory(root).read_dir().unwrap().count(), 0);
}

#[test]
fn empty_edit_remains_unsaved_and_does_not_replace_a_file_opened_at_startup() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let path = root.join("内容.md");
    fs::write(&path, "原稿").unwrap();
    let mut h = Harness::new(launch(Some(path.clone()), Some(root.to_owned())));
    h.key(Key::SelectAll);
    h.key(Key::Backspace);
    checkpoint(&mut h);
    drop(h);
    let mut h = Harness::new(launch(Some(path.clone()), Some(root.to_owned())));
    h.settle();
    h.click(Role::Button, "恢复");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.source, "原稿");
    h.shortcut(Shortcut::command(Key::Tab));
    let doc = &h.app.tabs.current().document;
    assert!(doc.source.is_empty() && doc.path.is_none() && doc.dirty());
    h.shortcut(Shortcut::command('w'));
    h.settle();
    h.click(Role::Button, "取消");
    assert_eq!(fs::read_to_string(path).unwrap(), "原稿");
}

#[test]
fn title_changes_update_the_copy_and_undo_to_clean_retires_it() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("写完再改名");
    checkpoint(&mut h);
    wait_for_writer(&mut h);
    h.click(Role::TextInput, "文件名");
    h.key(Key::SelectAll);
    h.type_text("月光.草稿");
    h.key(Key::Enter);
    checkpoint(&mut h);
    wait_for_writer(&mut h);
    let data = fs::read_to_string(first_copy(root)).unwrap();
    assert_eq!(data.lines().nth(1), Some("月光.草稿"));
    h.key(Key::Undo);
    h.settle();
    assert!(!h.app.tabs.current().document.dirty());
    h.key(Key::Redo);
    checkpoint(&mut h);
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    assert_eq!(h.app.tabs.current().name(), "月光.草稿");
    assert_eq!(h.app.tabs.current().document.source, "写完再改名");
}

#[test]
fn a_missing_or_relative_data_directory_never_falls_back_to_the_working_directory() {
    for data in [None, Some(PathBuf::from("relative"))] {
        let mut h = Harness::new(launch(None, data));
        h.shortcut(Shortcut::command('n'));
        h.type_text("需要手动保存");
        h.settle();
        h.get(Role::Label, "草稿备份失败，请手动保存");
        assert!(h.app.recovery.as_ref().unwrap().writer.is_none());
        assert!(matches!(h.app.flow, Flow::Idle));
    }
}

#[cfg(windows)]
#[test]
fn a_failed_replace_keeps_the_last_complete_draft_and_retries() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("最初的文字");
    checkpoint(&mut h);
    wait_for_writer(&mut h);
    let path = first_copy(root);
    let before = fs::read(&path).unwrap();
    // 仅允许其他句柄读取，模拟有外部程序暂时阻止 Windows 替换副本。
    let guard = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    h.type_text("，后来补充");
    checkpoint(&mut h);
    wait_for_writer(&mut h);
    h.settle();
    h.get(Role::Label, "草稿备份失败，请手动保存");
    assert_eq!(fs::read(&path).unwrap(), before);
    drop(guard);
    checkpoint(&mut h);
    wait_for_writer(&mut h);
    h.settle();
    h.get(Role::Label, "未保存");
    drop(h);
    let pending = store::scan(&directory(root));
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].draft.source, "最初的文字，后来补充");
}

#[cfg(windows)]
#[test]
fn a_blocked_discard_warns_and_leaves_the_copy_recoverable() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    leave_draft(root, "临时被占用");
    let mut h = start(root);
    let guard = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(first_copy(root))
        .unwrap();
    h.click(Role::Button, "丢弃…");
    h.settle();
    h.click(Role::Button, "确认丢弃");
    h.settle();
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("无法清理")));
    h.click(Role::Button, "知道了");
    h.settle();
    h.get(Role::Button, "新建文件");
    drop(guard);
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "临时被占用");
}

#[test]
fn startup_errors_and_failed_save_as_keep_the_recovered_draft() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    leave_draft(root, "需要保留的内容");
    let missing = root.join("未创建").join("路径.md");
    let mut h = Harness::new(launch(Some(missing.clone()), Some(root.to_owned())));
    h.settle();
    h.click(Role::Button, "知道了");
    h.settle();
    h.click(Role::Button, "恢复");
    h.settle();
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![missing.clone()]);
    h.settle();
    h.get(Role::Button, "知道了");
    assert!(h.app.tabs.current().document.dirty());
    assert!(!missing.exists());
    drop(h);
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "需要保留的内容");
}

#[test]
fn undo_to_saved_state_and_discarding_all_tabs_leave_no_restart_prompt() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("不要留在恢复列表");
    checkpoint(&mut h);
    h.key(Key::Undo);
    h.settle();
    drop(h);
    assert_eq!(directory(root).read_dir().unwrap().count(), 0);
    let mut h = start(root);
    for text in ["第一篇", "第二篇"] {
        h.shortcut(Shortcut::command('n'));
        h.type_text(text);
    }
    checkpoint(&mut h);
    h.click(Role::Button, "所有文稿");
    h.click(Role::MenuItem, "全部关闭");
    h.settle();
    h.click(Role::Button, "不保存");
    drop(h);
    assert_eq!(directory(root).read_dir().unwrap().count(), 0);
    assert!(matches!(start(root).app.flow, Flow::Idle));
}

#[test]
fn unavailable_storage_warns_in_the_status_bar_without_blocking_manual_save() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Fenlune")).unwrap();
    fs::write(directory(root), "保留").unwrap();
    let mut h = start(root);
    h.shortcut(Shortcut::command('n'));
    h.type_text("手动保存");
    checkpoint(&mut h);
    wait_for_writer(&mut h);
    h.settle();
    h.get(Role::Label, "草稿备份失败，请手动保存");
    assert!(matches!(h.app.flow, Flow::Idle));
    let file = root.join("测试.md");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![file.clone()]);
    assert_eq!(fs::read_to_string(file).unwrap(), "手动保存");
    assert_eq!(fs::read_to_string(directory(root)).unwrap(), "保留");
}

#[test]
fn a_truncated_record_is_preserved_without_blocking_other_drafts() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    for text in ["第一篇", "第二篇"] {
        h.shortcut(Shortcut::command('n'));
        h.type_text(text);
    }
    checkpoint(&mut h);
    drop(h);
    let path = first_copy(root);
    let mut broken = fs::read_to_string(&path).unwrap();
    let expected = if broken.ends_with("第一篇") {
        "第二篇"
    } else {
        assert!(broken.ends_with("第二篇"));
        "第一篇"
    };
    broken.pop();
    fs::write(&path, &broken).unwrap();
    let mut h = start(root);
    h.click(Role::Button, "恢复");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().document.source, expected);
    assert_eq!(fs::read_to_string(path).unwrap(), broken);
}

#[test]
fn recovery_prompt_fits_the_minimum_window_in_both_themes() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    for _ in 0..12 {
        h.shortcut(Shortcut::command('n'));
        h.type_text("多份可恢复的草稿");
    }
    checkpoint(&mut h);
    drop(h);
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new()
            .size(440, 300)
            .fonts(style::fonts())
            .theme(theme);
        let mut h = Harness::with(setup, launch(None, Some(root.to_owned())));
        h.ctx.set_text_scale(TextScale::Fixed(1.5));
        h.settle();
        let dialog = h.get(Role::Dialog, "恢复未保存的草稿？").rect();
        assert!(
            dialog.x >= 0. && dialog.right() <= 440. && dialog.y >= 0. && dialog.bottom() <= 300.,
            "{dialog:?}"
        );
        let mut right = dialog.x;
        for label in ["稍后", "丢弃…", "全部恢复"] {
            let rect = h.get(Role::Button, label).rect();
            assert!(
                rect.x > right && rect.right() < dialog.right() && rect.bottom() < dialog.bottom(),
                "{rect:?}"
            );
            right = rect.right();
        }
        assert!(
            h.all(Role::Label)
                .iter()
                .any(|item| item.name().is_some_and(|s| s.contains("12 篇")))
        );
        let button = h.get(Role::Button, "丢弃…").rect();
        h.scroll_at((210., 150.), 0., 1200.);
        h.settle();
        assert_eq!(button, h.get(Role::Button, "丢弃…").rect());
        h.click(Role::Button, "丢弃…");
        h.settle();
        assert!(
            h.all(Role::Label)
                .iter()
                .any(|item| item.name().is_some_and(|s| s.contains("12 份")))
        );
        h.click(Role::Button, "取消");
        h.settle();
        h.get(Role::Button, "全部恢复");
    }
}
