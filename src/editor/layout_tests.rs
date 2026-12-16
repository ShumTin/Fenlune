use cpui::{Font, FontSystem, Key, Rect};
use cpui_test::{Harness, Role, Setup};

use crate::app::Fenlune;
use crate::style;
use crate::tests::select_view;

#[test]
fn cross_paragraph_ime_follows_the_replacement_start_in_both_directions() {
    let prefix = format!("- **开头** {}", "换行 e\u{301} 🌙 中文。".repeat(5));
    let raw = format!("{prefix}选中\n\n末段结尾");
    let start = prefix.len();
    let end = raw.find("结尾").unwrap();
    for range in [start..end, end..start] {
        let mut h = Harness::new(Fenlune::default());
        h.resize(440, 640);
        h.type_text(&raw);
        h.app.tabs.current_mut().editor.jump(start);
        h.settle();
        let expected = h.output().ime_area.unwrap();
        let field = h.get(Role::MultilineTextInput, "当前段落").rect();
        assert!(expected.y > field.y && expected.x > field.x);
        h.app.tabs.current_mut().editor.reveal(range);
        h.settle();
        let actual = h.compose("xin").ime_area.unwrap();
        assert!(
            (actual.x - expected.x).abs() < 2. && (actual.y - expected.y).abs() < 3.,
            "{actual:?} 预期 {expected:?}"
        );
        assert_eq!(h.app.tabs.current().document.source, raw);
        h.type_text("新");
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("{prefix}新结尾")
        );
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}

#[test]
fn live_link_hides_only_the_destination_and_preserves_following_text_hits() {
    let raw = "去 [文档](a(b)) 后面\n\n尾段";
    let mut h = Harness::new(Fenlune::default());
    h.type_text(raw);
    let label = h.get(Role::Label, "去 文档 后面").rect();
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    let x = label.x + fonts.measure(Font::ui(16.), "去 文档 后");
    h.click_at((x, label.y + 5.));
    h.type_text("边");
    assert_eq!(
        h.app.tabs.current().document.source,
        raw.replace("后面", "后边面")
    );
    h.key(Key::Undo);
    select_view(&mut h, "阅读视图");
    h.get(Role::Label, "去 文档（a(b)） 后面");
}

// 比较同样一段英文在编辑前后的墨迹，避开标题标记和行尾光标。
fn ink(h: &Harness<Fenlune>, area: Rect) -> usize {
    let image = h.snapshot();
    let mut count = 0;
    for y in area.y as usize..area.bottom() as usize {
        let row = y * image.width as usize;
        count += image.pixels[row + area.x as usize..row + area.right() as usize]
            .iter()
            .filter(|p| **p & 255 < 128)
            .count();
    }
    count
}

#[test]
fn heading_and_bold_text_keep_their_weight_and_width_after_activation() {
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    let sample = "WiilllWiilllWiilll";
    for (raw, prefix, size) in [
        ("## WiilllWiilllWiilll 后", "## ", 22.),
        ("**WiilllWiilllWiilll** 后", "", 16.),
    ] {
        let mut h = Harness::with(Setup::new().theme(style::light()), Fenlune::default());
        h.type_text(&format!("{raw}\n\n尾段"));
        let label = h.get(Role::Label, &format!("{sample} 后")).rect();
        let face = Font::ui(size);
        let mut rect = Rect::new(label.x, label.y, fonts.measure(face, sample) + 2., label.h);
        let before = ink(&h, rect);
        assert!(before > 0);
        h.key(Key::SelectAll);
        h.settle();
        let selected = ink(&h, rect);
        assert!(
            before.abs_diff(selected) * 10 < before,
            "选区改变了字重 {raw} {before} → {selected}"
        );
        h.app.tabs.current_mut().editor.jump(raw.len());
        h.settle();
        rect.x += fonts.measure(face, prefix);
        let after = ink(&h, rect);
        assert!(
            before.abs_diff(after) * 20 < before,
            "{raw} {before} → {after}"
        );
        let expected_x = label.x + fonts.measure(face, &format!("{prefix}{sample} 后"));
        assert!((h.output().ime_area.unwrap().x - expected_x).abs() < 1.);
    }
}

#[test]
fn wrapped_preview_and_editor_agree_on_the_utf8_insertion_position() {
    for prefix in [
        format!("**{}** e\u{301}🌙 ", "Wiilll ".repeat(13).trim_end()),
        "甲\t乙\t丙 混排 abc שלום 我们。".repeat(5),
    ] {
        let raw = format!("{prefix}尾巴\n\n后文");
        let mut h = Harness::new(Fenlune::default());
        h.resize(440, 600);
        h.type_text(&raw);
        h.app.tabs.current_mut().editor.jump(prefix.len());
        h.settle();
        let caret = h.output().ime_area.unwrap();
        assert!(caret.y > h.get(Role::MultilineTextInput, "当前段落").rect().y);
        h.app.tabs.current_mut().editor.jump(raw.len());
        h.settle();
        h.click_at((caret.x, caret.y + 5.));
        h.type_text("新");
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("{prefix}新尾巴\n\n后文")
        );
    }
}

#[test]
fn grapheme_deletion_inside_emphasis_keeps_the_surrounding_text_and_marks() {
    for cluster in ["e\u{301}", "👨‍👩‍👧‍👦", "🇨🇳", "👍🏽"] {
        let raw = format!("前 **甲{cluster}乙** 后");
        for (at, key) in [
            (raw.find('乙').unwrap(), Key::Backspace),
            ("前 **甲".len(), Key::Delete),
        ] {
            let mut h = Harness::new(Fenlune::default());
            h.type_text(&raw);
            h.app.tabs.current_mut().editor.jump(at);
            h.settle();
            h.key(key);
            assert_eq!(
                h.app.tabs.current().document.source,
                "前 **甲乙** 后",
                "{cluster} {key:?}"
            );
            h.key(Key::Undo);
            assert_eq!(h.app.tabs.current().document.source, raw);
        }
    }
}

#[test]
fn empty_link_labels_keep_the_target_visible_around_a_folded_image() {
    let mut h = Harness::new(Fenlune::default());
    let raw = "[](/路径) ![**图**](a.png) ![](b.png)\n\n下一段";
    h.type_text(raw);
    let area = h.get(Role::Label, "（/路径） 图 （b.png）").rect();
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    let x = area.x + fonts.measure(Font::ui(16.), "（/路径） 图");
    h.click_at((x, area.y + 6.));
    h.type_text("片");
    assert_eq!(
        h.app.tabs.current().document.source,
        raw.replace('图', "图片")
    );
}

#[test]
fn code_hit_mapping_keeps_empty_lines_between_fences() {
    let mut h = Harness::new(Fenlune::default());
    let raw = "~~~rs\n一行\n\n末行\n~~~\n\n后文";
    h.type_text(raw);
    let code = h.get(Role::Label, "一行\n\n末行").rect();
    h.click_at((code.x + 10., code.y + code.h / 2.));
    h.type_text("二行");
    assert_eq!(
        h.app.tabs.current().document.source,
        "~~~rs\n一行\n二行\n末行\n~~~\n\n后文"
    );
}
