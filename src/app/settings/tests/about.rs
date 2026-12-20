use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use fenlune::Edition;
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::app::shortcuts::Binding;
use crate::tests::SettledInput;

use super::{
    MIN, Page, SIZE, Target, assert_centered, minimum_window, panel, panel_at_scale,
    search_settings,
};

#[test]
fn searching_for_copy_prefers_the_command_while_copy_version_finds_the_product() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    for (query, target, control) in [
        ("复制", Target::Binding(Binding::Copy), "修改复制快捷键"),
        ("复制版本号", Target::About, "复制版本号"),
        ("license", Target::License, "Apache-2.0"),
        ("品牌声明", Target::License, "Apache-2.0"),
        ("修改版", Target::License, "Apache-2.0"),
        ("NOTICE", Target::License, "Apache-2.0"),
        ("第三方声明", Target::License, "Apache-2.0"),
        #[cfg(windows)]
        ("GitHub", Target::Project, "GitHub"),
    ] {
        search_settings(&mut h, query);
        h.key_and_settle(Key::Enter);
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
        h.click_and_settle(Role::Button, "关于");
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
    minimum_window(&mut h, 2.25);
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
        search_settings(&mut h, query);
        h.key_and_settle(Key::Enter);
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
    search_settings(&mut h, "版本号");
    h.key_and_settle(Key::Enter);
    assert!(h.app.preferences.panel.highlighted(Target::About));
    let version = h.get(Role::Button, "复制版本号").rect();
    assert!(version.y > 40. && version.bottom() < MIN.1 && version.right() < MIN.0);
    #[cfg(windows)]
    assert!(h.get(Role::Button, "检查更新").rect().bottom() < MIN.1);
    assert!(!root.path().join("settings.json").exists());
}

#[track_caller]
fn copy_read_only_notice(h: &mut Harness<Fenlune>, title: &str) -> String {
    h.click(Role::MultilineTextInput, title);
    h.shortcut(Shortcut::command('a'));
    h.type_and_settle("不能修改");
    h.shortcut(Shortcut::command('c')).clipboard.unwrap()
}

#[test]
fn license_and_brand_notice_are_read_only_and_restore_focus_in_a_small_window() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    minimum_window(&mut h, 2.25);
    search_settings(&mut h, "winc");
    h.get(Role::Label, "没有找到匹配的设置或快捷键");
    search_settings(&mut h, "Apache");
    h.key_and_settle(Key::Enter);
    let trigger = h.get(Role::Button, "Apache-2.0").id;
    h.click_and_settle(Role::Button, "Apache-2.0");
    assert_centered(&h.get(Role::Dialog, "Fenlune 开源许可"));
    let title = "Apache License 2.0 全文";
    let field = h.get(Role::MultilineTextInput, title);
    let close = h.get(Role::Button, "关闭").rect();
    assert!(field.rect().bottom() <= close.y && close.bottom() <= MIN.1);
    assert!(h.app.preferences.panel.opening.is_none());
    let text = copy_read_only_notice(&mut h, title);
    assert_eq!(text, include_str!("../../../../LICENSE"));
    assert!(text.contains("Apache License") && text.contains("END OF TERMS AND CONDITIONS"));
    assert!(!text.contains("Lucide") && !text.contains("Feather"));
    h.key_and_settle(Key::Escape);
    assert!(h.find(Role::Dialog, "Fenlune 开源许可").is_none());
    assert!(!h.output().close_window);
    assert_eq!(h.focused().map(|entry| entry.id), Some(trigger));
    assert!(h.app.preferences.panel.license.is_none());

    h.key_and_settle(Key::Enter);
    h.get(Role::Dialog, "Fenlune 开源许可");
    let first = h.get(Role::RadioButton, "Fenlune").rect();
    let middle = h.get(Role::RadioButton, "品牌声明").rect();
    let last = h.get(Role::RadioButton, "第三方声明").rect();
    assert!(first.x >= 0. && first.right() <= middle.x);
    assert!(middle.right() <= last.x && last.right() <= MIN.0);
    h.click_and_settle(Role::RadioButton, "品牌声明");
    let title = "Fenlune 名称与应用图标声明";
    let field = h.get(Role::MultilineTextInput, title).rect();
    let close = h.get(Role::Button, "关闭").rect();
    assert!(middle.bottom() <= field.y && field.bottom() <= close.y && close.bottom() <= MIN.1);
    assert_eq!(
        copy_read_only_notice(&mut h, title),
        include_str!("../../../../NOTICE")
    );
    h.click_and_settle(Role::RadioButton, "第三方声明");
    h.get(Role::MultilineTextInput, "第三方组件清单和许可全文");
    assert!(h.find(Role::MultilineTextInput, title).is_none());
    h.click_and_settle(Role::Button, "关闭");
    assert!(h.find(Role::Dialog, "Fenlune 开源许可").is_none());
    assert_eq!(h.focused().map(|entry| entry.id), Some(trigger));
    h.key_and_settle(Key::Enter);
    h.get(Role::MultilineTextInput, "Apache License 2.0 全文");
    assert!(!root.path().join("settings.json").exists());
}

#[test]
fn bundled_notices_are_copyable_and_separate_from_the_project_license() {
    let root = tempdir().unwrap();
    let mut h = panel(root.path());
    h.click_and_settle(Role::Button, "关于");
    h.click_and_settle(Role::Button, "Apache-2.0");
    h.click_and_settle(Role::RadioButton, "第三方声明");
    let title = "第三方组件清单和许可全文";
    assert!(
        h.find(Role::MultilineTextInput, "Apache License 2.0 全文")
            .is_none()
    );
    let text = copy_read_only_notice(&mut h, title);
    assert!(text.starts_with("Fenlune  ·  第三方组件清单和许可文本"));
    assert!(text.contains("cpui ") && text.contains("winc-syntax "));
    assert!(
        text.contains(
            include_str!("../../../style/icon/LICENSE")
                .replace("\r\n", "\n")
                .trim()
        )
    );
    h.click_and_settle(Role::RadioButton, "Fenlune");
    assert!(h.find(Role::MultilineTextInput, title).is_none());
    assert_eq!(
        copy_read_only_notice(&mut h, "Apache License 2.0 全文"),
        include_str!("../../../../LICENSE")
    );
    h.key_and_settle(Key::Escape);
    assert!(h.app.preferences.panel.license.is_none());
    assert!(!root.path().join("settings.json").exists());
}
