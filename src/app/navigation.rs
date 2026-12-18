use std::ops::Range;

use cpui::{KeyCode, Ui};

use crate::editor::TextUpdate;
use crate::tabs::{Tab, Tabs};

use crate::workflow::Command;

use super::Fenlune;
use super::shortcuts::Binding;

const LIMIT: usize = 100;

#[derive(PartialEq)]
pub(crate) struct Location {
    id: u64,
    revision: u64,
    selection: Range<usize>,
}

impl Location {
    fn selection_in(self, tab: &Tab) -> Range<usize> {
        if self.revision == tab.revision {
            return self.selection;
        }
        // 整篇重写或原位置已被删除时，回到最近的标题。无标题时落在有效字符边界。
        let source = &tab.document.source;
        let at = self.selection.end;
        let offset = tab
            .editor
            .outline(source)
            .into_iter()
            .min_by_key(|h| h.offset.abs_diff(at))
            .map_or_else(
                || source.floor_char_boundary(at.min(source.len())),
                |h| h.offset,
            );
        offset..offset
    }

    fn shift(&mut self, inserted: &Range<usize>, removed: usize) {
        let end = inserted.start + removed;
        let adjust = |at: usize| {
            if at >= end {
                at - removed + inserted.len()
            } else {
                at.min(inserted.start)
            }
        };
        let lost = (inserted.start..end).contains(&self.selection.end);
        self.selection = adjust(self.selection.start)..adjust(self.selection.end);
        if !lost {
            self.revision += 1;
        }
    }
}

#[derive(Default)]
pub(super) struct Navigation {
    back: Vec<Location>,
    forward: Vec<Location>,
}

#[derive(Clone, Copy)]
pub(crate) struct Directions {
    pub back: bool,
    pub forward: bool,
}

impl Navigation {
    pub fn directions(&self, tabs: &Tabs) -> Directions {
        Directions {
            back: available(&self.back, tabs),
            forward: available(&self.forward, tabs),
        }
    }

    pub fn edited(&mut self, tab: &Tab, change: &TextUpdate) {
        let (TextUpdate::Line {
            inserted,
            removed_bytes,
            ..
        }
        | TextUpdate::Block {
            inserted,
            removed_bytes,
        }) = change
        else {
            return;
        };
        for place in self.back.iter_mut().chain(&mut self.forward) {
            if place.id == tab.id && place.revision == tab.revision {
                place.shift(inserted, *removed_bytes);
            }
        }
    }
}

fn push(stack: &mut Vec<Location>, place: Location) {
    if stack.last() == Some(&place) {
        return;
    }
    if stack.len() == LIMIT {
        stack.remove(0);
    }
    stack.push(place);
}

fn available(stack: &[Location], tabs: &Tabs) -> bool {
    stack.iter().rev().any(|place| tabs.get(place.id).is_some())
}

fn take_open(stack: &mut Vec<Location>, tabs: &Tabs) -> Option<Location> {
    while let Some(place) = stack.pop() {
        if tabs.get(place.id).is_some() {
            return Some(place);
        }
    }
    None
}

impl Fenlune {
    pub(super) fn take_navigation_shortcut(&self, ui: &mut Ui<'_>) -> Option<Command> {
        let &[chord] = ui.input().shortcuts.as_slice() else {
            return None;
        };
        let (command, stack) = if Binding::Back.key(ui) == Some(chord) {
            (Command::Back, &self.navigation.back)
        } else if Binding::Forward.key(ui) == Some(chord) {
            (Command::Forward, &self.navigation.forward)
        } else {
            return None;
        };
        // Alt 加方向键也会移动光标。没有目的地时只拦下原生按键，保留正文焦点和选区。
        if let KeyCode::Named(key) = chord.key {
            ui.take_key(key);
        }
        available(stack, &self.tabs).then_some(command)
    }

    pub(crate) fn location(&self, ui: &Ui<'_>) -> Location {
        let tab = self.tabs.current();
        Location {
            id: tab.id,
            revision: tab.revision,
            selection: tab.editor.location(ui),
        }
    }

    pub(crate) fn follow(&mut self, from: Location, offset: Option<usize>) {
        let tab = self.tabs.current_mut();
        if from.id != tab.id || offset.is_some_and(|at| at != from.selection.end) {
            push(&mut self.navigation.back, from);
            self.navigation.forward.clear();
        }
        if let Some(at) = offset {
            tab.editor.jump(at);
        }
    }

    pub(crate) fn go_back(&mut self, ui: &mut Ui<'_>) {
        if let Some(place) = take_open(&mut self.navigation.back, &self.tabs) {
            let current = self.location(ui);
            push(&mut self.navigation.forward, current);
            self.visit(ui, place);
        }
    }

    pub(crate) fn go_forward(&mut self, ui: &mut Ui<'_>) {
        if let Some(place) = take_open(&mut self.navigation.forward, &self.tabs) {
            let current = self.location(ui);
            push(&mut self.navigation.back, current);
            self.visit(ui, place);
        }
    }

    fn visit(&mut self, ui: &mut Ui<'_>, place: Location) {
        self.floating = false;
        self.tabs.activate(place.id);
        let tab = self.tabs.current_mut();
        let selection = place.selection_in(tab);
        tab.editor.reveal(selection);
        ui.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use cpui::{Key, Shortcut};
    use cpui_test::Role;

    use crate::tests::draft;

    use super::{LIMIT, Location, push};

    #[test]
    fn duplicate_visits_do_not_evict_a_different_location() {
        let mut stack = Vec::new();
        for i in 0..LIMIT + 2 {
            for _ in 0..2 {
                push(
                    &mut stack,
                    Location {
                        id: 1,
                        revision: 0,
                        selection: i..i,
                    },
                );
            }
        }
        assert_eq!(stack.len(), LIMIT);
        assert_eq!(stack[0].selection, 2..2);
        assert_eq!(stack.last().unwrap().selection, LIMIT + 1..LIMIT + 1);
    }

    #[test]
    fn deleted_position_returns_to_a_nearby_heading_and_new_jump_replaces_forward_history() {
        let initial =
            "# 甲\n\n第一章的内容比较长，接下来是下一章。\n\n# 乙\n\n删除这句\n\n# 丙\n\n尾声";
        let mut h = draft(initial);
        h.resize(940, 600);
        let at = initial.find("删除").unwrap();
        h.app.tabs.current_mut().editor.jump(at + 3);
        h.settle();
        h.click(Role::Tab, "大纲");
        h.click(Role::Link, "丙");
        h.settle();
        h.app
            .tabs
            .current_mut()
            .editor
            .reveal(at..at + "删除这句\n\n".len());
        h.settle();
        h.key(Key::Delete);
        h.settle();
        h.shortcut(Shortcut::new(Key::Left).alt());
        h.settle();
        let tab = h.app.tabs.current();
        let before = tab.document.source.clone();
        let revision = tab.revision;
        assert!(h.app.navigation.directions(&h.app.tabs).forward);
        h.type_text("位置");
        h.settle();
        assert!(h.app.tabs.current().document.source.contains("位置# 丙"));
        h.key(Key::Undo);
        h.settle();
        h.click(Role::Link, "甲");
        h.settle();
        let after = h.app.tabs.current();
        assert_eq!(after.document.source, before);
        assert_eq!(after.revision, revision + 2);
        assert!(!h.app.navigation.directions(&h.app.tabs).forward);
        h.shortcut(Shortcut::new(Key::Right).alt());
        h.settle();
        h.type_text("开头");
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("开头{before}")
        );
    }
}
