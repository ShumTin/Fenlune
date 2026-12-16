use cpui::{Font, FontSystem, Key, Rect, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};

use crate::app::Fenlune;
use crate::style;
use crate::tests::select_view;

#[test]
fn inline_code_and_body_share_the_baseline_and_the_padding_is_not_text() {
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let setup = Setup::new()
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let raw = "H `HHHH` H\n\n末段";
    h.type_text(raw);
    h.settle();
    let area = h.get(Role::Label, "H HHHH H").rect();
    let start = area.x + fonts.measure(Font::ui(16.), "H ");
    let width = fonts.measure(Font::mono(13.6), "HHHH");
    let end = start + width + 2. * 13.6 * 0.4;
    let frame = h.snapshot();
    let bottom = |left: f32, right: f32| {
        (area.y as usize..area.bottom() as usize)
            .rev()
            .find(|y| {
                (left.ceil() as usize..right.floor() as usize)
                    .any(|x| frame.pixels[y * frame.width as usize + x] & 255 < 150)
            })
            .unwrap()
    };
    assert!(bottom(area.x, start).abs_diff(bottom(start, end)) <= 1);
    let p = |x| (x, area.y + 8.);
    h.drag_at(p(start + 1.), p(end - 1.));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("HHHH"));
    h.type_text("B");
    assert_eq!(h.app.tabs.current().document.source, "H `B` H\n\n末段");
}

#[test]
fn code_label_and_highlight_keep_the_command_in_place_when_editing() {
    let setup = Setup::new()
        .size(1024, 520)
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let command = r#"cargo run --release --locked -- "D:\笔记\月光 草稿.md""#;
    let raw = format!("```PowerShell\n{command}\n```\n\n后文");
    h.type_text(&raw);
    h.settle();
    let line = h.get(Role::Label, command).rect();
    let lang = h.get(Role::Label, "powershell").rect();
    let next = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(lang.x > line.x + line.w * 0.8 && lang.y < line.y && lang.h < line.h);
    assert_eq!(line.x - next.x, 16.);
    assert!(lang.y + lang.h > line.y, "语言名占据了独立一行");
    let command_colors = |h: &mut Harness<Fenlune>| {
        let frame = h.snapshot();
        let (mut green, mut red) = (0, 0);
        for y in line.y as usize..line.bottom() as usize {
            for x in line.x as usize..line.right() as usize {
                let [b, g, r, _] = frame.pixels[y * frame.width as usize + x].to_le_bytes();
                green += usize::from(g > r.max(b).saturating_add(12));
                red += usize::from(r > g.max(b).saturating_add(12));
            }
        }
        (green, red)
    };
    let (green, red) = command_colors(&mut h);
    assert!(green > 20, "PowerShell 中文路径没有着色");
    assert!(red > 0, "PowerShell 参数前缀没有显示红色");
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let x = line.x + fonts.measure(Font::mono(13.6), "cargo ");
    h.click_at((x, line.y + 6.));
    h.settle();
    assert_eq!(h.get(Role::Label, "后文").rect().y, next.y);
    assert_eq!(h.get(Role::MultilineTextInput, "当前段落").rect().x, line.x);
    assert!((h.output().ime_area.unwrap().x - x).abs() < 1.);
    assert_eq!(command_colors(&mut h), (green, red));
    h.type_text("test ");
    assert_eq!(
        h.app.tabs.current().document.source,
        raw.replace("cargo run", "cargo test run")
    );
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, raw);
    h.resize(442, 620);
    h.app.tabs.current_mut().editor.jump(raw.len());
    h.settle();
    let lang = h.get(Role::Label, "powershell").rect();
    let code = h.get(Role::Label, command).rect();
    assert!(code.h > line.h && lang.bottom() <= code.y);
}

