use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use cpui::{App, Color, Font, Key, Shortcut, TextScale, Ui};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::style::{Families, body_font};
use crate::tests::{draft, select_view};

use super::super::Preferences;
use super::{Look, MIN, panel};

#[derive(Default)]
struct FontRows(Preferences);

impl App for FontRows {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.sync_fonts(ui);
        // 三行位置和内容恒定，不能靠布局变化触发重绘。
        ui.canvas(320, 144).paint(|p| {
            for (index, font) in [Font::ui(24.), body_font(24.), Font::mono(24.)]
                .into_iter()
                .enumerate()
            {
                p.text(
                    font,
                    (6., index as f32 * 48. + 5.),
                    "Fenlune Wi 0123",
                    Color::hex(0),
                );
            }
        });
    }
}

fn pixels(h: &mut Harness<FontRows>) -> [Vec<u32>; 3] {
    h.settle();
    let rows = &h.snapshot().pixels;
    let size = rows.len() / 3;
    std::array::from_fn(|i| rows[i * size..(i + 1) * size].to_vec())
}

#[test]
fn changing_a_family_repaints_only_its_glyphs_even_with_fixed_geometry() {
    let mut h = Harness::with(Setup::new().size(320, 144), FontRows::default());
    h.app.0.look.fonts = Families {
        interface: "Arial".into(),
        body: "Consolas".into(),
        mono: "Courier New".into(),
    };
    let first = pixels(&mut h);
    h.app.0.look.fonts.interface = "Times New Roman".into();
    let second = pixels(&mut h);
    assert!(first[0] != second[0], "界面文字没有刷新");
    assert!(first[1..] == second[1..]);
    h.app.0.look.fonts.body.clear();
    let third = pixels(&mut h);
    assert!(
        second[1] != third[1] && third[1] == third[0],
        "正文未跟随界面"
    );
    assert!(second[0] == third[0] && second[2] == third[2]);
    h.app.0.look.fonts.mono = "Consolas".into();
    let last = pixels(&mut h);
    assert!(third[2] != last[2], "等宽文字没有刷新");
    assert!(third[..2] == last[..2]);
}

fn choose(h: &mut Harness<Fenlune>, name: &str, value: &str) {
    choose_by_search(h, name, value, value);
}

