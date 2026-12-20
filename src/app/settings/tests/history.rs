use std::fs;

use cpui::{Appearance, Key, TextScale, Window};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::versions::{Policy, Settings};
use crate::app::{Fenlune, config};
use crate::tests::SettledInput;
use crate::workflow::Flow;

use super::{
    MIN, Page, Target, assert_centered, minimum_window, panel, search_settings, select_option,
};

const INFO: &str = "了解保留方式";
const TITLE: &str = "历史版本如何保留？";

fn locate(h: &mut Harness<Fenlune>, query: &str) {
    search_settings(h, query);
    h.click_and_settle(Role::Button, "历史版本 · 保留方式");
}

fn open_history(h: &mut Harness<Fenlune>) {
    h.click_and_settle(Role::Button, "历史版本");
}

#[test]
fn search_follows_the_active_retention_policy_without_enabling_hidden_options() {
    let dir = tempdir().unwrap();
    for (policy, enabled, query, label, target) in [
        ("tiered", true, "保留时间", "最长保留时间", Target::Lifetime),
        ("fixed", true, "保留时间", "保留时间", Target::Lifetime),
        ("fixed", true, "间隔", "快照间隔", Target::Interval),
        ("tiered", false, "快照间隔", "保留方式", Target::History),
        ("fixed", false, "保留时间", "保留方式", Target::History),
    ] {
        config::seed(
            dir.path(),
            serde_json::json!({"history":{"enabled":enabled,"policy":policy}}),
        );
        let path = dir.path().join(config::NAME);
        let before = fs::read(&path).unwrap();
        let mut h = panel(dir.path());
        h.resize(MIN.0, MIN.1);
        h.ctx.set_text_scale(TextScale::Fixed(2.));
        search_settings(&mut h, query);
        let result = if enabled {
            label
        } else {
            "历史版本 · 保留方式"
        };
        assert_eq!(
            h.get(Role::Button, result).node.description(),
            Some("历史版本")
        );
        h.key_and_settle(Key::Enter);
        assert!(h.app.preferences.panel.page == Page::History);
        assert!(h.app.preferences.panel.highlighted(target));
        let rect = h.get(Role::ComboBox, label).rect();
        assert!(
            rect.y > 40. && rect.bottom() <= MIN.1 && rect.right() < MIN.0,
            "{query} {rect:?}"
        );
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn retention_choices_remember_both_positive_durations_and_reset_as_a_group() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = panel(root);
    let defaults = Settings::default();
    assert_eq!(h.app.preferences.history, defaults);
    for query in ["历史版本", "快照", "保留方式"] {
        locate(&mut h, query);
        h.get(Role::ComboBox, "保留方式");
    }
    select_option(&mut h, "最长保留时间", "180 天");
    select_option(&mut h, "快照间隔", "15 分钟");
    assert_eq!(h.app.preferences.history.tiered_days.get(), 180);
    assert_eq!(h.app.preferences.history.interval_minutes.get(), 15);
    select_option(&mut h, "保留方式", "按固定时间保留");
    assert_eq!(h.app.preferences.history.policy, Policy::Fixed);
    select_option(&mut h, "保留时间", "14 天");
    assert_eq!(panel(root).app.preferences.history.fixed_days.get(), 14);
    select_option(&mut h, "保留方式", "不保留");
    assert!(h.find(Role::ComboBox, "保留时间").is_none());
    assert!(h.find(Role::ComboBox, "快照间隔").is_none());
    h.get(Role::Label, "已有版本仍可查看和恢复，按原策略到期清理。");
    let mut h = panel(root);
    assert!(!h.app.preferences.history.enabled);
    assert_eq!(h.app.preferences.history.policy, Policy::Fixed);
    open_history(&mut h);
    select_option(&mut h, "保留方式", "分级保留");
    let retained = config::load(root).config.history;
    assert!(retained.enabled);
    assert_eq!(retained.policy, Policy::Tiered);
    assert_eq!(retained.interval_minutes.get(), 15);
    assert_eq!(retained.tiered_days.get(), 180);
    assert_eq!(retained.fixed_days.get(), 14);
    h.click_and_settle(Role::Button, "恢复历史版本默认值");
    assert_eq!(h.app.preferences.history, defaults);
    assert_eq!(panel(root).app.preferences.history, defaults);
}

#[test]
fn failed_settings_write_does_not_change_policy_or_overwrite_bad_data() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    let path = dir.path().join(config::NAME);
    fs::write(&path, b"invalid").unwrap();
    open_history(&mut h);
    select_option(&mut h, "保留方式", "不保留");
    assert_eq!(h.app.preferences.history, Settings::default());
    assert_eq!(fs::read(path).unwrap(), b"invalid");
    h.get(Role::ComboBox, "快照间隔");
}