#[test]
fn changing_only_the_fence_language_recolors_the_live_code_and_undo_restores_it() {
    let setup = Setup::new()
        .size(850, 460)
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let raw = "```text\nconst total = 42;\n```";
    h.type_text(raw);
    h.app.tabs.current_mut().editor.reveal(3..7);
    h.settle();
    let colored = |h: &mut Harness<Fenlune>| {
        let area = h.get(Role::MultilineTextInput, "当前段落").rect();
        let frame = h.snapshot();
        let top = (area.y + area.h / 3.) as usize;
        (top..top + (area.h / 3.) as usize).any(|y| {
            (area.x as usize..area.right() as usize).any(|x| {
                let [b, g, r, _] = frame.pixels[y * frame.width as usize + x].to_le_bytes();
                r.max(g).max(b) - r.min(g).min(b) > 20
            })
        })
    };
    assert!(!colored(&mut h));
    h.type_text("javascript");
    h.settle();
    assert!(colored(&mut h));
    assert_eq!(
        h.app.tabs.current().document.source,
        raw.replace("text", "javascript")
    );
    h.key(Key::Undo);
    h.settle();
    assert!(!colored(&mut h));
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn inline_code_keeps_monospace_widths_in_preview_selection_and_composition() {
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let setup = Setup::new()
        .size(960, 600)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let raw = "按 `iiiiiiiiWWWW` 后续 ordinary\n\n末段";
    h.type_text(raw);
    h.settle();
    let code = Font::mono(13.6);
    let body = Font::ui(16.);
    let preview = h.get(Role::Label, "按 iiiiiiiiWWWW 后续 ordinary").rect();
    let start = preview.x + fonts.measure(body, "按 ") + code.size * 0.4;
    let narrow = fonts.measure(code, "iiiiiiii");
    h.click_at((start + narrow, preview.y + 5.));
    h.settle();
    let x = preview.x + fonts.measure(body, "按 `") + code.size * 0.4;
    let caret = h.output().ime_area.unwrap();
    assert!((caret.x - x - narrow).abs() < 1., "{caret:?}");
    h.shortcut(Shortcut::new(Key::Right).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("W"));
    assert!((h.output().ime_area.unwrap().x - caret.x - fonts.measure(code, "W")).abs() < 1.);
    let ime = h.compose("pin").ime_area.unwrap();
    assert!((ime.x - caret.x).abs() < 1. && (ime.y - caret.y).abs() < 1.);
    h.compose("");
    h.type_text("新");
    assert_eq!(
        h.app.tabs.current().document.source,
        raw.replacen('W', "新", 1)
    );
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn dragging_inside_active_inline_code_uses_its_visible_columns() {
    let setup = Setup::new().theme(style::light()).fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let raw = "前 `iiiiiiiiWWWW` 后";
    h.type_text(raw);
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let start = field.x + fonts.measure(Font::ui(16.), "前 ") + 13.6 * 0.4;
    let col = fonts.measure(Font::mono(13.6), "W");
    let point = |n: f32| (start + col * n, field.y + 8.);
    h.drag_at(point(6.), point(10.));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("iiWW"));
    h.type_text("x");
    assert_eq!(h.app.tabs.current().document.source, "前 `iiiiiixWW` 后");
}

#[test]
fn inline_code_wraps_by_monospace_columns_for_vertical_movement() {
    let mut h = Harness::with(
        Setup::new()
            .size(440, 600)
            .theme(style::light())
            .fonts(style::fonts()),
        Fenlune::with_draft(),
    );
    let raw = format!("`{}WW`", "i".repeat(78));
    h.type_text(&raw);
    h.app.tabs.current_mut().editor.jump(10);
    h.settle();
    let before = h.output().ime_area.unwrap();
    h.key(Key::Down);
    h.settle();
    let after = h.output().ime_area.unwrap();
    // 首行含有展开的反引号，下行停在距离原横坐标最近的字间。
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let cell = fonts.measure(Font::mono(13.6), "i");
    let left = h.get(Role::MultilineTextInput, "当前段落").rect().x;
    let nearest = left + ((before.x - left) / cell).round() * cell;
    assert!(
        after.y > before.y && (after.x - nearest).abs() < 1.,
        "{before:?} {after:?}"
    );
    h.key(Key::Up);
    h.settle();
    assert_eq!(h.output().ime_area.unwrap(), before);
    h.type_text("X");
    let mut expected = raw;
    expected.insert(10, 'X');
    assert_eq!(h.app.tabs.current().document.source, expected);
}

#[test]
fn a_long_inline_identifier_does_not_widen_the_paragraph_or_move_the_following_line() {
    let setup = Setup::new()
        .size(440, 600)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let word = "W".repeat(72);
    let raw = format!("前 `{word}` 后\n\n下一段");
    h.type_text(&raw);
    h.settle();
    let area = h.get(Role::Label, &format!("前 {word} 后")).rect();
    let next = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(area.right() < 440. && area.h > 24., "{area:?}");
    h.click_at((area.x + 12., area.y + 30.));
    h.settle();
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert_eq!(field.w, area.w);
    assert_eq!(h.get(Role::Label, "下一段").rect().y, next.y);
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[track_caller]
fn assert_caret_visible(h: &Harness<Fenlune>) {
    let caret = h.output().ime_area.expect("正文应可继续输入");
    let top = h.get(Role::Button, "阅读视图").rect().bottom();
    let bottom = h.get(Role::Label, "未保存").rect().y;
    assert!(
        caret.y > top && caret.bottom() <= bottom,
        "{caret:?} 应在 {top} 到 {bottom} 之间"
    );
}

#[test]
fn composing_after_scrolling_within_one_long_paragraph_reveals_the_caret() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    let raw = "在这个超长段落中写作。".repeat(120);
    h.type_text(&raw);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    assert_caret_visible(&h);
    h.scroll_at((210., 160.), 0., 780.);
    h.settle();
    assert!(h.app.tabs.current().editor.page_scroll.unwrap().1 > 300.);
    h.compose("xin");
    h.settle();
    assert_caret_visible(&h);
    h.compose("");
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, raw);
    h.compose("xin");
    h.type_text("新");
    assert_eq!(h.app.tabs.current().document.source, format!("新{raw}"));
}

