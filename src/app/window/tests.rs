use std::fs;
use std::path::Path;

use cpui::{App, Rect, Shortcut, Window};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::tests::{SettledInput, prompt_on_quit};
use crate::workflow::Flow;
use crate::{launch, window_options};

use super::{INITIAL_SIZE, Placement, fully_visible, initial_bounds};

fn start(root: &Path) -> Harness<Fenlune> {
    let mut h = Harness::new(launch(None, Some(root.to_owned())));
    h.settle();
    h
}

fn close(h: &mut Harness<Fenlune>) {
    assert!(!h.app.close_requested(Window::MAIN));
    h.frame();
    assert!(h.output().close_window);
}

#[test]
fn only_the_first_launch_uses_the_default_size() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = start(root);
    let first = window_options(&h.app);
    assert_eq!(first.size, (1100., 780.));
    assert_eq!(first.position, None);
    assert!(!first.maximized);
    h.ctx.set_window_position(Some((50., 100.)));
    h.resize(864, 577);
    h.ctx.set_window_position(Some((-1210.5, 68.5)));
    close(&mut h);
    drop(h);

    let note = root.join("笔记.md");
    fs::write(&note, "内容").unwrap();
    let app = launch(Some(note), Some(root.to_owned()));
    assert_eq!(app.tabs.current().document.source, "内容");
    let next = window_options(&app);
    assert_eq!(next.size, (864., 577.));
    assert_eq!(next.position, Some((-1210.5, 68.5)));
    assert!(!next.maximized);
}

#[test]
fn maximized_launches_preserve_the_last_normal_window_until_restored() {
    let dir = tempdir().unwrap();
    let mut h = start(dir.path());
    h.ctx.set_window_position(Some((140., 78.)));
    h.resize(923, 618);
    for _ in 0..2 {
        h.ctx.set_window_maximized(true);
        h.ctx.set_window_position(Some((0., 0.)));
        h.resize(1920, 1032);
        close(&mut h);
        drop(h);
        let app = launch(None, Some(dir.path().to_owned()));
        let next = window_options(&app);
        assert!(next.maximized);
        assert_eq!(next.position, Some((140., 78.)));
        assert_eq!(next.size, (923., 618.));
        h = Harness::new(app);
    }

    h.ctx.set_window_maximized(false);
    h.ctx.set_window_position(Some((208., 91.)));
    h.resize(1250, 850);
    close(&mut h);
    drop(h);
    let next = window_options(&start(dir.path()).app);
    assert!(!next.maximized);
    assert_eq!(next.size, (1250., 850.));
    assert_eq!(next.position, Some((208., 91.)));
}

#[test]
fn closing_tabs_and_cancelling_exit_leave_the_saved_window_alone() {
    let dir = tempdir().unwrap();
    let mut h = start(dir.path());
    h.ctx.set_window_position(Some((130., 50.)));
    h.resize(900, 700);
    close(&mut h);
    drop(h);
    let file = dir.path().join("Fenlune/settings.json");
    let saved = fs::read(&file).unwrap();
    let mut h = start(dir.path());
    h.ctx.set_window_position(Some((10., 30.)));
    h.resize(700, 500);
    h.shortcut(Shortcut::command('n'));
    h.click_and_settle(Role::Button, "所有文稿");
    h.click_and_settle(Role::MenuItem, "全部关闭");
    assert_eq!(fs::read(&file).unwrap(), saved);
    h.shortcut(Shortcut::command('n'));
    h.type_text("未保存的修改");
    prompt_on_quit(&mut h);
    h.click(Role::Button, "取消");
    assert!(!h.output().close_window);
    assert_eq!(fs::read(&file).unwrap(), saved);
    prompt_on_quit(&mut h);
    h.click(Role::Button, "不保存");
    assert!(h.output().close_window);
    drop(h);
    let next = window_options(&start(dir.path()).app);
    assert_eq!(next.position, Some((10., 30.)));
    assert_eq!(next.size, (700., 500.));
}

#[test]
fn broken_window_data_is_ignored_and_write_failure_does_not_prevent_exit() {
    for invalid in [
        r#"{"window":{"x":12,"y":34,"width":800}}"#,
        r#"{"window":{"x":1e999,"y":1,"width":800,"height":500,"maximized":true}}"#,
        r#"{"window":{"x":0,"y":0,"width":0,"height":100,"maximized":true}}"#,
        r#"{"window":{"x":0,"y":0,"width":999999,"height":777777,"maximized":false}}"#,
        r#"{"window":{"x":1,"y":2,"width":850,"height":600,"maximized":3}}"#,
    ] {
        let dir = tempdir().unwrap();
        let base = dir.path().join("Fenlune");
        fs::create_dir(&base).unwrap();
        fs::write(base.join("settings.json"), invalid).unwrap();
        let options = window_options(&launch(None, Some(dir.path().to_owned())));
        assert_eq!(options.size, INITIAL_SIZE);
        assert_eq!(options.position, None);
        assert!(!options.maximized);
    }
    let other = tempdir().unwrap();
    fs::create_dir_all(other.path().join("Fenlune/settings.json")).unwrap();
    let mut h = start(other.path());
    h.ctx.set_window_position(Some((120., 80.)));
    close(&mut h);
    assert!(other.path().join("Fenlune/settings.json").is_dir());
}

