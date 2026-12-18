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

use super::read_record;

// 只在测试进程的私有配置单元里写入样本，不改动当前用户的注册表。
struct Hive(HKEY);

impl Hive {
    fn new(path: &Path) -> Self {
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
    assert!(read_record(user.0).unwrap().is_none());
    let exe = r"D:\写作 目录🌙\Fenlune.exe";
    user.write(REG_SZ, exe);
    assert_eq!(read_record(user.0).unwrap(), Some(PathBuf::from(exe)));
    user.write(REG_SZ, "");
    assert!(read_record(user.0).is_err());
    user.write(REG_SZ, &format!("{exe}\0另一个路径"));
    assert!(read_record(user.0).is_err());
    user.write(REG_EXPAND_SZ, r"%TEMP%\fenlune.exe");
    assert!(read_record(user.0).is_err());
}
