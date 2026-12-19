use std::fs;

use cpui::{App, Key, Shortcut, TextScale};
use cpui_test::Role;
use fenlune::Edition;
use tempfile::tempdir;

use super::{MIN, Page, Target, panel, window_id};
use crate::app::settings::store;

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
    h.click(Role::Button, "关于");
    h.settle();
    assert!(h.app.preferences.panel.updates.automatic);
    h.click(Role::Switch, "自动更新");
    h.settle();
    assert!(!h.app.preferences.panel.updates.automatic);
    assert_eq!(
        crate::app::config::saved(installed.path())["extra"],
        "value"
    );
    let saved = crate::app::config::saved(installed.path());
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
            h.shortcut(Shortcut::command('f'));
            h.type_text(name);
            h.settle();
            h.get(Role::Button, name);
            h.key(Key::Enter);
            h.settle();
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
