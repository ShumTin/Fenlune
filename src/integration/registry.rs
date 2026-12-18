use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_SZ, RegCloseKey,
    RegDeleteKeyValueW, RegDeleteKeyW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegSetKeyValueW,
};

#[derive(Clone, Copy)]
pub(super) struct Registry(pub(super) HKEY);

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub key: String,
    pub name: String,
    pub value: String,
}

impl Entry {
    pub fn new(key: &str, name: &str, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            value: value.into(),
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn check(status: u32) -> io::Result<()> {
    match status {
        ERROR_SUCCESS => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

impl Registry {
    pub fn current() -> Self {
        Self(HKEY_CURRENT_USER)
    }

    pub fn read(self, key: &str, name: &str) -> io::Result<Option<String>> {
        // 只读普通字符串，绝不展开注册表里的环境变量或解析命令行。
        let mut buffer = vec![0u16; 32_768];
        let mut bytes = size_of_val(buffer.as_slice()) as u32;
        let result = unsafe {
            RegGetValueW(
                self.0,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                RRF_RT_REG_SZ | RRF_NOEXPAND,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if matches!(result, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            return Ok(None);
        }
        check(result)?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "注册表记录格式无效。");
        let raw = &buffer[..bytes as usize / 2];
        let text = raw.strip_suffix(&[0]).ok_or_else(invalid)?;
        if !bytes.is_multiple_of(2) || text.contains(&0) {
            return Err(invalid());
        }
        Ok(Some(String::from_utf16(text).map_err(|_| invalid())?))
    }

    fn write(self, key: &str, name: &str, value: &str) -> io::Result<()> {
        let data = wide(value);
        if data.len() > 32_768 || value.contains('\0') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "无法登记此路径。",
            ));
        }
        check(unsafe {
            RegSetKeyValueW(
                self.0,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                size_of_val(data.as_slice()) as u32,
            )
        })
    }

    fn remove(self, key: &str, name: &str) -> io::Result<()> {
        check(unsafe { RegDeleteKeyValueW(self.0, wide(key).as_ptr(), wide(name).as_ptr()) })
    }

    // 仅清理已无内容的专属键，保留其他程序或用户添加的值和子键。
    pub fn prune(self, key: &str) {
        let path = wide(key);
        let mut handle = null_mut();
        let mut children = 0;
        let mut values = 0;
        unsafe {
            if RegOpenKeyExW(self.0, path.as_ptr(), 0, KEY_READ, &mut handle) != ERROR_SUCCESS {
                return;
            }
            let result = RegQueryInfoKeyW(
                handle,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut children,
                null_mut(),
                null_mut(),
                &mut values,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            RegCloseKey(handle);
            if result == ERROR_SUCCESS && children == 0 && values == 0 {
                RegDeleteKeyW(self.0, path.as_ptr());
            }
        }
    }
}

struct Saved {
    entry: Entry,
    previous: Option<String>,
    written: Option<String>,
}

// 每次改动前保存旧值。批量登记失败时只回滚仍与本次写入一致的值。
pub(super) struct Changes {
    user: Registry,
    undo: Vec<Saved>,
}

impl Changes {
    pub fn new(user: Registry) -> Self {
        Self {
            user,
            undo: Vec::new(),
        }
    }

    pub fn put(&mut self, entry: Entry) -> io::Result<()> {
        let previous = self.user.read(&entry.key, &entry.name)?;
        if previous.as_ref() == Some(&entry.value) {
            return Ok(());
        }
        self.user.write(&entry.key, &entry.name, &entry.value)?;
        self.undo.push(Saved {
            written: Some(entry.value.clone()),
            previous,
            entry,
        });
        Ok(())
    }

    pub fn remove_matching(&mut self, entry: Entry) -> io::Result<()> {
        let previous = self.user.read(&entry.key, &entry.name)?;
        if previous.as_ref() == Some(&entry.value) {
            self.user.remove(&entry.key, &entry.name)?;
            self.undo.push(Saved {
                entry,
                previous,
                written: None,
            });
        }
        Ok(())
    }

    pub fn commit(mut self) {
        self.undo.clear();
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        for saved in self.undo.iter().rev() {
            let Entry { key, name, .. } = &saved.entry;
            if self
                .user
                .read(key, name)
                .is_ok_and(|now| now == saved.written)
            {
                if let Some(before) = &saved.previous {
                    let _ = self.user.write(key, name, before);
                } else {
                    let _ = self.user.remove(key, name);
                }
            }
        }
    }
}
