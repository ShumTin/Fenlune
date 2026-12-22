use cpui::{Key, TextScale};
use cpui_test::Role;
use fenlune::Edition;
use fenlune::integration::Status;
use tempfile::tempdir;

use super::{MIN, Page, assert_centered, panel, search_settings};
use crate::tests::SettledInput;

#[test]
fn searching_for_md_reaches_the_correct_edition_and_cancel_keeps_the_registration() {
    let dir = tempdir().unwrap();
    for (edition, scale) in [
        (Edition::Portable, 1.5),
        (Edition::Installed, 2.),
        (Edition::Portable, 2.25),
    ] {
        let mut h = panel(dir.path());
        h.app.edition = edition;
        h.resize(MIN.0, MIN.1);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        search_settings(&mut h, ".md");
        h.get(Role::Button, "Markdown 文件关联");
        // 每个窗口只搜索一次，复用同一页切换模拟登记，不操作真实打开方式。
        h.app.preferences.panel.association = Some(Ok(Status::Available));
        h.key(Key::Enter);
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
            h.app.preferences.panel.association = Some(Ok(status.clone()));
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
            h.click_and_settle(Role::Button, action);
            assert_centered(&h.only(Role::Dialog));
            let rect = h.get(Role::Button, confirm).rect();
            assert!(
                rect.x > 0. && rect.right() < MIN.0 && rect.y > 0. && rect.bottom() < MIN.1,
                "{edition:?} {scale} {confirm} {rect:?}"
            );
            match edition {
                Edition::Installed => h.click(Role::Button, "取消"),
                Edition::Portable => h.key(Key::Escape),
            };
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
        search_settings(&mut h, query);
        h.get(Role::Button, "Markdown 文件关联");
        // 测试进程不是安装版。只在进入文件与链接时预置旧状态，点击后必须重新核对。
        h.app.preferences.panel.association = Some(Ok(Status::Registered));
        h.key_and_settle(Key::Enter);
        h.click_and_settle(Role::Button, "刷新图标");
        h.get(Role::Button, "重试");
        assert!(h.find(Role::Button, "刷新图标").is_none());
        assert!(h.find(Role::Button, "确认取消登记").is_none());
        assert!(!dir.path().join("settings.json").exists());
    }
}
