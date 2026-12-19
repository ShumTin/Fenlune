use std::fs;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cpui::{App, Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::file::{Control, Export};
use crate::reader::html::Html;
use crate::tests::{choose_path, draft};
use crate::workflow::Flow;

use super::{Format, Job, Operation, Origin, Output, Report};

fn finish(h: &mut Harness<Fenlune>) {
    let end = Instant::now() + Duration::from_secs(12);
    while h.app.delivery.busy() {
        assert!(Instant::now() < end);
        h.frame();
        std::thread::yield_now();
    }
    h.settle();
}

// 用受控的返回时机复现生成完成后、主窗口接收前的交错，不依赖机器速度。
fn hold(h: &mut Harness<Fenlune>, operation: Operation) -> mpsc::Sender<Result<Output, String>> {
    let (send, result) = mpsc::channel();
    h.app.delivery.begin(Job {
        operation,
        control: Control::default(),
        result,
    });
    h.settle();
    send
}

#[test]
fn cancel_even_after_staging_leaves_prior_file_and_current_work_untouched() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("交付.pdf");
    fs::write(&target, "上次确认的内容").unwrap();
    let note = dir.path().join("正文.md");
    fs::write(&note, "第一版").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(note.clone())));
    h.resize(440, 300);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    h.shortcut(Shortcut::command(Key::End));
    let send = hold(&mut h, Operation::Publish(Format::Pdf));
    let staged = Export::prepare(&target, "pdf")
        .unwrap()
        .stage(b"pdf")
        .unwrap();
    h.type_text("继续");
    assert_eq!(h.app.tabs.current().document.source, "第一版继续");
    let cancel = h.get(Role::Button, "取消导出").rect();
    assert!(
        cancel.x >= 0. && cancel.right() <= 440. && cancel.bottom() <= 300.,
        "{cancel:?}"
    );
    h.click(Role::Button, "取消导出");
    send.send(Ok(Output::Ready(staged, None))).unwrap();
    finish(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(fs::read_to_string(&target).unwrap(), "上次确认的内容");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_eq!(fs::read_to_string(note).unwrap(), "第一版");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "第一版");
}

#[test]
fn changed_export_target_is_never_replaced_even_after_the_original_tab_is_closed() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("文稿.html");
    let path = dir.path().join("正文.md");
    fs::write(&path, "正文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    let send = hold(&mut h, Operation::Publish(Format::Html(Html::Offline)));
    let staged = Export::prepare(&target, "html")
        .unwrap()
        .stage(b"html")
        .unwrap();
    h.shortcut(Shortcut::command('w'));
    h.settle();
    assert!(h.app.tabs.current().is_start());
    h.get(Role::Button, "取消导出");
    fs::write(&target, "别人写入的内容").unwrap();
    send.send(Ok(Output::Ready(staged, None))).unwrap();
    finish(&mut h);
    assert!(matches!(&h.app.flow,Flow::Notice(text) if text.contains("导出期间目标已更改")));
    assert_eq!(fs::read_to_string(&target).unwrap(), "别人写入的内容");
    assert_eq!(fs::read_to_string(path).unwrap(), "正文");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn second_export_is_rejected_and_quitting_waits_for_a_decision() {
    let mut h = draft("修改中的正文");
    let send = hold(&mut h, Operation::Publish(Format::Pdf));
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "导出为离线 HTML");
    h.settle();
    assert!(h.output().file_dialog.is_none());
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    h.click(Role::Button, "知道了");
    h.settle();
    assert!(h.app.delivery.busy());
    assert!(!h.app.close_requested(Window::MAIN));
    h.frame();
    h.settle();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    h.click(Role::Button, "知道了");
    h.settle();
    h.click(Role::Button, "取消导出");
    send.send(Err("结束任务".to_owned())).unwrap();
    finish(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn a_stale_check_is_discarded_after_typing_or_switching_documents() {
    let mut h = draft("[失效](#无)");
    for changed in [true, false] {
        let original = h.app.tabs.current();
        let report = Report::scan(&original.document.source, None, &Control::default()).unwrap();
        let origin = Origin::new(original);
        let send = hold(&mut h, Operation::Check(origin));
        if changed {
            h.type_text("补充");
        } else {
            h.shortcut(Shortcut::command('n'));
        }
        h.settle();
        send.send(Ok(Output::Checked(report))).unwrap();
        finish(&mut h);
        assert!(matches!(h.app.flow, Flow::Idle));
        assert!(h.find(Role::Button, "关闭检查结果").is_none());
    }
}

#[test]
fn inspection_locates_a_missing_link_without_opening_it_or_polluting_undo() {
    let mut h = draft("# 章节\n\n第一段\n\n[原文](#不存在)\n\n[有效](#章节)");
    let revision = h.app.tabs.current().revision;
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "检查当前文稿");
    finish(&mut h);
    assert!(matches!(h.app.flow, Flow::Checked(_)));
    h.get(Role::Label, "第 5 行 · 标题 · 未找到");
    h.click(Role::Button, "定位第 5 行的标题 · #不存在");
    h.settle();
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("[原文](#不存在)")
    );
    assert_eq!(h.app.tabs.current().revision, revision);
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.shortcut(Shortcut::new(Key::Left).alt());
    h.settle();
    h.type_text("尾声");
    assert!(h.app.tabs.current().document.source.ends_with("尾声"));
    h.key(Key::Undo);
    h.settle();
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .ends_with("[有效](#章节)")
    );
}