#[test]
fn composing_over_a_cross_paragraph_selection_reveals_the_actual_wrapped_line() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    let prefix = "反复折行的段落内容。".repeat(90);
    let raw = format!("{prefix}被替换\n\n末段");
    h.type_text(&raw);
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(prefix.len()..raw.len());
    h.settle();
    h.compose("xin");
    h.settle();
    assert_caret_visible(&h);
    h.type_text("新");
    assert_eq!(h.app.tabs.current().document.source, format!("{prefix}新"));
}

#[test]
fn scaled_layout_preserves_wrapped_selection_across_resizes_and_theme_changes() {
    let prefix = format!(
        "开头\n\n- **英文字样** {}",
        "中文和英语 mixed words。".repeat(32)
    );
    let raw = format!("{prefix}月光继续写。\n\n后文");
    for scale in [1., 1.25, 1.5, 2.] {
        let setup = Setup::new()
            .size(960, 680)
            .scale(scale)
            .theme(style::light());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_themes(style::light(), style::dark());
        h.type_text(&raw);
        let revision = h.app.tabs.current().revision;
        h.app
            .tabs
            .current_mut()
            .editor
            .reveal(prefix.len()..prefix.len() + "月光".len());
        h.settle();
        for (width, height) in [(1920. / scale, 1080. / scale), (440., 300.), (760., 480.)] {
            h.resize(width, height);
            h.settle();
            assert_caret_visible(&h);
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
        }
        for action in ["切换侧栏", "切换到深色", "切换侧栏", "切换到浅色"] {
            h.click(Role::Button, action);
            h.settle();
            assert_caret_visible(&h);
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
        }
        assert_eq!(h.app.tabs.current().revision, revision);
        h.type_text("月色");
        assert_eq!(
            h.app.tabs.current().document.source,
            raw.replace("月光", "月色")
        );
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}

#[test]
fn reflow_keeps_the_first_visible_paragraph_when_the_cursor_is_out_of_view() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.ctx.set_themes(style::light(), style::dark());
    h.resize(960, 480);
    let raw = (0..120)
        .map(|index| format!("第 {index} 段，{}\n\n", "这里应当产生视觉折行。".repeat(6)))
        .collect::<String>();
    h.type_text(&raw);
    h.shortcut(Shortcut::command(Key::Home));
    h.settle();
    h.scroll_at((480., 240.), 0., 3400.);
    h.settle();
    let anchor = h.app.tabs.current().editor.page_scroll.unwrap();
    assert!(anchor.0 > 10 && anchor.0 < 200);
    let assert_anchor = |h: &Harness<Fenlune>| {
        let current = h.app.tabs.current().editor.page_scroll.unwrap();
        assert_eq!(current.0, anchor.0, "{anchor:?} → {current:?}");
        assert!(
            (current.1 - anchor.1).abs() < 1.,
            "{anchor:?} → {current:?}"
        );
    };
    for (width, height) in [(440, 300), (1920, 1080), (840, 480)] {
        h.resize(width, height);
        h.settle();
        assert_anchor(&h);
    }
    for action in ["切换侧栏", "切换到深色", "切换侧栏"] {
        h.click(Role::Button, action);
        h.settle();
        assert_anchor(&h);
    }
    h.ctx.set_text_scale(TextScale::Fixed(1.25));
    h.settle();
    assert_anchor(&h);
    h.click(Role::Button, "写作设置");
    h.settle();
    h.click(Role::Button, "增大字号");
    h.key(Key::Escape);
    h.settle();
    assert_anchor(&h);
    assert_eq!(h.app.tabs.current().document.source, raw);
}

