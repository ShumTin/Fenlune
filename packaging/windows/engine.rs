#![windows_subsystem = "windows"]

#[cfg(windows)]
use std::env;
#[cfg(windows)]
use std::fs::File;
#[cfg(windows)]
use std::io::{self, Write};
#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::process::ExitCode;

#[cfg(windows)]
use fenlune::integration::setup::{Locations, Markdown};

#[cfg(windows)]
fn run(media: &Path) -> io::Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let invalid = || io::Error::other("请通过 Fenlune 安装程序或系统卸载入口操作。");
    let [action, folder, programs, desktop, options @ ..] = args.as_slice() else {
        return Err(invalid());
    };
    let locations = Locations {
        folder: folder.into(),
        programs: programs.into(),
        desktop: desktop.into(),
    };
    match (action.to_str(), options) {
        (Some("install"), [selection]) => {
            let markdown = match selection.to_str() {
                Some("register") => Markdown::Register,
                Some("omit") => Markdown::Omit,
                _ => return Err(invalid()),
            };
            locations.install(media, markdown)
        }
        (Some("uninstall"), []) => locations.uninstall(),
        _ => Err(invalid()),
    }
}

#[cfg(windows)]
fn main() -> ExitCode {
    let Ok(exe) = env::current_exe() else {
        return ExitCode::FAILURE;
    };
    let Some(media) = exe.parent() else {
        return ExitCode::FAILURE;
    };
    if let Err(error) = run(media) {
        // 只在安装器的临时目录返回错误，供中文安装界面显示。
        if let Ok(mut file) = File::create_new(media.join("reason.txt")) {
            let message = error.to_string().replace(['\r', '\n'], " ");
            let bytes: Vec<_> = message.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let _ = file.write_all(&bytes);
        }
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn main() {
    eprintln!("安装程序仅适用于 Windows。");
}
