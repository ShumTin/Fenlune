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

fn main() -> Result<(), cpui::Error> {
    let path = env::args_os().nth(1).map(PathBuf::from);
    let options = Options::new(tabs::NEW_TAB)
        .size(960, 680)
        .min_size(440, 300)
        .decorations(false)
        .locale(Locale::zh_cn())
        .fonts(style::fonts())
        .themes(style::light(), style::dark());
    cpui::run(options, Fenlune::start(path))
}
