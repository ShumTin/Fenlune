use std::fs;
use std::time::{Duration, Instant};

use cpui::accesskit::Toggled;
use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use super::{Fenlune, Flow, SettledInput, View, choose_path, select_view, wait_for_delivery};
use crate::style;

const REVEAL: &str = "在系统资源管理器中显示";

#[test]
fn view_switch_icons_share_a_center_and_visible_size() {
    let setup = Setup::new().size(960, 540).scale(1.).theme(style::light());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let mut bounds = Vec::new();
    for label in ["阅读视图", "分栏模式", "即时模式"] {
        h.settle();
        let button = h.get(Role::Button, label).rect();
        let frame = h.snapshot();
        let mut edges = [usize::MAX, usize::MAX, 0, 0];
        for y in button.y as usize..button.bottom() as usize {
            for x in button.x as usize..button.right() as usize {
                if frame.pixels[y * frame.width as usize + x] & 255 < 205 {
                    edges = [
                        edges[0].min(x),
                        edges[1].min(y),
                        edges[2].max(x),
                        edges[3].max(y),
                    ];
                }
            }
        }
        assert!(edges[0] < edges[2] && edges[1] < edges[3]);
        bounds.push(edges);
        h.shortcut(Shortcut::command('e'));
    }
    assert_eq!(bounds[0], bounds[1]);
    assert_eq!(bounds[0], bounds[2]);
}

#[test]
fn view_tooltip_explains_the_current_view_and_the_actual_click_target() {
    let setup = Setup::new().size(440, 300).scale(1.).theme(style::dark());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    for (current, button, target, view) in [
        ("源码视图", "阅读视图", "阅读视图", View::Read),
        ("阅读视图", "分栏模式", "分栏模式", View::Split),
        ("分栏模式", "即时模式", "编辑视图", View::Live),
        ("编辑视图", "阅读视图", "阅读视图", View::Read),
    ] {
        h.move_to((10., 180.));
        h.hover(Role::Button, button);
        h.advance(Duration::from_millis(400));
        let hint = format!("该标签页处于{current}中\n点击此处切换至{target}");
        let trigger = h.get(Role::Button, button);
        assert_eq!(trigger.node.description(), Some(hint.as_str()));
        let tips = h.all(Role::Tooltip);
        assert_eq!(tips.len(), 1);
        let rect = tips[0].rect();
        assert!(rect.x >= 0. && rect.right() <= 440. && rect.y >= trigger.rect().bottom());
        assert!(rect.h >= 36. && rect.bottom() <= 300., "{rect:?}");
        h.click_and_settle(Role::Button, button);
        assert_eq!(h.app.tabs.current().editor.view, view);
    }
}

#[test]
fn typing_in_find_dismisses_a_parked_toolbar_tip_until_the_pointer_returns() {
    let setup = Setup::new().size(960, 540).scale(1.).theme(style::dark());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.type_and_settle("月光");
    h.hover(Role::Button, "阅读视图");
    h.advance(Duration::from_millis(400));
    h.only(Role::Tooltip);
    let hint = h
        .get(Role::Button, "阅读视图")
        .node
        .description()
        .unwrap()
        .to_owned();

    h.shortcut_and_settle(Shortcut::command('h'));
    h.get(Role::TextInput, "替换为");
    assert!(h.all(Role::Tooltip).is_empty());
    h.type_and_settle("月");
    h.advance(Duration::from_secs(2));
    assert_eq!(h.get(Role::TextInput, "查找内容").node.value(), Some("月"));
    assert!(h.all(Role::Tooltip).is_empty());
    assert_eq!(
        h.get(Role::Button, "阅读视图").node.description(),
        Some(hint.as_str())
    );
    h.key_and_settle(Key::Escape);
    assert!(h.find(Role::TextInput, "查找内容").is_none());
    assert_eq!(h.app.source(), "月光");

    h.move_to((10., 180.));
    h.hover(Role::Button, "阅读视图");
    h.advance(Duration::from_millis(400));
    h.only(Role::Tooltip);
}

