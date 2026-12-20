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
        ("license", Target::License, "Apache-2.0"),
        ("品牌声明", Target::License, "Apache-2.0"),
        ("NOTICE", Target::License, "Apache-2.0"),
        ("第三方声明", Target::License, "Apache-2.0"),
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
    for (scale, edition) in [
        (1., Edition::Portable),
        (1.25, Edition::Installed),
        (1.5, Edition::Portable),
        (2., Edition::Installed),
    ] {
        let mut h = panel_at_scale(root.path(), scale);
        h.app.edition = edition;
        h.click(Role::Button, "关于");
        h.settle();
        let logo = h.get(Role::Image, "Fenlune 应用图标");
        let title = h.get(Role::Label, "Fenlune");
        let version = h.get(Role::Label, env!("CARGO_PKG_VERSION"));
        let copy = h.get(Role::Button, "复制版本号");
        let bottom = h.get(Role::Button, "Apache-2.0");
        assert!(h.find(Role::Button, "Winc").is_none());
        assert!(h.find(Role::Label, "公式解析与代码高亮").is_none());
        assert!(h.get(Role::Button, "Lucide").rect().bottom() < bottom.rect().y);
        assert!((logo.center().0 - title.center().0).abs() < 1.);
        assert!(logo.rect().bottom() < title.rect().y);
        assert!(title.rect().bottom() <= version.rect().y);
        assert!(version.rect().right() < copy.rect().x);
        assert!(bottom.rect().bottom() < SIZE.1);
        #[cfg(all(windows, target_arch = "x86_64"))]
        h.get(Role::Label, "Windows x64");
        assert!(h.all(Role::Label).iter().all(|entry| {
            let name = entry.name().unwrap_or_default();
            !name.contains("安装版") && !name.contains("便携版")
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
        ("界面图标", Target::Icons, "Lucide", "https://lucide.dev/"),
        (
            "开源许可",
            Target::License,
            "Apache-2.0",
            "查看 Apache License 2.0 全文、品牌声明和第三方声明",
        ),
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

#[test]
fn fenlune_license_is_read_only_offline_and_returns_focus_to_about() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.25));
    h.settle();
    h.shortcut(Shortcut::command('f'));
    h.type_text("winc");
    h.settle();
    h.get(Role::Label, "没有找到匹配的设置或快捷键");
    h.shortcut(Shortcut::command('f'));
    h.type_text("Apache");
    h.settle();
    h.key(Key::Enter);
    h.settle();
    let trigger = h.get(Role::Button, "Apache-2.0").id;
    h.click(Role::Button, "Apache-2.0");
    h.settle();
    let dialog = h.get(Role::Dialog, "Fenlune 开源许可");
    let rect = dialog.rect();
    assert!(rect.y >= 0. && rect.bottom() <= MIN.1, "{rect:?}");
    assert!((dialog.center().0 - MIN.0 / 2.).abs() < 2.);
    assert!((dialog.center().1 - MIN.1 / 2.).abs() < 2.);
    let title = "Apache License 2.0 全文";
    let field = h.get(Role::MultilineTextInput, title);
    let close = h.get(Role::Button, "关闭").rect();
    assert!(field.rect().bottom() <= close.y && close.bottom() <= MIN.1);
    assert!(h.app.preferences.panel.opening.is_none());
    h.click(Role::MultilineTextInput, title);
    h.shortcut(Shortcut::command('a'));
    h.type_text("不能修改");
    h.settle();
    let output = h.shortcut(Shortcut::command('c'));
    let text = output.clipboard.as_deref().unwrap();
    assert_eq!(text, include_str!("../../../../LICENSE"));
    assert!(text.contains("Apache License") && text.contains("END OF TERMS AND CONDITIONS"));
    assert!(!text.contains("Lucide") && !text.contains("Feather"));
    h.key(Key::Escape);
    h.settle();
    assert!(h.find(Role::Dialog, "Fenlune 开源许可").is_none());
    assert!(!h.output().close_window);
    assert_eq!(h.focused().map(|entry| entry.id), Some(trigger));
    assert!(h.app.preferences.panel.license.is_none());

    h.key(Key::Enter);
    h.settle();
    h.get(Role::Dialog, "Fenlune 开源许可");
    h.click(Role::Button, "关闭");
    h.settle();
    assert!(h.find(Role::Dialog, "Fenlune 开源许可").is_none());
    assert_eq!(h.focused().map(|entry| entry.id), Some(trigger));
    assert!(!root.path().join("settings.json").exists());
}

#[test]
fn brand_notice_is_read_only_and_fits_the_smallest_window_at_large_text_scale() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.25));
    h.settle();
    h.shortcut(Shortcut::command('f'));
    h.type_text("修改版");
    h.settle();
    h.key(Key::Enter);
    h.settle();
    let trigger = h.get(Role::Button, "Apache-2.0").id;
    h.click(Role::Button, "Apache-2.0");
    h.settle();
    let first = h.get(Role::RadioButton, "Fenlune").rect();
    let middle = h.get(Role::RadioButton, "品牌声明").rect();
    let last = h.get(Role::RadioButton, "第三方声明").rect();
    assert!(first.x >= 0. && first.right() <= middle.x);
    assert!(middle.right() <= last.x && last.right() <= MIN.0);
    h.click(Role::RadioButton, "品牌声明");
    h.settle();
    let title = "Fenlune 名称与应用图标声明";
    let field = h.get(Role::MultilineTextInput, title).rect();
    let close = h.get(Role::Button, "关闭").rect();
    assert!(middle.bottom() <= field.y && field.bottom() <= close.y && close.bottom() <= MIN.1);
    h.click(Role::MultilineTextInput, title);
    h.shortcut(Shortcut::command('a'));
    h.type_text("不能修改");
    h.settle();
    let output = h.shortcut(Shortcut::command('c'));
    assert_eq!(
        output.clipboard.as_deref(),
        Some(include_str!("../../../../NOTICE"))
    );
    h.click(Role::RadioButton, "第三方声明");
    h.settle();
    h.get(Role::MultilineTextInput, "第三方组件清单和许可全文");
    assert!(h.find(Role::MultilineTextInput, title).is_none());
    h.click(Role::Button, "关闭");
    h.settle();
    assert_eq!(h.focused().map(|entry| entry.id), Some(trigger));
    h.key(Key::Enter);
    h.settle();
    h.get(Role::MultilineTextInput, "Apache License 2.0 全文");
    assert!(!root.path().join("settings.json").exists());
}

