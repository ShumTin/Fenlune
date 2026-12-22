use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::Edition;
use crate::integration::Status;
use crate::integration::crypto::digest;
use crate::integration::tests::Hive;

use super::{
    APP, Association, Changes, Entry, INSTALL, Locations, Markdown, REMOVER, UNINSTALL, read_record,
};

const DOCUMENTS: [&str; 2] = ["LICENSE", "NOTICE"];

fn paths(root: &Path) -> Locations {
    let layout = Locations {
        folder: root.join("自选 路径 🌙").join("Fenlune"),
        programs: root.join("开始菜单"),
        desktop: root.join("桌面"),
    };
    fs::create_dir(&layout.programs).unwrap();
    fs::create_dir(&layout.desktop).unwrap();
    layout
}

fn media(root: &Path, version: &str) -> PathBuf {
    let package = root.join(version);
    fs::create_dir(&package).unwrap();
    for name in [APP, REMOVER, "start.lnk"].into_iter().chain(DOCUMENTS) {
        fs::write(package.join(name), format!("{name}/{version}")).unwrap();
    }
    package
}

fn assert_documents(folder: &Path, package: &Path) {
    for name in DOCUMENTS {
        assert_eq!(
            fs::read(folder.join(name)).unwrap(),
            fs::read(package.join(name)).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn upgrade_and_removal_preserve_notes_custom_files_and_the_other_edition() {
    let hive = Hive::new();
    let user = hive.user;
    let locations = paths(hive.path());
    let first = media(hive.path(), "old");
    let second = media(hive.path(), "new");
    fs::write(first.join("desktop.lnk"), b"desktop").unwrap();
    let portable = Association {
        edition: Edition::Portable,
        exe: hive.path().join("独立便携.exe"),
    };
    let mut changes = Changes::new(user);
    portable.add(user, &mut changes).unwrap();
    changes.commit();

    let app = locations.folder.join(APP);
    let uninstaller = locations.folder.join(REMOVER);
    let installed = Association::installed(app.clone());
    locations
        .deploy(user, &first, Markdown::Register, "old")
        .unwrap();
    assert_eq!(read_record(&user).unwrap(), Some(app.clone()));
    assert_eq!(installed.inspect(user).unwrap(), Status::Registered);
    assert_eq!(portable.inspect(user).unwrap(), Status::Registered);
    assert_eq!(
        user.read(UNINSTALL, "UninstallString").unwrap().unwrap(),
        format!("\"{}\"", uninstaller.display())
    );
    assert_eq!(
        user.read(UNINSTALL, "DisplayVersion").unwrap().as_deref(),
        Some("old")
    );
    let start = locations.programs.join("Fenlune.lnk");
    let desktop = locations.desktop.join("Fenlune.lnk");
    assert_eq!(fs::read(&desktop).unwrap(), b"desktop");
    assert_documents(&locations.folder, &first);
    assert!(!locations.folder.join("使用说明.md").exists());
    assert!(!locations.folder.join("markdown-doc.ico").exists());
    assert!(user.read(INSTALL, "GuideHash").unwrap().is_none());
    let notes = [
        "data/settings.json",
        "data/trash-index.json",
        "data/recovery/saved.draft",
        "data/trash/旧文.md",
        "文稿.md",
        "使用说明.md",
        "assets/图.png",
    ];
    for note in notes {
        let path = locations.folder.join(note);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, note.as_bytes()).unwrap();
    }
    locations
        .deploy(user, &second, Markdown::Register, "new")
        .unwrap();
    assert!(!desktop.exists());
    assert_eq!(fs::read(&app).unwrap(), b"Fenlune.exe/new");
    assert_eq!(fs::read(&start).unwrap(), b"start.lnk/new");
    assert_documents(&locations.folder, &second);
    assert_eq!(
        user.read(UNINSTALL, "DisplayVersion").unwrap().as_deref(),
        Some("new")
    );
    assert_eq!(installed.inspect(user).unwrap(), Status::Registered);
    fs::write(&start, "用户创建的快捷方式").unwrap();
    let mut extra = Changes::new(user);
    extra
        .put(Entry::new(UNINSTALL, "Unrelated", "keep"))
        .unwrap();
    extra.commit();
    locations.remove(user).unwrap();
    assert!(!app.exists() && !uninstaller.exists());
    for name in DOCUMENTS {
        assert!(!locations.folder.join(name).exists());
    }
    for key in ["GuideHash", "LicenseHash", "NoticeHash"] {
        assert!(user.read(INSTALL, key).unwrap().is_none());
    }
    assert_eq!(fs::read_to_string(start).unwrap(), "用户创建的快捷方式");
    assert_eq!(
        user.read(UNINSTALL, "Unrelated").unwrap().as_deref(),
        Some("keep")
    );
    assert!(user.read(UNINSTALL, "UninstallString").unwrap().is_none());
    assert!(read_record(&user).unwrap().is_none());
    assert_eq!(installed.inspect(user).unwrap(), Status::Available);
    assert_eq!(portable.inspect(user).unwrap(), Status::Registered);
    for note in notes {
        assert_eq!(
            fs::read(locations.folder.join(note)).unwrap(),
            note.as_bytes()
        );
    }
}

#[test]
fn upgrade_retires_only_an_unmodified_guide_and_rolls_back_its_receipt_on_failure() {
    for contents in ["旧版说明", "自己修改的说明"] {
        let hive = Hive::new();
        let user = hive.user;
        let locations = paths(hive.path());
        let old = media(hive.path(), "old");
        let new = media(hive.path(), "new");
        locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
        let guide = locations.folder.join("使用说明.md");
        fs::write(&guide, contents).unwrap();
        let hash = digest("旧版说明".as_bytes()).unwrap();
        let mut previous = Changes::new(user);
        previous
            .put(Entry::new(INSTALL, "GuideHash", &hash))
            .unwrap();
        previous.commit();

        let notice = locations.folder.join("NOTICE");
        fs::write(&notice, "用户修改过的声明").unwrap();
        assert!(locations.deploy(user, &new, Markdown::Omit, "new").is_err());
        assert_eq!(fs::read_to_string(&guide).unwrap(), contents);
        assert_eq!(user.read(INSTALL, "GuideHash").unwrap(), Some(hash));

        fs::copy(old.join("NOTICE"), &notice).unwrap();
        locations.deploy(user, &new, Markdown::Omit, "new").unwrap();
        assert!(user.read(INSTALL, "GuideHash").unwrap().is_none());
        if contents == "旧版说明" {
            assert!(!guide.exists());
        } else {
            assert_eq!(fs::read_to_string(&guide).unwrap(), contents);
            locations.remove(user).unwrap();
            assert_eq!(fs::read_to_string(&guide).unwrap(), contents);
        }
    }
}

#[test]
fn upgrade_adds_missing_documents_and_start_menu_entry_without_enabling_desktop() {
    let hive = Hive::new();
    let user = hive.user;
    let mut locations = paths(hive.path());
    locations.programs.push("Programs");
    let new = media(hive.path(), "new");
    fs::create_dir_all(locations.folder.join("data")).unwrap();
    let mut previous = Changes::new(user);
    for entry in locations.records("old", &locations.folder.join(APP)) {
        previous.put(entry).unwrap();
    }
    for (name, key) in [(APP, "ProgramHash"), (REMOVER, "UninstallerHash")] {
        let bytes = format!("{name}/old");
        fs::write(locations.folder.join(name), &bytes).unwrap();
        previous
            .put(Entry::new(INSTALL, key, digest(bytes.as_bytes()).unwrap()))
            .unwrap();
    }
    previous.commit();
    locations.deploy(user, &new, Markdown::Omit, "new").unwrap();
    assert_documents(&locations.folder, &new);
    let start = locations.programs.join("Fenlune.lnk");
    let shortcut = fs::read(&start).unwrap();
    assert_eq!(shortcut, fs::read(new.join("start.lnk")).unwrap());
    assert_eq!(
        user.read(INSTALL, "StartHash").unwrap(),
        Some(digest(&shortcut).unwrap())
    );
    assert!(!locations.desktop.join("Fenlune.lnk").exists());
    locations.remove(user).unwrap();
    assert!(!start.exists());
    assert!(locations.folder.join("data").is_dir());
    assert_eq!(locations.folder.read_dir().unwrap().count(), 1);
}

#[test]
fn missing_start_menu_shortcut_aborts_install_and_preserves_previous_version() {
    let hive = Hive::new();
    let user = hive.user;
    let locations = paths(hive.path());
    let incomplete = media(hive.path(), "incomplete");
    fs::rename(incomplete.join("start.lnk"), incomplete.join("desktop.lnk")).unwrap();
    let install = || locations.deploy(user, &incomplete, Markdown::Omit, "incomplete");
    assert!(install().is_err());
    assert!(read_record(&user).unwrap().is_none());
    assert!(!locations.folder.join(APP).exists());
    let old = media(hive.path(), "old");
    locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
    let hash = user.read(INSTALL, "StartHash").unwrap();
    assert!(install().is_err());
    assert_eq!(user.read(INSTALL, "StartHash").unwrap(), hash);
    assert_eq!(
        fs::read(locations.programs.join("Fenlune.lnk")).unwrap(),
        b"start.lnk/old"
    );
    assert_eq!(
        fs::read(locations.folder.join(APP)).unwrap(),
        b"Fenlune.exe/old"
    );
    assert!(!locations.desktop.join("Fenlune.lnk").exists());
}

#[test]
fn foreign_and_edited_documents_are_preserved_and_failed_deployments_roll_back() {
    let hive = Hive::new();
    let user = hive.user;
    let mut locations = paths(hive.path());
    let old = media(hive.path(), "old");
    let new = media(hive.path(), "new");
    fs::create_dir_all(&locations.folder).unwrap();
    let existing = locations.folder.join("LICENSE");
    fs::write(&existing, "已有项目的许可").unwrap();
    assert!(locations.deploy(user, &new, Markdown::Omit, "new").is_err());
    assert_eq!(fs::read_to_string(existing).unwrap(), "已有项目的许可");
    assert!(!locations.folder.join(APP).exists());
    assert!(!locations.folder.join("使用说明.md").exists());
    assert!(read_record(&user).unwrap().is_none());
    assert!(user.read(INSTALL, "GuideHash").unwrap().is_none());

    locations.folder = hive.path().join("新目录");
    locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
    let edited = locations.folder.join("NOTICE");
    fs::write(&edited, "用户修改过的声明").unwrap();
    assert!(locations.deploy(user, &new, Markdown::Omit, "new").is_err());
    for name in [APP, REMOVER, "LICENSE"] {
        assert_eq!(
            fs::read(locations.folder.join(name)).unwrap(),
            fs::read(old.join(name)).unwrap()
        );
    }
    assert_eq!(
        user.read(INSTALL, "Version").unwrap().as_deref(),
        Some("old")
    );
    locations.remove(user).unwrap();
    assert_eq!(fs::read_to_string(edited).unwrap(), "用户修改过的声明");
    assert!(!locations.folder.join("LICENSE").exists());
    assert!(!locations.folder.join("使用说明.md").exists());
    assert!(user.read(INSTALL, "NoticeHash").unwrap().is_none());
}

#[test]
fn upgrading_lowercase_executable_keeps_the_same_installation() {
    let hive = Hive::new();
    let user = hive.user;
    let locations = paths(hive.path());
    let old = media(hive.path(), "old");
    let new = media(hive.path(), "new");
    locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
    let app = locations.folder.join("Fenlune.exe");
    let legacy = locations.folder.join("fenlune.exe");
    fs::rename(&app, &legacy).unwrap();
    let mut changed = Changes::new(user);
    for record in locations.records("old", &legacy) {
        changed.put(record).unwrap();
    }
    Association::installed(legacy.clone())
        .add(user, &mut changed)
        .unwrap();
    changed.commit();
    assert_eq!(read_record(&user).unwrap(), Some(legacy));
    locations
        .deploy(user, &new, Markdown::Register, "new")
        .unwrap();
    assert_eq!(read_record(&user).unwrap(), Some(app.clone()));
    assert_eq!(fs::read(&app).unwrap(), b"Fenlune.exe/new");
    assert!(
        locations
            .folder
            .read_dir()
            .unwrap()
            .any(|item| item.unwrap().file_name() == "Fenlune.exe")
    );
    assert_eq!(
        Association::installed(app).inspect(user).unwrap(),
        Status::Registered
    );
}

#[test]
fn failed_install_and_upgrade_restore_program_shortcuts_and_registry() {
    let hive = Hive::new();
    let user = hive.user;
    let locations = paths(hive.path());
    let old = media(hive.path(), "old");
    let new = media(hive.path(), "new");
    let app = locations.folder.join(APP);
    let start = locations.programs.join("Fenlune.lnk");
    let desktop = locations.desktop.join("Fenlune.lnk");
    fs::write(new.join("desktop.lnk"), b"link").unwrap();
    fs::write(&desktop, b"foreign").unwrap();
    assert!(
        locations
            .deploy(user, &new, Markdown::Register, "new")
            .is_err()
    );
    assert_eq!(fs::read(&desktop).unwrap(), b"foreign");
    assert!(!app.exists() && !start.exists());
    assert!(read_record(&user).unwrap().is_none());
    assert!(user.read(INSTALL, "ProgramHash").unwrap().is_none());
    locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
    let hash = user.read(INSTALL, "ProgramHash").unwrap();
    assert!(
        locations
            .deploy(user, &new, Markdown::Register, "new")
            .is_err()
    );
    assert_eq!(fs::read(&app).unwrap(), b"Fenlune.exe/old");
    assert_eq!(fs::read(&start).unwrap(), b"start.lnk/old");
    assert_eq!(user.read(INSTALL, "ProgramHash").unwrap(), hash);
    assert_eq!(
        user.read(UNINSTALL, "DisplayVersion").unwrap().as_deref(),
        Some("old")
    );
    assert_eq!(
        Association::installed(app.clone()).inspect(user).unwrap(),
        Status::Available
    );
    let locked = fs::File::options()
        .read(true)
        .share_mode(0)
        .open(&app)
        .unwrap();
    assert!(locations.remove(user).is_err());
    assert_eq!(read_record(&user).unwrap().as_ref(), Some(&app));
    drop(locked);
    assert_eq!(fs::read(&app).unwrap(), b"Fenlune.exe/old");
}

#[test]
fn blocked_data_or_a_different_installation_stops_before_any_replacement() {
    let hive = Hive::new();
    let user = hive.user;
    let mut locations = paths(hive.path());
    let old = media(hive.path(), "old");
    let data = locations.folder.join("data");
    fs::create_dir_all(&locations.folder).unwrap();
    fs::write(&data, b"occupied").unwrap();
    assert!(
        locations
            .deploy(user, &old, Markdown::Register, "old")
            .is_err()
    );
    assert_eq!(fs::read(data).unwrap(), b"occupied");
    assert!(!locations.folder.join(APP).exists());
    assert!(read_record(&user).unwrap().is_none());
    locations.folder = hive.path().join("合法位置");
    locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
    let app = locations.folder.join(APP);
    locations.folder = hive.path().join("其他位置");
    assert!(
        locations
            .deploy(user, &old, Markdown::Register, "new")
            .is_err()
    );
    assert!(locations.remove(user).is_err());
    assert!(!locations.folder.exists());
    assert_eq!(read_record(&user).unwrap().as_ref(), Some(&app));
    assert_eq!(fs::read(app).unwrap(), b"Fenlune.exe/old");
}

#[test]
fn uninstall_keeps_registration_that_was_reassigned_to_a_different_program() {
    let hive = Hive::new();
    let user = hive.user;
    let locations = paths(hive.path());
    let old = media(hive.path(), "old");
    locations.deploy(user, &old, Markdown::Omit, "old").unwrap();
    let other = Association::installed(hive.path().join("另一安装位置").join(APP));
    let mut changes = Changes::new(user);
    other.add(user, &mut changes).unwrap();
    changes.commit();
    locations.remove(user).unwrap();
    assert_eq!(other.inspect(user).unwrap(), Status::Registered);
    assert!(!locations.folder.join(APP).exists());
    assert!(user.read(UNINSTALL, "DisplayName").unwrap().is_none());
}
