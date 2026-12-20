#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
use std::ptr::null_mut;
use std::{env, path::PathBuf};

use cpui::Options;
#[cfg(windows)]
use fenlune::integration::update;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MB_ICONWARNING, MB_OK, MessageBoxW, SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
};
#[cfg(windows)]
use windows_sys::core::w;

use crate::app::Fenlune;
use crate::data::DataRoot;

mod app;
mod chrome;
mod data;
mod document;
mod editor;
mod file;
mod reader;
mod sidebar;
mod style;
mod tabs;
mod workflow;

#[cfg(test)]
mod tests;

fn launch_with_data(path: Option<PathBuf>, data: Result<DataRoot, String>) -> Fenlune {
    let mut app = Fenlune::start(None);
    let recovery = match data.and_then(DataRoot::prepare) {
        Ok(root) => {
            app.edition = root.edition;
            app.restore_local(&root.path);
            Some(root.path.join("recovery"))
        }
        Err(reason) => {
            app.data_warning = Some(reason);
            None
        }
    };
    if let Some(path) = path {
        app.open(path);
    }
    app.enable_recovery(recovery);
    app
}

#[cfg(test)]
fn launch(path: Option<PathBuf>, local_data: Option<PathBuf>) -> Fenlune {
    launch_with_data(path, DataRoot::portable(local_data))
}

fn window_options(app: &Fenlune) -> Options {
    let (light, dark) = window_themes();
    let options = Options::new(tabs::NEW_TAB)
        .min_size(app::MIN_WINDOW_WIDTH, app::MIN_WINDOW_HEIGHT)
        .decorations(false)
        .appearance(app.appearance())
        .locale(style::locale())
        .fonts(style::fonts())
        .themes(light, dark);
    match app.window.normal {
        Some(r) => options
            .size(r.w, r.h)
            .position(r.x, r.y)
            .maximized(app.window.maximized),
        None => options.size(app::INITIAL_SIZE.0, app::INITIAL_SIZE.1),
    }
}

fn window_themes() -> (cpui::Theme, cpui::Theme) {
    let themes = (style::light(), style::dark());
    #[cfg(windows)]
    {
        // 启动时读取 Windows 的动画效果设置。查询失败时保留主题默认值。
        let mut enabled = 1i32;
        let ok = unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
        };
        if ok != 0 && enabled == 0 {
            let (mut light, mut dark) = themes;
            light.motion = 0.;
            dark.motion = 0.;
            return (light, dark);
        }
    }
    themes
}

#[cfg(windows)]
fn update_warning(message: &str) {
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    // 仅辅助进程没有主窗口，直接显示失败原因。
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            w!("Fenlune 更新未完成"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

fn main() -> Result<(), cpui::Error> {
    let mut args = env::args_os().skip(1);
    let path = args.next().map(PathBuf::from);
    #[cfg(windows)]
    if path.as_deref().and_then(|p| p.to_str()) == Some("--fenlune-apply") {
        if let Err(err) = update::apply(&args.collect::<Vec<_>>()) {
            update_warning(&err.to_string());
        }
        return Ok(());
    }
    let app = launch_with_data(path, DataRoot::current());
    #[cfg(windows)]
    let app = app.enable_updates().enable_default_prompt();
    cpui::run(window_options(&app), app)
}
