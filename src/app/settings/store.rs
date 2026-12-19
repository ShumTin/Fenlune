use std::path::{Path, PathBuf};

use cpui::{Action, Appearance, Shortcut};

use crate::app::config::{self, Config, DEFAULT_FONT};
use crate::app::shortcuts::Binding;
use crate::document::images::Settings;
use crate::editor::{EditorSettings, TAB_COLUMNS};
use crate::file::trash::TrashSettings;
use crate::file::{self, FileError};
use crate::style::{Families, PageLayout};

pub(super) use crate::app::config::{MAX_FONT, MIN_FONT, valid_family};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct Look {
    pub theme: Appearance,
    pub fonts: Families,
    pub font_size: i32,
    pub wheel_zoom: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Appearance::System,
            fonts: Families::default(),
            font_size: DEFAULT_FONT,
            wheel_zoom: false,
        }
    }
}

pub(super) fn preferences(
    root: &Path,
    data: &Config,
) -> (Look, EditorSettings, TrashSettings, bool) {
    let family = |name: &str| {
        if valid_family(name) {
            name.to_owned()
        } else {
            String::new()
        }
    };
    let look = Look {
        theme: data.theme,
        fonts: Families {
            interface: family(&data.interface_font),
            body: family(&data.body_font),
            mono: family(&data.mono_font),
        },
        font_size: if (MIN_FONT..=MAX_FONT).contains(&data.font_size) {
            data.font_size
        } else {
            DEFAULT_FONT
        },
        wheel_zoom: data.wheel_zoom,
    };
    let editor = EditorSettings {
        default_view: data.default_view,
        auto_pair: data.auto_pair,
        continue_lists: data.continue_lists,
        use_tabs: data.use_tabs,
        indent: if TAB_COLUMNS.contains(&data.indent_width) {
            data.indent_width
        } else {
            crate::editor::DEFAULT_INDENT
        },
        layout: PageLayout {
            width: data.body_width,
            spacing: data.line_spacing,
        },
    };
    let mut trash = TrashSettings::for_root(root);
    trash.confirm = data.confirm_delete;
    trash.method = data.delete_method;
    if let Some(dir) = &data.trash_directory {
        trash.directory = file::local_path(dir).then(|| dir.clone());
    }
    (look, editor, trash, data.auto_update)
}

#[cfg(test)]
pub(super) fn load(root: &Path) -> (Look, EditorSettings, TrashSettings, bool) {
    preferences(root, &config::load(root).config)
}

#[cfg(windows)]
pub(super) fn save_update(root: &Path, automatic: bool) -> Result<(), FileError> {
    config::update(root, |data| data.auto_update = automatic)
}

pub(super) fn reset_general(root: &Path) -> Result<(), FileError> {
    config::update(root, |data| {
        let defaults = Config::default();
        data.theme = defaults.theme;
        data.interface_font.clear();
        data.body_font.clear();
        data.mono_font.clear();
        data.font_size = defaults.font_size;
        data.wheel_zoom = defaults.wheel_zoom;
        data.history = defaults.history;
        data.delete_method = defaults.delete_method;
        data.confirm_delete = defaults.confirm_delete;
        data.trash_directory = None;
        data.image_location = defaults.image_location;
        data.image_directory = None;
        data.remote_images = defaults.remote_images;
    })
}

fn custom(path: Option<&Path>, default: &Path) -> Option<PathBuf> {
    path.filter(|dir| *dir != default).map(Path::to_owned)
}

pub(super) fn save_trash(
    root: &Path,
    settings: &TrashSettings,
    previous: &TrashSettings,
) -> Result<(), FileError> {
    config::update(root, |data| {
        if settings.method != previous.method {
            data.delete_method = settings.method;
        }
        if settings.confirm != previous.confirm {
            data.confirm_delete = settings.confirm;
        }
        if settings.directory != previous.directory {
            data.trash_directory = custom(settings.directory.as_deref(), &root.join("trash"));
        }
    })
}

impl Look {
    pub(super) fn save(&self, root: &Path, previous: &Self) -> Result<(), FileError> {
        config::update(root, |data| {
            if self.fonts.interface != previous.fonts.interface {
                data.interface_font.clone_from(&self.fonts.interface);
            }
            if self.fonts.body != previous.fonts.body {
                data.body_font.clone_from(&self.fonts.body);
            }
            if self.fonts.mono != previous.fonts.mono {
                data.mono_font.clone_from(&self.fonts.mono);
            }
            if self.theme != previous.theme {
                data.theme = self.theme;
            }
            if self.font_size != previous.font_size {
                data.font_size = self.font_size;
            }
            if self.wheel_zoom != previous.wheel_zoom {
                data.wheel_zoom = self.wheel_zoom;
            }
        })
    }
}

pub(super) fn save_editor(
    root: &Path,
    settings: EditorSettings,
    previous: EditorSettings,
) -> Result<(), FileError> {
    config::update(root, |data| {
        if settings.default_view != previous.default_view {
            data.default_view = settings.default_view;
        }
        if settings.use_tabs != previous.use_tabs {
            data.use_tabs = settings.use_tabs;
        }
        if settings.indent != previous.indent {
            data.indent_width = settings.indent;
        }
        if settings.auto_pair != previous.auto_pair {
            data.auto_pair = settings.auto_pair;
        }
        if settings.continue_lists != previous.continue_lists {
            data.continue_lists = settings.continue_lists;
        }
        if settings.layout.width != previous.layout.width {
            data.body_width = settings.layout.width;
        }
        if settings.layout.spacing != previous.layout.spacing {
            data.line_spacing = settings.layout.spacing;
        }
    })
}

pub(super) fn save_images(
    root: &Path,
    settings: &Settings,
    previous: &Settings,
) -> Result<(), FileError> {
    config::update(root, |data| {
        if settings.remote != previous.remote {
            data.remote_images = settings.remote;
        }
        if settings.location != previous.location {
            data.image_location = settings.location;
        }
        if settings.shared() != previous.shared() {
            data.image_directory = custom(settings.shared(), &root.join("images"));
        }
    })
}

pub(super) fn reset_keys(root: &Path) -> Result<(), FileError> {
    config::update(root, |data| {
        for binding in Binding::all() {
            data.shortcuts.remove(binding.name());
        }
    })
}

pub(super) fn save_key(
    root: &Path,
    binding: Binding,
    key: Option<Shortcut>,
) -> Result<(), FileError> {
    let value = match key {
        None => Some("none".to_owned()),
        Some(k) if k == binding.default_key() => None,
        Some(k) => k.to_text(),
    };
    config::update(root, |data| {
        if let Some(text) = value {
            data.shortcuts.insert(binding.name().into(), text);
        } else {
            data.shortcuts.remove(binding.name());
        }
    })
}
