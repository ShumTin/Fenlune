use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::release::{Package, REPOSITORY, Release, VERSION};
use crate::integration::http::Request;

const INDEX_LIMIT: usize = 1024 * 1024;

fn asset_address(url: &str) -> bool {
    let Some((host, path)) = url.strip_prefix("https://").and_then(|s| s.split_once('/')) else {
        return false;
    };
    matches!(
        host,
        "release-assets.githubusercontent.com"
            | "objects.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    ) && !path.is_empty()
        && !url
            .bytes()
            .any(|c| !c.is_ascii_graphic() || matches!(c, b'\\' | b'#'))
}

fn response(status: u32) -> io::Error {
    let message = match status {
        403 | 429 => "GitHub 限制了请求，请稍后再试。",
        404 => {
            return io::Error::new(
                io::ErrorKind::NotFound,
                "GitHub 上的更新文件不存在，请稍后重试。",
            );
        }
        _ => "无法获取 GitHub 发布信息，请稍后重试。",
    };
    io::Error::other(format!("{message}（HTTP {status}）"))
}

fn get(
    cancel: &AtomicBool,
    mut url: String,
    limit: usize,
    progress: impl FnMut(usize),
) -> io::Result<Vec<u8>> {
    let offline = || io::Error::other("无法连接 GitHub，请检查网络后重试。");
    let deadline = Instant::now() + Duration::from_secs(90);
    for _ in 0..=4 {
        if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err(io::Error::other("检查已取消或超时。"));
        }
        let request = Request::get(&url).ok_or_else(offline)?;
        request.disable_redirects().ok_or_else(offline)?;
        match request.send(cancel).ok_or_else(offline)? {
            200 => return request.read(limit, deadline, cancel, progress),
            301 | 302 | 303 | 307 | 308 => {
                // 只允许发布文件跳转到 GitHub 的下载服务器，不跟随登录页或第三方链接。
                url = request
                    .location()
                    .filter(|s| asset_address(s))
                    .ok_or_else(|| io::Error::other("更新下载地址不可信，已停止更新。"))?;
            }
            status => return Err(response(status)),
        }
    }
    Err(io::Error::other("下载地址跳转次数过多。"))
}

pub fn check(cancel: &AtomicBool) -> io::Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    match get(cancel, url, INDEX_LIMIT, |_| {}) {
        Ok(index) => Release::parse(&index, VERSION),
        // 没有已公开的稳定版时，GitHub 的最新发布接口返回 404。附件缺失仍按下载失败处理。
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

pub(super) fn download(
    url: String,
    package: &Package,
    cancel: &AtomicBool,
    progress: impl Fn(usize, usize),
) -> io::Result<Vec<u8>> {
    progress(0, package.size);
    let bytes = get(cancel, url, package.size, |done| {
        progress(done, package.size)
    })?;
    package.check(&bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_redirects_to_github_release_storage_are_allowed() {
        assert!(asset_address(
            "https://release-assets.githubusercontent.com/123/item?sig=aa%2Fbb&n=1"
        ));
        for address in [
            "http://release-assets.githubusercontent.com/p",
            "https://release-assets.githubusercontent.com.fake.tld/p",
            "https://objects.githubusercontent.com@fake.tld/p",
            "https://objects.githubusercontent.com:444/p",
            "https://objects.githubusercontent.com\\@invalid/p",
            "https://objects.githubusercontent.com/hello\nhost:new",
            "https://github.com/elsewhere/releases/download/fake",
            "file:///C:/fenlune.exe",
        ] {
            assert!(!asset_address(address), "{address}");
        }
    }
}