#[test]
fn window_storage_lost_during_editing_reports_the_path_and_allows_cancel_or_exit() {
    let temp = tempdir().unwrap();
    let mut h = start(temp.path());
    h.ctx.set_window_position(Some((100., 80.)));
    h.resize(900, 620);
    let file = temp.path().join("Fenlune").join("settings.json");
    fs::create_dir(&file).unwrap();
    h.shortcut(Shortcut::command('n'));
    h.type_text("未保存的正文");
    for action in ["取消", "继续退出"] {
        prompt_on_quit(&mut h);
        h.click_and_settle(Role::Button, "不保存");
        assert!(!h.output().close_window);
        let Flow::WindowSaveFailed(message) = &h.app.flow else {
            panic!("没有提示窗口位置写入失败");
        };
        assert!(message.contains(file.to_str().unwrap()), "{message}");
        let output = h.click(Role::Button, action);
        assert_eq!(output.close_window, action == "继续退出");
        if action == "取消" {
            h.settle();
            assert_eq!(h.app.source(), "未保存的正文");
            assert!(h.app.tabs.current().document.dirty());
            assert!(h.app.recovery.is_some());
        }
    }
    assert!(file.is_dir());
    assert!(h.app.recovery.is_none());
}

#[test]
fn startup_preserves_visible_windows_and_fits_disconnected_or_smaller_screens() {
    let desktop = Rect::new(0., 0., 1920., 1040.);
    let laptop = Rect::new(0., 0., 1366., 728.);
    assert_eq!(
        initial_bounds((140., 70.), INITIAL_SIZE, laptop),
        Rect::new(140., 0., 1100., 728.)
    );
    let secondary = Rect::new(-1280., -160., 1280., 720.);
    let position = (-1150., -90.);
    let saved = (928., 608.);
    assert_eq!(
        initial_bounds(position, saved, secondary),
        Rect::new(-1150., -90., 928., 608.)
    );
    assert_eq!(
        initial_bounds(position, saved, desktop),
        Rect::new(0., 0., 928., 608.)
    );
    assert_eq!(
        initial_bounds(position, (1500., 960.), secondary),
        secondary
    );
    let shifted = initial_bounds((1100., 600.), saved, desktop);
    assert_eq!((shifted.w, shifted.h), saved);
    assert_eq!(shifted.right(), desktop.right());
    assert_eq!(shifted.bottom(), desktop.bottom());
}

#[test]
fn an_open_window_refits_after_scaling_and_after_the_taskbar_resizes() {
    let desktop = Rect::new(0., 0., 1280., 672.);
    let scaled = Rect::new(0., 0., 1097., 617.);
    let work = Rect::new(0., 0., 1097., 569.);
    let settings = Rect::new(10., 0., 960., 672.);
    let mut placement = Placement::default();
    assert!(placement.changed(1.5, [desktop].into_iter()));
    assert!(!placement.changed(1.5, [desktop].into_iter()));
    assert!(placement.changed(1.75, [scaled].into_iter()));
    assert!(!fully_visible(settings, [scaled].into_iter()));
    assert!(placement.changed(1.75, [work].into_iter()));
    let fitted = initial_bounds((settings.x, settings.y), (settings.w, settings.h), work);
    assert_eq!(fitted, Rect::new(10., 0., 960., 569.));
    assert!(!placement.changed(1.75, [work].into_iter()));
    assert!(placement.changed(1.5, [desktop].into_iter()));
    assert!(fully_visible(fitted, [desktop].into_iter()));
}

#[test]
fn a_spanning_window_is_accessible_only_while_both_work_areas_cover_it() {
    let left = Rect::new(-1280., 0., 1280., 720.);
    let right = Rect::new(0., 0., 1920., 1032.);
    let across = Rect::new(-410., 95., 940., 584.);
    assert!(fully_visible(across, [left, right].into_iter()));
    assert!(!fully_visible(across, [right].into_iter()));
    let over_taskbar = Rect::new(-410., 205., 940., 584.);
    assert!(!fully_visible(over_taskbar, [left, right].into_iter()));
}
