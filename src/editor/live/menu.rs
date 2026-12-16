use std::ops::Range;

use cpui::{Id, Key, Response, Shortcut, Ui};

use super::{Paragraph, Projection};

// CPUI 的原生菜单只操作一个输入框。即时视图的菜单以右击位置和全文选区为准。
pub(super) struct EditMenu {
    open: Option<(Id, usize)>,
    target: Option<Response>,
}

#[derive(PartialEq)]
enum Action {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

fn items(ui: &mut Ui<'_>, range: &Range<usize>, source: &str) -> Option<Action> {
    let l = ui.locale();
    let mut chosen = None;
    for (label, key, disabled, action) in [
        (l.cut, 'x', range.is_empty(), Action::Cut),
        (l.copy, 'c', range.is_empty(), Action::Copy),
        (l.paste, 'v', false, Action::Paste),
        (l.select_all, 'a', source.is_empty(), Action::SelectAll),
    ] {
        if action == Action::SelectAll {
            ui.menu_separator();
        }
        if ui
            .menu_item(label)
            .shortcut(Shortcut::command(key))
            .disabled(disabled)
            .clicked()
        {
            chosen = Some(action);
        }
    }
    chosen
}

impl EditMenu {
    pub fn load(ui: &mut Ui<'_>) -> Self {
        Self {
            open: ui.local("edit-menu", || None),
            target: None,
        }
    }

    pub fn track(&mut self, area: Response, hit: impl FnOnce() -> Option<usize>) {
        // 列表也会接到子控件的右击，优先使用最内层的命中结果。
        if area.secondary_clicked() && !self.target.is_some_and(|r| r.secondary_clicked()) {
            self.open = hit().map(|pos| (area.id(), pos));
        }
        if self.open.is_some_and(|(id, _)| id == area.id()) {
            self.target = Some(area);
        }
    }

    pub fn show(
        self,
        ui: &mut Ui<'_>,
        full: &Response,
        page: &Paragraph<'_>,
        projection: &Projection<'_>,
    ) -> Option<Range<usize>> {
        let (_, at) = self.open?;
        let source = page.source;
        let mut range = page.selection.range();
        if !(range.start..=range.end).contains(&at) {
            range = at..at;
        }
        let choice = self.target.and_then(|target| {
            ui.context_menu(&target)
                .children(|ui| items(ui, &range, source))
        });
        let pending = if choice == Some(None) {
            self.open
        } else {
            None
        };
        ui.local_mut("edit-menu", || None, |slot| *slot = pending);
        let original = page.selection.anchor..page.selection.caret;
        if ui.input().keys.contains(&Key::Escape) {
            return Some(original);
        }
        let selected = source.get(range.clone())?;
        let text = match choice.flatten()? {
            Action::SelectAll => return Some(0..source.len()),
            Action::Copy => {
                ui.copy_text(selected);
                return Some(original);
            }
            Action::Cut => {
                ui.copy_text(selected);
                String::new()
            }
            Action::Paste => match ui.clipboard_text() {
                Some(text) if !text.is_empty() => text,
                _ => return Some(original),
            },
        };
        let row = &page.rows[page.index].range;
        if range.start >= row.start && range.end <= row.end {
            let edit = projection.splice(range, &text);
            ui.replace_text(full, edit.target, &edit.text);
            return Some(edit.selection);
        }
        let caret = range.start + text.len();
        ui.replace_text(full, range, &text);
        Some(caret..caret)
    }
}
