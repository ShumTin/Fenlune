use std::ops::Range;

use cpui::{Key, Rect, Response, Ui};

use super::{Projection, hit, line_metrics};

// 两个显示行共用同一字节位置时，CPUI 默认绘制下行首。仅 End 需要记住上行末。
struct Edge {
    line: Range<usize>,
    caret: Rect,
    width: f32,
}

pub(super) fn line_end(
    ui: &mut Ui<'_>,
    field: Option<Response>,
    projection: &Projection<'_>,
    selection: &Range<usize>,
) -> Option<Rect> {
    let previous = ui.local_mut("wrap-end", || None::<Edge>, Option::take);
    let field = field.filter(Response::focused)?;
    let input = ui.input();
    if input.pressed || !input.text.is_empty() || !input.preedit.is_empty() {
        return None;
    }
    if previous.is_none() && input.keys.as_slice() != [Key::End] {
        return None;
    }
    let width = field.rect().w;
    let advance = line_metrics(ui).1;
    let mut edge = previous
        .filter(|e| e.line.end == selection.end && e.width == width && e.caret.h == advance);
    match input.keys.as_slice() {
        &[key @ (Key::Home | Key::End)] if !input.command => {
            if key == Key::End && edge.is_none() {
                let font = projection.font(ui.theme().font_size);
                let (line, caret) =
                    hit::wrap_end(ui, &projection.text, selection.end, width, font, advance)?;
                edge = Some(Edge { line, caret, width });
            }
            let line = &edge.as_ref()?.line;
            let pos = if key == Key::Home {
                line.start
            } else {
                line.end
            };
            let anchor = if input.shift { selection.start } else { pos };
            ui.take_key(key);
            ui.select_text(&field, anchor..pos);
            if key == Key::Home {
                return None;
            }
        }
        [] | [Key::Copy] => {}
        _ => return None,
    }
    let caret = edge.as_ref()?.caret;
    ui.local_mut("wrap-end", || None, |slot| *slot = edge);
    Some(caret)
}
pub(super) fn draw_caret(ui: &mut Ui<'_>, field: &Response, caret: Rect) {
    ui.set_ime_caret(field, caret);
    let color = ui.theme().accent;
    let height = line_metrics(ui).0;
    ui.column()
        .absolute()
        .left(caret.x)
        .top(caret.y)
        .size(1.5, height)
        .bg(color);
}

#[cfg(test)]
mod tests {
    use cpui::{Font, FontSystem, Key, Shortcut};
    use cpui_test::{Harness, Role, Setup};

    use crate::app::Fenlune;
    use crate::style;
    use crate::tests::draft;

    fn code_draft(source: &str) -> Harness<Fenlune> {
        let setup = Setup::new().theme(style::light()).fonts(style::fonts());
        let mut h = Harness::with(setup, Fenlune::default());
        h.resize(440, 600);
        h.type_text(source);
        h.settle();
        h
    }

    #[test]
    fn dragging_from_a_wrapped_code_line_keeps_the_original_character() {
        let raw = format!("```rs\n{}WW\n```\n\n后文", "i".repeat(53));
        let start = raw.find("WW").unwrap();
        let mut h = code_draft(&raw);
        h.app.tabs.current_mut().editor.jump(start);
        h.settle();
        let caret = h.output().ime_area.unwrap();
        let field = h.get(Role::MultilineTextInput, "当前段落").rect();
        assert!(caret.y >= field.y + 2. * caret.h, "{field:?} {caret:?}");
        let next = h.get(Role::Label, "后文").rect();
        h.drag_at((caret.x, caret.y + 5.), (next.x + 1., next.y + 5.));
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("WW\n```\n\n"));
        assert_eq!(h.app.tabs.current().document.source, raw);
    }

    #[test]
    fn selected_code_keeps_its_monospace_layout_for_hit_testing_and_composition() {
        let raw = format!("~~~rs\n{}WW\n~~~\n\n后文", "i".repeat(53));
        let start = raw.find("WW").unwrap();
        let mut h = code_draft(&raw);
        h.app.tabs.current_mut().editor.jump(start);
        h.settle();
        let caret = h.output().ime_area.unwrap();
        h.app.tabs.current_mut().editor.reveal(start..raw.len());
        h.settle();
        let selected = h.compose("xin").ime_area.unwrap();
        assert!(
            (caret.x - selected.x).abs() < 1. && (caret.y - selected.y).abs() < 1.,
            "{caret:?} → {selected:?}"
        );
        let code = h.get(Role::Label, raw.split("\n\n").next().unwrap()).rect();
        assert!(code.h > 3. * caret.h);
        h.compose("");
        h.settle();
        h.click_at((caret.x, caret.y + 5.));
        h.type_text("新");
        assert_eq!(
            h.app.tabs.current().document.source,
            raw.replace("WW", "新WW")
        );
    }

    #[test]
    fn wrapped_code_preview_maps_the_second_line_to_the_right_source_byte() {
        let code = "i".repeat(68);
        let raw = format!("```\n{code}\n```\n\n后文");
        let mut h = code_draft(&raw);
        let bounds = h.get(Role::Label, &code).rect();
        let fonts = FontSystem::new(&style::fonts()).unwrap();
        let glyph = fonts.measure(Font::mono(16.), "i");
        let wrap = (bounds.w / glyph).floor() as usize;
        assert!(
            wrap + 5 < code.len() && code.len() <= 2 * wrap,
            "{bounds:?} {glyph:?} {wrap}"
        );
        h.click_at((bounds.x + 5. * glyph, bounds.y + bounds.h * 0.75));
        h.type_text("新");
        let mut expected = raw;
        expected.insert("```\n".len() + wrap + 5, '新');
        assert_eq!(h.app.tabs.current().document.source, expected);
    }

    #[test]
    fn typing_after_end_uses_the_painted_caret_without_adding_a_line_break() {
        let raw = "春夏秋冬".repeat(32);
        let mut h = draft(&raw);
        h.resize(440, 600);
        h.shortcut(Shortcut::command(Key::Home));
        h.settle();
        h.shortcut(Shortcut::new(Key::Down).shift());
        let first = h.key(Key::Copy).clipboard.unwrap();
        h.key(Key::Left);
        h.settle();
        let before = h.snapshot().pixels.to_vec();
        h.key(Key::End);
        h.settle();
        let caret = h.output().ime_area.unwrap();
        let after = h.snapshot();
        let changed = (caret.y as usize..caret.bottom() as usize)
            .filter(|y| {
                let x = y * after.width as usize + caret.x as usize;
                before[x..x + 2] != after.pixels[x..x + 2]
            })
            .count();
        assert!(changed > 5, "行末未绘制光标 {caret:?}");
        h.type_text("新");
        let mut expected = raw.clone();
        expected.insert(first.len(), '新');
        assert_eq!(h.app.tabs.current().document.source, expected);
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, raw);
    }
}
