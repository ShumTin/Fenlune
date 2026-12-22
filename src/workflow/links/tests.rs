use std::fs;
use std::time::Duration;

use cpui::{CursorIcon, Font, FontSystem, Key, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;
use crate::tests::{SettledInput, change_body_size, draft, select_view};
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
            h.click_at_and_settle(at);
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
fn link_and_image_hints_use_the_same_interface_size_at_both_body_size_limits() {
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    for (scale, theme) in [(1., style::light()), (1.5, style::dark())] {
        let setup = Setup::new()
            .size(1100, 720)
            .theme(theme)
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.type_and_settle("[查阅路线](杭州西湖.md)\n\n![小径](沿岸小径.png)\n\n末段");
        let font = Font::ui(theme.with_text_scale(scale).font_size);
        for step in [-4, 12] {
            change_body_size(&mut h, step);
            for (label, text) in [
                ("查阅路线", "Ctrl + 单击打开链接"),
                ("小径 · 图片不可用", "沿岸小径.png"),
            ] {
                let anchor = h.get(Role::Label, label).rect();
                h.move_to((anchor.x + 8., anchor.y + 8.));
                h.advance(Duration::from_millis(480));
                h.settle();
                let tip = h.only(Role::Tooltip).rect();
                let width = fonts.measure(font, text) + 16.;
                assert!(
                    (tip.w - width).abs() <= 2.,
                    "{label} {tip:?} 预期宽度 {width}"
                );
                h.leave();
                h.settle();
            }
        }
    }
}

#[test]
fn live_tooltip_stays_below_each_link_when_moving_within_one_paragraph() {
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    let raw = "[使用与构建](../README.md) · [编辑区设计与验收](编辑区设计与验收.md) 结尾";
    for tail in ["", "\n\n后文"] {
        let mut h = draft(&format!("{raw}{tail}"));
        let area = if tail.is_empty() {
            h.get(Role::MultilineTextInput, "当前段落").rect()
        } else {
            h.get(Role::Label, "使用与构建 · 编辑区设计与验收 结尾")
                .rect()
        };
        let point = |prefix: &str| {
            (
                area.x + fonts.measure(Font::ui(16.), prefix) + 5.,
                area.y + 7.,
            )
        };
        h.move_to(point(""));
        assert!(h.all(Role::Tooltip).is_empty());
        h.advance(Duration::from_millis(450));
        h.settle();
        h.get(Role::Label, "Ctrl + 单击打开链接\n../README.md");
        let first = h.all(Role::Tooltip)[0].rect();
        let next = point("使用与构建 · 编辑区设");
        // 真实窗口在同一控件内移动时不一定重绘，不能直接用 move_to 强制画一帧。
        h.ctx.input.pointer = Some(next);
        if !h.ctx.hover_changed() {
            assert!(
                h.output()
                    .wake
                    .is_some_and(|at| at <= h.now() + Duration::from_millis(60))
            );
        }
        h.advance(Duration::from_millis(60));
        h.get(Role::Label, "Ctrl + 单击打开链接\n编辑区设计与验收.md");
        assert!(
            h.find(Role::Label, "Ctrl + 单击打开链接\n../README.md")
                .is_none()
        );
        let tips = h.all(Role::Tooltip);
        assert_eq!(tips.len(), 1);
        let second = tips[0].rect();
        let start = area.x + fonts.measure(Font::ui(16.), "使用与构建 · ");
        assert!(
            (first.x - area.x).abs() < 2. && (second.x - start).abs() < 2.,
            "{first:?} {second:?}"
        );
        assert!(second.y > next.1 && second.y == first.y, "{second:?}");
        h.move_to(point("使用与构建 · 编"));
        assert_eq!(h.all(Role::Tooltip)[0].rect(), second);
        h.key(Key::Escape);
        h.advance(Duration::from_millis(250));
        assert!(h.all(Role::Tooltip).is_empty());
        h.move_to(point("使用与"));
        assert_eq!(h.all(Role::Tooltip)[0].rect(), first);
        h.move_to(point("使用与构建 "));
        h.settle();
        assert!(h.all(Role::Tooltip).is_empty());
        assert_eq!(h.app.source(), format!("{raw}{tail}"));
    }
}

#[test]
fn typing_below_a_hovered_link_clears_the_tip_without_following_it() {
    let raw = "[交通路线](路线.md)\n\n湖边";
    let mut h = draft(raw);
    let link = h.get(Role::Label, "交通路线").rect();
    h.move_to((link.x + 5., link.y + 5.));
    h.advance(Duration::from_millis(400));
    h.only(Role::Tooltip);
    h.type_and_settle("散步");
    h.advance(Duration::from_millis(500));
    assert!(h.all(Role::Tooltip).is_empty());
    assert_eq!(h.app.source(), format!("{raw}散步"));
}

#[test]
fn separate_links_to_the_same_file_have_independent_anchors_and_dismissal() {
    let mut h = draft("[前页](同名.md)[查看**详情**](同名.md)\n\n后文");
    let area = h.get(Role::Label, "前页查看详情").rect();
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    let point = |prefix: &str| {
        (
            area.x + fonts.measure(Font::ui(16.), prefix) + 4.,
            area.y + 5.,
        )
    };
    h.move_to(point(""));
    h.advance(Duration::from_millis(350));
    let first = h.all(Role::Tooltip)[0].rect();
    h.key(Key::Escape);
    h.move_to(point("前页查看"));
    h.advance(Duration::from_millis(150));
    let second = h.all(Role::Tooltip)[0].rect();
    assert!((second.x - first.x - fonts.measure(Font::ui(16.), "前页")).abs() < 2.);
    h.move_to(point("前页"));
    assert_eq!(h.all(Role::Tooltip)[0].rect(), second);
}

#[test]
fn wrapped_link_tooltips_use_the_hovered_line_and_stay_inside_narrow_windows() {
    let label = "月光笔记".repeat(18);
    let raw = format!("开头 [{label}](目录/冬天的月光与星空.md)\n\n末段");
    for (theme, scale) in [(style::light(), 1.), (style::dark(), 1.5)] {
        let setup = Setup::new()
            .size(440, 480)
            .scale(1.25)
            .theme(theme)
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.type_and_settle(&raw);
        let area = h.get(Role::Label, &format!("开头 {label}")).rect();
        let line = 24. * scale;
        assert!(area.h > line * 2., "{area:?}");
        h.move_to((area.x + 10., area.y + line + 5.));
        h.advance(Duration::from_millis(350));
        let tip = h.all(Role::Tooltip)[0].rect();
        assert!((tip.x - area.x).abs() < 2., "{tip:?} {area:?}");
        assert!((tip.y - area.y - 2. * line).abs() <= 8., "{tip:?} {area:?}");
        assert!(tip.right() <= 440. && tip.bottom() <= 480., "{tip:?}");
    }
}

#[test]
fn long_link_addresses_wrap_and_leave_the_link_visible_near_the_window_edge() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("长链接.md");
    for part in ["abcdef1234", "abcdef123/"] {
        let address = format!("https://example.test/{}", part.repeat(60));
        let raw = format!("# 文稿\n\n[很长的地址]({address})\n\n下一段");
        fs::write(&note, &raw).unwrap();
        let setup = Setup::new()
            .size(440, 300)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::start(Some(note.clone())));
        h.settle();
        let link = h.get(Role::Label, "很长的地址").rect();
        h.move_to((link.x + 8., link.y + 6.));
        h.advance(Duration::from_millis(350));
        h.settle();
        let tip = h.get(Role::Tooltip, &address).rect();
        let text = h
            .get(Role::Label, &format!("Ctrl + 单击打开链接\n{address}"))
            .rect();
        assert!(tip.y >= 0. && tip.bottom() <= link.y, "{tip:?} {link:?}");
        assert!(tip.x >= 0. && tip.right() <= 440., "{tip:?}");
        assert!(
            text.h > link.h * 3. && text.right() <= tip.right(),
            "{text:?}"
        );
        assert_eq!(h.app.source(), raw);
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
        h.shortcut_and_settle(Shortcut::command(Key::End));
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
    h.click_at_and_settle((area.x + 9., area.y + 7.));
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
    h.type_and_settle("\n\n## 新段落\n\n未保存");
    h.app.open(index);
    h.settle();
    select_view(&mut h, "阅读视图");
    let at = h.get(Role::Label, "查看（记录.md#新段落）").rect();
    h.click_at_and_settle((at.x + 6., at.y + 8.));
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&note));
    select_view(&mut h, "源码视图");
    h.type_text("此处");
    assert_eq!(h.app.source(), "开头\n\n此处## 新段落\n\n未保存");
    assert_eq!(fs::read_to_string(note).unwrap(), "开头");
}

