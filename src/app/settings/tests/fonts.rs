use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use cpui::{Key, Shortcut, TextScale};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style::Families;
use crate::tests::{draft, select_view};

use super::{Look, MIN, panel};

fn choose(h: &mut Harness<Fenlune>, name: &str, value: &str) {
    h.click(Role::Button, name);
    h.settle();
    h.click(Role::TextInput, "搜索本机字体");
    h.type_text(value);
    let until = Instant::now() + Duration::from_secs(15);
    while h.find(Role::Button, value).is_none() && Instant::now() < until {
        thread::sleep(Duration::from_millis(5));
        h.settle();
    }
    h.click(Role::Button, value);
    h.settle();
    assert!(h.find(Role::TextInput, "搜索本机字体").is_none());
}

fn names() -> [&'static str; 3] {
    let fonts = cpui_render::installed_fonts();
    let mut normal = fonts.iter().filter(|f| !f.monospaced && f.name.is_ascii());
    let mono = fonts
        .iter()
        .find(|f| f.monospaced && f.name.is_ascii())
        .unwrap();
    [
        &normal.next().unwrap().name,
        &normal.next().unwrap().name,
        &mono.name,
    ]
}

fn settings(root: &Path) -> Families {
    super::super::store::load(root).0.fonts
}

fn caret_x(h: &mut Harness<Fenlune>) -> f32 {
    h.settle().ime_area.expect("编辑光标应保持可见").x
}

#[test]
fn body_and_interface_fonts_reposition_the_caret_only_when_inherited() {
    let source = "iiiiiiiiiiiiiiiiiiii";
    let mut h = draft(source);
    h.app.preferences.look.fonts.interface = "Arial".into();
    let inherited = caret_x(&mut h);
    h.app.preferences.look.fonts.body = "Consolas".into();
    let wide = caret_x(&mut h);
    assert!(wide > inherited + 50., "{wide} {inherited}");
    h.app.preferences.look.fonts.interface = "Times New Roman".into();
    assert_eq!(caret_x(&mut h), wide);
    h.app.preferences.look.fonts.body.clear();
    assert!(caret_x(&mut h) < wide - 40.);
    assert_eq!(h.app.tabs.current().document.source, source);
}

#[test]
fn source_caret_tracks_the_mono_family_and_tab_stops_without_rewriting_text() {
    let source = "\tiiiiiiiiiiiiiiiiiiii";
    let mut h = draft(source);
    select_view(&mut h, "源码视图");
    h.app.preferences.look.fonts.mono = "Consolas".into();
    h.app.tabs.editing.indent = 2;
    let narrow = caret_x(&mut h);
    h.app.tabs.editing.indent = 6;
    let wide = caret_x(&mut h);
    assert!(wide > narrow + 24., "{wide} {narrow}");
    h.app.preferences.look.fonts.body = "Arial".into();
    assert_eq!(caret_x(&mut h), wide);
    h.app.preferences.look.fonts.mono = "Courier New".into();
    assert!((caret_x(&mut h) - wide).abs() > 5.);
    assert_eq!(h.app.tabs.current().document.source, source);
}

#[test]
fn separate_families_round_trip_and_can_be_reset_together_or_individually() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let ini = root.join("settings.ini");
    fs::write(&ini, "\u{feff}# 保留\r\nother=42\r\n").unwrap();
    let [interface, body, mono] = names();
    let mut h = panel(root);
    choose(&mut h, "选择正文字体", body);
    choose(&mut h, "选择等宽字体", mono);
    choose(&mut h, "选择界面字体", interface);
    let mut h = panel(root);
    assert_eq!(
        h.app.preferences.look.fonts,
        Families {
            interface: interface.into(),
            body: body.into(),
            mono: mono.into()
        }
    );
    h.click(Role::Button, "选择正文字体");
    h.settle();
    h.click(Role::Button, "跟随界面字体");
    h.settle();
    let saved = settings(root);
    assert_eq!(saved.body, "");
    assert_eq!(saved.mono, mono);
    assert_eq!(saved.interface, interface);
    h.click(Role::Button, "恢复常规默认值");
    h.settle();
    assert_eq!(settings(root), Families::default());
    assert_eq!(
        fs::read_to_string(ini).unwrap(),
        "\u{feff}# 保留\r\nother=42\r\n"
    );
}

#[test]
fn picker_can_close_without_saving_and_failed_save_keeps_previous_value() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut h = panel(root);
    h.click(Role::Button, "选择界面字体");
    h.settle();
    h.key(Key::Escape);
    h.settle();
    assert!(h.find(Role::TextInput, "搜索本机字体").is_none());
    assert!(!root.join("settings.ini").exists());
    fs::create_dir(root.join("settings.ini")).unwrap();
    choose(&mut h, "选择正文字体", names()[1]);
    assert_eq!(h.app.preferences.look, Look::default());
}

#[test]
fn picker_and_sliders_remain_reachable_at_minimum_window_size() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("settings.ini"), "interface_font=C:\\fonts\\bad.ttf\nbody_font=不存在的字体\nfont_size=23\nindent_width=7\nuse_tabs=true\n").unwrap();
    assert!(settings(root).interface.is_empty());
    let mut h = panel(root);
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    for title in ["正文字体", "等宽字体", "界面字体", "正文字号", "制表符宽度"]
    {
        h.shortcut(Shortcut::command('f'));
        h.type_text(title);
        h.settle();
        h.click(Role::Button, title);
        h.settle();
        if title.ends_with("字体") {
            h.click(Role::Button, &format!("选择{title}"));
            h.settle();
            let input = h.get(Role::TextInput, "搜索本机字体").rect();
            assert!(
                input.y >= 0. && input.right() <= MIN.0 && input.bottom() < MIN.1,
                "{input:?}"
            );
            h.click(Role::Button, "关闭字体选择");
        } else {
            h.click(Role::Button, &format!("恢复默认{title}"));
        }
        h.settle();
    }
    assert_eq!(h.app.preferences.look.font_size, 16);
    assert_eq!(h.app.tabs.editing.indent, crate::editor::DEFAULT_INDENT);
    assert!(h.app.tabs.editing.use_tabs);
}
