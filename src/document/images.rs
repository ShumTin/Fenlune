use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::atomic::Ordering;

use cpui::Bitmap;
use percent_encoding::percent_decode_str;

use crate::file::local_path;
use crate::reader::links;

pub(crate) use self::storage::{Location, RemoteImages, Settings};

#[cfg(windows)]
mod remote;
mod storage;
#[cfg(test)]
mod tests;

pub(crate) const TYPES: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "svg", "bmp", "avif", "tif", "tiff", "ico",
];

pub(crate) fn is_image(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| TYPES.iter().any(|kind| ext.eq_ignore_ascii_case(kind)))
        && path.is_file()
}

pub(crate) fn address(target: &str) -> String {
    let safe = target.replace('<', "%3C").replace('>', "%3E");
    if safe.contains(char::is_whitespace) || safe.contains(['(', ')']) {
        format!("<{safe}>")
    } else {
        safe
    }
}

fn relative_to(note: &Path, image: &Path) -> Option<PathBuf> {
    note.parent()?
        .ancestors()
        .enumerate()
        .find_map(|(up, dir)| {
            let tail = image.strip_prefix(dir).ok()?;
            Some(PathBuf::from("../".repeat(up)).join(tail))
        })
}

// 文稿还没有位置或与图片跨盘时，保留完整地址。
pub(crate) fn address_from(note: Option<&Path>, file: &Path) -> String {
    let relative = note.and_then(|path| relative_to(path, file));
    file_address(relative.as_deref().unwrap_or(file))
}

pub(crate) fn file_address(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    address(
        &text
            .replace('%', "%25")
            .replace('&', "%26")
            .replace('#', "%23")
            .replace('?', "%3F"),
    )
}

// 先还原 Markdown 地址，再判断是否为本地路径。远程地址和网络共享都不触发文件访问。
pub(crate) fn decoded_path(target: &str) -> Option<PathBuf> {
    let target = target.split(['#', '?']).next()?;
    let decoded = percent_decode_str(target).decode_utf8().ok()?;
    let path = decoded.replace('\\', "/");
    if path.is_empty() || path.starts_with("//") || path.contains('\0') {
        return None;
    }
    let file = PathBuf::from(path.replace('/', std::path::MAIN_SEPARATOR_STR));
    if path.contains(':')
        && !(file.is_absolute()
            && path.as_bytes().get(1..3) == Some(b":/")
            && !path[2..].contains(':'))
    {
        return None;
    }
    (file.is_absolute() || !file.has_root()).then_some(file)
}

pub(crate) fn resolve(note: Option<&Path>, target: &str) -> Option<PathBuf> {
    let file = decoded_path(target)?;
    if file.is_absolute() {
        return Some(file);
    }
    let base = note?.parent()?;
    if !local_path(base) {
        return None;
    }
    Some(base.join(file))
}

const MAX_FILE: u64 = 48 * 1024 * 1024;

pub(crate) fn load(path: &Path) -> Option<Bitmap> {
    try_load(path).ok()
}

pub(crate) fn try_load(path: &Path) -> io::Result<Bitmap> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() > MAX_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    decode(&bytes).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

pub(crate) fn remote_url(target: &str) -> Option<&str> {
    let url = target.split('#').next()?;
    (target.len() <= 8192 && links::web_address(target)).then_some(url)
}

#[cfg(windows)]
pub(crate) fn download(target: &str, cancelled: &AtomicBool) -> Option<Bitmap> {
    let data = remote::fetch(remote_url(target)?, cancelled)?;
    if cancelled.load(Ordering::Acquire) {
        return None;
    }
    decode(&data)
}

#[cfg(not(windows))]
pub(crate) fn download(_: &str, _: &AtomicBool) -> Option<Bitmap> {
    None
}

fn decode(bytes: &[u8]) -> Option<Bitmap> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Bitmap::from_png(bytes).ok();
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Bitmap::from_jpeg(bytes).ok();
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return Bitmap::from_webp(bytes).ok();
    }
    None
}

pub(crate) fn fitted(
    (width, height): (u32, u32),
    requested: Option<u32>,
    available: f32,
) -> (f32, f32) {
    let w = (requested.unwrap_or(width) as f32).min(available.max(1.));
    (w, w * height as f32 / width.max(1) as f32)
}
