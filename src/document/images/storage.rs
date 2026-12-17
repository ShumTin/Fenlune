use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cpui::ClipboardImage;
use tempfile::Builder;

use crate::reader::Reader;

use super::{MAX_FILE, file_address, local_path, relative_to, resolve};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Location {
    #[default]
    Shared,
    Assets,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Reference {
    #[default]
    Auto,
    Relative,
    Absolute,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub location: Location,
    pub reference: Reference,
    shared: Option<PathBuf>,
    staging: Option<PathBuf>,
}

impl Settings {
    pub(crate) fn defaults(root: &Path) -> Self {
        Self {
            shared: Some(root.join("images")),
            staging: Some(root.join("draft-images")),
            ..Self::default()
        }
    }

    pub(crate) fn load(root: &Path) -> Self {
        let mut settings = Self::defaults(root);
        if let Ok(text) = fs::read_to_string(root.join("images.ini")) {
            for line in text.trim_start_matches('\u{feff}').lines() {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                match (key.trim(), value.trim()) {
                    ("location", "assets") => settings.location = Location::Assets,
                    ("location", "shared") => settings.location = Location::Shared,
                    ("path", "relative") => settings.reference = Reference::Relative,
                    ("path", "absolute") => settings.reference = Reference::Absolute,
                    ("path", "auto") => settings.reference = Reference::Auto,
                    ("directory", dir) if !dir.is_empty() => {
                        settings.shared = local_path(Path::new(dir)).then(|| dir.into());
                    }
                    _ => {}
                }
            }
        }
        settings
    }

    pub(crate) fn shared(&self) -> Option<&Path> {
        self.shared.as_deref()
    }

    pub(crate) fn choose_directory(&mut self, dir: PathBuf) -> Result<(), &'static str> {
        if !local_path(&dir) || !dir.is_dir() {
            return Err("请选择本机上可用的文件夹。");
        }
        let Some(text) = dir.to_str() else {
            return Err("文件夹名称无法写入 UTF-8 配置。");
        };
        if text.trim() != text || text.contains(['\r', '\n']) {
            return Err("文件夹路径不能以空白结尾或包含换行符。");
        }
        self.shared = Some(dir);
        Ok(())
    }

    pub(crate) fn reset_directory(&mut self, root: &Path) {
        self.shared = Some(root.join("images"));
    }

    pub(crate) fn example(&self, note: &Path) -> io::Result<String> {
        let file = self.directory(Some(note))?.join("shot-示例.png");
        Ok(self.screenshot_address(Some(note), &file))
    }

    fn directory(&self, document: Option<&Path>) -> io::Result<PathBuf> {
        match (self.location, document) {
            (Location::Shared, _) => local_directory(self.shared.clone()),
            (Location::Assets, Some(note)) => assets_directory(note),
            (Location::Assets, None) => local_directory(self.staging.clone()),
        }
    }

    // 已有文件只建立引用。未指定引用方式时，保留同盘优先使用相对路径的行为。
    pub(crate) fn existing(&self, note: Option<&Path>, file: &Path) -> String {
        if self.reference != Reference::Absolute
            && let Some(relative) = note.and_then(|path| relative_to(path, file))
        {
            return file_address(&relative);
        }
        file_address(file)
    }

    fn screenshot_address(&self, note: Option<&Path>, file: &Path) -> String {
        if self.reference == Reference::Auto && self.location == Location::Shared {
            file_address(file)
        } else {
            self.existing(note, file)
        }
    }

    pub(crate) fn paste(&self, note: Option<&Path>, image: ClipboardImage) -> io::Result<String> {
        if image.png().len() as u64 > MAX_FILE {
            return Err(io::Error::other("截图超过 48 MiB，无法插入。"));
        }
        let dir = self.directory(note)?;
        fs::create_dir_all(&dir)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let path = write_unique(&dir, &format!("shot-{stamp}-"), image.png())?;
        Ok(self.screenshot_address(note, &path))
    }

    // 首次保存和跨目录另存只处理真实的图片节点，普通链接和代码中的示例保持原样。
    pub(crate) fn for_new_path(
        &self,
        source: &str,
        origin: Option<&Path>,
        note: &Path,
    ) -> io::Result<Option<String>> {
        let moved = origin.filter(|file| file.parent() != note.parent());
        if !source.contains("![") || !source.contains("shot-") && moved.is_none() {
            return Ok(None);
        }
        let mut result = None;
        let mut staged = HashMap::new();
        let reader = Reader::parse(source);
        for picture in reader.blocks.iter().flat_map(|b| &b.pictures).rev() {
            let Some(range) = picture.destination(source) else {
                continue;
            };
            let Some(file) = resolve(None, &picture.target) else {
                // 另存到其他目录时让新文稿仍能找到原图，不改动已有图片文件。
                if let Some(original) = moved
                    && let Some(path) = resolve(Some(original), &picture.target)
                    && !picture.target.contains(['?', '#'])
                    && super::is_image(&path)
                {
                    let path = std::path::absolute(path)?;
                    let new = self.existing(Some(note), &path);
                    if source[range.clone()] != new {
                        result
                            .get_or_insert_with(|| source.to_owned())
                            .replace_range(range, &new);
                    }
                }
                continue;
            };
            if !is_shot(&file) {
                continue;
            }
            let replacement = if self.staging.is_some() && file.parent() == self.staging.as_deref()
            {
                // 暂存截图已选择随文稿存放，首次保存前更换全局目录不应改变它的去向。
                if !staged.contains_key(&file) {
                    let dir = assets_directory(note)?;
                    staged.insert(file.clone(), transfer(&file, &dir)?);
                }
                self.existing(Some(note), &staged[&file])
            } else if self.reference == Reference::Relative
                && self.shared.is_some()
                && file.parent() == self.shared.as_deref()
            {
                self.existing(Some(note), &file)
            } else {
                continue;
            };
            if source[range.clone()] != replacement {
                result
                    .get_or_insert_with(|| source.to_owned())
                    .replace_range(range, &replacement);
            }
        }
        Ok(result)
    }
}

