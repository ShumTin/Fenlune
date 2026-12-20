use std::fs;

use cpui::{App, Key, TextScale};
use cpui_test::Role;
use fenlune::Edition;
use tempfile::tempdir;

use super::{MIN, Page, Target, panel, search_settings, window_id};
use crate::app::settings::store;
use crate::tests::SettledInput;

#[test]
fn turn_off_updates_per_edition_and_preserve_the_other_preferences() {
    let installed = tempdir().unwrap();
    let portable = tempdir().unwrap();
    crate::app::config::seed(
        installed.path(),
        serde_json::json!({"theme":"dark","extra":"value"}),
    );
    let mut h = panel(installed.path());
    h.app.edition = Edition::Installed;
    h.click_and_settle(Role::Button, "关于");
    assert!(h.app.preferences.panel.updates.automatic);
    h.click_and_settle(Role::Switch, "自动更新");
    assert!(!h.app.preferences.panel.updates.automatic);
    let saved = crate::app::config::saved(installed.path());
    assert_eq!(saved["extra"], "value");
    assert_eq!(saved["auto_update"], false);
    assert_eq!(saved["theme"], "dark");
    assert!(h.app.close_requested(window_id()));
    assert!(!h.app.preferences.panel.updates.automatic);
    assert!(
        !panel(installed.path())
            .app
            .preferences
            .panel
            .updates
            .automatic
    );
    assert!(
        panel(portable.path())
            .app
            .preferences
            .panel
            .updates
            .automatic
    );
    assert!(!portable.path().join("settings.json").exists());
}

#[test]
fn update_controls_fit_search_results_at_minimum_size_with_large_text() {
    let root = tempdir().unwrap();
    for scale in [1., 1.5, 2., 2.25] {
        let mut h = panel(root.path());
        h.resize(MIN.0, MIN.1);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        for (name, role, target) in [
            ("检查更新", Role::Button, Target::CheckUpdate),
            ("自动更新", Role::Switch, Target::Update),
        ] {
            search_settings(&mut h, name);
            h.get(Role::Button, name);
            h.key_and_settle(Key::Enter);
            assert!(h.app.preferences.panel.page == Page::About);
            assert!(h.app.preferences.panel.highlighted(target));
            let rect = h.get(role, name).rect();
            assert!(
                rect.y > 40. && rect.bottom() <= MIN.1 && rect.right() < MIN.0,
                "{name} {scale} {rect:?}"
            );
        }
        let switch = h.get(Role::Switch, "自动更新").rect();
        let button = h.get(Role::Button, "检查更新").rect();
        assert!(button.bottom() < switch.y);
        assert!(!root.path().join("settings.json").exists());
    }
}

#[test]
fn unreadable_or_malformed_settings_do_not_enable_network_checks() {
    for invalid in [br#"{"auto_update":"maybe"}"#.as_slice(), b"\xff\xfe\xff"] {
        let root = tempdir().unwrap();
        let path = root.path().join("settings.json");
        fs::write(&path, invalid).unwrap();
        assert!(!store::load(root.path()).3);
        assert_eq!(fs::read(&path).unwrap(), invalid);
    }
    let data = tempdir().unwrap();
    fs::create_dir(data.path().join("settings.json")).unwrap();
    assert!(!store::load(data.path()).3);
}
