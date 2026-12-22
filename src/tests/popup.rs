use std::fs;
use std::time::Duration;

use cpui::{Key, Rect, Shortcut, TextScale, Theme, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;
use crate::tests::SettledInput;
use crate::workflow::Flow;

fn editor(theme: Theme) -> Harness<Fenlune> {
    let setup = Setup::new().size(960, 540).theme(theme).motion(true);
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.ctx.set_locale(style::locale());
    h.type_and_settle("冬夜观星");
    h
}

fn pixels(h: &Harness<Fenlune>, rect: Rect) -> Vec<u8> {
    let s = h.snapshot();
    let width = s.width as usize;
    (rect.y as usize..rect.bottom() as usize)
        .flat_map(|y| {
            let row = y * width;
            s.pixels[row + rect.x as usize..row + rect.right() as usize]
                .iter()
                .map(|p| *p as u8)
        })
        .collect()
}

fn difference(a: &[u8], b: &[u8]) -> u64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u64).sum()
}

// 遮罩也在变暗，比较相邻像素的明暗起伏才能分辨卡片内容是否真的渐显。
fn detail(pixels: &[u8]) -> u64 {
    difference(&pixels[1..], &pixels[..pixels.len() - 1])
}

fn submenu_rect(h: &Harness<Fenlune>, parent: Rect) -> Rect {
    let menus = h.all(Role::Menu);
    assert_eq!(menus.len(), 2);
    menus
        .into_iter()
        .map(|m| m.rect())
        .find(|r| *r != parent)
        .unwrap()
}

// 先核对画面，再核对交互树。退场首帧应接续上一帧，不能先消失再闪回。
fn check_fade(h: &mut Harness<Fenlune>, role: Role) {
    let rect = h.only(role).rect();
    let start = pixels(h, rect);
    h.advance(Duration::from_millis(38));
    let opening = pixels(h, rect);
    assert!(!h.settle().repaint);
    let full = pixels(h, rect);
    assert_eq!(rect, h.only(role).rect());
    h.key(Key::Escape);
    let first = pixels(h, rect);
    assert!(h.all(role).is_empty());
    h.advance(Duration::from_millis(32));
    let closing = pixels(h, rect);
    assert!(!h.settle().repaint);
    let rest = pixels(h, rect);
    let total = difference(&full, &rest);
    assert!(total > 0);
    assert!(difference(&first, &full) < total / 10, "{role:?}");
    assert!(difference(&start, &rest) < total / 10, "{role:?}");
    for part in [opening, closing] {
        assert!(
            detail(&rest) < detail(&part) && detail(&part) < detail(&full),
            "{role:?}"
        );
    }
}

#[test]
fn modal_and_context_menu_fade_as_a_whole_and_release_input_on_escape() {
    for theme in [style::light(), style::dark()] {
        let mut h = editor(theme);
        h.secondary_click(Role::MultilineTextInput, "当前段落");
        check_fade(&mut h, Role::Menu);
        h.shortcut(Shortcut::command('k'));
        check_fade(&mut h, Role::Dialog);
        assert!(matches!(h.app.flow, Flow::Idle));
        assert_eq!(h.app.source(), "冬夜观星");
    }
}

#[test]
fn toolbar_menu_labels_are_distinct_from_secondary_and_disabled_text() {
    for theme in [style::light(), style::dark()] {
        let mut h = editor(theme);
        h.click_and_settle(Role::Button, "更多操作");
        let ink = (theme.foreground.b * 255.).round() as u8;
        let muted = (theme.muted_foreground.b * 255.).round() as u8;
        let label_has_ink = |label| {
            let mut rect = h.get(Role::MenuItem, label).rect();
            // 跳过左侧图标，检查文字笔画是否接近主文字颜色。
            rect.x += 32.;
            rect.w -= 32.;
            pixels(&h, rect)
                .into_iter()
                .any(|p| p.abs_diff(ink) < ink.abs_diff(muted) / 2)
        };
        assert!(label_has_ink("检查当前文稿"));
        assert!(!label_has_ink("在系统资源管理器中显示"));
    }
}

#[test]
fn an_interrupted_link_prompt_never_replays_input_or_commits_on_cancel() {
    let mut h = editor(style::dark());
    h.shortcut(Shortcut::command('k'));
    h.type_text("旧文字");
    h.advance(Duration::from_millis(50));
    h.key(Key::Escape);
    h.advance(Duration::from_millis(20));
    h.shortcut(Shortcut::command('k'));
    h.type_and_settle("新文字");
    assert_eq!(
        h.get(Role::TextInput, "链接文字").node.value(),
        Some("新文字")
    );
    h.click(Role::Button, "取消");
    h.frame();
    h.type_and_settle("。");
    assert!(h.all(Role::Dialog).is_empty());
    assert_eq!(h.app.source(), "冬夜观星。");
}

