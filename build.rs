use std::env;

use winresource::{VersionInfo, WindowsResource};

fn windows_version() -> u64 {
    // 文件属性的第四段保留预览版序号，安装程序也直接读取这四段。
    let revision = env!("CARGO_PKG_VERSION_PRE")
        .rsplit_once('.')
        .map_or("0", |(_, number)| number);
    [
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH"),
        revision,
    ]
    .into_iter()
    .fold(0, |version, part| {
        let number = part.parse::<u16>().expect("Windows 版本号分段无效");
        (version << 16) | u64::from(number)
    })
}

fn main() {
    println!("cargo:rerun-if-changed=assets/fenlune.ico");
    println!("cargo:rerun-if-changed=assets/markdown-doc.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = windows_version();
        WindowsResource::new()
            .set("FileDescription", "Fenlune")
            .set("ProductName", "Fenlune")
            .set_version_info(VersionInfo::FILEVERSION, version)
            .set_version_info(VersionInfo::PRODUCTVERSION, version)
            .set_icon("assets/fenlune.ico")
            .set_icon_with_id("assets/markdown-doc.ico", "2")
            .compile()
            .expect("无法嵌入应用或文档图标，请检查 Windows SDK 和图标文件");
    }
}
