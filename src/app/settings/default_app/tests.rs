use std::fs;
use std::io;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use cpui::{Key, Shortcut, TextScale, Window};
use cpui_test::{Harness, Role, Setup};
use fenlune::Edition;
use fenlune::integration::Status;
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::app::settings::window_id;
use crate::style;

use super::{Check, DISPLAY, MESSAGE, Prompt, config};

fn startup(root: &Path, result: io::Result<bool>) -> Fenlune {
    let mut app = Fenlune::start(None);
    app.restore_local(root);
    let (sender, receiver) = mpsc::channel();
    sender.send(result).unwrap();
    let state = &mut app.preferences.panel.default_app;
    state.prompt = Prompt::Waiting;
    state.check = Check::Reading(receiver);
    app
}

#[test]
fn launch_is_deferred_and_a_missing_or_failed_answer_cannot_claim_another_default() {
    let dir = tempdir().unwrap();
    let mut app = Fenlune::start(None);
    app.restore_local(dir.path());
    let mut h = Harness::new(app.enable_default_prompt());
    h.frame();
    let state = &h.app.preferences.panel.default_app;
    assert!(matches!(state.prompt, Prompt::Delay(_)));
    assert!(matches!(state.check, Check::Idle));
    for result in [Ok(true), Err(io::Error::other("读取失败"))] {
        let mut h = Harness::new(startup(dir.path(), result));
        h.settle();
        assert!(h.find(Role::Button, "设为默认").is_none());
        assert!(h.find(Role::Button, "不再询问").is_none());
        assert!(!dir.path().join(config::NAME).exists());
    }
}

#[test]
fn mute_persists_independently_of_deletion_and_resets_without_changing_the_association() {
    for edition in [Edition::Installed, Edition::Portable] {
        let dir = tempdir().unwrap();
        config::seed(
            dir.path(),
            serde_json::json!({"extra": 42, "font_size": 18}),
        );
        let mut app = startup(dir.path(), Ok(false));
        app.edition = edition;
        let mut h = Harness::new(app);
        h.settle();
        h.get(Role::Label, MESSAGE);
        h.get(Role::Button, "设为默认");
        h.click(Role::Button, "不再询问");
        h.settle();
        assert!(h.find(Role::Button, "设为默认").is_none());
        let saved = config::saved(dir.path());
        assert_eq!(saved["hide_default_prompt"], true);
        assert_eq!(saved["confirm_delete"], true);
        assert_eq!(saved["extra"], 42);
        let mut h = Harness::new(startup(dir.path(), Ok(false)));
        h.settle();
        assert!(h.find(Role::Button, "不再询问").is_none());
        h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
        h.resize(960., 680.);
        h.settle();
        h.click(Role::Button, "文件管理");
        h.settle();
        let panel = &mut h.app.preferences.panel;
        panel.association = Some(Ok(Status::Registered));
        panel.default_app.check = Check::Other;
        h.frame();
        h.get(Role::Button, "设为默认");
        h.click(Role::Button, "恢复文件管理默认值");
        h.settle();
        assert_eq!(config::saved(dir.path())["hide_default_prompt"], false);
        assert_eq!(config::saved(dir.path())["font_size"], 18);
        assert_eq!(
            h.app.preferences.panel.association,
            Some(Ok(Status::Registered))
        );
        assert!(h.find(Role::Button, "恢复文件管理默认值").is_none());
        let mut h = Harness::new(startup(dir.path(), Ok(false)));
        h.settle();
        h.get(Role::Button, "不再询问");
    }
}

#[test]
fn reminder_keeps_both_actions_during_window_activation() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(startup(dir.path(), Ok(false)));
    h.settle();
    let before = h.get(Role::Button, "不再询问").rect();
    h.ctx.set_window_focused(false);
    h.settle();
    h.get(Role::Button, "设为默认");
    assert_eq!(h.get(Role::Button, "不再询问").rect(), before);
    h.click(Role::Button, "不再询问");
    h.ctx.set_window_focused(true);
    h.settle();
    assert!(h.find(Role::Button, "设为默认").is_none());
    assert!(config::load(dir.path()).config.hide_default_prompt);
}

