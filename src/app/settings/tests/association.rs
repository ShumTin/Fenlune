use cpui::{Key, Shortcut, TextScale};
use cpui_test::Role;
use fenlune::Edition;
use fenlune::integration::Status;
use tempfile::tempdir;

use super::{MIN, Page, panel};

#[test]
fn searching_for_md_reaches_the_correct_edition_and_cancel_keeps_the_registration() {
    let dir = tempdir().unwrap();
    for (edition, scale) in [
        (Edition::Portable, 1.5),
        (Edition::Installed, 2.),
        (Edition::Portable, 2.25),
    ] {
        for (status, action, confirm) in [
            (Status::Available, "登记打开方式…", "确认登记"),
            (Status::Registered, "取消登记…", "确认取消登记"),
            (
                Status::Other(r"D:\以前的位置\程序.exe".into()),
                "重新登记…",
                "重新登记",
            ),
            (Status::Incomplete, "修复登记…", "确认登记"),
        ] {
            let mut h = panel(dir.path());
            h.app.edition = edition;
            h.resize(MIN.0, MIN.1);
            h.ctx.set_text_scale(TextScale::Fixed(scale));
            h.shortcut(Shortcut::command('f'));
            h.type_text(".md");
            h.settle();
            h.get(Role::Button, "Markdown 文件关联");
            // 使用预置状态，只验收确认与取消路径，不能改动真实用户的打开方式。
            h.app.preferences.panel.association = Some(Ok(status.clone()));
            h.key(Key::Enter);
            h.settle();
            assert!(h.app.preferences.panel.page == Page::Files);
            let button = h.get(Role::Button, action).rect();
            if status == Status::Registered {
                let refresh = h.get(Role::Button, "刷新图标").rect();
                assert!(refresh.x > 0. && refresh.right() <= button.x);
                assert!(refresh.y > 40. && refresh.bottom() < MIN.1);
            } else {
                assert!(h.find(Role::Button, "刷新图标").is_none());
            }
            assert!(
                button.right() < MIN.0 && button.y > 40. && button.bottom() < MIN.1,
                "{edition:?} {scale} {action} {button:?}"
            );
            h.click(Role::Button, action);
            h.settle();
            let dialog = h.only(Role::Dialog);
            let (x, y) = dialog.center();
            assert!((x - MIN.0 / 2.).abs() < 2. && (y - MIN.1 / 2.).abs() < 2.);
            let bounds = dialog.rect();
            assert!(bounds.x >= 0. && bounds.right() <= MIN.0);
            assert!(bounds.y >= 0. && bounds.bottom() <= MIN.1);
            let rect = h.get(Role::Button, confirm).rect();
            assert!(
                rect.x > 0. && rect.right() < MIN.0 && rect.y > 0. && rect.bottom() < MIN.1,
                "{edition:?} {scale} {confirm} {rect:?}"
            );
            h.click(Role::Button, "取消");
            h.settle();
            assert!(h.find(Role::Button, confirm).is_none());
            h.click(Role::Button, action);
            h.settle();
            h.key(Key::Escape);
            h.settle();
            assert!(h.find(Role::Button, confirm).is_none());
            assert_eq!(h.app.preferences.panel.association, Some(Ok(status)));
            h.get(Role::Button, action);
            assert!(!dir.path().join("settings.json").exists());
        }
    }
}

#[test]
fn document_icon_search_and_refresh_handle_a_stale_install_record() {
    let dir = tempdir().unwrap();
    for query in ["刷新图标", "白纸图标"] {
        let mut h = panel(dir.path());
        h.app.edition = Edition::Installed;
        h.shortcut(Shortcut::command('f'));
        h.type_text(query);
        h.settle();
        h.get(Role::Button, "Markdown 文件关联");
        // 测试进程不是安装版。只在进入文件管理时预置旧状态，点击后必须重新核对。
        h.app.preferences.panel.association = Some(Ok(Status::Registered));
        h.key(Key::Enter);
        h.settle();
        h.click(Role::Button, "刷新图标");
        h.settle();
        h.get(Role::Button, "重试");
        assert!(h.find(Role::Button, "刷新图标").is_none());
        assert!(h.find(Role::Button, "确认取消登记").is_none());
        assert!(!dir.path().join("settings.json").exists());
    }
}