#[test]
fn read_link_finds_the_second_heading_in_the_unsaved_buffer() {
    let mut h = draft("[定位](#章节-1)\n\n# 章节\n\n甲\n\n# 章节\n\n乙");
    select_view(&mut h, "阅读视图");
    let at = h.get(Role::Label, "定位（#章节-1）").rect();
    h.click_at_and_settle((at.x + 4., at.y + 6.));
    assert!(matches!(h.app.flow, Flow::Idle));
    select_view(&mut h, "源码视图");
    h.type_text("新");
    assert!(h.app.source().ends_with("甲\n\n新# 章节\n\n乙"));
}

#[test]
fn link_history_uses_open_tab_ids_and_skips_closed_destinations() {
    let dir = tempdir().unwrap();
    let first = dir.path().join("目录.md");
    let second = dir.path().join("第二 篇.md");
    let third = dir.path().join("尾页.md");
    fs::write(&first, "[去第二篇](第二%20篇.md#重复-1)").unwrap();
    fs::write(&second, "# 重复\n\n甲\n\n# 重复\n\n[尾页](尾页.md)").unwrap();
    fs::write(&third, "末尾").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(first.clone())));
    h.resize(1060, 740);
    h.settle();
    select_view(&mut h, "阅读视图");
    let area = h.get(Role::Label, "去第二篇（第二%20篇.md#重复-1）").rect();
    h.click_at_and_settle((area.x + 5., area.y + 10.));
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&second));
    h.shortcut_and_settle(Shortcut::new(Key::Left).alt());
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&first));
    h.shortcut_and_settle(Shortcut::new(Key::Right).alt());
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&second));
    h.type_text("定位");
    assert_eq!(
        h.app.source(),
        "# 重复\n\n甲\n\n定位# 重复\n\n[尾页](尾页.md)"
    );
    h.key_and_settle(Key::Undo);
    select_view(&mut h, "阅读视图");
    let area = h.get(Role::Label, "尾页（尾页.md）").rect();
    h.click_at_and_settle((area.x + 5., area.y + 10.));
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&third));
    h.click_and_settle(Role::Button, "关闭 第二 篇.md");
    h.shortcut_and_settle(Shortcut::new(Key::Left).alt());
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&first));
    assert_eq!(h.app.tabs.pages.len(), 2);
    h.shortcut_and_settle(Shortcut::new(Key::Right).alt());
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&third));
    assert_eq!(
        fs::read_to_string(&second).unwrap(),
        "# 重复\n\n甲\n\n# 重复\n\n[尾页](尾页.md)"
    );
}
