use std::path::Path;

#[cfg(windows)]
pub mod integration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edition {
    #[default]
    Portable,
    Installed,
}

pub fn local_path(path: &Path) -> bool {
    path.is_absolute()
        && !(cfg!(windows)
            && matches!(
                path.as_os_str().as_encoded_bytes().first(),
                Some(b'\\' | b'/')
            ))
}