#[test]
fn read_only_help_keeps_scroll_and_focus_in_a_small_settings_window() {
    for (appearance, scale) in [(Appearance::Light, 1.), (Appearance::Dark, 2.)] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let mut h = panel(root);
        h.resize(MIN.0, MIN.1);
        h.ctx.set_appearance(appearance);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        locate(&mut h, "快照");
        // 帮助内容与策略无关。分别验证鼠标打开、回车和空格再次打开。
        for (mode, reopen) in [
            ("分级保留", Some(Key::Enter)),
            ("按固定时间保留", Some(Key::Space)),
            ("不保留", None),
        ] {
            select_option(&mut h, "保留方式", mode);
            let state = h.app.preferences.history;
            let config = root.join(config::NAME);
            let before = fs::read(&config).ok();
            let info = h.get(Role::Button, INFO);
            let selector = h.get(Role::ComboBox, "保留方式").rect();
            let r = info.rect();
            assert!(
                r.x >= selector.right() && r.right() <= MIN.0 && r.bottom() <= MIN.1,
                "{r:?} {selector:?}"
            );
            assert!((info.center().1 - (selector.y + selector.h / 2.)).abs() < 3.);
            h.click_and_settle(Role::Button, INFO);
            let dialog = h.get(Role::Dialog, TITLE);
            assert_centered(&dialog);
            assert!(h.get(Role::Button, "知道了").rect().bottom() <= MIN.1);
            assert!(
                h.all(Role::Label)
                    .iter()
                    .any(|e| e.name().is_some_and(|s| s.contains("10:05、10:25、10:55")))
            );
            h.scroll_at(dialog.center(), 0., 1600.);
            h.settle();
            h.key_and_settle(Key::Escape);
            assert!(h.find(Role::Dialog, TITLE).is_none());
            assert_eq!(h.focused().map(|e| e.id), Some(info.id));
            if let Some(key) = reopen {
                h.key_and_settle(key);
                h.get(Role::Dialog, TITLE);
                h.click_and_settle(Role::Button, "知道了");
                assert!(h.find(Role::Dialog, TITLE).is_none());
                assert_eq!(h.focused().map(|e| e.id), Some(info.id));
            }
            assert!(!h.output().close_window);
            assert!((h.get(Role::Button, INFO).rect().y - r.y).abs() < 1.);
            assert_eq!(state, h.app.preferences.history);
            assert_eq!(before, fs::read(&config).ok());
            assert!(!root.join("history").exists());
        }
    }
}

#[test]
fn dropdowns_keep_stored_values_and_fit_the_zoomed_settings_card() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    config::seed(
        root,
        serde_json::json!({"history":{"interval_minutes":8,"tiered_days":125,"fixed_days":24}}),
    );
    let original = fs::read(root.join(config::NAME)).unwrap();
    let mut h = panel(root);
    open_history(&mut h);
    assert!(h.all(Role::SpinButton).is_empty());
    for (field, custom, first, last) in [
        ("快照间隔", "8 分钟", "1 分钟", "60 分钟"),
        ("最长保留时间", "125 天", "1 天", "365 天"),
    ] {
        h.click_and_settle(Role::ComboBox, field);
        for option in [custom, first, last] {
            h.get(Role::ListBoxOption, option);
        }
        h.key_and_settle(Key::Escape);
    }
    assert_eq!(fs::read(root.join(config::NAME)).unwrap(), original);
    select_option(&mut h, "保留方式", "按固定时间保留");
    select_option(&mut h, "保留时间", "24 天");
    assert_eq!(config::load(root).config.history.fixed_days.get(), 24);
    minimum_window(&mut h, 2.);
    h.scroll_at((520., 320.), 0., 3600.);
    h.settle();
    for name in ["快照间隔", "保留时间"] {
        let r = h.get(Role::ComboBox, name).rect();
        assert!(r.x >= 0. && r.right() < MIN.0 - 20., "{name} {r:?}");
    }
    h.click_and_settle(Role::ComboBox, "保留时间");
    h.get(Role::ListBoxOption, "365 天");
    h.key_and_settle(Key::Escape);
    assert!(!h.output().close_window);
}

#[test]
fn the_settings_link_opens_history_on_the_main_window() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("已保存.md");
    fs::write(&path, "盘中稿").unwrap();
    let mut h = panel(dir.path());
    h.app.open(path);
    open_history(&mut h);
    h.click_and_settle(Role::Button, "查看当前文稿历史");
    assert!(h.app.preferences.browse_history);
    let mut main = Harness::new(Fenlune::default());
    main.ctx
        .set_windows(Window::MAIN, &[Window::MAIN, super::window_id()]);
    std::mem::swap(&mut main.app, &mut h.app);
    main.settle();
    assert!(!main.app.preferences.browse_history);
    assert!(matches!(main.app.flow, Flow::History(_)));
    main.get(Role::Dialog, "历史版本");
}
