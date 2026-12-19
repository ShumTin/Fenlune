use std::fs;
use std::io;
use std::path::Path;

use cpui::{Action, Appearance, Keymap, Shortcut};

use crate::app::shortcuts::{self, Binding};
use crate::document::images::{Location, RemoteImages, Settings};
use crate::editor::{EditorSettings, TAB_COLUMNS, View};
use crate::file::trash::{DeleteMethod, TrashSettings};
use crate::file::{self, FileError, Snapshot};
use crate::style::{BodyWidth, Families, LineSpacing};

use super::general::General;

pub(super) const MIN_FONT: i32 = 12;
pub(super) const MAX_FONT: i32 = 24;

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
            font_size: 16,
            wheel_zoom: false,
        }
    }
}

pub(super) fn load(root: &Path) -> (Look, EditorSettings, TrashSettings, bool) {
    let mut look = Look::default();
    let mut editor = EditorSettings::default();
    let mut trash = TrashSettings::for_root(root);
    let mut automatic = true;
    let text = match fs::read_to_string(root.join("settings.ini")) {
        Ok(text) => text,
        // 已有设置无法读取时，不能假定用户允许联网。
        Err(err) => return (look, editor, trash, err.kind() == io::ErrorKind::NotFound),
    };
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match (key.trim(), value.trim()) {
            ("theme", "light") => look.theme = Appearance::Light,
            ("theme", "dark") => look.theme = Appearance::Dark,
            ("theme", "system") => look.theme = Appearance::System,
            ("interface_font", name) if valid_family(name) => look.fonts.interface = name.into(),
            ("body_font", name) if valid_family(name) => look.fonts.body = name.into(),
            ("mono_font", name) if valid_family(name) => look.fonts.mono = name.into(),
            ("font_size", size) => {
                if let Ok(size @ MIN_FONT..=MAX_FONT) = size.parse() {
                    look.font_size = size;
                }
            }
            ("wheel_zoom", value) => look.wheel_zoom = value.parse().unwrap_or(look.wheel_zoom),
            ("auto_update", value) => automatic = value == "true",
            ("default_view", "live") => editor.default_view = View::Live,
            ("default_view", "source") => editor.default_view = View::Source,
            ("default_view", "read") => editor.default_view = View::Read,
            ("default_view", "split") => editor.default_view = View::Split,
            ("auto_pair", value) => editor.auto_pair = value.parse().unwrap_or(editor.auto_pair),
            ("continue_lists", value) => {
                editor.continue_lists = value.parse().unwrap_or(editor.continue_lists)
            }
            ("body_width", "narrow") => editor.layout.width = BodyWidth::Narrow,
            ("body_width", "standard") => editor.layout.width = BodyWidth::Standard,
            ("body_width", "wide") => editor.layout.width = BodyWidth::Wide,
            ("body_width", "window") => editor.layout.width = BodyWidth::Window,
            ("line_spacing", "compact") => editor.layout.spacing = LineSpacing::Compact,
            ("line_spacing", "standard") => editor.layout.spacing = LineSpacing::Standard,
            ("line_spacing", "loose") => editor.layout.spacing = LineSpacing::Loose,
            ("indent_width", value) => {
                if let Ok(size) = value.parse()
                    && TAB_COLUMNS.contains(&size)
                {
                    editor.indent = size;
                }
            }
            ("use_tabs", value) => editor.use_tabs = value.parse().unwrap_or(editor.use_tabs),
            ("delete_method", "fenlune") => trash.method = DeleteMethod::Fenlune,
            ("delete_method", "permanent") => trash.method = DeleteMethod::Permanent,
            ("delete_method", _) => trash.method = DeleteMethod::System,
            ("confirm_delete", value) => trash.confirm = value != "false",
            ("trash_directory", dir) => {
                trash.directory = file::local_path(Path::new(dir)).then(|| dir.into());
            }
            _ => {}
        }
    }
    (look, editor, trash, automatic)
}

pub(super) fn valid_family(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control)
}

