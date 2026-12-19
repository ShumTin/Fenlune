use std::time::Duration;

use fenlune_editor::{Edit, EditorCore, TextUpdate, indent, outdent, splice};

#[test]
fn reversed_multiline_selection_keeps_its_direction_and_skips_the_last_line() {
    let original = "首🌙\n  乙\n末行";
    let mut source = original.to_owned();
    let mut core = EditorCore::default();
    let range = source.find('末').unwrap().."首".len();
    core.select(&source, range.clone());
    let change = indent(&source, &core.selection());
    let mut copy = source.clone();
    core.apply(&mut source, change)
        .unwrap()
        .sync_text(&mut copy, &source);
    assert_eq!(copy, "\t首🌙\n\t  乙\n末行");
    assert_eq!(source, copy);
    let selected = core.selection();
    assert_eq!(&source[selected.end..selected.start], "🌙\n\t  乙\n");
    let change = outdent(&source, &selected);
    core.apply(&mut source, change).unwrap();
    assert_eq!(source, original);
    assert_eq!(core.selection(), range);
    core.undo(&mut source).unwrap();
    assert_eq!(core.selection(), selected);
    core.undo(&mut source).unwrap();
    assert_eq!(source, original);
    assert_eq!(core.selection(), range);
    core.redo(&mut source).unwrap();
    assert_eq!(source, copy);
}

#[test]
fn outdent_removes_one_tab_or_at_most_four_spaces_and_preserves_content() {
    let mut source = "\t\t标题\n      代码\n  短缩进\n正文\t内容\n".to_owned();
    let mut core = EditorCore::default();
    let change = outdent(&source, &(0..source.len()));
    core.apply(&mut source, change).unwrap();
    assert_eq!(source, "\t标题\n  代码\n短缩进\n正文\t内容\n");
    assert_eq!(core.selection(), 0..source.len());
}

#[test]
fn editing_repeated_text_and_unicode_is_anchored_to_the_original_selection() {
    let mut core = EditorCore::default();
    let mut source = "月月".to_owned();
    core.select(&source, 0..0);
    let update = core.reconcile(&mut source, "月月月", 3..3).unwrap();
    assert_eq!(
        update,
        TextUpdate::Line {
            inserted: 0..3,
            removed_bytes: 0,
            removed_chars: 0
        }
    );
    let end = source.len();
    core.select(&source, end..3);
    let update = core.reconcile(&mut source, "月🌙", 7..7).unwrap();
    assert_eq!(
        update,
        TextUpdate::Line {
            inserted: 3..7,
            removed_bytes: 6,
            removed_chars: 2
        }
    );
    core.undo(&mut source).unwrap();
    assert_eq!(source, "月月月");
    assert_eq!(core.selection(), end..3);
    core.apply(&mut source, splice(3..end, "光")).unwrap();
    assert_eq!(source, "月光");
    assert!(!core.can_redo());
}

#[test]
fn composition_is_one_step_and_cancellation_does_not_discard_redo() {
    let mut core = EditorCore::default();
    let mut source = String::new();
    core.typing(Duration::ZERO);
    core.reconcile(&mut source, "a", 1..1);
    core.typing(Duration::from_millis(300));
    core.reconcile(&mut source, "ab", 2..2);
    core.begin_composition();
    assert!(core.composing());
    assert_eq!(source, "ab");
    core.end_composition();
    core.reconcile(&mut source, "ab月光", 8..8);
    core.undo(&mut source).unwrap();
    assert_eq!(source, "ab");
    core.begin_composition();
    core.end_composition();
    core.redo(&mut source).unwrap();
    assert_eq!(source, "ab月光");
    core.undo(&mut source).unwrap();
    core.undo(&mut source).unwrap();
    assert!(source.is_empty() && !core.can_undo());
}

#[test]
fn invalid_byte_offsets_do_not_split_text_or_damage_undo() {
    let mut core = EditorCore::default();
    let mut source = "月🌙".to_owned();
    let outside = usize::MAX;
    core.select(&source, outside..4);
    assert_eq!(core.selection(), source.len().."月".len());
    assert!(core.apply(&mut source, splice(0..4, "错")).is_none());
    assert!(core.apply(&mut source, splice(8..8, "错")).is_none());
    assert!(
        core.apply(&mut source, splice(outside..outside, "错"))
            .is_none()
    );
    assert_eq!(source, "月🌙");
    assert!(!core.can_undo());
    let unchanged = Edit {
        target: 0..3,
        text: "月".into(),
        selection: 0..0,
    };
    assert!(core.apply(&mut source, unchanged).is_none());
    assert_eq!(core.selection(), 0..0);
    assert!(!core.can_undo());
}

#[test]
fn independent_documents_do_not_share_typing_or_undo() {
    let mut a = EditorCore::default();
    let mut b = EditorCore::default();
    let mut one = String::from("原稿");
    let mut two = String::new();
    a.apply(&mut one, splice(0..0, "第一篇")).unwrap();
    b.apply(&mut two, splice(0..0, "第二篇")).unwrap();
    a.undo(&mut one).unwrap();
    assert_eq!(one, "原稿");
    assert_eq!(two, "第二篇");
    assert!(a.can_redo() && !b.can_redo());
    assert_eq!(b.selection(), two.len()..two.len());
}

#[test]
fn forward_delete_targets_the_correct_identical_character_and_noop_keeps_redo() {
    let mut source = String::from("月月月");
    let mut core = EditorCore::default();
    core.select(&source, 3..3);
    let update = core.reconcile(&mut source, "月月", 3..3).unwrap();
    assert_eq!(
        update,
        TextUpdate::Line {
            inserted: 3..3,
            removed_bytes: 3,
            removed_chars: 1
        }
    );
    core.undo(&mut source).unwrap();
    assert_eq!(source, "月月月");
    assert!(core.reconcile(&mut source, "月月月", 0..3).is_none());
    assert!(core.can_redo());
    assert_eq!(core.selection(), 0..3);
    core.redo(&mut source).unwrap();
    assert_eq!(source, "月月");
    assert_eq!(core.selection(), 3..3);
}
