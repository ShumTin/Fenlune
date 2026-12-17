use std::time::Duration;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};

use crate::app::Fenlune;
use crate::tests::select_view;

fn editors() -> impl Iterator<Item = Harness<Fenlune>> {
    [None, Some("源码视图"), Some("分栏模式")]
        .into_iter()
        .map(|label| {
            let mut h = Harness::new(Fenlune::with_draft());
            if let Some(label) = label {
                select_view(&mut h, label);
            }
            h
        })
}

fn undo_to(h: &mut Harness<Fenlune>, expected: &str) {
    let view = h.app.tabs.current().editor.view;
    h.key(Key::Undo);
    let tab = h.app.tabs.current();
    assert_eq!(tab.document.source, expected, "{view:?}");
    assert_eq!(tab.editor.view, view);
}

#[test]
fn consecutive_typing_undoes_and_redoes_together_in_every_editor() {
    for mut h in editors() {
        for ch in ["a", "b", "c"] {
            h.type_text(ch);
            h.settle();
        }
        assert_eq!(h.app.tabs.current().document.source, "abc");
        h.advance(Duration::from_secs(2));
        h.type_text("d");
        undo_to(&mut h, "abc");
        undo_to(&mut h, "");
        h.key(Key::Redo);
        assert_eq!(h.app.tabs.current().document.source, "abc");
    }
}

#[test]
fn composition_commit_is_one_step_separate_from_typing_on_both_sides() {
    for mut h in editors() {
        h.type_text("a");
        h.compose("yue");
        h.compose("yueguang");
        assert_eq!(h.app.tabs.current().document.source, "a");
        h.type_text("月光");
        h.compose("hao");
        h.type_text("好");
        h.type_text("b");
        undo_to(&mut h, "a月光好");
        undo_to(&mut h, "a月光");
        undo_to(&mut h, "a");
        undo_to(&mut h, "");
    }
}

#[test]
fn cancelled_composition_keeps_the_redo_step() {
    for mut h in editors() {
        h.type_text("初稿");
        undo_to(&mut h, "");
        h.compose("shi");
        h.compose("");
        assert!(!h.app.tabs.current().document.dirty());
        h.key(Key::Redo);
        assert_eq!(h.app.tabs.current().document.source, "初稿");
    }
}

#[test]
fn returning_to_the_same_position_starts_a_new_typing_group() {
    for mut h in editors() {
        h.type_text("a");
        h.key(Key::Left);
        h.key(Key::Right);
        h.type_text("b");
        assert_eq!(h.app.tabs.current().document.source, "ab");
        undo_to(&mut h, "a");
    }
}

#[test]
fn paste_survives_a_following_undo_and_is_removed_in_one_step() {
    for mut h in editors() {
        h.type_text("a");
        h.ctx.input.text.push('字');
        h.shortcut(Shortcut::command('v'));
        h.ctx.input.text.push_str("甲\n\n乙");
        h.shortcut(Shortcut::command('v'));
        h.type_text("b");
        assert_eq!(h.app.tabs.current().document.source, "a字甲\n\n乙b");
        undo_to(&mut h, "a字甲\n\n乙");
        undo_to(&mut h, "a字");
        undo_to(&mut h, "a");
    }
}

#[test]
fn plain_paste_shortcut_keeps_literal_text_and_its_own_undo_step() {
    let literal = "```\n\t原文 **保留**\n```\n";
    for mut h in editors() {
        h.type_text("旧文");
        h.key(Key::SelectAll);
        h.ctx.input.text.push_str(literal);
        h.shortcut(Shortcut::command('v').shift());
        assert_eq!(h.app.tabs.current().document.source, literal);
        h.type_text("续");
        undo_to(&mut h, literal);
        undo_to(&mut h, "旧文");
    }
}

#[test]
fn formatting_and_switching_tabs_end_the_typing_group() {
    for mut h in editors() {
        let view = h.app.tabs.current().editor.view;
        h.type_text("a");
        h.shortcut(Shortcut::command('n'));
        h.type_text("另文");
        h.shortcut(Shortcut::command(Key::Tab));
        assert_eq!(h.app.tabs.current().editor.view, view);
        h.type_text("b");
        h.click(Role::Button, "引用");
        assert_eq!(h.app.tabs.current().document.source, "> ab");
        h.type_text("c");
        undo_to(&mut h, "> ab");
        undo_to(&mut h, "ab");
        undo_to(&mut h, "a");
    }
}
