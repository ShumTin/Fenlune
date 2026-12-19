use std::path::Path;
use std::time::Duration;

use cpui::accesskit::{Action, ActionRequest, Toggled, TreeId};
use cpui::{Key, Shortcut, TextScale, Theme};
use cpui_test::{Harness, Role, Setup};

use crate::app::Fenlune;
use crate::style;

fn workspace(width: u32, theme: Theme) -> Harness<Fenlune> {
    let setup = Setup::new().size(width, 540).theme(theme).motion(true);
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.type_text("冬夜🌙");
    h.settle();
    h
}

#[test]
fn only_the_window_close_button_fades_to_red_with_a_white_cross() {
    for theme in [style::light(), style::dark()] {
        let mut h = workspace(960, theme);
        let close = h.get(Role::Button, "关闭窗口").rect();
        let sample = |h: &Harness<Fenlune>, x: f32, y: f32| {
            let frame = h.snapshot();
            let p = frame.pixels[y as usize * frame.width as usize + x as usize];
            [(p >> 16) as u8, (p >> 8) as u8, p as u8]
        };
        let corner = |h: &Harness<Fenlune>| sample(h, close.x + 4., close.y + 4.);
        let rest = corner(&h);
        h.hover(Role::Button, "关闭窗口");
        h.advance(Duration::from_millis(35));
        let during = corner(&h);
        h.settle();
        let [r, g, b] = corner(&h);
        assert!(r > 200 && g < 90 && b < 90);
        assert!(during != rest && during != [r, g, b]);
        let (x, y) = h.get(Role::Button, "关闭窗口").center();
        assert!((-5..=5).any(|dy| {
            (-5..=5).any(|dx| {
                sample(&h, x + dx as f32, y + dy as f32)
                    .iter()
                    .all(|&v| v > 230)
            })
        }));
        for label in ["最大化", "最小化", "关闭 未命名"] {
            h.hover(Role::Button, label);
            h.settle();
            assert_eq!(corner(&h), rest);
            let rect = h.get(Role::Button, label).rect();
            let [r, g, b] = sample(&h, rect.x + 4., rect.y + 4.);
            assert!(r == g && g == b, "{label}");
        }
        assert!(h.click(Role::Button, "关闭窗口").request_close);
    }
}

#[test]
fn maximized_window_responds_at_the_last_pixel_of_the_top_edge() {
    for scale in [1., 1.25, 2.] {
        let setup = Setup::new()
            .size(960, 540)
            .scale(scale)
            .theme(style::dark());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_window_maximized(true);
        h.settle();
        let last = h.snapshot().width as usize - 1;
        let corner = (last as f32 / scale, 0.);
        h.move_to(corner);
        let pixel = h.snapshot().pixels[last];
        let red = (pixel >> 16) as u8;
        let green = (pixel >> 8) as u8;
        assert!(red > 200 && green < 90, "{scale} {pixel:x}");
        assert!(h.click_at(corner).request_close);
    }
}

#[test]
fn docked_sidebar_moves_as_one_piece_and_reverses_without_losing_the_selection() {
    for theme in [style::light(), style::dark()] {
        let mut h = workspace(960, theme);
        let tab = h.get(Role::Tab, "未命名").rect();
        let files = h.get(Role::Tab, "文件").rect();
        let footer = h.get(Role::Button, "Fenlune 回收站").rect();
        h.shortcut(Shortcut::new(Key::Left).shift());
        h.click(Role::Button, "切换侧栏");
        h.advance(Duration::from_millis(40));
        let moving = h.get(Role::Tab, "未命名").rect();
        let offset = tab.x - moving.x;
        assert!(offset > 20. && offset < 150., "{moving:?}");
        assert_eq!(
            footer.x - h.get(Role::Button, "Fenlune 回收站").rect().x,
            offset
        );
        assert_eq!(files.w, h.get(Role::Tab, "文件").rect().w);
        assert!(h.find(Role::Splitter, "侧栏宽度").is_none());
        let toggle = h.get(Role::Button, "切换侧栏").rect();
        assert!(toggle.x >= 0. && toggle.right() < moving.x);
        h.click(Role::Button, "切换侧栏");
        assert_eq!(h.get(Role::Tab, "未命名").rect(), moving);
        h.advance(Duration::from_millis(20));
        assert!((moving.x..tab.x).contains(&h.get(Role::Tab, "未命名").rect().x));
        assert!(!h.settle().repaint);
        assert_eq!(h.get(Role::Tab, "未命名").rect(), tab);
        assert_eq!(h.get(Role::Tab, "文件").rect(), files);
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙"));
    }
}

