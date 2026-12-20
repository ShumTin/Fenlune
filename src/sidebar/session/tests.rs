use std::collections::BTreeSet;
use std::fs;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cpui_test::Harness;
use tempfile::tempdir;

use crate::launch;
use crate::sidebar::EntryKind;
use crate::tests::folder_link;

use super::{Loaded, Restore};

#[test]
fn a_late_read_cannot_reopen_a_collapsed_or_closed_root() {
    let temp = tempdir().unwrap();
    let first = temp.path().join("收起");
    let second = temp.path().join("关闭");
    let mut app = launch(None, Some(temp.path().to_owned()));
    for root in [&first, &second] {
        fs::create_dir_all(root.join("旧条目")).unwrap();
        app.sidebar.add_folder(root.clone()).unwrap();
    }
    let mut next = launch(None, Some(temp.path().to_owned()));
    let sidebar = &mut next.sidebar;
    sidebar.load_folder_state();
    let replies: Vec<_> = sidebar
        .entries
        .iter()
        .map(|root| Loaded {
            path: root.path.clone(),
            entries: root.children(),
        })
        .collect();
    sidebar.collapse(0);
    sidebar.close_folder(1);
    for reply in replies {
        sidebar.apply_folder(reply);
    }
    assert_eq!(sidebar.entries.len(), 1);
    assert_eq!(sidebar.entries[0].path, first);
    assert!(sidebar.entries[0].kind == EntryKind::Collapsed);
}

#[test]
fn file_creation_during_restore_retries_the_affected_directory() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("恢复中");
    fs::create_dir(&root).unwrap();
    let mut app = launch(None, Some(temp.path().to_owned()));
    app.sidebar.add_folder(root.clone()).unwrap();
    let mut next = launch(None, Some(temp.path().to_owned()));
    next.sidebar.load_folder_state();
    let (sender, results) = mpsc::channel();
    next.sidebar.session.restore = Restore::Reading {
        results,
        changed: BTreeSet::new(),
    };
    let new_file = root.join("新稿.md");
    fs::write(&new_file, "正文").unwrap();
    next.sidebar.created(&new_file, 0).unwrap();
    sender
        .send(Loaded {
            path: root,
            entries: Ok(Vec::new()),
        })
        .unwrap();
    drop(sender);

    let mut h = Harness::new(next);
    h.resize(980, 700);
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.app.sidebar.entries[0].kind == EntryKind::Loading {
        assert!(Instant::now() < deadline);
        h.frame();
    }
    h.settle();
    assert_eq!(
        folder_link(&h, "新稿.md").node.description(),
        new_file.to_str()
    );
    assert_eq!(h.app.sidebar.entries.len(), 2);
}
