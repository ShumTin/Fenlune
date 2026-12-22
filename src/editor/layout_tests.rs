use std::time::Duration;

use cpui::{Appearance, Font, FontSystem, Key, Rect, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};

use crate::app::Fenlune;
use crate::style;
use crate::tests::{SettledInput, change_body_size, draft, select_view};

const LISTS: &str = "1. 编号\n- 圆点\n- [ ] 待办\n- [x] 完成\n\n下段";

#[test]
fn empty_body_is_blank_and_focusable_with_or_without_the_preview() {
    for theme in [style::light(), style::dark()] {
        for view in [super::View::Live, super::View::Source, super::View::Split] {
            let app = Fenlune::with_draft_in(view);
            let mut h = Harness::with(Setup::new().size(960, 680).theme(theme), app);
            h.settle();
            let label = if view == super::View::Live {
                "当前段落"
            } else {
                "Markdown 源码"
            };
            let area = h.get(Role::MultilineTextInput, label).rect();
            let image = h.snapshot();
            let start = area.x as usize + 5;
            for y in area.y.ceil() as usize..area.y as usize + 22 {
                let row = y * image.width as usize;
                let background = image.pixels[row + start + 175];
                assert!(
                    image.pixels[row + start..row + start + 160]
                        .iter()
                        .all(|&p| p == background),
                    "空白区域出现了占位文字 {view:?}"
                );
            }
            h.click_at((area.x + 60., area.y + 10.));
            h.type_text("首字");
            assert_eq!(h.app.source(), "首字");
        }
    }
}

fn list_rows(h: &Harness<Fenlune>) -> [Rect; 4] {
    ["编号", "圆点", "待办", "完成"].map(|text| h.get(Role::Label, text).rect())
}

fn check_list_columns(h: &Harness<Fenlune>, boxes: [Rect; 2]) {
    let rows = list_rows(h);
    let number = h.get(Role::Label, "1.").rect();
    let dot = h.get(Role::Label, "•").rect();
    for (item, mark) in rows.into_iter().zip([number, dot, boxes[0], boxes[1]]) {
        assert_eq!(item.x, rows[0].x, "正文起点不同，{rows:?}");
        assert_eq!((mark.x, mark.w), (number.x, number.w));
        assert!(mark.right() < item.x, "标记覆盖了正文，{item:?} {mark:?}");
        assert!(
            (item.y + item.h / 2. - mark.y - mark.h / 2.).abs() < 1.,
            "标记与首行中心不齐，{item:?} {mark:?}"
        );
    }
}

#[test]
fn mixed_lists_keep_the_same_indent_and_center_while_toggling() {
    for scale in [0.75, 1., 1.25, 1.5] {
        let mut h = draft(LISTS);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        let boxes =
            ["标记为已完成", "标记为未完成"].map(|label| h.get(Role::CheckBox, label).rect());
        check_list_columns(&h, boxes);
        let rows = list_rows(&h);
        let advance = h.output().ime_area.unwrap().h;
        for pair in rows.windows(2) {
            assert_eq!(pair[1].y - pair[0].y, advance);
        }
        h.click_and_settle(Role::CheckBox, "标记为已完成");
        assert_eq!(h.app.source(), LISTS.replace("[ ]", "[x]"));
        assert_eq!(list_rows(&h), rows);
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), LISTS);
        h.click_at_and_settle((rows[2].x + 1., rows[2].y + rows[2].h / 2.));
        assert_eq!(h.app.source(), LISTS);
        assert_eq!(
            h.get(Role::MultilineTextInput, "当前段落").node.value(),
            Some("待办")
        );
    }
}

#[test]
fn mixed_lists_keep_checkmarks_on_their_tasks_as_rows_move() {
    let setup = Setup::new()
        .size(440, 520)
        .motion(true)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let raw = "- 圆点\n- [ ] 待办\n- [x] 完成";
    h.type_text(raw);
    h.app
        .tabs
        .current_mut()
        .editor
        .jump(raw.find('\n').unwrap());
    h.settle();
    let marks = |h: &Harness<Fenlune>| {
        ["标记为已完成", "标记为未完成"].map(|label| ink(h, h.get(Role::CheckBox, label).rect()))
    };
    let before = marks(&h);
    assert!(before[0] < before[1]);
    h.key(Key::Enter);
    assert_eq!(h.app.source(), raw.replacen('\n', "\n- \n", 1));
    assert_eq!(marks(&h), before, "插入行后的第一帧显示了相邻任务的勾号");
    h.settle();
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
    assert_eq!(marks(&h), before, "撤销后的第一帧显示了相邻任务的勾号");
}

