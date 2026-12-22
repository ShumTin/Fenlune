use std::fs;
use std::time::{Duration, Instant};

use cpui::accesskit::Toggled;
use cpui_test::Role;
use tempfile::tempdir;

use crate::file::trash::DeleteMethod;
use crate::tests::SettledInput;

use super::{Target, panel, search_settings, select_option};

#[test]
fn opening_a_missing_trash_directory_reports_the_path_and_allows_retry() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    let missing = root.path().join("已移走");
    h.app.tabs.trash.directory = Some(missing.clone());
    h.click_and_settle(Role::Button, "文件与链接");
    let button = "打开回收站目录";
    assert!(!missing.exists());
    h.click(Role::Button, button);
    let deadline = Instant::now() + Duration::from_secs(5);
    let message = format!("目录尚未创建或无法访问。\n{}", missing.display());
    while h.find(Role::Status, &message).is_none() {
        assert!(Instant::now() < deadline, "未显示目录打开失败提示");
        h.frame();
        std::thread::yield_now();
    }
    assert!(!h.get(Role::Button, button).node.is_disabled());
    assert!(!missing.exists());
    assert!(!root.path().join("settings.json").exists());
}

#[test]
fn trash_directory_is_ready_on_first_launch_and_changes_do_not_migrate_files() {
    let root = tempdir().unwrap();
    let data = root.path().join("Fenlune");
    let default = data.join("trash");
    let config = data.join("settings.json");
    let chosen = root.path().join("自定义 = 目录");
    fs::create_dir(&chosen).unwrap();
    let mut h = panel(&data);
    assert!(default.is_dir());
    assert!(!config.exists());
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::System);
    assert_eq!(h.app.tabs.trash.directory.as_ref(), Some(&default));
    fs::write(default.join("旧文.md"), "旧文").unwrap();
    fs::write(&config, r#"{"font_size":17,"extra":1}"#).unwrap();
    search_settings(&mut h, "trash");
    h.get(Role::Button, "删除方式");
    h.click_and_settle(Role::Button, "Fenlune 回收站目录");
    assert!(h.app.preferences.panel.highlighted(Target::TrashDirectory));
    h.click(Role::Button, "更改目录…");
    h.pick_and_settle(vec![]);
    h.click(Role::Button, "更改目录…");
    h.pick_and_settle(vec![root.path().join("不存在")]);
    assert_eq!(h.app.tabs.trash.directory.as_ref(), Some(&default));
    h.click(Role::Button, "更改目录…");
    h.pick_and_settle(vec![chosen.clone()]);
    assert_eq!(h.app.tabs.trash.directory.as_ref(), Some(&chosen));
    assert_eq!(
        h.app.tabs.images.shared(),
        Some(data.join("images").as_path())
    );
    assert_eq!(
        h.click(Role::Button, "复制回收站路径").clipboard.as_deref(),
        chosen.to_str()
    );
    select_option(&mut h, "删除方式", "移至 Fenlune 回收站");
    let saved = crate::app::config::saved(&data);
    assert_eq!(saved["extra"], 1);
    assert_eq!(saved["font_size"], 17);
    assert_eq!(saved["delete_method"], "fenlune");
    assert_eq!(saved["trash_directory"], serde_json::json!(chosen));
    fs::write(chosen.join("自存.md"), "自存").unwrap();
    let mut h = panel(&data);
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::Fenlune);
    assert_eq!(h.app.tabs.trash.directory.as_ref(), Some(&chosen));
    h.click_and_settle(Role::Button, "文件与链接");
    assert!(h.find(Role::Button, "恢复默认回收站目录").is_none());
    select_option(&mut h, "删除方式", "永久删除");
    assert_eq!(panel(&data).app.tabs.trash.method, DeleteMethod::Permanent);
    h.click_and_settle(Role::Button, "恢复文件与链接默认值");
    let restored = panel(&data);
    assert_eq!(restored.app.tabs.trash.method, DeleteMethod::System);
    assert_eq!(restored.app.tabs.trash.directory.as_ref(), Some(&default));
    assert_eq!(restored.app.preferences.look.font_size, 17);
    assert_eq!(crate::app::config::saved(&data)["extra"], 1);
    assert!(crate::app::config::saved(&data)["trash_directory"].is_null());
    assert_eq!(fs::read_to_string(default.join("旧文.md")).unwrap(), "旧文");
    assert_eq!(fs::read_to_string(chosen.join("自存.md")).unwrap(), "自存");
    assert_eq!(default.read_dir().unwrap().count(), 1);
    assert_eq!(chosen.read_dir().unwrap().count(), 1);
}

#[test]
fn confirmation_can_be_re_enabled_but_permanent_deletion_always_prompts() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.click_and_settle(Role::Button, "文件与链接");
    assert!(h.app.tabs.trash.requires_confirmation());
    h.click_and_settle(Role::Switch, "删除前确认");
    assert!(!h.app.tabs.trash.requires_confirmation());
    assert!(!panel(dir.path()).app.tabs.trash.confirm);
    assert_eq!(
        crate::app::config::saved(dir.path())["confirm_delete"],
        false
    );
    select_option(&mut h, "删除方式", "永久删除");
    let toggle = h.get(Role::Switch, "删除前确认");
    assert!(toggle.node.is_disabled());
    assert_eq!(toggle.node.toggled(), Some(Toggled::True));
    assert!(panel(dir.path()).app.tabs.trash.requires_confirmation());
    select_option(&mut h, "删除方式", "移至系统回收站");
    assert!(!h.app.tabs.trash.requires_confirmation());
    h.click_and_settle(Role::Switch, "删除前确认");
    assert!(panel(dir.path()).app.tabs.trash.confirm);
    assert_eq!(
        crate::app::config::saved(dir.path())["confirm_delete"],
        true
    );
}

#[test]
fn unusable_data_directory_or_config_does_not_redirect_trash_or_change_preferences() {
    let root = tempdir().unwrap();
    let path = root.path().join("trash");
    fs::write(&path, "同名文件").unwrap();
    let config = root.path().join("settings.json");
    fs::write(&config, [255, 254]).unwrap();
    let mut h = panel(root.path());
    assert_eq!(h.app.tabs.trash.directory, None);
    h.click_and_settle(Role::Button, "文件与链接");
    select_option(&mut h, "删除方式", "永久删除");
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::System);
    assert_eq!(fs::read(&config).unwrap(), [255, 254]);
    assert_eq!(fs::read_to_string(path).unwrap(), "同名文件");
    crate::app::config::seed(
        root.path(),
        serde_json::json!({"trash_directory":"../相对路径"}),
    );
    let h = panel(root.path());
    assert_eq!(h.app.tabs.trash.directory, None);
    assert_eq!(h.app.tabs.trash.method, DeleteMethod::System);
}