#[cfg(windows)]
pub(super) fn save_update(root: &Path, automatic: bool) -> Result<(), FileError> {
    let value = if automatic { "true" } else { "false" };
    update(root, "settings.ini", &[("auto_update", Some(value))])
}

pub(super) fn reset_general(
    root: &Path,
    current: &General,
    defaults: &General,
) -> Result<(), FileError> {
    // 先读完两份配置，避免第二份无法解析时只恢复了部分常规设置。
    let settings = if current.look != defaults.look || current.trash != defaults.trash {
        Reset::prepare(
            &root.join("settings.ini"),
            &[
                "theme",
                "interface_font",
                "body_font",
                "mono_font",
                "font_size",
                "wheel_zoom",
                "delete_method",
                "confirm_delete",
                "trash_directory",
            ],
        )?
    } else {
        None
    };
    let images = if current.images != defaults.images {
        Reset::prepare(
            &root.join("images.ini"),
            &["location", "directory", "remote"],
        )?
    } else {
        None
    };
    let saved = settings.map(Reset::apply).transpose()?;
    if let Some(images) = images
        && let Err(err) = images.apply()
    {
        if let Some((before, after)) = saved {
            before.restore(&after)?;
        }
        return Err(err);
    }
    Ok(())
}

struct Reset {
    original: Snapshot,
    bytes: Vec<u8>,
}

impl Reset {
    fn prepare(path: &Path, fields: &[&str]) -> Result<Option<Self>, FileError> {
        let original = match Snapshot::read(path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.into()),
        };
        let (text, format) = original.decode()?;
        let kept = without_fields(&text, |key| fields.contains(&key));
        if kept == text {
            return Ok(None);
        }
        Ok(Some(Self {
            original,
            bytes: format.encode(&kept),
        }))
    }

    fn apply(self) -> Result<(Snapshot, Snapshot), FileError> {
        let saved = file::write(
            self.original.target.clone(),
            self.bytes,
            Some(&self.original),
        )?;
        Ok((self.original, saved))
    }
}

pub(super) fn save_trash(
    root: &Path,
    settings: &TrashSettings,
    previous: &TrashSettings,
) -> Result<(), FileError> {
    let mut fields = Vec::new();
    if settings.method != previous.method {
        let value = match settings.method {
            DeleteMethod::System => None,
            DeleteMethod::Fenlune => Some("fenlune"),
            DeleteMethod::Permanent => Some("permanent"),
        };
        fields.push(("delete_method", value));
    }
    if settings.confirm != previous.confirm {
        fields.push(("confirm_delete", (!settings.confirm).then_some("false")));
    }
    if settings.directory != previous.directory {
        let custom = settings
            .directory
            .as_deref()
            .filter(|dir| *dir != root.join("trash"));
        fields.push(("trash_directory", custom.and_then(Path::to_str)));
    }
    update(root, "settings.ini", &fields)
}

impl Look {
    pub(super) fn save(&self, root: &Path, previous: &Self) -> Result<(), FileError> {
        let mut fields = Vec::new();
        for (key, now, old) in [
            (
                "interface_font",
                &self.fonts.interface,
                &previous.fonts.interface,
            ),
            ("body_font", &self.fonts.body, &previous.fonts.body),
            ("mono_font", &self.fonts.mono, &previous.fonts.mono),
        ] {
            if now != old {
                fields.push((key, (!now.is_empty()).then_some(now.as_str())));
            }
        }
        if self.theme != previous.theme {
            let theme = match self.theme {
                Appearance::Light => "light",
                Appearance::Dark => "dark",
                Appearance::System => "system",
            };
            fields.push(("theme", Some(theme)));
        }
        let size = self.font_size.to_string();
        if self.font_size != previous.font_size {
            fields.push(("font_size", Some(size.as_str())));
        }
        if self.wheel_zoom != previous.wheel_zoom {
            fields.push((
                "wheel_zoom",
                Some(if self.wheel_zoom { "true" } else { "false" }),
            ));
        }
        update(root, "settings.ini", &fields)
    }
}