#[test]
fn split_source_wraps_once_while_the_preview_and_sidebar_slide() {
    let mut h = workspace(1040, style::light());
    h.click(Role::Button, "阅读视图");
    h.settle();
    h.click(Role::Button, "分栏模式");
    h.settle();
    let source = |h: &Harness<Fenlune>| h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    let preview = |h: &Harness<Fenlune>| h.get(Role::Label, "冬夜🌙").rect();
    let left = source(&h);
    let right = preview(&h);
    h.click(Role::Button, "切换侧栏");
    for _ in 0..4 {
        h.advance(Duration::from_millis(30));
        assert_eq!(source(&h).w, left.w);
        assert!(source(&h).x < left.x);
        assert!(preview(&h).x < right.x && preview(&h).w > right.w);
    }
    h.key(Key::End);
    h.type_text("星");
    h.settle();
    assert!(source(&h).w > left.w);
    h.get(Role::Label, "冬夜🌙星");
    h.click(Role::Button, "切换侧栏");
    h.advance(Duration::from_millis(40));
    assert_eq!(source(&h).w, left.w);
    h.settle();
    assert_eq!(source(&h), left);
    h.key(Key::Undo);
    h.settle();
    assert_eq!(preview(&h), right);
}

#[test]
fn floating_sidebar_shades_the_page_without_moving_it_and_releases_the_backdrop() {
    let mut h = workspace(440, style::light());
    let page = h.get(Role::Button, "撤销").rect();
    let paper = |h: &Harness<Fenlune>| h.snapshot().pixels[401 + 322 * 440] & 255;
    let full = paper(&h);
    h.click(Role::Button, "切换侧栏");
    h.advance(Duration::from_millis(40));
    let during = paper(&h);
    let moving = h.get(Role::Button, "Fenlune 回收站").rect();
    assert_eq!(h.get(Role::Button, "撤销").rect(), page);
    h.settle();
    assert!(full > during && during > paper(&h));
    assert!(moving.x > 0. && moving.x < h.get(Role::Button, "Fenlune 回收站").rect().x);
    h.click_at((401., 322.));
    h.advance(Duration::from_millis(40));
    assert!(paper(&h) < full);
    h.settle();
    assert_eq!(paper(&h), full);
    assert!(h.find(Role::Tab, "文件").is_none());
    h.click(Role::Button, "撤销");
    h.settle();
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn resizing_during_a_slide_switches_layouts_without_a_lingering_overlay() {
    let mut h = workspace(960, style::light());
    let tab = h.get(Role::Tab, "未命名").rect();
    h.click(Role::Button, "切换侧栏");
    h.advance(Duration::from_millis(40));
    h.resize(699, 540);
    assert!(h.find(Role::Tab, "文件").is_none());
    h.click(Role::Button, "切换侧栏");
    h.advance(Duration::from_millis(40));
    h.get(Role::Tab, "文件");
    h.resize(960, 540);
    assert!(h.find(Role::Tab, "文件").is_none());
    h.click(Role::Button, "切换侧栏");
    h.advance(Duration::from_millis(40));
    h.resize(440, 540);
    assert!(h.find(Role::Tab, "文件").is_none());
    h.resize(960, 540);
    assert_eq!(h.get(Role::Tab, "未命名").rect(), tab);
    h.get(Role::Splitter, "侧栏宽度");
    h.click(Role::Button, "撤销");
    h.settle();
    assert!(h.app.tabs.current().document.source.is_empty());
}

#[test]
fn group_toggle_reports_its_state_and_accepts_accessibility_and_keyboard_input() {
    let mut h = workspace(960, style::light());
    h.app.sidebar.opened(Path::new("随笔.md"));
    h.settle();
    let recent = h.get(Role::Button, "最近打开");
    assert_eq!(recent.node.toggled(), Some(Toggled::True));
    assert!(h.ctx.accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: recent.id,
        data: None,
    }));
    h.frame();
    h.settle();
    let closed = h.get(Role::Button, "最近打开");
    assert_eq!(closed.node.toggled(), Some(Toggled::False));
    assert!(h.find(Role::Link, "随笔.md").is_none());
    // 辅助功能发起的点击不会替用户移动键盘焦点，单独请求聚焦后再用空格键切换。
    assert!(h.ctx.accessibility_action(ActionRequest {
        action: Action::Focus,
        target_tree: TreeId::ROOT,
        target_node: closed.id,
        data: None,
    }));
    h.frame();
    assert_eq!(h.focused().unwrap().id, closed.id);
    h.key(Key::Space);
    h.settle();
    assert_eq!(
        h.get(Role::Button, "最近打开").node.toggled(),
        Some(Toggled::True)
    );
    h.get(Role::Link, "随笔.md");
}