#[test]
fn mixed_lists_share_the_widest_marker_until_a_blank_line() {
    let source = "+ 准备\n9. 第一项\n10. 第二项\n- 圆点\n- [ ] 待办\n\n+ 单独一组\n\n下段";
    let mut h = draft(source);
    for view in ["即时模式", "阅读视图", "分栏模式"] {
        if view != "即时模式" {
            select_view(&mut h, view);
        }
        let x = h.get(Role::Label, "第二项").rect().x;
        for text in ["准备", "第一项", "圆点", "待办"] {
            assert_eq!(h.get(Role::Label, text).rect().x, x, "{view} {text}");
        }
        assert!(h.get(Role::Label, "单独一组").rect().x < x);
    }
}

#[test]
fn mixed_lists_in_a_quote_keep_the_left_rule_straight() {
    let setup = Setup::new()
        .size(440, 520)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.type_and_settle("> 9. 编号\n> 10. 进位\n> - 圆点\n> - [ ] 待办\n\n下段");
    let image = h.snapshot();
    let first = h.get(Role::Label, "编号").rect();
    let rule = |item: Rect| {
        let y = (item.y + item.h / 2.) as usize;
        (0..item.x as usize)
            .find(|x| image.pixels[y * image.width as usize + x] & 255 < 128)
            .unwrap()
    };
    for label in ["进位", "圆点", "待办"] {
        let item = h.get(Role::Label, label).rect();
        assert_eq!(item.x, first.x);
        assert_eq!(rule(item), rule(first), "{label}");
    }
}

#[test]
fn mixed_lists_start_new_items_and_composition_at_the_text_column() {
    for prefix in ["- ", "+ ", "* ", "- [ ] ", "- [x] "] {
        let raw = format!("1. 编号\n{prefix}内容");
        let mut h = draft(&raw);
        h.key_and_settle(Key::Enter);
        let number = h.get(Role::Label, "编号").rect();
        let row = h.get(Role::Label, "内容").rect();
        let caret = h.output().ime_area.unwrap();
        assert_eq!(row.x, number.x);
        assert_eq!(caret.x, row.x);
        assert_eq!(caret.y, row.y + caret.h);
        let new = prefix.replace("[x]", "[ ]");
        let ime = h.compose("xin").ime_area.unwrap();
        assert_eq!((ime.x, ime.y), (caret.x, caret.y));
        assert_eq!(h.app.source(), format!("{raw}\n{new}"));
        h.type_text("新项");
        assert_eq!(h.app.source(), format!("{raw}\n{new}新项"));
    }
}

#[test]
fn mixed_lists_align_wrapped_text_and_markers_with_the_first_line() {
    let setup = Setup::new()
        .size(440, 630)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let dot = "无序列表折行后要和正文第一个字对齐，圆点留在首行。";
    let task = "任务列表折行后要和正文第一个字对齐，方框留在首行。";
    h.type_and_settle(&format!("1. 编号\n- {dot}\n- [ ] {task}\n\n下段"));
    let first = h.get(Role::Label, "编号").rect();
    let markers = [
        h.get(Role::Label, "•").rect(),
        h.get(Role::CheckBox, "标记为已完成").rect(),
    ];
    for (text, marker) in [dot, task].into_iter().zip(markers) {
        let body = h.get(Role::Label, text).rect();
        assert!(body.h > first.h);
        assert_eq!(body.x, first.x);
        assert!((marker.y + marker.h / 2. - body.y - first.h / 2.).abs() < 1.);
        h.click_at_and_settle((body.x + 1., body.y + first.h / 2.));
        let active = h.get(Role::MultilineTextInput, "当前段落");
        assert_eq!(active.node.value(), Some(text));
        assert_eq!(active.rect().x, first.x);
    }
}

#[test]
fn mixed_lists_preserve_explicit_gaps_in_reading_and_split_views() {
    let mut h = draft(LISTS);
    for view in ["阅读视图", "分栏模式"] {
        select_view(&mut h, view);
        let boxes = ["[ ]", "[x]"].map(|label| h.get(Role::Label, label).rect());
        check_list_columns(&h, boxes);
        let rows = list_rows(&h);
        for pair in rows.windows(2) {
            assert_eq!(pair[0].bottom(), pair[1].y, "{view}");
        }
        assert!(h.get(Role::Label, "下段").rect().y > rows[3].bottom());
    }
}