pub(super) fn save_editor(
    root: &Path,
    settings: EditorSettings,
    previous: EditorSettings,
) -> Result<(), FileError> {
    let mut fields = Vec::new();
    if settings.default_view != previous.default_view {
        let view = match settings.default_view {
            View::Live => "live",
            View::Source => "source",
            View::Read => "read",
            View::Split => "split",
        };
        fields.push(("default_view", Some(view)));
    }
    for (key, current, old) in [
        ("use_tabs", settings.use_tabs, previous.use_tabs),
        ("auto_pair", settings.auto_pair, previous.auto_pair),
        (
            "continue_lists",
            settings.continue_lists,
            previous.continue_lists,
        ),
    ] {
        if current != old {
            fields.push((key, Some(if current { "true" } else { "false" })));
        }
    }
    if settings.layout.width != previous.layout.width {
        let width = match settings.layout.width {
            BodyWidth::Narrow => "narrow",
            BodyWidth::Standard => "standard",
            BodyWidth::Wide => "wide",
            BodyWidth::Window => "window",
        };
        fields.push(("body_width", Some(width)));
    }
    if settings.layout.spacing != previous.layout.spacing {
        let spacing = match settings.layout.spacing {
            LineSpacing::Compact => "compact",
            LineSpacing::Standard => "standard",
            LineSpacing::Loose => "loose",
        };
        fields.push(("line_spacing", Some(spacing)));
    }
    let width = settings.indent.to_string();
    if settings.indent != previous.indent {
        fields.push(("indent_width", Some(&width)));
    }
    update(root, "settings.ini", &fields)
}

pub(super) fn save_images(
    root: &Path,
    settings: &Settings,
    previous: &Settings,
) -> Result<(), FileError> {
    let mut fields = Vec::new();
    if settings.remote != previous.remote {
        let value = match settings.remote {
            RemoteImages::Visible => "visible",
            RemoteImages::Click => "click",
        };
        fields.push(("remote", Some(value)));
    }
    if settings.location != previous.location {
        let value = match settings.location {
            Location::Shared => "shared",
            Location::Assets => "assets",
        };
        fields.push(("location", Some(value)));
    }
    if settings.shared() != previous.shared() {
        let custom = settings.shared().filter(|dir| *dir != root.join("images"));
        fields.push(("directory", custom.and_then(Path::to_str)));
    }
    update(root, "images.ini", &fields)
}

pub(super) fn load_keys(root: &Path) -> Keymap {
    let text = fs::read_to_string(root.join("shortcuts.ini")).unwrap_or_default();
    shortcuts::parse(&text)
}

pub(super) fn reset_keys(root: &Path) -> Result<(), FileError> {
    let fields: Vec<_> = Binding::all()
        .iter()
        .map(|binding| (binding.name(), None))
        .collect();
    update(root, "shortcuts.ini", &fields)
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
    let custom = value.as_deref();
    update(root, "shortcuts.ini", &[(binding.name(), custom)])
}

// 只更新用户刚修改的字段，保留注释、其他配置和原文件的 BOM 与换行格式。
fn update(root: &Path, name: &str, fields: &[(&str, Option<&str>)]) -> Result<(), FileError> {
    fs::create_dir_all(root)?;
    let target = file::resolve(&root.join(name))?;
    let snapshot = match Snapshot::read(&target) {
        Ok(file) => Some(file),
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err.into()),
    };
    let (text, format) = snapshot
        .as_ref()
        .map(Snapshot::decode)
        .transpose()?
        .unwrap_or_default();
    let mut result = without_fields(&text, |key| fields.iter().any(|(field, _)| *field == key));
    if !result.is_empty() && !result.ends_with('\n') {
        result.push('\n');
    }
    for (key, value) in fields {
        if let Some(value) = value {
            result.push_str(key);
            result.push('=');
            result.push_str(value);
            result.push('\n');
        }
    }
    file::write(target, format.encode(&result), snapshot.as_ref())?;
    Ok(())
}

fn without_fields(text: &str, matches: impl Fn(&str) -> bool) -> String {
    text.split_inclusive('\n')
        .filter(|line| {
            !line
                .split_once('=')
                .is_some_and(|(key, _)| matches(key.trim()))
        })
        .collect()
}
