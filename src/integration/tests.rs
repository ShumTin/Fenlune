use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use tempfile::tempdir;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, KEY_ALL_ACCESS, REG_EXPAND_SZ, REG_PROCESS_APPKEY, REG_SZ, RegCloseKey, RegLoadAppKeyW,
    RegSetKeyValueW,
};
use windows_sys::core::w;

use crate::Edition;

use super::registry::{Changes, Entry};
use super::{Association, Registry, Status, read_record};

mod markdown;

// 只在测试进程的私有配置单元里写入样本，不改动当前用户的注册表。
pub(super) struct Hive(pub(super) HKEY);

impl Hive {
    pub(super) fn new(path: &Path) -> Self {
        let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut key = null_mut();
        let status = unsafe {
            RegLoadAppKeyW(
                path.as_ptr(),
                &mut key,
                KEY_ALL_ACCESS,
                REG_PROCESS_APPKEY,
                0,
            )
        };
        assert_eq!(status, ERROR_SUCCESS);
        Self(key)
    }

    fn write(&self, kind: u32, text: &str) {
        let value: Vec<_> = text.encode_utf16().chain([0]).collect();
        let status = unsafe {
            RegSetKeyValueW(
                self.0,
                w!("Software\\Fenlune\\Install"),
                w!("Executable"),
                kind,
                value.as_ptr().cast(),
                size_of_val(value.as_slice()) as u32,
            )
        };
        assert_eq!(status, ERROR_SUCCESS);
    }
}

