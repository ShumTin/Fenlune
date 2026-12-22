use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use cpui::Appearance;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::document::images::{Location, RemoteImages};
use crate::editor::{EditorSettings, View};
use crate::file::trash::DeleteMethod;
use crate::file::{self, FileError, Snapshot, json};
use crate::style::{BodyWidth, LineSpacing};

use super::versions;
use super::window::Geometry;

#[cfg(test)]
mod tests;

pub(crate) const NAME: &str = "settings.json";
pub(crate) const RECENT_LIMIT: usize = 20;
const VERSION: u32 = 1;
pub(super) const MIN_FONT: i32 = 12;
pub(super) const MAX_FONT: i32 = 24;
pub(super) const DEFAULT_FONT: i32 = 16;

#[derive(Serialize, Deserialize)]
#[serde(remote = "Appearance", rename_all = "lowercase")]
enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Folders {
    pub collapsed: bool,
    pub roots: Vec<Root>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Root {
    pub path: PathBuf,
    #[serde(default)]
    pub expanded: Vec<PathBuf>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Config {
    version: u32,
    #[serde(with = "Theme")]
    pub theme: Appearance,
    pub interface_font: String,
    pub body_font: String,
    pub mono_font: String,
    pub font_size: i32,
    pub wheel_zoom: bool,
    pub default_view: View,
    pub show_file_title: bool,
    pub body_width: BodyWidth,
    pub line_spacing: LineSpacing,
    pub auto_pair: bool,
    pub continue_lists: bool,
    pub image_location: Location,
    pub image_directory: Option<PathBuf>,
    pub remote_images: RemoteImages,
    pub delete_method: DeleteMethod,
    pub confirm_delete: bool,
    pub trash_directory: Option<PathBuf>,
    pub history: versions::Settings,
    pub auto_update: bool,
    pub hide_default_prompt: bool,
    pub shortcuts: BTreeMap<String, String>,
    pub recent: Vec<PathBuf>,
    pub folders: Folders,
    pub window: Option<Geometry>,
    // 读写已知设置时保留其他版本增加的字段。
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}

impl Default for Config {
    fn default() -> Self {
        let editor = EditorSettings::default();
        Self {
            version: VERSION,
            theme: Appearance::System,
            interface_font: String::new(),
            body_font: String::new(),
            mono_font: String::new(),
            font_size: DEFAULT_FONT,
            wheel_zoom: false,
            default_view: editor.default_view,
            show_file_title: editor.show_file_title,
            body_width: editor.layout.width,
            line_spacing: editor.layout.spacing,
            auto_pair: editor.auto_pair,
            continue_lists: editor.continue_lists,
            image_location: Location::default(),
            image_directory: None,
            remote_images: RemoteImages::default(),
            delete_method: DeleteMethod::default(),
            confirm_delete: true,
            trash_directory: None,
            history: versions::Settings::default(),
            auto_update: true,
            hide_default_prompt: false,
            shortcuts: BTreeMap::new(),
            recent: Vec::new(),
            folders: Folders::default(),
            window: None,
            extra: BTreeMap::new(),
        }
    }
}

pub(crate) fn valid_family(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && !name.contains(['/', '\\', ':'])
        && !name.contains(char::is_control)
}

impl Folders {
    fn validate(&mut self) {
        let mut seen = BTreeSet::new();
        self.roots.retain_mut(|root| {
            if !file::local_path(&root.path)
                || !valid_path(&root.path)
                || !seen.insert(root.path.clone())
            {
                return false;
            }
            // 只接受当前根目录和它下面的相对路径，目录读取时还会逐层核对实际子项。
            root.expanded.retain(|path| {
                path == Path::new(".")
                    || (valid_path(path)
                        && path.components().all(|c| matches!(c, Component::Normal(_))))
            });
            true
        });
    }
}

pub(crate) fn valid_path(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|s| !s.is_empty() && !s.contains(['\0', '\r', '\n']))
}

fn read(path: &Path) -> Result<(Config, Option<Snapshot>), FileError> {
    let Some((mut config, disk)) = json::read::<Config>(path)? else {
        return Ok((Config::default(), None));
    };
    if config.version != VERSION {
        return Err(json::invalid("此版本不支持当前配置格式，已保留原文件。"));
    }
    config.folders.validate();
    Ok((config, Some(disk)))
}

pub(crate) struct Loaded {
    pub config: Config,
    pub warning: Option<FileError>,
}

pub(crate) fn load(root: &Path) -> Loaded {
    match read(&root.join(NAME)) {
        Ok((config, _)) => Loaded {
            config,
            warning: None,
        },
        // 无法确认已有联网偏好时，暂停自动检查更新和自动加载网络图片。
        Err(err) => Loaded {
            config: Config {
                auto_update: false,
                remote_images: RemoteImages::Click,
                ..Config::default()
            },
            warning: Some(err),
        },
    }
}

// 设置窗口、侧栏和退出流程各自只提交实际修改的字段。持久化之前重新读取最新版本。
pub(crate) fn update(root: &Path, edit: impl FnOnce(&mut Config)) -> Result<(), FileError> {
    fs::create_dir_all(root)?;
    let path = root.join(NAME);
    let (mut config, original) = read(&path)?;
    edit(&mut config);
    json::save(&path, &config, original.as_ref())
}

#[cfg(test)]
pub(crate) fn seed(root: &Path, data: Value) {
    fs::write(root.join(NAME), serde_json::to_vec(&data).unwrap()).unwrap();
}

#[cfg(test)]
pub(crate) fn saved(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(root.join(NAME)).unwrap()).unwrap()
}
