use std::fs;

use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Element, Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;
use crate::workflow::Flow;

use super::{choose_path, draft};

fn welcome_folder_button(h: &Harness<Fenlune>) -> Element {
    let column = h.get(Role::Button, "打开文件").rect();
    h.all(Role::Button)
        .into_iter()
        .find(|b| b.name() == Some("打开文件夹") && b.rect().x == column.x)
        .expect("起始页的打开文件夹按钮应与打开文件对齐")
}

#[test]
fn startup_and_plus_show_the_same_actions_until_a_file_is_created() {
    let mut h = Harness::new(Fenlune::start(None));
    h.get(Role::Button, "新建文件");
    welcome_folder_button(&h);
    h.get(Role::Tab, "新标签页");
    h.get(Role::Heading, "Fenlune");
    assert!(h.all(Role::MultilineTextInput).is_empty());
    assert!(h.find(Role::Button, "阅读视图").is_none());
    for key in ['s', 'e', 'f', 'h'] {
        h.shortcut(Shortcut::command(key));
        assert!(matches!(h.app.flow, Flow::Idle));
    }
    h.click(Role::Button, "新建文件");
    h.type_text("甲稿");
    assert!(h.find(Role::Heading, "Fenlune").is_none());
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().name(), "未命名");
    h.click(Role::Button, "新建标签页");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    h.get(Role::Tab, "新标签页");
    assert!(h.find(Role::Link, "新标签页").is_none());
    assert!(h.all(Role::MultilineTextInput).is_empty());
    h.click(Role::Button, "新建文件");
    h.type_text("乙稿");
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().name(), "未命名 2");
    assert_eq!(h.app.tabs.current().document.source, "乙稿");
    h.shortcut(Shortcut::command(Key::Tab));
    assert_eq!(h.app.tabs.current().document.source, "甲稿");
    h.key(Key::Undo);
    assert!(h.app.tabs.current().document.source.is_empty());
    assert!(h.find(Role::Button, "新建文件").is_none());
}

#[test]
fn a_new_tab_never_takes_input_from_the_background_document() {
    let mut h = draft("月光草稿");
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.shortcut(Shortcut::command('t').shift());
    h.settle();
    h.get(Role::Tab, "新标签页");
    h.type_text("不应写入");
    h.shortcut(Shortcut::command('w'));
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().document.source, "月光草稿");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("稿"));
    h.type_text("下");
    assert_eq!(h.app.tabs.current().document.source, "月光草下");
}

#[test]
fn open_reuses_only_the_selected_start_tab_after_the_file_loads() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("原稿.md");
    fs::write(&path, "文章").unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.shortcut(Shortcut::command('n'));
    h.type_text("旧稿");
    h.click(Role::Button, "新建标签页");
    h.settle();
    h.click(Role::Button, "打开文件");
    choose_path(&mut h, vec![]);
    h.settle();
    h.click(Role::Button, "打开文件");
    choose_path(&mut h, vec![dir.path().join("不存在.md")]);
    h.settle();
    h.click(Role::Button, "知道了");
    h.settle();
    h.click(Role::Button, "打开文件");
    choose_path(&mut h, vec![path]);
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.app.tabs.current().document.source, "文章");
    assert_eq!(h.app.tabs.pages[0].document.source, "旧稿");
    assert!(h.find(Role::Tab, "新标签页").is_none());
}

#[test]
fn folder_picker_keeps_the_start_tab_until_a_document_is_chosen() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("清单.md"), "资料").unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.resize(960, 600);
    h.click_at(welcome_folder_button(&h).center());
    choose_path(&mut h, vec![dir.path().to_owned()]);
    h.settle();
    h.get(Role::Button, "新建文件");
    assert!(h.find(Role::Link, "新标签页").is_none());
    h.click(Role::Link, "清单.md");
    h.settle();
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.tabs.current().document.source, "资料");
}

#[test]
fn wordmark_stays_centered_and_the_star_clears_the_crescent_at_each_scale() {
    for theme in [style::light(), style::dark()] {
        for scale in [1., 1.25, 1.5, 2.] {
            let setup = Setup::new().size(440, 300).scale(scale).theme(theme);
            let h = Harness::with(setup, Fenlune::start(None));
            let mark = h.get(Role::Heading, "Fenlune");
            let action = h.get(Role::Button, "新建文件");
            assert!((mark.center().0 - action.center().0).abs() < 1.);
            assert!(mark.rect().bottom() < action.rect().y);

            // 穿过星芒中心的横线，跳过左侧的 F 后应只穿过两处笔画。
            let area = mark.rect();
            let image = h.snapshot();
            let row = ((area.y + 11.) * scale) as usize * image.width as usize;
            let left = ((area.x + area.w / 3.) * scale) as usize;
            let right = (area.right() * scale) as usize;
            let line = &image.pixels[row + left..row + right];
            let paper = line[0] & 255;
            let strokes = line
                .split(|p| (p & 255).abs_diff(paper) < 96)
                .filter(|stroke| !stroke.is_empty())
                .count();
            assert_eq!(strokes, 2, "缩放 {scale} 下月牙与星芒应清晰分离");
        }
    }
}

#[test]
fn start_actions_fit_the_smallest_window_and_reverse_contrast_by_theme() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(440, 300).scale(1.).theme(theme);
        let mut h = Harness::with(setup, Fenlune::start(None));
        h.ctx.set_text_scale(TextScale::Fixed(2.));
        h.settle();
        let first = h.get(Role::Button, "新建文件").rect();
        let second = h.get(Role::Button, "打开文件").rect();
        let last = welcome_folder_button(&h).rect();
        assert!(h.get(Role::Button, "设置").rect().right() <= last.x);
        assert!(h.find(Role::Button, "切换到浅色").is_none());
        assert!(h.find(Role::Button, "切换到深色").is_none());
        assert!(first.y > 41. && first.bottom() < second.y);
        assert!(second.bottom() < last.y && last.bottom() < 300.);
        assert!(first.x > 0. && first.right() < 440.);
        assert!((first.x + first.w / 2. - 220.).abs() < 1.);
        let image = h.snapshot();
        let x = (first.x + 6.) as usize;
        let pixel = |y: f32| image.pixels[y as usize * image.width as usize + x] & 255;
        let main = pixel(first.y + first.h / 2.);
        let other = pixel(second.y + second.h / 2.);
        assert!(main.abs_diff(other) > 140);
        assert_eq!(main > other, theme.is_dark());
    }
}
