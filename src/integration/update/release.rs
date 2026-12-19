use std::io;

use semver::Version;
use serde::Deserialize;

use crate::Edition;
use crate::integration::crypto::digest;

pub(super) const PACKAGE_LIMIT: usize = 32 * 1024 * 1024;
pub(super) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(super) const REPOSITORY: &str = "ShumTin/Fenlune";

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
    browser_download_url: String,
}

pub struct Release {
    pub version: String,
    tag: String,
    assets: Vec<Asset>,
}

pub(super) struct Package {
    pub name: String,
    pub size: usize,
    pub sha256: String,
}

pub fn project_page() -> String {
    format!("https://github.com/{REPOSITORY}")
}

pub fn releases_page() -> String {
    format!("{}/releases/latest", project_page())
}

fn stable(text: &str) -> Option<Version> {
    let version = Version::parse(text).ok()?;
    (version.pre.is_empty() && version.build.is_empty() && version.to_string() == text)
        .then_some(version)
}

pub(super) fn newer(current: &str, candidate: &str) -> bool {
    let (Ok(from), Some(to)) = (Version::parse(current), stable(candidate)) else {
        return false;
    };
    to > from
}

fn filename(version: &str, edition: Edition) -> String {
    match edition {
        Edition::Installed => format!("Fenlune-{version}-windows-x64-setup.exe"),
        Edition::Portable => "Fenlune.exe".into(),
    }
}

fn matches_filename(expected: &str, name: &str) -> bool {
    // 旧版便携附件使用小写文件名，下载地址仍须逐字匹配实际附件。
    name == expected || expected == "Fenlune.exe" && name == "fenlune.exe"
}

impl Release {
    pub(super) fn parse(bytes: &[u8], current: &str) -> io::Result<Option<Self>> {
        let release: GithubRelease = serde_json::from_slice(bytes)
            .map_err(|_| io::Error::other("无法读取 GitHub 的最新发布信息。"))?;
        let tag = release.tag_name;
        let version = tag.strip_prefix('v').unwrap_or(&tag);
        if release.draft || release.prerelease || !newer(current, version) {
            return Ok(None);
        }
        Ok(Some(Self {
            version: version.to_owned(),
            tag,
            assets: release.assets,
        }))
    }

    pub(super) fn package(&self, edition: Edition) -> io::Result<(String, Package)> {
        let name = filename(&self.version, edition);
        let mut selected = self
            .assets
            .iter()
            .filter(|a| matches_filename(&name, &a.name));
        let asset = selected
            .next()
            .ok_or_else(|| io::Error::other(format!("最新发布缺少 {name}。")))?;
        let name = asset.name.clone();
        let url = format!(
            "https://github.com/{REPOSITORY}/releases/download/{}/{name}",
            self.tag
        );
        // 只读取指定仓库和标签下的同名附件，不允许任意主机、查询参数或重复附件。
        if selected.next().is_some() || asset.browser_download_url != url {
            return Err(io::Error::other("GitHub 更新附件的下载地址或名称不符。"));
        }
        let sha256 = asset
            .digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .unwrap_or_default();
        let package = Package {
            name,
            size: asset.size,
            sha256: sha256.to_ascii_lowercase(),
        };
        package.validate(&self.version, edition)?;
        Ok((url, package))
    }
}

impl Package {
    pub fn validate(&self, version: &str, edition: Edition) -> io::Result<()> {
        if !matches_filename(&filename(version, edition), &self.name)
            || !(1..=PACKAGE_LIMIT).contains(&self.size)
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(io::Error::other(
                "GitHub 更新附件类型、大小或 SHA-256 无效。",
            ));
        }
        Ok(())
    }

    pub fn check(&self, bytes: &[u8]) -> io::Result<()> {
        if self.size != bytes.len() || !bytes.starts_with(b"MZ") || digest(bytes)? != self.sha256 {
            return Err(io::Error::other(
                "更新文件的大小、格式或 SHA-256 不符，已停止更新。",
            ));
        }
        Ok(())
    }
}
