#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{env, path::PathBuf};

use cpui::Options;

use crate::app::Fenlune;

mod app;
mod document;
mod editor;
mod file;
mod reader;
mod workflow;

#[cfg(test)]
mod tests;

fn main() -> Result<(), cpui::Error> {
    let path = env::args_os().nth(1).map(PathBuf::from);
    let options = Options::new("Fenlune").size(960, 680).min_size(440, 300);
    cpui::run(options, Fenlune::start(path))
}
