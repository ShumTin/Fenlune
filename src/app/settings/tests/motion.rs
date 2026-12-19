use std::time::Duration;

use cpui::{Key, Shortcut, Window};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style;

use super::{Group, SIZE, Target, panel, window_id};

// 只看按钮右侧留白处的蓝色选中底纹，不把文字、图标或悬停算进去。
fn selection_y(h: &Harness<Fenlune>) -> Option<f32> {
    let first = h.get(Role::Button, "外观").rect();
    let last = h.get(Role::Button, "关于").rect();
    let frame = h.snapshot();
    let x = first.right() as usize - 12;
    let mut selected = (first.y as usize..last.bottom() as usize).filter(|&y| {
        let pixel = frame.pixels[y * frame.width as usize + x];
        pixel & 255 > ((pixel >> 16) & 255) + 6
    });
    let top = selected.next()?;
    Some((top + selected.next_back()? + 1) as f32 * 0.5)
}

fn contrast(h: &Harness<Fenlune>, label: &str) -> u8 {
    let rect = h.get(Role::Label, label).rect();
    let frame = h.snapshot();
    let (low, high) = frame
        .pixels
        .chunks_exact(frame.width as usize)
        .skip(rect.y as usize)
        .take(rect.h as usize)
        .flat_map(|row| &row[rect.x as usize..rect.right() as usize])
        .map(|&pixel| pixel as u8)
        .fold((255, 0), |(min, max), v| (min.min(v), max.max(v)));
    high - low
}

#[test]
fn navigation_reverses_in_place_and_new_controls_work_during_the_fade() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    let start = h.get(Role::Button, "外观").center().1;
    let end = h.get(Role::Button, "关于").center().1;
    assert_eq!(selection_y(&h), Some(start));
    h.click(Role::Button, "关于");
    h.advance(Duration::from_millis(48));
    let moving = selection_y(&h).unwrap();
    assert!(start < moving && moving < end);
    h.click(Role::Button, "编辑器");
    assert_eq!(selection_y(&h), Some(moving));
    let name = "自动配对 Markdown 符号";
    let switch = h.get(Role::Switch, name).rect();
    let first = contrast(&h, name);
    h.click(Role::Switch, name);
    assert!(!h.app.tabs.editing.auto_pair);
    h.advance(Duration::from_millis(32));
    let part = contrast(&h, name);
    let target = h.get(Role::Button, "编辑器").center().1;
    assert!((target..moving).contains(&selection_y(&h).unwrap()));
    assert!(!h.settle().repaint);
    assert!(first < part && part < contrast(&h, name));
    assert_eq!(selection_y(&h), Some(target));
    assert_eq!(h.get(Role::Switch, name).rect(), switch);
    assert!(!panel(dir.path()).app.tabs.editing.auto_pair);
}

#[test]
fn refining_a_search_does_not_restart_the_fade_or_lose_the_destination() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.shortcut(Shortcut::command('f'));
    h.type_text("默认");
    h.settle();
    assert_eq!(selection_y(&h), None);
    let full = contrast(&h, "搜索结果");
    h.type_text("打开");
    assert_eq!(contrast(&h, "搜索结果"), full);
    h.key(Key::Enter);
    h.settle();
    assert!(h.app.preferences.panel.highlighted(Target::DefaultView));
    assert_eq!(
        selection_y(&h),
        Some(h.get(Role::Button, "编辑器").center().1)
    );
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn shortcut_groups_keep_keyboard_focus_while_switching_lists() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.click(Role::Button, "快捷键");
    h.settle();
    h.click(Role::RadioButton, "格式与插入");
    h.advance(Duration::from_millis(36));
    h.get(Role::Button, "修改粗体快捷键");
    h.key(Key::Left);
    h.settle();
    assert_eq!(h.app.preferences.panel.group, Group::Text);
    assert_eq!(h.focused().unwrap().name(), Some("编辑与查找"));
    h.get(Role::Button, "修改复制快捷键");
    assert!(h.find(Role::Button, "修改粗体快捷键").is_none());
    assert!(!dir.path().join("settings.json").exists());
}

#[test]
fn reduced_motion_selects_the_page_and_shows_its_content_immediately() {
    let setup = Setup::new().size(SIZE.0, SIZE.1).theme(style::dark());
    let mut h = Harness::with(setup, Fenlune::default());
    h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
    h.settle();
    h.click(Role::Button, "关于");
    assert_eq!(
        selection_y(&h),
        Some(h.get(Role::Button, "关于").center().1)
    );
    let first = contrast(&h, "当前版本");
    assert!(!h.settle().repaint);
    assert_eq!(first, contrast(&h, "当前版本"));
}