#[test]
fn ordered_list_uses_one_column_and_line_height_while_typing() {
    let setup = Setup::new()
        .size(440, 460)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let source = "1. 第一项\n2. 第二项\n3. 第三项\n4. 第四项";
    h.type_text(source);
    h.key_and_settle(Key::Enter);
    let caret = h.output().ime_area.unwrap();
    let first = h.get(Role::Label, "第一项").rect();
    let mut numbers = Vec::new();
    for (i, label) in ["第一项", "第二项", "第三项", "第四项"].iter().enumerate() {
        let number = h.get(Role::Label, &format!("{}.", i + 1)).rect();
        let body = h.get(Role::Label, label).rect();
        assert_eq!((number.y, number.h), (body.y, body.h));
        assert_eq!(body.x, first.x);
        assert_eq!(body.y - first.y, i as f32 * caret.h);
        numbers.push(number);
    }
    let fifth = h.get(Role::Label, "5.").rect();
    assert_eq!(fifth.right(), numbers[0].right());
    assert!((caret.x - first.x).abs() < 1.);
    assert_eq!(caret.y, first.y + 4. * caret.h);
    h.type_and_settle("新项");
    assert_eq!(h.app.source(), format!("{source}\n5. 新项"));
    h.click_and_settle(Role::Label, "第二项");
    let field = h.get(Role::MultilineTextInput, "当前段落");
    assert_eq!(field.node.value(), Some("第二项"));
    assert_eq!(field.rect().x, first.x);
    assert_eq!(h.get(Role::Label, "新项").rect().x, first.x);
    for (i, number) in numbers.iter().enumerate() {
        assert_eq!(h.get(Role::Label, &format!("{}.", i + 1)).rect(), *number);
    }
}

#[test]
fn ordered_list_preview_keeps_only_explicit_paragraph_gaps() {
    let mut h = draft("1. 第一项\n2. 第二项\n\n3. 第三项\n4. 第四项\n\n普通段落");
    for view in ["阅读视图", "分栏模式"] {
        select_view(&mut h, view);
        let [a, b, c, d, end] = ["第一项", "第二项", "第三项", "第四项", "普通段落"]
            .map(|name| h.get(Role::Label, name).rect());
        assert_eq!(a.bottom(), b.y, "{view}");
        assert!(b.bottom() < c.y, "{view}");
        assert_eq!(c.bottom(), d.y, "{view}");
        assert!(d.bottom() < end.y, "{view}");
        let number = h.get(Role::Label, "1.").rect();
        assert_eq!((number.y, number.h), (a.y, a.h));
    }
}

#[test]
fn ordered_list_columns_fit_the_largest_number_at_each_level() {
    let setup = Setup::new()
        .size(440, 620)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.ctx.set_text_scale(TextScale::Fixed(1.5));
    let long = "转到下一行时仍然需要对齐首行的正文开头。";
    let source = format!("99. 前项\n    1. 子项\n    2. 子项二\n100. {long}\n101. 末项");
    h.type_and_settle(&source);
    let first = h.get(Role::Label, "前项").rect();
    let wrapped = h.get(Role::Label, long).rect();
    let active = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(wrapped.h > first.h);
    assert_eq!(first.x, wrapped.x);
    assert_eq!(active.x, first.x);
    let last = h.get(Role::Label, "101.").rect();
    for label in ["99.", "100.", "101."] {
        let number = h.get(Role::Label, label).rect();
        assert_eq!(number.right(), last.right());
        assert_eq!(number.h, first.h);
        assert!(number.right() < first.x);
    }
    let nested = h.get(Role::Label, "子项").rect();
    assert!(nested.x > first.x);
    assert_eq!(nested.x, h.get(Role::Label, "子项二").rect().x);
    assert!(h.get(Role::Label, "1.").rect().w < last.w);
}