fn assets_directory(note: &Path) -> io::Result<PathBuf> {
    local_directory(note.parent().map(|dir| dir.join("assets")))
}

fn local_directory(dir: Option<PathBuf>) -> io::Result<PathBuf> {
    dir.filter(|path| local_path(path))
        .ok_or_else(|| io::Error::other("图片目录不可用，请在设置中选择本机文件夹。"))
}

fn is_shot(file: &Path) -> bool {
    let Some(name) = file
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("shot-"))
        .and_then(|name| name.strip_suffix(".png"))
    else {
        return false;
    };
    let Some((stamp, suffix)) = name.split_once('-') else {
        return false;
    };
    stamp.parse::<u128>().is_ok()
        && suffix.len() == 12
        && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
}

fn write_unique(dir: &Path, prefix: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let mut file = Builder::new()
        .prefix(prefix)
        .rand_bytes(12)
        .suffix(".png")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    let (_, path) = file.keep()?;
    Ok(path)
}

fn transfer(source: &Path, folder: &Path) -> io::Result<PathBuf> {
    let info = source.symlink_metadata()?;
    if !info.is_file() || info.len() > MAX_FILE {
        return Err(io::Error::other("草稿图片不可用。"));
    }
    let data = fs::read(source)?;
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(io::Error::other("草稿图片格式无效。"));
    }
    fs::create_dir_all(folder)?;
    let path = folder.join(source.file_name().unwrap());
    if path.try_exists()? {
        if path.symlink_metadata()?.is_file()
            && path.metadata()?.len() == info.len()
            && fs::read(&path)? == data
        {
            return Ok(path);
        }
        return write_unique(folder, "shot-copy-", &data);
    }
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&data)?;
    file.persist_noclobber(&path).map_err(|e| e.error)?;
    Ok(path)
}