#[test]
fn view_menu_keys_choose_the_view_without_editing_the_document() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("第一行\n第二行");
    for expected in [View::Source, View::Live] {
        h.click_and_settle(Role::Button, "更多操作");
        h.key(Key::Down);
        h.key(Key::Down);
        h.key_and_settle(Key::Enter);
        assert_eq!(h.app.tabs.current().editor.view, expected);
        assert!(h.all(Role::MenuItemCheckBox).is_empty());
        assert_eq!(h.app.source(), "第一行\n第二行");
    }
}

#[test]
fn short_windows_keep_the_last_file_and_document_actions_in_view_at_large_text_sizes() {
    for (theme, scale) in [(style::light(), 1.5), (style::dark(), 2.25)] {
        let setup = Setup::new()
            .size(440, 300)
            .theme(theme)
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        h.click_and_settle(Role::Button, "更多操作");
        let last = h.get(Role::MenuItem, REVEAL).rect();
        assert!(last.y >= 0. && last.bottom() <= 300., "{scale} {last:?}");
        h.click_and_settle(Role::MenuItem, "查找");
        h.get(Role::TextInput, "查找内容");
        h.key_and_settle(Key::Escape);
        h.click_and_settle(Role::Button, "切换侧栏");
        h.click_and_settle(Role::Button, "文件");
        let last = h.get(Role::MenuItem, "设置").rect();
        assert!(last.y >= 0. && last.bottom() <= 300., "{scale} {last:?}");
        assert_eq!(h.click(Role::MenuItem, "设置").open_windows.len(), 1);
    }
}

#[test]
fn document_menu_fits_the_smallest_window_and_toggles_each_view() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    h.settle();
    h.click_and_settle(Role::Button, "更多操作");
    assert!(h.find(Role::MenuItem, "即时模式").is_none());
    let mut bottom = 0.;
    for (role, name) in [
        (Role::MenuItemCheckBox, "阅读视图"),
        (Role::MenuItemCheckBox, "源码视图"),
        (Role::MenuItemCheckBox, "分栏模式"),
        (Role::MenuItem, "检查当前文稿"),
        (Role::MenuItem, "导出为 PDF"),
        (Role::MenuItem, "导出为 HTML"),
        (Role::MenuItem, "导出为离线 HTML"),
        (Role::MenuItem, "查找"),
        (Role::MenuItem, "替换"),
        (Role::MenuItem, REVEAL),
    ] {
        let item = h.get(role, name);
        assert_eq!(item.node.is_disabled(), name == REVEAL, "{name}");
        let rect = item.rect();
        assert!(rect.x >= 0. && rect.right() <= 440., "{name} {rect:?}");
        assert!(rect.y >= bottom && rect.bottom() <= 300., "{name} {rect:?}");
        bottom = rect.bottom();
    }
    h.key_and_settle(Key::Escape);
    let mut checked = None;
    for (target, expected) in [
        ("阅读视图", View::Read),
        ("阅读视图", View::Live),
        ("源码视图", View::Source),
        ("源码视图", View::Live),
        ("阅读视图", View::Read),
        ("源码视图", View::Source),
        ("分栏模式", View::Split),
        ("分栏模式", View::Live),
    ] {
        h.click_and_settle(Role::Button, "更多操作");
        let items = h.all(Role::MenuItemCheckBox);
        assert_eq!(items.len(), 3);
        for item in items {
            assert_eq!(
                item.node.toggled(),
                Some(Toggled::from(item.name() == checked))
            );
        }
        h.click_and_settle(Role::MenuItemCheckBox, target);
        assert!(h.all(Role::MenuItemCheckBox).is_empty());
        assert_eq!(h.app.tabs.current().editor.view, expected);
        checked = (expected != View::Live).then_some(target);
    }
    h.type_text("收起后输入");
    assert_eq!(h.app.source(), "收起后输入");
}

#[test]
fn keyboard_and_primary_button_share_the_same_cycle_after_source() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    for (button, next) in [
        ("阅读视图", View::Read),
        ("分栏模式", View::Split),
        ("即时模式", View::Live),
        ("阅读视图", View::Read),
    ] {
        h.get(Role::Button, button);
        h.shortcut_and_settle(Shortcut::command('e'));
        assert_eq!(h.app.tabs.current().editor.view, next);
    }
}