impl Drop for Hive {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

#[test]
fn reads_only_an_unambiguous_string_from_the_installers_private_record() {
    let temp = tempdir().unwrap();
    let user = Hive::new(&temp.path().join("记录.dat"));
    assert!(read_record(&Registry(user.0)).unwrap().is_none());
    let exe = r"D:\写作 目录🌙\Fenlune.exe";
    user.write(REG_SZ, exe);
    assert_eq!(
        read_record(&Registry(user.0)).unwrap(),
        Some(PathBuf::from(exe))
    );
    user.write(REG_SZ, "");
    assert!(read_record(&Registry(user.0)).is_err());
    user.write(REG_SZ, &format!("{exe}\0另一个路径"));
    assert!(read_record(&Registry(user.0)).is_err());
    user.write(REG_EXPAND_SZ, r"%TEMP%\fenlune.exe");
    assert!(read_record(&Registry(user.0)).is_err());
}

fn add(user: Registry, app: &Association) {
    let mut changes = Changes::new(user);
    app.add(user, &mut changes).unwrap();
    changes.commit();
}

fn remove(user: Registry, app: &Association) {
    let mut changes = Changes::new(user);
    assert!(app.remove(user, &mut changes).unwrap());
    changes.commit();
    app.prune(user);
}

fn portable(exe: &str) -> Association {
    Association {
        edition: Edition::Portable,
        exe: exe.into(),
    }
}

#[test]
fn shell_candidates_are_separate_preserve_the_default_and_follow_explicit_moves() {
    let dir = tempdir().unwrap();
    let hive = Hive::new(&dir.path().join("user.dat"));
    let user = Registry(hive.0);
    let selected = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.md\UserChoice";
    let extension = r"Software\Classes\.md";
    let open_with = format!(r"{extension}\OpenWithProgids");
    let mut original = Changes::new(user);
    original
        .put(Entry::new(selected, "ProgId", "Editor.Other"))
        .unwrap();
    original
        .put(Entry::new(extension, "", "Editor.Other"))
        .unwrap();
    original
        .put(Entry::new(&open_with, "Editor.Other", ""))
        .unwrap();
    original.commit();
    let a = Association::installed(r"D:\软件 🌙\Fenlune\fenlune.exe".into());
    let b = portable(r"E:\便携,文件\写作.exe");
    assert_eq!(b.inspect(user).unwrap(), Status::Available);
    add(user, &a);
    assert_eq!(b.inspect(user).unwrap(), Status::Available);
    add(user, &b);
    for (app, name) in [(&a, "Installed"), (&b, "Portable")] {
        let id = format!("Fenlune.Markdown.{name}");
        let class = format!(r"Software\Classes\{id}");
        let command = user
            .read(&format!(r"{class}\shell\open\command"), "")
            .unwrap()
            .unwrap();
        assert_eq!(command, format!(r#""{}" "%1""#, app.exe.display()));
        let icon = user
            .read(&format!(r"{class}\DefaultIcon"), "")
            .unwrap()
            .unwrap();
        assert_eq!(icon, format!(r#""{}",-2"#, app.exe.display()));
        assert_eq!(user.read(&open_with, &id).unwrap().as_deref(), Some(""));
        let capabilities = user
            .read(r"Software\RegisteredApplications", app.edition.label())
            .unwrap()
            .unwrap();
        assert_eq!(
            user.read(&format!(r"{capabilities}\FileAssociations"), ".md")
                .unwrap(),
            Some(id)
        );
        assert_eq!(app.inspect(user).unwrap(), Status::Registered);
        assert!(!app.edition.defaults_uri().contains(' '));
    }
    let moved = portable(r"D:\换个位置\便携版.exe");
    assert_eq!(moved.inspect(user).unwrap(), Status::Other(b.exe.clone()));
    assert_eq!(b.inspect(user).unwrap(), Status::Registered);
    add(user, &moved);
    assert!(!b.remove(user, &mut Changes::new(user)).unwrap());
    remove(user, &a);
    assert_eq!(a.inspect(user).unwrap(), Status::Available);
    assert_eq!(moved.inspect(user).unwrap(), Status::Registered);
    remove(user, &moved);
    assert_eq!(moved.inspect(user).unwrap(), Status::Available);
    assert_eq!(
        user.read(extension, "").unwrap().as_deref(),
        Some("Editor.Other")
    );
    assert_eq!(
        user.read(selected, "ProgId").unwrap().as_deref(),
        Some("Editor.Other")
    );
    assert_eq!(
        user.read(&open_with, "Editor.Other").unwrap().as_deref(),
        Some("")
    );
}

#[test]
fn a_conflicting_handler_is_never_overwritten_or_removed() {
    let dir = tempdir().unwrap();
    let hive = Hive::new(&dir.path().join("user.dat"));
    let user = Registry(hive.0);
    let app = portable(r"C:\Fenlune\程序.exe");
    add(user, &app);
    let key = r"Software\Classes\Fenlune.Markdown.Portable\shell\open\command";
    let mut edit = Changes::new(user);
    edit.put(Entry::new(key, "", "Other")).unwrap();
    edit.commit();
    assert!(app.inspect(user).is_err());
    assert!(app.add(user, &mut Changes::new(user)).is_err());
    remove(user, &app);
    assert_eq!(user.read(key, "").unwrap().as_deref(), Some("Other"));
}

#[test]
fn partial_registration_rolls_back_and_respects_later_edits() {
    let dir = tempdir().unwrap();
    let hive = Hive::new(&dir.path().join("user.dat"));
    let user = Registry(hive.0);
    let app = portable(r"C:\Fenlune\便携.exe");
    add(user, &app);
    let moved = portable(r"D:\重命名.exe");
    let mut changes = Changes::new(user);
    moved.add(user, &mut changes).unwrap();
    assert_eq!(moved.inspect(user).unwrap(), Status::Registered);
    assert!(
        changes
            .put(Entry::new("invalid", "", "bad\0value"))
            .is_err()
    );
    drop(changes);
    assert_eq!(app.inspect(user).unwrap(), Status::Registered);
    let mut first = Changes::new(user);
    first.put(Entry::new("other", "handler", "first")).unwrap();
    let mut another = Changes::new(user);
    another
        .put(Entry::new("other", "handler", "later"))
        .unwrap();
    another.commit();
    drop(first);
    assert_eq!(
        user.read("other", "handler").unwrap().as_deref(),
        Some("later")
    );
}
