use std::path::Path;

use tempfile::tempdir;

use crate::integration::registry::{Changes, Entry};
use crate::integration::{Association, Registry, Status};

use super::{Hive, add, portable, remove};

const APP: &str = r"Software\Classes\Applications\Fenlune.exe";
const EXE: &str = r"D:\写作 软件\Fenlune\Fenlune.exe";
const ID: &str = "Fenlune.Markdown.Installed";
const CAPS: &str = r"Software\Fenlune\Installed\Capabilities";
const REGISTERED: &str = r"Software\RegisteredApplications";

#[test]
fn icon_refresh_rechecks_ownership_and_preserves_the_default_and_open_command() {
    let root = tempdir().unwrap();
    let hive = Hive::new(&root.path().join("图标.dat"));
    let user = Registry(hive.0);
    let choice = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.md\UserChoice";
    let mut original = Changes::new(user);
    original
        .put(Entry::new(choice, "ProgId", "Other.Editor"))
        .unwrap();
    original.commit();
    let app = Association::installed(EXE.into());
    let other = Association::installed(r"D:\另一份\Fenlune.exe".into());
    let mut notifications = 0;
    let mut notify = || notifications += 1;
    assert!(app.refresh_registered_icons(user, &mut notify).is_err());
    add(user, &app);
    app.refresh_registered_icons(user, &mut notify).unwrap();
    assert!(other.refresh_registered_icons(user, &mut notify).is_err());
    assert_eq!(app.inspect(user).unwrap(), Status::Registered);
    assert_eq!(
        user.read(choice, "ProgId").unwrap().as_deref(),
        Some("Other.Editor")
    );
    assert!(user.read(r"Software\Classes\.md", "").unwrap().is_none());

    // 模拟打开设置后，其他程序改写了命令。刷新不得把命令改回或继续通知。
    let key = format!(r"{APP}\shell\open\command");
    let mut changes = Changes::new(user);
    changes.put(Entry::new(&key, "", "Other")).unwrap();
    changes.commit();
    assert!(app.refresh_registered_icons(user, &mut notify).is_err());
    assert_eq!(user.read(&key, "").unwrap().as_deref(), Some("Other"));
    assert_eq!(notifications, 1);
}

#[test]
fn explorer_and_open_with_support_only_markdown_without_changing_windows_defaults() {
    let root = tempdir().unwrap();
    let hive = Hive::new(&root.path().join("private.dat"));
    let user = Registry(hive.0);
    let app = Association::installed(EXE.into());
    let candidate = portable(r"D:\另一位置\Fenlune.exe");
    let extensions = [".md", ".markdown", ".mdown"];
    let choice = |ext: &str| {
        format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}\UserChoice")
    };
    let mut original = Changes::new(user);
    for ext in extensions {
        original
            .put(Entry::new(&choice(ext), "ProgId", "Another.Editor"))
            .unwrap();
        original
            .put(Entry::new(
                &format!(r"Software\Classes\{ext}"),
                "",
                "System.Editor",
            ))
            .unwrap();
    }
    original.commit();
    add(user, &candidate);
    assert!(user.read(APP, "FriendlyAppName").unwrap().is_none());
    add(user, &app);
    assert_eq!(
        user.read(APP, "FriendlyAppName").unwrap().as_deref(),
        Some("Fenlune")
    );
    assert_eq!(
        user.read(REGISTERED, "Fenlune").unwrap().as_deref(),
        Some(CAPS)
    );
    let command = format!(r#""{EXE}" "%1""#);
    assert_eq!(
        user.read(&format!(r"{APP}\shell\open\command"), "")
            .unwrap()
            .as_ref(),
        Some(&command)
    );
    for ext in extensions {
        let verb = format!(r"Software\Classes\SystemFileAssociations\{ext}\shell\Fenlune.Open");
        assert_eq!(
            user.read(&verb, "").unwrap().as_deref(),
            Some("通过Fenlune打开")
        );
        assert_eq!(
            user.read(&format!(r"{verb}\command"), "").unwrap().as_ref(),
            Some(&command)
        );
        assert_eq!(
            user.read(&format!(r"{APP}\SupportedTypes"), ext)
                .unwrap()
                .as_deref(),
            Some("")
        );
        assert_eq!(
            user.read(&format!(r"{CAPS}\FileAssociations"), ext)
                .unwrap()
                .as_deref(),
            Some(ID)
        );
        assert_eq!(
            user.read(&format!(r"Software\Classes\{ext}\OpenWithProgids"), ID)
                .unwrap()
                .as_deref(),
            Some("")
        );
        assert_eq!(
            user.read(&choice(ext), "ProgId").unwrap().as_deref(),
            Some("Another.Editor")
        );
        assert_eq!(
            user.read(&format!(r"Software\Classes\{ext}"), "")
                .unwrap()
                .as_deref(),
            Some("System.Editor")
        );
    }
    assert!(
        user.read(&format!(r"{APP}\SupportedTypes"), ".txt")
            .unwrap()
            .is_none()
    );
    assert!(
        user.read(r"Software\Classes\*\shell\Fenlune.Open", "")
            .unwrap()
            .is_none()
    );
    remove(user, &app);
    for ext in extensions {
        assert!(
            user.read(
                &format!(
                    r"Software\Classes\SystemFileAssociations\{ext}\shell\Fenlune.Open\command"
                ),
                ""
            )
            .unwrap()
            .is_none()
        );
        assert!(
            user.read(&format!(r"Software\Classes\{ext}\OpenWithProgids"), ID)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            user.read(&choice(ext), "ProgId").unwrap().as_deref(),
            Some("Another.Editor")
        );
    }
    assert_eq!(candidate.inspect(user).unwrap(), Status::Registered);
    assert_eq!(app.inspect(user).unwrap(), Status::Available);
}