#[test]
fn offline_export_runs_on_the_snapshot_while_the_live_tab_is_edited_and_switched() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("校对稿.md");
    let target = dir.path().join("发出.html");
    let raw = "文稿内容\n\n".repeat(3000);
    fs::write(&path, &raw).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.type_text("导出版本");
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "导出为离线 HTML");
    let dialog = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(dialog.file_name.as_deref(), Some("校对稿.html"));
    choose_path(&mut h, vec![target.clone()]);
    h.settle();
    h.type_text("导出后才输入");
    h.shortcut(Shortcut::command('n'));
    finish(&mut h);
    assert_eq!(h.app.tabs.pages.len(), 2);
    let page = fs::read_to_string(&target).unwrap();
    assert!(page.contains("<title>校对稿</title>") && page.contains("导出版本"));
    assert!(!page.contains("导出后才输入"));
    assert!(page.contains("img-src data:;"));
    assert_eq!(fs::read_to_string(path).unwrap(), raw);
    h.shortcut(Shortcut::command(Key::Tab));
    h.settle();
    let doc = &h.app.tabs.current().document;
    assert!(doc.dirty() && doc.source.contains("导出后才输入"));
}

#[test]
fn closing_the_source_tab_keeps_its_snapshot_and_missing_picture_line() {
    let root = tempdir().unwrap();
    let path = root.path().join("带图.md");
    let target = root.path().join("打印.pdf");
    let source = "正文\n\n![示例](缺失.png)";
    fs::write(&path, source).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "导出为 PDF");
    choose_path(&mut h, vec![target.clone()]);
    h.shortcut(Shortcut::command('w'));
    finish(&mut h);
    assert!(h.app.tabs.current().is_start());
    assert!(
        matches!(&h.app.flow,Flow::Notice(message) if message.contains("第 3 行") && message.contains("已导出 PDF"))
    );
    assert!(fs::read(&target).unwrap().starts_with(b"%PDF-"));
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn large_text_in_the_small_window_keeps_the_menu_and_last_issue_reachable() {
    let raw = (1..=12)
        .map(|i| format!("[章节{i}](#缺{i})\n\n"))
        .collect::<String>();
    let mut h = draft(&raw);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.resize(440, 300);
    h.settle();
    h.click(Role::Button, "更多操作");
    h.settle();
    let first = h.get(Role::MenuItem, "检查当前文稿").rect();
    h.scroll_at((first.x + 20., first.y + 6.), 0., 550.);
    h.settle();
    let last = h.get(Role::MenuItem, "在系统资源管理器中显示").rect();
    assert!(last.y >= 0. && last.bottom() <= 300., "{last:?}");
    h.key(Key::Escape);
    h.settle();
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "检查当前文稿");
    finish(&mut h);
    let close = h.get(Role::Button, "关闭检查结果").rect();
    assert!(close.y >= 0. && close.right() <= 440.);
    let go = h.get(Role::Button, "定位第 1 行的标题 · #缺1").rect();
    assert!(go.right() <= 440. && go.bottom() <= 300.);
    h.scroll_at((go.x - 60., go.y + 10.), 0., 1800.);
    h.settle();
    let label = "定位第 23 行的标题 · #缺12";
    let last = h.get(Role::Button, label).rect();
    assert!(last.y >= 0. && last.bottom() <= 300., "{last:?}");
    h.click(Role::Button, label);
    h.settle();
    assert_eq!(
        h.key(Key::Copy).clipboard.as_deref(),
        Some("[章节12](#缺12)")
    );
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn bound_inspection_opens_the_same_report_and_leaves_the_document_unchanged() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"shortcuts":{"check_document":"f3"}}),
    );
    let mut app = Fenlune::with_draft();
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    h.type_text("[章节](#缺少)");
    h.settle();
    let revision = h.app.tabs.current().revision;
    h.key(Key::F3);
    finish(&mut h);
    h.get(Role::Label, "第 1 行 · 标题 · 未找到");
    assert_eq!(h.app.tabs.current().revision, revision);
}
