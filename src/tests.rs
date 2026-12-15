use super::Fenlune;
use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};

#[test]
fn composition_stays_in_source_until_committed() {
    let mut harness = Harness::new(Fenlune::default());
    let composing = harness.compose("yueguang");
    assert!(composing.ime && composing.ime_area.is_some());
    harness.shortcut(Shortcut::command('e'));
    assert!(!harness.app.read_only);
    assert!(harness.app.source.is_empty());

    harness.type_text("月光");
    harness.key(Key::Enter);
    harness.type_text("Moon 🌙");
    assert_eq!(harness.app.source, "月光\nMoon 🌙");
}

#[test]
fn read_only_round_trip_keeps_unicode_selection_and_undo_history() {
    let mut harness = Harness::new(Fenlune::default());
    harness.type_text("Moon 月光🌙");
    harness.shortcut(Shortcut::new(Key::Left).shift());
    harness.shortcut(Shortcut::new(Key::Left).shift());
    harness.shortcut(Shortcut::command('e'));
    harness.type_text("禁止写入");
    harness.key(Key::Backspace);
    assert_eq!(harness.app.source, "Moon 月光🌙");

    harness.shortcut(Shortcut::command('e'));
    assert_eq!(harness.key(Key::Copy).clipboard.as_deref(), Some("光🌙"));
    harness.key(Key::Undo);
    assert!(harness.app.source.is_empty());
    harness.key(Key::Redo);
    assert_eq!(harness.app.source, "Moon 月光🌙");
}

#[test]
fn resizing_and_clicking_back_to_source_restore_typing() {
    let mut harness = Harness::new(Fenlune::default());
    harness.type_text("第一行");
    let role = Role::MultilineTextInput;
    let before = harness.get(role, "Markdown 源码").rect();
    harness.click(Role::RadioButton, "只读");
    assert!(harness.app.read_only);
    harness.resize(400, 280);
    let after = harness.get(role, "Markdown 源码").rect();
    assert!(after.w < before.w && after.h < before.h);
    harness.click(Role::RadioButton, "源码");
    harness.key(Key::Enter);
    harness.type_text("第二行");
    assert_eq!(harness.app.source, "第一行\n第二行");
}