#[test]
fn opening_a_dialog_from_a_context_menu_keeps_only_the_new_target() {
    let root = tempdir().unwrap();
    let path = root.path().join("星图.md");
    fs::write(&path, "原文").unwrap();
    let setup = Setup::new()
        .size(960, 540)
        .theme(style::dark())
        .motion(true);
    let mut h = Harness::with(setup, Fenlune::start(Some(path.clone())));
    h.settle();
    h.secondary_click(Role::Link, "星图.md");
    h.advance(Duration::from_millis(53));
    h.click(Role::MenuItem, "重命名");
    h.advance(Duration::from_millis(30));
    assert!(h.all(Role::Dialog).is_empty());
    assert!(h.all(Role::Menu).is_empty());
    let input = h.get(Role::TextInput, "新文件名");
    assert_eq!(h.focused().unwrap().id, input.id);
    h.key_and_settle(Key::Escape);
    h.secondary_click(Role::Link, "星图.md");
    h.advance(Duration::from_millis(53));
    h.click(Role::MenuItem, "删除");
    h.advance(Duration::from_millis(30));
    h.get(Role::Dialog, "删除文件");
    assert!(h.all(Role::Menu).is_empty());
    h.key(Key::Escape);
    h.resize(440, 320);
    h.settle();
    assert!(h.all(Role::Dialog).is_empty());
    assert_eq!(fs::read_to_string(path).unwrap(), "原文");
}

#[test]
fn repeated_right_click_reanchors_the_menu_and_discards_the_old_image() {
    let mut h = editor(style::dark());
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.secondary_click_at((field.x + 30., field.y + 8.));
    h.settle();
    let old = h.only(Role::Menu).rect();
    let before = pixels(&h, old);
    h.secondary_click_at((field.right() - 20., field.y + 8.));
    let new = h.only(Role::Menu).rect();
    assert!(new.x > old.right());
    let first = pixels(&h, new);
    let cleared = pixels(&h, old);
    h.advance(Duration::from_millis(42));
    let part = pixels(&h, new);
    h.settle();
    let full = pixels(&h, new);
    assert!(detail(&first) < detail(&part) && detail(&part) < detail(&full));
    assert!(difference(&cleared, &before) > 0);
    assert_eq!(difference(&cleared, &pixels(&h, old)), 0);
    h.click_at((field.x + 12., field.y + 8.));
    assert!(h.all(Role::Menu).is_empty());
    h.settle();
    assert_eq!(h.app.source(), "冬夜观星");
}

#[test]
fn submenu_releases_the_parent_on_escape_and_a_new_action_runs_once() {
    let mut h = editor(style::light());
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.secondary_click_at((field.x + 16., field.y + 6.));
    h.settle();
    let parent = h.only(Role::Menu).rect();
    h.click_and_settle(Role::MenuItem, "段落");
    let child = submenu_rect(&h, parent);
    let full = pixels(&h, child);
    h.key(Key::Escape);
    assert_eq!(h.only(Role::Menu).rect(), parent);
    h.advance(Duration::from_millis(32));
    let part = pixels(&h, child);
    assert!(detail(&part) > 0 && detail(&part) < detail(&full));
    h.click(Role::MenuItem, "段落");
    h.advance(Duration::from_millis(40));
    h.click_and_settle(Role::MenuItem, "三级标题");
    assert!(h.all(Role::Menu).is_empty());
    assert_eq!(h.app.source(), "### 冬夜观星");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "冬夜观星");
}

#[test]
fn a_submenu_fades_above_the_parent_even_when_they_overlap() {
    let mut h = editor(style::dark());
    h.resize(440, 520);
    // 让两层菜单本身比窗口还宽，检验必须重叠时的退场合成。
    h.ctx.set_text_scale(TextScale::Fixed(2.25));
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.secondary_click_at((field.x + 95., field.y + 10.));
    h.settle();
    let parent = h.only(Role::Menu).rect();
    h.click_and_settle(Role::MenuItem, "插入");
    let child = submenu_rect(&h, parent);
    let overlap = parent.intersect(child).inset(4., 4.);
    assert!(overlap.w > 0. && overlap.h > 0., "{parent:?} {child:?}");
    let full = pixels(&h, overlap);
    h.key(Key::Escape);
    let first = pixels(&h, overlap);
    h.advance(Duration::from_millis(28));
    let part = pixels(&h, overlap);
    h.settle();
    let rest = pixels(&h, overlap);
    let change = difference(&rest, &full);
    assert!(difference(&first, &full) < change / 10);
    assert!(difference(&part, &full) > change / 10);
    assert!(difference(&part, &rest) > change / 10);
    assert_eq!(h.only(Role::Menu).rect(), parent);
}

