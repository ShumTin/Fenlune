#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, path::PathBuf};

use cpui::{Locale, Options};

use crate::app::Fenlune;

mod app;
mod chrome;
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

fn launch(path: Option<PathBuf>, local_data: Option<PathBuf>) -> Fenlune {
    let mut app = Fenlune::start(path);
    if let Some(base) = local_data.filter(|dir| dir.is_absolute()) {
        app.sidebar
            .restore_recent(base.join("Fenlune").join("recent.txt"));
    }
    app
}

fn main() -> Result<(), cpui::Error> {
    let path = env::args_os().nth(1).map(PathBuf::from);
    let local_data = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let options = Options::new(tabs::NEW_TAB)
        .size(960, 680)
        .min_size(app::MIN_WINDOW_WIDTH, 300)
        .decorations(false)
        .locale(Locale::zh_cn())
        .fonts(style::fonts())
        .themes(style::light(), style::dark());
    cpui::run(options, launch(path, local_data))
}
