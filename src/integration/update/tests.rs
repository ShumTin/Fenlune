use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use crate::Edition;
use crate::integration::crypto::digest;
use crate::integration::http;

use super::check;
use super::release::{PACKAGE_LIMIT, REPOSITORY, Release, newer};

const CURRENT: &str = "0.4.0-alpha.68";

fn asset(name: &str, bytes: &[u8]) -> Value {
    json!({
        "name":name,
        "size":bytes.len(),
        "digest":format!("sha256:{}",digest(bytes).unwrap()),
        "browser_download_url":format!("https://github.com/{REPOSITORY}/releases/download/v0.4.0/{name}")
    })
}

fn sample() -> Value {
    json!({
        "tag_name":"v0.4.0","prerelease":false,"draft":false,
        "assets":[asset("Fenlune.exe",b"MZP"),asset("Fenlune-0.4.0-windows-x64-setup.exe",b"MZI"),asset("readme.txt",b"info")],
        "unrelated":{"a":true}
    })
}

fn parse(value: &Value) -> Option<Release> {
    Release::parse(&serde_json::to_vec(value).unwrap(), CURRENT).unwrap()
}

#[test]
fn alpha_and_stable_install_only_strictly_newer_stable_releases() {
    assert!(newer(CURRENT, "0.4.0"));
    assert!(newer("0.9.9", "0.10.0"));
    for tag in ["v0.4.0", "0.4.0"] {
        let mut data = sample();
        data["tag_name"] = json!(tag);
        assert_eq!(parse(&data).unwrap().version, "0.4.0");
    }
    for field in ["draft", "prerelease"] {
        let mut data = sample();
        data[field] = json!(true);
        assert!(parse(&data).is_none());
    }
    for candidate in [
        "0.3.0",
        "0.4.0-alpha.69",
        "0.5.0-beta.1",
        "2.0.0-rc.1",
        "1.0.0+build",
        "1.0.0/../file",
        "1.2",
        "01.0.0",
    ] {
        let mut data = sample();
        data["tag_name"] = json!(format!("v{candidate}"));
        assert!(parse(&data).is_none(), "{candidate}");
        assert!(!newer("0.4.0", candidate));
    }
    assert!(!newer("1.2.3", "1.2.3"));
    for invalid in ["{}", "[{}]", "{", "null"] {
        assert!(Release::parse(invalid.as_bytes(), CURRENT).is_err());
    }
}

#[test]
fn select_only_the_expected_edition_and_require_matching_github_digest() {
    let release = parse(&sample()).unwrap();
    let (url, portable) = release.package(Edition::Portable).unwrap();
    assert!(url.ends_with("/v0.4.0/Fenlune.exe"));
    portable.check(b"MZP").unwrap();
    for bad in [b"MZI".as_slice(), b"MZ", b"MZPX", b"bad"] {
        assert!(portable.check(bad).is_err());
    }
    let (url, setup) = release.package(Edition::Installed).unwrap();
    assert!(url.ends_with("/v0.4.0/Fenlune-0.4.0-windows-x64-setup.exe"));
    setup.check(b"MZI").unwrap();
    assert!(setup.validate("0.4.0", Edition::Portable).is_err());
    assert!(setup.validate("0.4.1", Edition::Installed).is_err());
    let mut single = sample();
    single["assets"].as_array_mut().unwrap().remove(0);
    let installed_only = parse(&single).unwrap();
    assert!(installed_only.package(Edition::Portable).is_err());
    assert!(installed_only.package(Edition::Installed).is_ok());
}

#[test]
fn previous_portable_name_requires_an_exact_url_and_unambiguous_asset() {
    let mut data = sample();
    data["assets"][0] = asset("fenlune.exe", b"MZP");
    let (url, package) = parse(&data).unwrap().package(Edition::Portable).unwrap();
    assert!(url.ends_with("/v0.4.0/fenlune.exe"));
    package.check(b"MZP").unwrap();
    data["assets"][0]["name"] = json!("Fenlune.exe");
    assert!(parse(&data).unwrap().package(Edition::Portable).is_err());
    let mut both = sample();
    both["assets"]
        .as_array_mut()
        .unwrap()
        .push(asset("fenlune.exe", b"MZX"));
    assert!(parse(&both).unwrap().package(Edition::Portable).is_err());
}

#[test]
fn mismatched_asset_origins_sizes_or_digests_are_rejected_before_download() {
    for (field, value) in [
        ("name", json!("another.exe")),
        ("size", json!(0)),
        ("size", json!(PACKAGE_LIMIT + 1)),
        ("digest", json!("sha256:bad")),
        ("digest", json!(format!("sha256:{}", "G".repeat(64)))),
        ("digest", Value::Null),
        (
            "browser_download_url",
            json!("https://github.com/fake/repo/releases/download/v0.4.0/Fenlune.exe"),
        ),
        (
            "browser_download_url",
            json!(format!(
                "https://github.com/{REPOSITORY}/releases/download/v1.0.0/Fenlune.exe"
            )),
        ),
        (
            "browser_download_url",
            json!(format!(
                "http://github.com/{REPOSITORY}/releases/download/v0.4.0/Fenlune.exe"
            )),
        ),
    ] {
        let mut data = sample();
        data["assets"][0][field] = value;
        assert!(
            parse(&data).unwrap().package(Edition::Portable).is_err(),
            "{field}"
        );
    }
    let mut data = sample();
    data["assets"]
        .as_array_mut()
        .unwrap()
        .push(asset("Fenlune.exe", b"MZX"));
    assert!(parse(&data).unwrap().package(Edition::Portable).is_err());
}

#[test]
fn cancelled_check_never_requests_a_release() {
    let before = http::REQUEST_ATTEMPTS.get();
    assert!(check(&AtomicBool::new(true)).is_err());
    assert_eq!(http::REQUEST_ATTEMPTS.get(), before);
}
