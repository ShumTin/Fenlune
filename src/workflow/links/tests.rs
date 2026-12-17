use std::fs;
use std::time::Duration;

use cpui::{CursorIcon, Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::tests::{draft, select_view};
use crate::workflow::Flow;

use super::{Destination, destination};

#[test]
fn link_routing_only_hands_safe_addresses_to_the_system() {
    for address in [
        "https://example.test/文章?a=1&b=2",
        "HTTP://localhost:1234",
        "mailto:a@example.org",
        "tel:+86123",
    ] {
        assert_eq!(
            destination(address, None).unwrap(),
            Destination::External(address.into())
        );
    }
    let dir = tempdir().unwrap();
    let note = dir.path().join("当前.md");
    for address in [
        "javascript:alert(1)",
        "file://host/x.md",
        "data:text/html,a",
        "https:///x",
        "https://x\n注入",
        "//server/share/note.md",
        "程序.exe",
        "x.cmd",
        "x.url",
        "x.md:run.exe",
        "x%00.md",
    ] {
        assert!(destination(address, Some(&note)).is_err(), "{address}");
    }
    assert_eq!(
        destination("子%20页.md#标题", Some(&note)).unwrap(),
        Destination::Document(dir.path().join("子 页.md"), Some("标题".into()))
    );
}

#[test]
fn read_and_split_follow_local_links_next_to_plain_text_and_inline_code() {
    for view in ["阅读视图", "分栏模式"] {
        for tail in ["", " 与 `code`"] {
            let dir = tempdir().unwrap();
            let note = dir.path().join("首页.md");
            let target = dir.path().join("月 亮.md");
            fs::write(&note, format!("[前往](月%20亮.md){tail}")).unwrap();
            fs::write(&target, "# 下一篇").unwrap();
            let mut h = Harness::new(Fenlune::start(Some(note.clone())));
            h.resize(1100, 700);
            h.settle();
            select_view(&mut h, view);
            let shown = format!("前往（月%20亮.md）{}", tail.replace('`', ""));
            let area = h.get(Role::Label, &shown).rect();
            let at = (area.x + 6., area.y + 8.);
            assert_eq!(h.move_to(at).cursor, CursorIcon::Pointer, "{view} {tail}");
            h.click_at(at);
            h.settle();
            assert_eq!(
                h.app.tabs.current().document.path.as_ref(),
                Some(&target),
                "{view} {tail}"
            );
            assert_eq!(h.app.tabs.pages.len(), 2);
            assert_eq!(h.app.tabs.pages[0].document.path.as_ref(), Some(&note));
        }
    }
}

#[test]
fn live_ctrl_click_opens_a_link_while_a_normal_click_preserves_editing() {
    for tail in ["", "\n\n后文"] {
        let dir = tempdir().unwrap();
        let note = dir.path().join("首页.md");
        let target = dir.path().join("目标.md");
        let raw = format!("[文稿](目标.md){tail}");
        fs::write(&note, &raw).unwrap();
        fs::write(&target, "目标").unwrap();
        let mut h = Harness::new(Fenlune::start(Some(note.clone())));
        h.settle();
        h.shortcut(Shortcut::command(Key::End));
        h.settle();
        let area = if tail.is_empty() {
            h.get(Role::MultilineTextInput, "当前段落").rect()
        } else {
            h.get(Role::Label, "文稿").rect()
        };
        let at = (area.x + 7., area.y + 7.);
        h.move_to(at);
        h.advance(Duration::from_millis(520));
        h.settle();
        assert!(!h.all(Role::Tooltip).is_empty());
        h.hold_command(true);
        assert_eq!(h.move_to(at).cursor, CursorIcon::Pointer);
        h.click_at(at);
        h.hold_command(false);
        h.settle();
        assert_eq!(
            h.app.tabs.current().document.path.as_ref(),
            Some(&target),
            "{tail:?}"
        );
        assert_eq!(h.app.tabs.pages[0].document.source, raw);
    }

    let mut h = draft("[点击](稿.md)");
    let area = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.hold_command(true);
    h.click_at((area.x + 125., area.y + 7.));
    h.hold_command(false);
    h.click_at((area.x + 9., area.y + 7.));
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(
        h.get(Role::MultilineTextInput, "当前段落").node.value(),
        Some("[点击](稿.md)")
    );
}

#[test]
fn source_ctrl_click_uses_the_link_under_the_pointer_in_both_source_panes() {
    for view in ["源码视图", "分栏模式"] {
        let dir = tempdir().unwrap();
        let note = dir.path().join("首页.md");
        let target = dir.path().join("下一页.md");
        fs::write(&note, "[文稿](下一页.md \"标题\") 和 [别的](其他.md)").unwrap();
        fs::write(&target, "目标").unwrap();
        let mut h = Harness::new(Fenlune::start(Some(note)));
        h.resize(1100, 700);
        h.settle();
        select_view(&mut h, view);
        let area = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
        h.hold_command(true);
        h.click_at((area.x + 19., area.y + 8.));
        h.hold_command(false);
        h.settle();
        assert_eq!(
            h.app.tabs.current().document.path.as_ref(),
            Some(&target),
            "{view}"
        );
    }
}

#[test]
fn jumping_back_to_an_open_note_uses_its_unsaved_headings() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("记录.md");
    let index = dir.path().join("索引.md");
    fs::write(&note, "开头").unwrap();
    fs::write(&index, "[查看](记录.md#新段落)").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(note.clone())));
    h.settle();
    h.shortcut(Shortcut::command(Key::End));
    h.type_text("\n\n## 新段落\n\n未保存");
    h.settle();
    h.app.open(index);
    h.settle();
    select_view(&mut h, "阅读视图");
    let at = h.get(Role::Label, "查看（记录.md#新段落）").rect();
    h.click_at((at.x + 6., at.y + 8.));
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&note));
    select_view(&mut h, "源码视图");
    h.type_text("此处");
    assert_eq!(
        h.app.tabs.current().document.source,
        "开头\n\n此处## 新段落\n\n未保存"
    );
    assert_eq!(fs::read_to_string(note).unwrap(), "开头");
}

#[test]
fn read_link_finds_the_second_heading_in_the_unsaved_buffer() {
    let mut h = draft("[定位](#章节-1)\n\n# 章节\n\n甲\n\n# 章节\n\n乙");
    select_view(&mut h, "阅读视图");
    let at = h.get(Role::Label, "定位（#章节-1）").rect();
    h.click_at((at.x + 4., at.y + 6.));
    h.settle();
    assert!(matches!(h.app.flow, Flow::Idle));
    select_view(&mut h, "源码视图");
    h.type_text("新");
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .ends_with("甲\n\n新# 章节\n\n乙")
    );
}
