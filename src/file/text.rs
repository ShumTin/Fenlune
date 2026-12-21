use std::ops::{Deref, DerefMut};
use std::sync::Arc;

// 正文和磁盘快照一致时共享同一份 UTF-8 数据。编辑时才分离，快照始终保留原文。
#[derive(Clone, Debug, Default)]
pub(crate) struct Text(Arc<String>);

impl Text {
    pub fn into_string(self) -> String {
        Arc::unwrap_or_clone(self.0)
    }
}

impl From<String> for Text {
    fn from(value: String) -> Self {
        Self(Arc::new(value))
    }
}

impl From<&str> for Text {
    fn from(value: &str) -> Self {
        value.to_owned().into()
    }
}

impl Deref for Text {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl DerefMut for Text {
    fn deref_mut(&mut self) -> &mut String {
        Arc::make_mut(&mut self.0)
    }
}

impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        self
    }
}

impl<T: AsRef<str> + ?Sized> PartialEq<T> for Text {
    fn eq(&self, other: &T) -> bool {
        self.as_str() == other.as_ref()
    }
}
