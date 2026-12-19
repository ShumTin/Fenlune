use cpui::{Key, Shortcut, TextScale};
use cpui_test::Role;
use fenlune::Edition;
use tempfile::tempdir;

use crate::app::shortcuts::Binding;

use super::{MIN, Page, SIZE, Target, panel, panel_at_scale};

#[test]
fn searching_for_copy_prefers_the_command_while_copy_version_finds_the_product() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    for (query, target, control) in [
        ("复制", Target::Binding(Binding::Copy), "修改复制快捷键"),
        ("复制版本号", Target::About, "复制版本号"),
        #[cfg(windows)]
        ("GitHub", Target::Project, "GitHub"),
    ] {
        h.shortcut(Shortcut::command('f'));
        h.type_text(query);
        h.settle();
        h.key(Key::Enter);
        h.settle();
        assert!(h.app.preferences.panel.highlighted(target), "{query}");
        h.get(Role::Button, control);
    }
    assert!(!root.path().join("settings.json").exists());
}

#[test]
fn about_centers_the_product_and_copies_only_the_running_version() {
    let root = tempdir().unwrap();
    for (scale, edition, label) in [
        (1., Edition::Portable, "便携版"),
        (1.25, Edition::Installed, "安装版"),
        (1.5, Edition::Portable, "便携版"),
        (2., Edition::Installed, "安装版"),
    ] {
        let mut h = panel_at_scale(root.path(), scale);
        h.app.edition = edition;
        h.click(Role::Button, "关于");
        h.settle();
        let logo = h.get(Role::Image, "Fenlune 应用图标");
        let title = h.get(Role::Label, "Fenlune");
        let version = h.get(Role::Label, env!("CARGO_PKG_VERSION"));
        let copy = h.get(Role::Button, "复制版本号");
        let bottom = h.get(Role::Button, "Lucide");
        assert!((logo.center().0 - title.center().0).abs() < 1.);
        assert!(logo.rect().bottom() < title.rect().y);
        assert!(title.rect().bottom() <= version.rect().y);
        assert!(version.rect().right() < copy.rect().x);
        assert!(bottom.rect().bottom() < SIZE.1);
        assert!(h.all(Role::Label).iter().any(|entry| {
            entry
                .name()
                .is_some_and(|name| name.starts_with(label) && name.contains(" · "))
        }));
        assert!(h.find(Role::Label, "Markdown 文件关联").is_none());
        let output = h.click(Role::Button, "复制版本号");
        assert_eq!(output.clipboard.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        h.settle();
        assert!(!root.path().join("settings.json").exists());
    }
}

#[test]
fn about_search_reveals_each_link_and_can_return_to_the_version_in_a_short_window() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.25));
    h.settle();
    for (query, target, link, address) in [
        #[cfg(windows)]
        (
            "项目主页",
            Target::Project,
            "GitHub",
            "https://github.com/ShumTin/Fenlune",
        ),
        ("CPUI", Target::Framework, "CPUI", "https://cpui.io/"),
        (
            "winc",
            Target::Syntax,
            "Winc",
            "https://github.com/DEEIX-AI/Winc",
        ),
        ("界面图标", Target::Icons, "Lucide", "https://lucide.dev/"),
    ] {
        h.shortcut(Shortcut::command('f'));
        h.type_text(query);
        h.settle();
        h.key(Key::Enter);
        h.settle();
        assert!(h.app.preferences.panel.page == Page::About);
        assert!(h.app.preferences.panel.highlighted(target));
        let button = h.get(Role::Button, link);
        assert_eq!(button.node.description(), Some(address));
        let rect = button.rect();
        assert!(
            rect.y > 40. && rect.bottom() <= MIN.1 && rect.right() < MIN.0,
            "{link} {rect:?}"
        );
    }
    h.shortcut(Shortcut::command('f'));
    h.type_text("版本号");
    h.settle();
    h.key(Key::Enter);
    h.settle();
    assert!(h.app.preferences.panel.highlighted(Target::About));
    let version = h.get(Role::Button, "复制版本号").rect();
    assert!(version.y > 40. && version.bottom() < MIN.1 && version.right() < MIN.0);
    #[cfg(windows)]
    assert!(h.get(Role::Button, "检查更新").rect().bottom() < MIN.1);
    assert!(!root.path().join("settings.json").exists());
}