#[test]
fn inline_code_and_body_share_the_baseline_and_the_padding_is_not_text() {
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let setup = Setup::new()
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let raw = "H `HHHH` H\n\n末段";
    h.type_and_settle(raw);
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
    assert_eq!(h.app.source(), "H `B` H\n\n末段");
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
    h.type_and_settle(&raw);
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
    h.click_at_and_settle((x, line.y + 6.));
    assert_eq!(h.get(Role::Label, "后文").rect().y, next.y);
    assert_eq!(h.get(Role::MultilineTextInput, "当前段落").rect().x, line.x);
    assert!((h.output().ime_area.unwrap().x - x).abs() < 1.);
    assert_eq!(command_colors(&mut h), (green, red));
    h.type_text("test ");
    assert_eq!(h.app.source(), raw.replace("cargo run", "cargo test run"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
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
    h.type_and_settle("javascript");
    assert!(colored(&mut h));
    assert_eq!(h.app.source(), raw.replace("text", "javascript"));
    h.key_and_settle(Key::Undo);
    assert!(!colored(&mut h));
    assert_eq!(h.app.source(), raw);
}

#[test]
fn inline_composition_moves_the_suffix_and_only_commits_the_candidate() {
    let setup = Setup::new()
        .size(960, 480)
        .theme(style::light())
        .scale(1.)
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let raw = "**湖边**，月光";
    h.type_and_settle(raw);
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let width = fonts.measure(style::body_font(16.), "yueguang");
    for replaced in ["", "月"] {
        let start = raw.find('月').unwrap();
        let range = start..start + replaced.len();
        h.app.tabs.current_mut().editor.reveal(range.clone());
        h.settle();
        let caret = h.compose("yueguang").ime_area.unwrap();
        h.settle();
        assert_eq!(h.app.source(), raw);
        // 输入框的值不包含拼音，直接检查预编辑串右侧是否还有完整的后文。
        let rest = Rect::new(caret.x + width + 2., caret.y, 30., caret.h);
        assert!(ink(&h, rest) > 10, "预编辑覆盖了后文，原选区为 {replaced}");
        h.compose("");
        h.settle();
        assert_eq!(h.app.tabs.current().editor.selection(), range);
        assert_eq!(ink(&h, rest), 0);
        h.compose("xing");
        h.type_and_settle("星");
        let mut committed = raw.to_owned();
        committed.replace_range(range, "星");
        assert_eq!(h.app.source(), committed);
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), raw);
    }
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
    h.type_and_settle(raw);
    let code = Font::mono(13.6);
    let body = Font::ui(16.);
    let preview = h.get(Role::Label, "按 iiiiiiiiWWWW 后续 ordinary").rect();
    let start = preview.x + fonts.measure(body, "按 ") + code.size * 0.4;
    let narrow = fonts.measure(code, "iiiiiiii");
    h.click_at_and_settle((start + narrow, preview.y + 5.));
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
    assert_eq!(h.app.source(), raw.replacen('W', "新", 1));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), raw);
}

#[test]
fn dragging_inside_active_inline_code_uses_its_visible_columns() {
    let setup = Setup::new().theme(style::light()).fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let raw = "前 `iiiiiiiiWWWW` 后";
    h.type_and_settle(raw);
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let start = field.x + fonts.measure(Font::ui(16.), "前 ") + 13.6 * 0.4;
    let col = fonts.measure(Font::mono(13.6), "W");
    let point = |n: f32| (start + col * n, field.y + 8.);
    h.drag_at(point(6.), point(10.));
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("iiWW"));
    h.type_text("x");
    assert_eq!(h.app.source(), "前 `iiiiiixWW` 后");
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
    h.key_and_settle(Key::Down);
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
    h.key_and_settle(Key::Up);
    assert_eq!(h.output().ime_area.unwrap(), before);
    h.type_text("X");
    let mut expected = raw;
    expected.insert(10, 'X');
    assert_eq!(h.app.source(), expected);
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
    h.type_and_settle(&raw);
    let area = h.get(Role::Label, &format!("前 {word} 后")).rect();
    let next = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert!(area.right() < 440. && area.h > 24., "{area:?}");
    h.click_at_and_settle((area.x + 12., area.y + 30.));
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert_eq!(field.w, area.w);
    assert_eq!(h.get(Role::Label, "下一段").rect().y, next.y);
    assert_eq!(h.app.source(), raw);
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
fn adding_a_blank_line_below_the_view_still_reveals_the_caret() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(840, 400);
    h.type_text(&"段落\n".repeat(36));
    h.shortcut_and_settle(Shortcut::command(Key::End));
    let bottom = h.output().ime_area.unwrap();
    for _ in 0..4 {
        h.key_and_settle(Key::Enter);
        assert_caret_visible(&h);
        let caret = h.output().ime_area.unwrap();
        assert!(
            caret.y > bottom.y - bottom.h,
            "光标应留在视口下方 {caret:?}"
        );
    }
}

