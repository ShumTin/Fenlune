use std::fs;
use std::io;
use std::path::Path;

use cpui::Appearance;

use crate::document::images::{Location, Reference, Settings};
use crate::file::{self, FileError, Snapshot};

pub(super) const MIN_FONT: i32 = 12;
pub(super) const MAX_FONT: i32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) struct Look {
    pub theme: Appearance,
    pub font_size: i32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Appearance::System,
            font_size: 16,
        }
    }
}

impl Look {
    pub(super) fn load(root: &Path) -> Self {
        let mut look = Self::default();
        let Ok(text) = fs::read_to_string(root.join("settings.ini")) else {
            return look;
        };
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("theme", "light") => look.theme = Appearance::Light,
                ("theme", "dark") => look.theme = Appearance::Dark,
                ("theme", "system") => look.theme = Appearance::System,
                ("font_size", size) => {
                    if let Ok(size @ MIN_FONT..=MAX_FONT) = size.parse() {
                        look.font_size = size;
                    }
                }
                _ => {}
            }
        }
        look
    }

    pub(super) fn save(self, root: &Path, previous: Self) -> Result<(), FileError> {
        let mut fields = Vec::new();
        if self.theme != previous.theme {
            let theme = match self.theme {
                Appearance::Light => "light",
                Appearance::Dark => "dark",
                Appearance::System => "system",
            };
            fields.push(("theme", Some(theme)));
        }
        let size = self.font_size.to_string();
        if self.font_size != previous.font_size {
            fields.push(("font_size", Some(size.as_str())));
        }
        update(root, "settings.ini", &fields)
    }
}

pub(super) fn save_images(
    root: &Path,
    settings: &Settings,
    previous: &Settings,
) -> Result<(), FileError> {
    let mut fields = Vec::new();
    if settings.location != previous.location {
        let value = match settings.location {
            Location::Shared => "shared",
            Location::Assets => "assets",
        };
        fields.push(("location", Some(value)));
    }
    if settings.reference != previous.reference {
        let value = match settings.reference {
            Reference::Auto => "auto",
            Reference::Relative => "relative",
            Reference::Absolute => "absolute",
        };
        fields.push(("path", Some(value)));
    }
    if settings.shared() != previous.shared() {
        let custom = settings.shared().filter(|dir| *dir != root.join("images"));
        fields.push(("directory", custom.and_then(Path::to_str)));
    }
    update(root, "images.ini", &fields)
}

// 只更新用户刚修改的字段，保留注释、其他配置和原文件的 BOM 与换行格式。
fn update(root: &Path, name: &str, fields: &[(&str, Option<&str>)]) -> Result<(), FileError> {
    fs::create_dir_all(root)?;
    let target = file::resolve(&root.join(name))?;
    let snapshot = match Snapshot::read(&target) {
        Ok(file) => Some(file),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err.into()),
    };
    let (text, format) = snapshot
        .as_ref()
        .map(Snapshot::decode)
        .transpose()?
        .unwrap_or_default();
    let mut result = String::new();
    for line in text.lines() {
        if let Some((key, _)) = line.split_once('=')
            && fields.iter().any(|(field, _)| *field == key.trim())
        {
            continue;
        }
        result.push_str(line);
        result.push('\n');
    }
    for (key, value) in fields {
        if let Some(value) = value {
            result.push_str(key);
            result.push('=');
            result.push_str(value);
            result.push('\n');
        }
    }
    file::write(target, format.encode(&result), snapshot.as_ref())?;
    Ok(())
}