#[test]
fn both_file_groups_can_reverse_while_sharing_the_same_space() {
    let mut h = workspace(960, style::dark());
    h.app.sidebar.opened(Path::new("随笔.md"));
    h.settle();
    let divider = h.get(Role::Splitter, "最近打开高度").center();
    h.drag_at(divider, (divider.0, divider.1 - 65.));
    h.settle();
    let folder = |h: &Harness<Fenlune>| h.get(Role::Button, "文件夹").rect().y;
    let start = folder(&h);
    h.click(Role::Button, "最近打开");
    h.advance(Duration::from_millis(40));
    let part = folder(&h);
    assert!(part < start && part > h.get(Role::Button, "最近打开").rect().bottom());
    assert!(h.get(Role::Link, "随笔.md").node.is_disabled());
    h.click(Role::Button, "最近打开");
    h.settle();
    assert_eq!(folder(&h), start);
    h.click(Role::Button, "文件夹");
    h.advance(Duration::from_millis(50));
    let part = folder(&h);
    assert!(part > start);
    h.settle();
    assert!(folder(&h) > part);
    h.click(Role::Button, "文件夹");
    h.settle();
    assert_eq!(folder(&h), start);
    assert!(!h.get(Role::Link, "随笔.md").node.is_disabled());
}

#[test]
fn find_and_replace_animate_independently_and_route_input_from_the_first_frame() {
    for (width, scale) in [(960, 1.), (440, 1.5)] {
        let mut h = workspace(width, style::light());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        let top = |h: &Harness<Fenlune>| h.get(Role::TextInput, "文件名").rect().y;
        let start = top(&h);
        h.shortcut(Shortcut::command('f'));
        h.type_text("冬");
        h.advance(Duration::from_millis(55));
        let part = top(&h);
        h.get(Role::Label, "1/1");
        assert_eq!(h.app.tabs.current().document.source, "冬夜🌙");
        h.settle();
        let find = top(&h);
        assert!(start < part && part < find, "{start} {part} {find}");
        let field = h.get(Role::TextInput, "查找内容").rect();
        h.shortcut(Shortcut::command('h'));
        h.advance(Duration::from_millis(40));
        let part = top(&h);
        assert_eq!(h.get(Role::TextInput, "查找内容").rect(), field);
        h.settle();
        assert!(find < part && part < top(&h));
        h.click(Role::TextInput, "替换为");
        h.type_text("春");
        h.key(Key::Escape);
        h.get(Role::Label, "1/1");
        h.type_text("夏");
        h.advance(Duration::from_millis(50));
        assert_eq!(h.app.tabs.current().document.source, "夏夜🌙");
        assert!(h.get(Role::Button, "全部替换").node.is_disabled());
        h.settle();
        assert!(h.find(Role::TextInput, "查找内容").is_none());
        assert_eq!(top(&h), start);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, "冬夜🌙");
    }
}