#[test]
fn composing_after_scrolling_within_one_long_paragraph_reveals_the_caret() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(440, 300);
    let raw = "在这个超长段落中写作。".repeat(120);
    h.type_text(&raw);
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    assert_caret_visible(&h);
    h.scroll_at((210., 160.), 0., 780.);
    h.settle();
    assert!(h.app.tabs.current().editor.page_scroll.unwrap().1 > 300.);
    h.compose("xin");
    h.settle();
    assert_caret_visible(&h);
    h.compose("");
    h.settle();
    assert_eq!(h.app.source(), raw);
    h.compose("xin");
    h.type_text("新");
    assert_eq!(h.app.source(), format!("新{raw}"));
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
    assert_eq!(h.app.source(), format!("{prefix}新"));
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
        let check_selection = |h: &mut Harness<Fenlune>| {
            h.settle();
            assert_caret_visible(h);
            assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("月光"));
        };
        h.click(Role::Button, "切换侧栏");
        check_selection(&mut h);
        for theme in [Appearance::Dark, Appearance::Light] {
            h.ctx.set_appearance(theme);
            check_selection(&mut h);
        }
        h.click(Role::Button, "切换侧栏");
        check_selection(&mut h);
        assert_eq!(h.app.tabs.current().revision, revision);
        h.type_text("月色");
        assert_eq!(h.app.source(), raw.replace("月光", "月色"));
        h.key(Key::Undo);
        assert_eq!(h.app.source(), raw);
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
    h.shortcut_and_settle(Shortcut::command(Key::Home));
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
    h.click_and_settle(Role::Button, "切换侧栏");
    assert_anchor(&h);
    h.ctx.set_appearance(Appearance::Dark);
    h.settle();
    assert_anchor(&h);
    h.click_and_settle(Role::Button, "切换侧栏");
    assert_anchor(&h);
    h.ctx.set_text_scale(TextScale::Fixed(1.25));
    h.settle();
    assert_anchor(&h);
    change_body_size(&mut h, 1);
    assert_anchor(&h);
    assert_eq!(h.app.source(), raw);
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
        assert_eq!(h.app.source(), raw);
        h.type_text("新");
        assert_eq!(h.app.source(), format!("{prefix}新结尾"));
        h.key(Key::Undo);
        assert_eq!(h.app.source(), raw);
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
    assert_eq!(h.app.source(), raw.replace("后面", "后边面"));
    h.key(Key::Undo);
    select_view(&mut h, "阅读视图");
    h.get(Role::Label, "去 文档（a(b)） 后面");
}

// 对比同一区域在编辑前后的深色像素数量。
fn ink(h: &Harness<Fenlune>, area: Rect) -> usize {
    ink_rows(h, area).iter().map(|(_, count)| count).sum()
}

fn ink_rows(h: &Harness<Fenlune>, area: Rect) -> Vec<(usize, usize)> {
    let image = h.snapshot();
    let mut rows = Vec::new();
    for y in area.y as usize..area.bottom() as usize {
        let row = y * image.width as usize;
        let count = image.pixels[row + area.x as usize..row + area.right() as usize]
            .iter()
            .filter(|p| **p & 255 < 128)
            .count();
        if count > 0 {
            rows.push((y, count));
        }
    }
    rows
}