#[test]
fn bundled_notices_are_copyable_and_separate_from_the_project_license() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    h.click(Role::Button, "关于");
    h.settle();
    h.click(Role::Button, "Apache-2.0");
    h.settle();
    h.click(Role::RadioButton, "第三方声明");
    h.settle();
    let title = "第三方组件清单和许可全文";
    assert!(
        h.find(Role::MultilineTextInput, "Apache License 2.0 全文")
            .is_none()
    );
    h.click(Role::MultilineTextInput, title);
    h.shortcut(Shortcut::command('a'));
    h.type_text("不能修改");
    h.settle();
    let output = h.shortcut(Shortcut::command('c'));
    let text = output.clipboard.as_deref().unwrap();
    assert!(text.starts_with("Fenlune  ·  第三方组件清单和许可文本"));
    assert!(text.contains("cpui ") && text.contains("winc-syntax "));
    assert!(
        text.contains(
            include_str!("../../../style/icon/LICENSE")
                .replace("\r\n", "\n")
                .trim()
        )
    );
    h.click(Role::RadioButton, "Fenlune");
    h.settle();
    assert!(h.find(Role::MultilineTextInput, title).is_none());
    h.click(Role::MultilineTextInput, "Apache License 2.0 全文");
    h.shortcut(Shortcut::command('a'));
    let output = h.shortcut(Shortcut::command('c'));
    assert_eq!(
        output.clipboard.as_deref(),
        Some(include_str!("../../../../LICENSE"))
    );
    h.key(Key::Escape);
    h.settle();
    assert!(h.app.preferences.panel.license.is_none());
    assert!(!root.path().join("settings.json").exists());
}
