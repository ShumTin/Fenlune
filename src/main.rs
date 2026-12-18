#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, path::PathBuf};

use cpui::Options;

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
    let mut app = Fenlune::start(None);
    let dir = local_data
        .filter(|dir| dir.is_absolute())
        .map(|base| base.join("Fenlune"));
    if let Some(dir) = &dir {
        app.restore_local(dir);
    }
    if let Some(path) = path {
        app.open(path);
    }
    app.enable_recovery(dir.map(|dir| dir.join("recovery")));
    app
}

fn window_options(app: &Fenlune) -> Options {
    let options = Options::new(tabs::NEW_TAB)
        .min_size(app::MIN_WINDOW_WIDTH, app::MIN_WINDOW_HEIGHT)
        .decorations(false)
        .appearance(app.appearance())
        .locale(style::locale())
        .fonts(style::fonts())
        .themes(style::light(), style::dark());
    match app.window.normal {
        Some(r) => options
            .size(r.w, r.h)
            .position(r.x, r.y)
            .maximized(app.window.maximized),
        None => options.size(app::INITIAL_SIZE.0, app::INITIAL_SIZE.1),
    }
}

fn main() -> Result<(), cpui::Error> {
    let path = env::args_os().nth(1).map(PathBuf::from);
    let local_data = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let app = launch(path, local_data);
    cpui::run(window_options(&app), app)
}