#[test]
fn cross_paragraph_ime_follows_the_replacement_start_in_both_directions() {
    let prefix = format!("- **开头** {}", "换行 e\u{301} 🌙 中文。".repeat(5));
    let raw = format!("{prefix}选中\n\n末段结尾");
    let start = prefix.len();
    let end = raw.find("结尾").unwrap();
    for range in [start..end, end..start] {
        let mut h = Harness::new(Fenlune::with_draft());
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
    let mut h = Harness::new(Fenlune::with_draft());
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
fn neighbouring_bold_english_and_inline_code_keep_chinese_glyphs_unchanged() {
    let setup = Setup::new()
        .size(960, 460)
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let chinese = "在系统资源管理器中显示";
    let raw =
        format!("**{chinese}**\n\n**{chinese}** **PDF**\n\n**{chinese}** **PDF** `Ctrl`\n\n末段");
    h.type_text(&raw);
    h.settle();
    let width = FontSystem::new(&style::fonts())
        .unwrap()
        .measure(Font::ui(16.), chinese);
    let pixels = |label: &str| {
        let area = h.get(Role::Label, label).rect();
        ink(&h, Rect::new(area.x, area.y, width, area.h))
    };
    let expected = pixels(chinese);
    assert!(expected > 0);
    assert_eq!(pixels(&format!("{chinese} PDF")), expected);
    assert_eq!(pixels(&format!("{chinese} PDF Ctrl")), expected);
}

#[test]
fn removing_a_bullet_keeps_the_next_lines_and_bold_glyphs_in_place() {
    for above in ["**导出为 PDF**", "按 `Ctrl+F` 查找"] {
        let setup = Setup::new()
            .size(980, 480)
            .scale(1.)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        let text =
            format!("前文\n\n- {above}\n- **在系统资源管理器中显示**打开文稿。\n- 末项\n\n后文");
        let start = text.find("- **在").unwrap();
        h.type_text(&text);
        h.app.tabs.current_mut().editor.jump(start + 2);
        h.settle();
        let baseline = h.get(Role::Label, "前文").rect();
        let below = h.get(Role::Label, "末项").rect();
        let before = h.output().ime_area.unwrap();
        assert_eq!(before.x - baseline.x, 24.);
        let sample = |caret: Rect| Rect::new(caret.x + 4., caret.y, 148., caret.h);
        let bold = ink(&h, sample(before));
        assert!(bold > 0);
        h.key(Key::Backspace);
        h.settle();
        let after = h.output().ime_area.unwrap();
        assert_eq!(
            h.app.tabs.current().document.source,
            text.replacen("- **在", "**在", 1)
        );
        assert_eq!((after.y, after.h), (before.y, before.h));
        assert_eq!(h.get(Role::Label, "末项").rect(), below);
        assert_eq!(ink(&h, sample(after)), bold, "{above}");
        assert_eq!(after.x, baseline.x);
        h.key(Key::Undo);
        h.settle();
        assert_eq!(h.app.tabs.current().document.source, text);
        assert_eq!(h.output().ime_area.unwrap(), before);
    }
}

#[test]
fn hidden_list_markup_does_not_reserve_an_extra_wrapped_line() {
    let setup = Setup::new()
        .size(884, 540)
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let line = format!("按 `Ctrl+F`，{}", "**查找** 资料。".repeat(6));
    let text = format!("- {line}\n- 下一项\n- 末项\n\n后文");
    h.type_text(&text);
    h.settle();
    let first = h.get(Role::Label, &line.replace(['`', '*'], "")).rect();
    let next = h.get(Role::Label, "下一项").rect();
    let last = h.get(Role::Label, "末项").rect();
    assert_eq!(next.y - first.bottom(), last.y - next.bottom());
    h.app
        .tabs
        .current_mut()
        .editor
        .jump(text.find("下一项").unwrap());
    h.settle();
    h.key(Key::Backspace);
    h.settle();
    assert_eq!(h.output().ime_area.unwrap().y, next.y);
    assert_eq!(h.get(Role::Label, "末项").rect(), last);
}

#[test]
fn heading_and_bold_text_keep_their_weight_and_width_after_activation() {
    let fonts = FontSystem::new(&cpui_test::fonts()).unwrap();
    let sample = "WiilllWiilllWiilll";
    for (raw, prefix, size) in [
        ("## WiilllWiilllWiilll 后", "## ", 22.),
        ("**WiilllWiilllWiilll** 后", "", 16.),
    ] {
        let mut h = Harness::with(Setup::new().theme(style::light()), Fenlune::with_draft());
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
    let bullet = format!("- **开头** {}", "同一位置插入，正文不变。".repeat(5));
    for (scale, prefix) in [
        (
            1.,
            format!("**{}** e\u{301}🌙 ", "Wiilll ".repeat(13).trim_end()),
        ),
        (1., "甲\t乙\t丙 混排 abc שלום 我们。".repeat(5)),
        (1.25, bullet.clone()),
        (1.5, bullet),
    ] {
        let raw = format!("{prefix}尾巴\n\n后文");
        let mut h = Harness::new(Fenlune::with_draft());
        h.resize(440, 600);
        h.type_text(&raw);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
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
            let mut h = Harness::new(Fenlune::with_draft());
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
    let mut h = Harness::new(Fenlune::with_draft());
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
    let mut h = Harness::new(Fenlune::with_draft());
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