#[test]
fn reminder_does_not_interrupt_writing_or_return_after_its_timeout() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("稿件.md");
    fs::write(&file, "原稿").unwrap();
    let mut app = startup(dir.path(), Ok(false));
    app.open(file);
    let mut h = Harness::new(app);
    h.settle();
    h.get(Role::Label, MESSAGE);
    h.type_text("添加");
    h.settle();
    assert!(h.app.tabs.current().document.source.contains("添加"));
    h.advance(DISPLAY + Duration::from_secs(1));
    h.settle();
    assert!(h.find(Role::Button, "不再询问").is_none());
    h.ctx.set_window_focused(false);
    h.frame();
    h.ctx.set_window_focused(true);
    h.settle();
    assert!(h.find(Role::Button, "设为默认").is_none());
    assert!(!config::load(dir.path()).config.hide_default_prompt);
}

#[test]
fn a_delayed_default_check_cannot_move_the_trash_path_during_a_click() {
    let dir = tempdir().unwrap();
    for result in [Ok(false), Ok(true), Err(io::Error::other("读取失败"))] {
        let mut app = Fenlune::start(None);
        app.restore_local(dir.path());
        let mut h = Harness::new(app);
        h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
        h.resize(660., 400.);
        h.ctx.set_text_scale(TextScale::Fixed(2.));
        h.settle();
        h.shortcut(Shortcut::command('f'));
        h.type_text("回收站目录");
        h.settle();
        h.key(Key::Enter);
        let (send, wait) = mpsc::channel();
        let state = &mut h.app.preferences.panel.default_app;
        state.visiting = true;
        state.check = Check::Reading(wait);
        h.settle();
        let copy = h.get(Role::Button, "复制回收站路径");
        let position = copy.center();
        h.press_at(position);
        send.send(result).unwrap();
        h.frame();
        let moved = h.get(Role::Button, "复制回收站路径").center();
        let output = h.release_at(position);
        assert_eq!(position, moved);
        assert_eq!(
            output.clipboard.as_deref(),
            dir.path().join("trash").to_str()
        );
    }
}

#[test]
fn search_shows_the_effective_default_separately_from_registered_candidates() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(startup(dir.path(), Ok(true)));
    h.ctx.set_windows(window_id(), &[Window::MAIN, window_id()]);
    h.resize(660., 400.);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    h.shortcut(Shortcut::command('f'));
    h.type_text("默认应用");
    h.settle();
    h.get(Role::Button, "默认应用");
    h.key(Key::Enter);
    h.settle();
    h.app.preferences.panel.association = Some(Ok(Status::Registered));
    h.app.preferences.panel.default_app.check = Check::Other;
    h.settle();
    let button = h.get(Role::Button, "设为默认").rect();
    assert!(
        button.x > 0. && button.right() < 660. && button.y > 0. && button.bottom() < 400.,
        "{button:?}"
    );
    h.app.preferences.panel.default_app.check = Check::Current;
    h.settle();
    assert!(h.find(Role::Button, "设为默认").is_none());
    h.get(Role::Label, "已设为默认");
    h.ctx.set_window_focused(false);
    h.frame();
    assert!(!h.app.preferences.panel.default_app.visiting);
    h.ctx.set_window_focused(true);
    h.frame();
    assert!(h.app.preferences.panel.default_app.visiting);
}

#[test]
fn both_reminder_actions_fit_a_small_window_with_large_fonts() {
    let dir = tempdir().unwrap();
    for theme in [style::light(), style::dark()] {
        for scale in [1., 1.5, 2.] {
            let mut h = Harness::with(
                Setup::new()
                    .size(440, 300)
                    .theme(theme)
                    .fonts(style::fonts()),
                startup(dir.path(), Ok(false)),
            );
            h.ctx.set_text_scale(TextScale::Fixed(scale));
            h.settle();
            let text = h.get(Role::Label, MESSAGE).rect();
            let mute = h.get(Role::Button, "不再询问").rect();
            let set = h.get(Role::Button, "设为默认").rect();
            assert!(
                text.y > 0.
                    && text.right() < 440.
                    && text.bottom() <= mute.y
                    && mute.right() < set.x
                    && set.right() < 440.
                    && set.bottom() < 300.,
                "{scale} {text:?} {mute:?} {set:?}"
            );
        }
    }
}