#[test]
fn rename_tooltip_tracks_interface_scale_and_ignores_document_size() {
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let hint = "双击重命名文件";
    for (theme, scale, width, name) in [
        (style::light(), 1., 960, "未命名"),
        (style::dark(), 1.5, 960, "湖边的傍晚"),
        (
            style::light(),
            2.25,
            440,
            "很长的文件名，提示不能挡住第一行正文",
        ),
    ] {
        let setup = Setup::new()
            .size(width, 540)
            .theme(theme)
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.app.tabs.rename_current(name).unwrap();
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.type_and_settle("第一行正文");
        let font = Font::ui(theme.with_text_scale(scale).font_size_sm);
        let expected = fonts.measure(font, hint);
        for steps in [0, 8, -12] {
            if steps != 0 {
                change_body_size(&mut h, steps);
            }
            h.hover(Role::Label, "文件名");
            h.advance(Duration::from_millis(480));
            h.settle();
            assert_eq!(h.get(Role::Label, "文件名").node.description(), Some(hint));
            let tip = h.only(Role::Tooltip).rect();
            let title = h.get(Role::Label, "文件名").rect();
            let first = h.get(Role::MultilineTextInput, "当前段落").rect();
            assert!(tip.x >= 0. && tip.right() <= width as f32 && tip.y >= 0.);
            assert!(tip.bottom() <= first.y, "{tip:?} {first:?}");
            assert!(
                tip.x >= title.right() || tip.bottom() <= title.y,
                "{tip:?} {title:?}"
            );
            assert!(
                (tip.w - 16. - expected).abs() <= 2.,
                "{tip:?}，预期文字宽度 {expected}"
            );
            h.leave();
            h.settle();
        }
    }
}

#[test]
fn file_title_is_muted_and_smaller_than_a_heading_at_each_text_scale() {
    for (scale, size, name) in [
        (1., 16, "未命名"),
        (1.5, 16, "未命名"),
        (1., 16, "Fenlune 日记"),
        (1.5, 16, "Fenlune 日记"),
        (1.25, 12, "春天"),
        (1., 24, "秋日"),
        (1.5, 24, "冬夜"),
    ] {
        // 扣除分栏线后两侧都从整数像素起笔，便于逐次比较文字墨迹。
        let setup = Setup::new()
            .size(961, 680)
            .theme(style::light())
            .fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.app.tabs.rename_current(name).unwrap();
        h.type_and_settle(&format!("# {name}\n\n正文"));
        if size != 16 {
            change_body_size(&mut h, size - 16);
        }
        let label = |h: &Harness<Fenlune>| h.get(Role::Label, "文件名").rect();
        let title = label(&h);
        for view in ["即时", "阅读视图", "分栏模式"] {
            if view != "即时" {
                select_view(&mut h, view);
            }
            let field = label(&h);
            let heading = h
                .all(Role::Label)
                .into_iter()
                .find(|item| item.name() == Some(name) && item.rect().y >= field.y - 8.)
                .unwrap()
                .rect();
            assert!(field.h < heading.h, "{view} {scale} {name}");
            assert!(ink(&h, field) > 0 && ink(&h, field) < ink(&h, heading));
            if view != "分栏模式" {
                assert_eq!(field.x, heading.x);
                assert!(field.bottom() < heading.y);
            }
        }
        select_view(&mut h, "源码视图");
        assert_eq!(label(&h).h, title.h);
    }
}

#[test]
fn long_file_title_scrolls_with_the_caret_and_returns_to_its_start() {
    let setup = Setup::new()
        .size(440, 450)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.type_and_settle("正文");
    let body = h.get(Role::MultilineTextInput, "当前段落").rect();
    h.double_click(Role::Label, "文件名");
    h.key(Key::SelectAll);
    let name = "一".repeat(22) + &"田".repeat(22);
    h.type_and_settle(&name);
    let field = h.get(Role::TextInput, "文件名").rect();
    let end = ink(&h, field);
    assert!(h.output().ime_area.unwrap().x > field.x + field.w / 2.);
    h.key_and_settle(Key::Home);
    let start = ink(&h, field);
    assert!(start > 0 && start < end, "行首和行末未随光标滚动");
    h.key_and_settle(Key::End);
    assert_eq!(ink(&h, field), end);
    h.key_and_settle(Key::Enter);
    assert_eq!(h.app.tabs.current().title(), name);
    assert_eq!(h.app.source(), "正文");
    assert_eq!(h.get(Role::MultilineTextInput, "当前段落").rect(), body);
    assert!(ink(&h, field) < end);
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
    h.type_and_settle(&raw);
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
fn chinese_text_after_inline_bold_keeps_its_position() {
    let setup = Setup::new()
        .size(960, 460)
        .scale(1.)
        .theme(style::light())
        .fonts(style::fonts());
    let mut h = Harness::with(setup, Fenlune::with_draft());
    h.type_and_settle("每次停留 **20 分钟**，记下结果\n\n## 停留**二十分钟**，记下结果\n\n尾段");
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    let check = |h: &Harness<Fenlune>| {
        for (prefix, size) in [("每次停留 20 分钟，记下", 16.), ("停留二十分钟，记下", 22.)]
        {
            // 标签宽度在重叠时仍然正确，直接检查句末两个字的墨迹。
            let area = h.get(Role::Label, &format!("{prefix}结果")).rect();
            let face = style::body_font(size);
            let x = area.x + fonts.measure(face, prefix);
            let tail = Rect::new(x, area.y, fonts.measure(face, "结果"), area.h);
            assert!(ink(h, tail) > 0, "句末文字错位：{prefix}结果");
        }
    };
    check(&h);
    select_view(&mut h, "阅读视图");
    check(&h);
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
        h.key_and_settle(Key::Backspace);
        let after = h.output().ime_area.unwrap();
        assert_eq!(h.app.source(), text.replacen("- **在", "**在", 1));
        assert_eq!((after.y, after.h), (before.y, before.h));
        assert_eq!(h.get(Role::Label, "末项").rect(), below);
        assert_eq!(ink(&h, sample(after)), bold, "{above}");
        assert_eq!(after.x, baseline.x);
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), text);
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
    h.type_and_settle(&text);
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
    h.key_and_settle(Key::Backspace);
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
        h.key_and_settle(Key::SelectAll);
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
        assert_eq!(h.app.source(), format!("{prefix}新尾巴\n\n后文"));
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
            assert_eq!(h.app.source(), "前 **甲乙** 后", "{cluster} {key:?}");
            h.key(Key::Undo);
            assert_eq!(h.app.source(), raw);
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
    assert_eq!(h.app.source(), raw.replace('图', "图片"));
}