fn choose_by_search(h: &mut Harness<Fenlune>, name: &str, query: &str, value: &str) {
    h.click(Role::Button, name);
    h.settle();
    h.click(Role::TextInput, "搜索本机字体");
    h.type_text(query);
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

#[test]
fn picker_finds_an_alias_but_saves_the_family_name() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    let (family, alias) = cpui_render::installed_fonts()
        .iter()
        .filter(|font| super::super::store::valid_family(&font.name))
        .find_map(|font| {
            font.aliases
                .iter()
                .find(|alias| !font.name.to_lowercase().contains(&alias.to_lowercase()))
                .map(|alias| (&font.name, alias))
        })
        .expect("本机应有具备其他名称的字体");
    choose_by_search(&mut h, "选择界面字体", alias, family);
    assert_eq!(settings(dir.path()).interface, *family);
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
fn right_to_left_body_keeps_the_logical_end_on_the_left_after_switching_fonts() {
    let text = "שלום עולם";
    let mut h = draft(text);
    for family in ["Arial", "Times New Roman"] {
        h.app.preferences.look.fonts.body = family.to_owned();
        h.shortcut(Shortcut::command(Key::End));
        let end = caret_x(&mut h);
        h.shortcut(Shortcut::command(Key::Home));
        let start = caret_x(&mut h);
        assert!(start > end + 10., "{family} {start} {end}");
    }
    assert_eq!(h.app.tabs.current().document.source, text);
}

#[test]
fn a_live_paragraph_rewraps_after_font_and_window_changes_without_moving_the_selection() {
    let text = "iiiiii ".repeat(41);
    let mut h = draft(&text);
    h.resize(740, 720);
    h.app.preferences.look.fonts.body = "Arial".into();
    h.settle();
    let selection = h.app.tabs.current().editor.selection();
    let height = |h: &Harness<Fenlune>| h.get(Role::MultilineTextInput, "当前段落").rect().h;
    let narrow_letters = height(&h);
    h.app.preferences.look.fonts.body = "Consolas".into();
    h.settle();
    let wide_letters = height(&h);
    assert!(
        wide_letters > narrow_letters,
        "{wide_letters} {narrow_letters}"
    );
    h.resize(1240, 720);
    h.settle();
    assert!(height(&h) < wide_letters);
    h.resize(740, 720);
    h.app.preferences.look.fonts.body = "Arial".into();
    h.settle();
    assert_eq!(height(&h), narrow_letters);
    assert_eq!(h.app.tabs.current().editor.selection(), selection);
    assert_eq!(h.app.tabs.current().document.source, text);
}

#[test]
fn interface_font_change_repositions_a_wrapped_line_end_when_body_is_inherited() {
    let text = "iiiii ".repeat(80);
    let mut h = draft(&text);
    h.resize(740, 720);
    h.app.preferences.look.fonts.interface = "Arial".into();
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.key(Key::End);
    let first = h.settle().ime_area.unwrap();
    let selection = h.app.tabs.current().editor.selection();
    assert!(selection.end > 0 && selection.end < text.len());
    h.app.preferences.look.fonts.mono = "Courier New".into();
    assert_eq!(h.settle().ime_area.unwrap(), first);
    h.app.preferences.look.fonts.interface = "Consolas".into();
    let moved = h.settle().ime_area.unwrap();
    assert!(moved.y > first.y + first.h / 2., "{first:?} → {moved:?}");
    assert_eq!(h.app.tabs.current().editor.selection(), selection);
    assert_eq!(h.app.tabs.current().document.source, text);
}

#[test]
fn source_caret_tracks_the_mono_family_and_tab_stops_without_rewriting_text() {
    let source = "\tiiiiiiiiiiiiiiiiiiii";
    let mut h = draft(source);
    select_view(&mut h, "源码视图");
    h.app.preferences.look.fonts.mono = "Consolas".into();
    let wide = caret_x(&mut h);
    let mut spaces = draft(&source.replace('\t', "    "));
    select_view(&mut spaces, "源码视图");
    spaces.app.preferences.look.fonts.mono = "Consolas".into();
    assert!((caret_x(&mut spaces) - wide).abs() < 1.);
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
    crate::app::config::seed(root, serde_json::json!({"other":42}));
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
    h.click(Role::Button, "恢复外观默认值");
    h.settle();
    assert_eq!(settings(root), Families::default());
    assert_eq!(crate::app::config::saved(root)["other"], 42);
}

#[test]
fn font_search_stays_in_place_when_the_list_empties_during_opening() {
    let dir = tempdir().unwrap();
    let mut h = panel(dir.path());
    h.click(Role::Button, "选择界面字体");
    let geometry = |h: &Harness<Fenlune>| {
        (
            h.only(Role::Dialog).rect(),
            h.get(Role::TextInput, "搜索本机字体").rect(),
        )
    };
    let opening = geometry(&h);
    h.advance(Duration::from_millis(42));
    h.type_text("没有这一种字体XYZ");
    let until = Instant::now() + Duration::from_secs(15);
    while h.find(Role::Label, "正在读取本机字体…").is_some() && Instant::now() < until {
        thread::sleep(Duration::from_millis(5));
        h.frame();
    }
    h.get(Role::Label, "没有匹配的本机字体");
    assert_eq!(geometry(&h), opening);
    h.key(Key::SelectAll);
    h.key(Key::Backspace);
    h.settle();
    assert!(h.find(Role::Label, "没有匹配的本机字体").is_none());
    assert_eq!(geometry(&h), opening);
    h.key(Key::Escape);
    h.settle();
    assert!(!dir.path().join("settings.json").exists());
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
    assert!(!root.join("settings.json").exists());
    fs::create_dir(root.join("settings.json")).unwrap();
    choose(&mut h, "选择正文字体", names()[1]);
    assert_eq!(h.app.preferences.look, Look::default());
}

#[test]
fn picker_and_sliders_remain_reachable_at_minimum_window_size() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    crate::app::config::seed(
        root,
        serde_json::json!({"interface_font":r"C:\fonts\bad.ttf","body_font":"不存在的字体","font_size":23,"indent_width":7,"use_tabs":true}),
    );
    assert!(settings(root).interface.is_empty());
    let mut h = panel(root);
    h.resize(MIN.0, MIN.1);
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    for title in ["正文字体", "等宽字体", "界面字体", "正文字号"] {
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
}