fn export_dialog(h: &mut Harness<Fenlune>) {
    h.click(Role::Button, "更多操作");
    h.click(Role::MenuItem, "导出为 PDF");
}

#[test]
fn html_menu_exports_the_current_buffer_without_saving_or_overwriting_an_unconfirmed_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原稿.第二版.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.key(Key::End);
    h.type_text("**补充**");
    let pick = |h: &mut Harness<Fenlune>| {
        h.click(Role::Button, "更多操作");
        h.click(Role::MenuItem, "导出为 HTML");
    };
    pick(&mut h);
    let picker = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(picker.file_name.as_deref(), Some("原稿.第二版.html"));
    assert_eq!(picker.directory.as_deref(), Some(dir.path()));
    h.pick_and_settle(vec![]);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    let target = dir.path().join("阅读版");
    pick(&mut h);
    choose_path(&mut h, vec![target.clone()]);
    wait_for_delivery(&mut h);
    let page = fs::read_to_string(target.with_extension("html")).unwrap();
    assert!(page.contains("<title>原稿.第二版</title>"));
    assert!(page.contains("原文<strong>补充</strong>"));
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "原文");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "原文");
    pick(&mut h);
    h.pick_and_settle(vec![target.clone()]);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(
        fs::read_to_string(target.with_extension("html")).unwrap(),
        page
    );
}

#[test]
fn pdf_picker_cancels_or_exports_without_saving_the_markdown() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原稿.第一版.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.key(Key::End);
    h.type_text("补充");
    export_dialog(&mut h);
    let picker = &h.output().file_dialog.as_ref().unwrap().1;
    assert_eq!(picker.file_name.as_deref(), Some("原稿.第一版.pdf"));
    assert_eq!(picker.directory.as_deref(), Some(dir.path()));
    h.pick_and_settle(vec![]);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    export_dialog(&mut h);
    let target = dir.path().join("导出 副本");
    choose_path(&mut h, vec![target.clone()]);
    wait_for_delivery(&mut h);
    assert!(matches!(h.app.flow, Flow::Idle));
    let bytes = fs::read(target.with_extension("pdf")).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    let pdf = String::from_utf8_lossy(&bytes);
    for ch in "原文补充".chars() {
        assert!(pdf.contains(&format!("<{:04X}>", ch as u32)), "缺少{ch}");
    }
    let doc = &h.app.tabs.current().document;
    assert!(doc.dirty());
    assert_eq!(doc.source, "原文补充");
    assert_eq!(doc.path.as_ref(), Some(&path));
    assert_eq!(fs::read_to_string(&path).unwrap(), "原文");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "原文");
}

#[test]
fn export_does_not_overwrite_a_pdf_after_appending_the_extension() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("已有.pdf");
    fs::write(&path, "保留").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("草稿");
    export_dialog(&mut h);
    choose_path(&mut h, vec![dir.path().join("已有")]);
    assert!(matches!(&h.app.flow, Flow::Notice(message) if message.contains("已存在")));
    assert_eq!(fs::read_to_string(&path).unwrap(), "保留");
    assert!(h.app.tabs.current().document.path.is_none());
}

#[test]
fn export_refuses_to_replace_a_file_open_in_another_tab() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("实际为文本.pdf");
    fs::write(&path, "另一篇").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.shortcut(Shortcut::command('n'));
    h.type_text("新稿");
    export_dialog(&mut h);
    choose_path(&mut h, vec![path.clone()]);
    assert!(matches!(&h.app.flow, Flow::Notice(_)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "另一篇");
    assert_eq!(h.app.source(), "新稿");
}

#[test]
fn reveal_reports_a_missing_file_and_keeps_the_draft() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("继续编辑");
    h.app.tabs.current_mut().document.path = Some(dir.path().join("失效路径.md"));
    h.click(Role::Button, "更多操作");
    assert!(!h.get(Role::MenuItem, REVEAL).node.is_disabled());
    h.click(Role::MenuItem, REVEAL);
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.app.reveal.is_some() {
        assert!(Instant::now() < deadline);
        h.frame();
    }
    h.settle();
    assert!(matches!(&h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.source(), "继续编辑");
    assert!(h.app.tabs.current().document.dirty());
}