#[test]
fn code_hit_mapping_keeps_empty_lines_between_fences() {
    let mut h = Harness::new(Fenlune::with_draft());
    let raw = "~~~rs\n一行\n\n末行\n~~~\n\n后文";
    h.type_text(raw);
    let code = h.get(Role::Label, "一行\n\n末行").rect();
    h.click_at((code.x + 10., code.y + code.h / 2.));
    h.type_text("二行");
    assert_eq!(h.app.source(), "~~~rs\n一行\n二行\n末行\n~~~\n\n后文");
}

#[test]
fn page_width_limits_text_and_adapts_to_the_window_without_affecting_other_views() {
    let mut h = draft("第一段。\n\n下一段。");
    h.resize(1440, 720);
    h.settle();
    for (view, label) in [
        (super::View::Live, "当前段落"),
        (super::View::Source, "Markdown 源码"),
    ] {
        h.app.tabs.current_mut().editor.view = view;
        h.settle();
        let mut widths = Vec::new();
        for width in [
            style::BodyWidth::Narrow,
            style::BodyWidth::Standard,
            style::BodyWidth::Wide,
            style::BodyWidth::Window,
        ] {
            h.app.tabs.editing.layout.width = width;
            h.settle();
            widths.push(h.get(Role::MultilineTextInput, label).rect().w);
        }
        assert!(
            widths.windows(2).all(|w| w[0] < w[1]),
            "{view:?} {widths:?}"
        );
        assert!((widths[1] - 700.).abs() < 1., "{view:?} {widths:?}");
    }
    h.app.tabs.current_mut().editor.view = super::View::Split;
    h.resize(640, 480);
    h.settle();
    let field = h.get(Role::MultilineTextInput, "Markdown 源码").rect();
    assert!(field.w > 0. && field.w < 320.);
    assert_eq!(h.app.source(), "第一段。\n\n下一段。");
}

#[test]
fn changing_line_spacing_moves_successive_list_items_without_overlapping() {
    for view in [super::View::Live, super::View::Read, super::View::Split] {
        let mut h = draft(LISTS);
        h.app.tabs.current_mut().editor.view = view;
        h.settle();
        let mut distances = Vec::new();
        for spacing in [
            style::LineSpacing::Compact,
            style::LineSpacing::Standard,
            style::LineSpacing::Loose,
        ] {
            h.app.tabs.editing.layout.spacing = spacing;
            h.settle();
            let rows = list_rows(&h);
            for pair in rows.windows(2) {
                assert!(
                    pair[0].bottom() <= pair[1].y + 0.5,
                    "{view:?} {spacing:?} {pair:?}"
                );
            }
            distances.push(rows[1].y - rows[0].y);
            assert_eq!(h.app.source(), LISTS);
        }
        assert!(
            distances.windows(2).all(|d| d[0] < d[1]),
            "{view:?} {distances:?}"
        );
    }
}