#[test]
fn legacy_display_names_migrate_and_roll_back_without_replacing_an_unrelated_handler() {
    let root = tempdir().unwrap();
    let hive = Hive::new(&root.path().join("private.dat"));
    let user = Registry(hive.0);
    let app = Association::installed(EXE.into());
    let class = format!(r"Software\Classes\{ID}");
    let legacy = "Fenlune 安装版";
    let mut old = Changes::new(user);
    old.put(Entry::new(&class, "FenluneExecutable", EXE))
        .unwrap();
    old.put(Entry::new(
        &format!(r"{class}\Application"),
        "ApplicationName",
        legacy,
    ))
    .unwrap();
    old.put(Entry::new(CAPS, "ApplicationName", legacy))
        .unwrap();
    old.put(Entry::new(REGISTERED, legacy, CAPS)).unwrap();
    old.commit();
    assert_eq!(app.inspect(user).unwrap(), Status::Incomplete);
    {
        let mut rollback = Changes::new(user);
        app.add(user, &mut rollback).unwrap();
        assert_eq!(app.inspect(user).unwrap(), Status::Registered);
        assert!(user.read(REGISTERED, legacy).unwrap().is_none());
    }
    assert_eq!(
        user.read(CAPS, "ApplicationName").unwrap().as_deref(),
        Some(legacy)
    );
    assert_eq!(
        user.read(REGISTERED, legacy).unwrap().as_deref(),
        Some(CAPS)
    );
    assert!(user.read(APP, "FriendlyAppName").unwrap().is_none());
    add(user, &app);
    let key = format!(r"{APP}\shell\open\command");
    let mut external = Changes::new(user);
    external.put(Entry::new(&key, "", "Other")).unwrap();
    external.commit();
    assert!(app.add(user, &mut Changes::new(user)).is_err());
    remove(user, &app);
    assert_eq!(user.read(&key, "").unwrap().as_deref(), Some("Other"));
    assert!(user.read(REGISTERED, legacy).unwrap().is_none());
}

#[test]
fn default_check_compares_the_running_executable_including_its_directory() {
    let current = Path::new(EXE);
    for (handler, expected) in [
        (r"\\?\d:\写作 软件\Fenlune\fenlune.EXE", true),
        (r"D:\另一位置\Fenlune.exe", false),
        (r"D:\写作 软件\Fenlune\Other.exe", false),
        (r"D:\写作 软件\Fenlune\Fenlune.exe.bak", false),
    ] {
        assert_eq!(
            Association::matches_handler(current, Path::new(handler)).unwrap(),
            expected
        );
    }
}
