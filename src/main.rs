#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, path::PathBuf};

use cpui::Options;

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
    let app = launch_with_data(path, DataRoot::current());
    cpui::run(window_options(&app), app)
}