#[test]
fn disabling_motion_shows_the_final_panel_immediately_and_skips_exit() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(960, 540).theme(theme);
        let mut still = Harness::with(setup, Fenlune::with_draft());
        still.ctx.set_locale(style::locale());
        still.type_and_settle("冬夜观星");
        let mut moving = editor(theme);
        for role in [Role::Menu, Role::Dialog] {
            for h in [&mut moving, &mut still] {
                if role == Role::Menu {
                    h.secondary_click(Role::MultilineTextInput, "当前段落");
                } else {
                    h.shortcut(Shortcut::command('k'));
                }
            }
            moving.settle();
            let rect = moving.only(role).rect();
            assert_eq!(rect, still.only(role).rect());
            let inner = rect.inset(12., 12.);
            let full = pixels(&moving, inner);
            let instant = pixels(&still, inner);
            assert!(difference(&full, &instant) < full.len() as u64, "{role:?}");
            moving.key_and_settle(Key::Escape);
            still.key(Key::Escape);
            let closed = pixels(&still, inner);
            assert!(
                difference(&closed, &pixels(&moving, inner)) < closed.len() as u64,
                "{role:?}"
            );
            still.settle();
        }
    }
}

#[test]
fn history_slides_back_without_holding_the_editor_focus() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("手记.md");
    fs::write(&path, "原文").unwrap();
    let setup = Setup::new()
        .size(960, 540)
        .theme(style::light())
        .motion(true);
    let mut h = Harness::with(setup, Fenlune::start(Some(path.clone())));
    h.settle();
    h.key(Key::End);
    h.click_and_settle(Role::Button, "文件");
    h.click_and_settle(Role::MenuItem, "历史版本");
    let rect = h.get(Role::Dialog, "历史版本").rect();
    let full = pixels(&h, rect);
    h.key(Key::Escape);
    h.advance(Duration::from_millis(45));
    let part = pixels(&h, rect);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(h.find(Role::Button, "关闭历史版本").is_none());
    h.type_and_settle("。");
    let rest = pixels(&h, rect);
    let total = difference(&full, &rest);
    assert!(difference(&part, &full) > total / 10);
    assert!(difference(&part, &rest) > total / 10);
    assert_eq!(h.app.source(), "原文。");
    assert_eq!(fs::read_to_string(path).unwrap(), "原文");
}

#[test]
fn settings_help_does_not_replace_the_main_windows_dialog_snapshot() {
    let root = tempdir().unwrap();
    let mut main = editor(style::light());
    main.app.restore_local(root.path());
    main.shortcut(Shortcut::command('k'));
    main.type_and_settle("星图");
    let rect = main.only(Role::Dialog).rect();
    let full = pixels(&main, rect);

    let setup = Setup::new()
        .size(660, 400)
        .scale(1.25)
        .theme(style::light())
        .motion(true);
    let mut settings = Harness::with(setup, Fenlune::default());
    let id = Window::named("settings");
    settings.ctx.set_windows(id, &[Window::MAIN, id]);
    std::mem::swap(&mut main.app, &mut settings.app);
    settings.settle();
    settings.shortcut(Shortcut::command('f'));
    settings.type_and_settle("快照");
    settings.click_and_settle(Role::Button, "历史版本 · 保留方式");
    settings.click_and_settle(Role::Button, "了解保留方式");
    let center = settings.only(Role::Dialog).center();
    settings.scroll_at(center, 0., 1300.);
    settings.settle();
    settings.key(Key::Escape);
    settings.advance(Duration::from_millis(36));
    assert_eq!(settings.focused().unwrap().name(), Some("了解保留方式"));

    std::mem::swap(&mut main.app, &mut settings.app);
    main.key(Key::Escape);
    let first = pixels(&main, rect);
    main.settle();
    let rest = pixels(&main, rect);
    assert!(difference(&full, &first) < difference(&full, &rest) / 10);
    assert_eq!(main.app.source(), "冬夜观星");
}