#[test]
fn search_keeps_chinese_composition_through_the_opening_animation() {
    let mut h = workspace(440, style::dark());
    h.shortcut(Shortcut::command('f'));
    h.compose("dongye");
    h.advance(Duration::from_millis(50));
    h.key(Key::Escape);
    h.advance(Duration::from_millis(200));
    h.type_text("冬夜");
    h.get(Role::Label, "1/1");
    assert_eq!(h.app.tabs.current().document.source, "冬夜🌙");
    h.key(Key::Escape);
    h.settle();
    assert!(h.find(Role::TextInput, "查找内容").is_none());
}

fn tab_outline(h: &Harness<Fenlune>) -> f32 {
    let frame = h.snapshot();
    let y = 6 * frame.width as usize;
    let line = &frame.pixels[y..y + frame.width as usize];
    // 标签上沿是一段连续的浅灰细线，不受标题、状态点或悬停底色影响。
    let first = line.iter().position(|&p| p & 0xffffff == 0xd6d6d6).unwrap();
    let last = line
        .iter()
        .rposition(|&p| p & 0xffffff == 0xd6d6d6)
        .unwrap();
    (first + last + 1) as f32 / 2.
}

#[test]
fn tab_outline_glides_while_text_and_click_targets_switch_immediately() {
    let mut h = workspace(1040, style::light());
    for name in ["夏天", "秋天"] {
        h.shortcut(Shortcut::command('n'));
        h.type_text(name);
    }
    h.settle();
    let first = h.get(Role::Tab, "未命名").center();
    let last = h.get(Role::Tab, "未命名 3").center();
    assert!((tab_outline(&h) - last.0).abs() < 2.);
    h.click_at(first);
    h.advance(Duration::from_millis(35));
    let moving = tab_outline(&h);
    assert!(first.0 + 10. < moving && moving < last.0 - 10.);
    assert_eq!(h.app.tabs.current().document.source, "冬夜🌙");
    assert_eq!(h.get(Role::Tab, "未命名 3").center(), last);
    h.click_at(last);
    assert_eq!(tab_outline(&h), moving);
    h.key(Key::End);
    h.type_text("。");
    h.advance(Duration::from_millis(170));
    assert!((tab_outline(&h) - last.0).abs() < 2.);
    assert_eq!(h.app.tabs.current().document.source, "秋天。");
    assert_eq!(h.app.tabs.pages[0].document.source, "冬夜🌙");
    assert!(!h.settle().repaint);
}

#[test]
fn disabling_motion_skips_all_intermediate_frames() {
    let setup = Setup::new().size(960, 540).theme(style::light());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.shortcut(Shortcut::command('n'));
    h.click(Role::Tab, "未命名");
    assert!((tab_outline(&h) - h.get(Role::Tab, "未命名").center().0).abs() < 2.);
    h.click(Role::Button, "切换侧栏");
    assert!(h.find(Role::Tab, "文件").is_none());
    h.click(Role::Button, "切换侧栏");
    h.click(Role::Button, "最近打开");
    let recent = h.get(Role::Button, "最近打开").rect();
    let folders = h.get(Role::Button, "文件夹").rect();
    assert!(folders.y - recent.bottom() < 10.);
    h.shortcut(Shortcut::command('h'));
    h.get(Role::TextInput, "替换为");
    h.key(Key::Escape);
    assert!(h.find(Role::TextInput, "查找内容").is_none());
}
