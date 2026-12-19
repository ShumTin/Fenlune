use std::fs;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

use cpui::Appearance;
use serde_json::json;
use tempfile::tempdir;

use crate::document::images::RemoteImages;

use super::{NAME, load, saved, update};

#[test]
fn fresh_profile_does_not_create_settings_until_the_first_change() {
    let root = tempdir().unwrap();
    assert!(load(root.path()).warning.is_none());
    assert!(!root.path().join(NAME).exists());
    update(root.path(), |config| config.wheel_zoom = true).unwrap();
    assert!(load(root.path()).config.wheel_zoom);
    let data = saved(root.path());
    assert!(data.get("use_tabs").is_none() && data.get("indent_width").is_none());
    let names: Vec<_> = fs::read_dir(root.path())
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    assert_eq!(names, [NAME]);
}

#[test]
fn only_json_is_read_and_existing_text_files_are_left_alone() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let old = [
        ("settings.ini", "theme=dark\nauto_update=false\n"),
        ("images.ini", "location=assets\n"),
        ("shortcuts.ini", "new=f3\n"),
        ("folders.txt", "group=closed\n"),
        ("window.txt", "24 24 800 600 true\n"),
        ("recent.txt", "ignored"),
    ];
    for (name, text) in old {
        fs::write(root.join(name), text).unwrap();
    }
    let data = load(root);
    assert!(data.warning.is_none());
    assert_eq!(data.config.theme, Appearance::System);
    assert!(data.config.auto_update);
    assert!(data.config.shortcuts.is_empty());
    assert!(data.config.window.is_none());
    assert!(!data.config.folders.collapsed);
    assert!(data.config.recent.is_empty());
    assert!(!root.join(NAME).exists());
    update(root, |config| config.font_size = 19).unwrap();
    let value = saved(root);
    assert_eq!(value["theme"], "system");
    assert_eq!(value["image_location"], "shared");
    assert_eq!(value["font_size"], 19);
    for (name, text) in old {
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), text);
    }
}

#[test]
fn simultaneous_first_saves_do_not_overwrite_another_instance() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let result = update(root, |c| {
        c.theme = Appearance::Dark;
        update(root, |other| other.font_size = 20).unwrap();
    });
    assert!(result.unwrap_err().is_conflict());
    assert_eq!(saved(root)["font_size"], 20);
    assert_eq!(load(root).config.theme, Appearance::System);
}

#[test]
fn malformed_or_newer_json_is_preserved_even_after_a_save_attempt() {
    for invalid in [
        "",
        "{",
        "null",
        r#"{"default_view":"unsupported"}"#,
        r#"{"delete_method":"unexpected"}"#,
        "[]",
        r#"{"version":2,"theme":"light"}"#,
        r#"{"auto_update":"yes"}"#,
        r#"{"theme":"dark","theme":"system"}"#,
    ] {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let path = root.join(NAME);
        fs::write(&path, invalid).unwrap();
        let failed = load(root);
        assert!(failed.warning.is_some(), "{invalid}");
        assert_eq!(failed.config.theme, Appearance::System);
        assert!(!failed.config.auto_update);
        assert_eq!(failed.config.remote_images, RemoteImages::Click);
        assert!(update(root, |config| config.font_size = 19).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), invalid);
    }
}

#[test]
fn patches_preserve_unknown_fields_and_reject_changes_during_saving() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let path = root.join(NAME);
    let before = r#"{"theme":"light","folders":{"unknown":2},"other":[1,{"key":"值"}]}"#;
    fs::write(&path, format!("\u{feff}{before}\r\n")).unwrap();
    assert_eq!(load(root).config.theme, Appearance::Light);
    update(root, |c| c.folders.collapsed = true).unwrap();
    update(root, |c| {
        c.shortcuts.insert("save".into(), "none".into());
    })
    .unwrap();
    let saved = saved(root);
    assert_eq!(saved["theme"], "light");
    assert_eq!(saved["folders"]["unknown"], 2);
    assert_eq!(saved["folders"]["collapsed"], true);
    assert_eq!(saved["other"], json!([1,{"key":"值"}]));
    assert_eq!(saved["shortcuts"]["save"], "none");
    let error = update(root, |c| {
        c.font_size = 20;
        fs::write(&path, before).unwrap();
    })
    .unwrap_err();
    assert!(error.is_conflict());
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn json_folder_expansions_cannot_escape_their_root() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("工作区");
    let value = json!({"folders":{"roots":[
        {"path":"relative","expanded":["."]},
        {"path":folder,"expanded":[".","子目录","../外部","","坏\u{0}路径",root.join("外部")]},
        {"path":folder,"expanded":["重复"]}
    ]}});
    fs::write(root.join(NAME), value.to_string()).unwrap();
    let data = load(root).config;
    assert_eq!(data.folders.roots.len(), 1);
    let restored = &data.folders.roots[0];
    assert_eq!(restored.path, folder);
    assert_eq!(
        restored.expanded,
        [PathBuf::from("."), PathBuf::from("子目录")]
    );
}

#[cfg(windows)]
#[test]
fn locked_json_is_not_replaced_and_can_be_read_after_unlocking() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let path = root.join(NAME);
    let initial = r#"{"font_size":22,"remote_images":"visible"}"#;
    fs::write(&path, initial).unwrap();
    let locked = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    let failed = load(root);
    assert!(failed.warning.is_some());
    assert!(!failed.config.auto_update);
    assert_eq!(failed.config.remote_images, RemoteImages::Click);
    assert!(update(root, |config| config.font_size = 17).is_err());
    drop(locked);
    assert_eq!(fs::read_to_string(path).unwrap(), initial);
    let current = load(root);
    assert!(current.warning.is_none());
    assert_eq!(current.config.font_size, 22);
    assert_eq!(current.config.remote_images, RemoteImages::Visible);
}
