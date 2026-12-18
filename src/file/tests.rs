use crate::document::Document;
use crate::file::FileError;
use std::fs;
use std::io::{self, Write};
use tempfile::tempdir;

#[test]
fn editing_preserves_bom_crlf_and_absence_of_final_newline() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("月光 草稿.md");
    fs::write(&path, "\u{feff}# 草稿\r\n\r\n月光🌙").unwrap();
    let mut doc = Document::open(&path).unwrap();
    assert_eq!(doc.source, "# 草稿\n\n月光🌙");
    assert_eq!(doc.encoding(), "UTF-8 BOM");
    assert_eq!(doc.line_ending(), "CRLF");
    assert!(!doc.dirty());
    doc.source.push_str(" 中文");
    doc.save(&path).unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        "\u{feff}# 草稿\r\n\r\n月光🌙 中文".as_bytes()
    );
    assert!(!doc.dirty());
    assert_eq!(Document::open(&path).unwrap().source, doc.source);
}

#[test]
fn saving_blank_document_and_later_edits_tracks_the_latest_baseline() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("new.md");
    let mut doc = Document::default();
    doc.save(&path).unwrap();
    assert!(fs::read(&path).unwrap().is_empty());
    doc.source.push_str("第一行\n第二行\n");
    doc.save(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), "第一行\n第二行\n".as_bytes());
    doc.source.push('🌙');
    assert!(doc.dirty());
    doc.source.pop();
    assert!(!doc.dirty());
    doc.source.push_str("第三行");
    doc.save(&path).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), doc.source);
}

#[test]
fn unchanged_save_skips_replacement_and_preserves_mixed_endings() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("mixed.md");
    let original = "一\r\n二\n三\r";
    fs::write(&path, original).unwrap();
    let mut doc = Document::open(&path).unwrap();
    assert!(doc.mixed());
    assert_eq!(doc.source, "一\n二\n三\n");
    doc.save(&path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    doc.source.push('四');
    doc.save(&path).unwrap();
    assert!(!doc.mixed());
    assert_eq!(fs::read_to_string(&path).unwrap(), "一\n二\n三\n四");
}

#[test]
fn invalid_utf8_is_rejected_without_lossy_conversion() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("bad.md");
    let bytes = [0xef, 0xbb, 0xbf, 0xff];
    fs::write(&path, bytes).unwrap();
    assert!(matches!(Document::open(&path), Err(FileError::InvalidUtf8)));
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn external_format_only_change_cannot_be_overwritten_via_alias() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("draft.md");
    fs::write(&path, "一\r\n二").unwrap();
    let mut doc = Document::open(&path).unwrap();
    doc.source.push_str("\n三");
    fs::write(&path, "一\n二").unwrap();
    let alias = fs::canonicalize(&path).unwrap();
    assert!(doc.save(&alias).unwrap_err().is_conflict());
    assert!(doc.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "一\n二");
    let copy = dir.path().join("copy.md");
    doc.save(&copy).unwrap();
    assert_eq!(fs::read_to_string(copy).unwrap(), "一\r\n二\r\n三");
    assert!(!doc.dirty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn save_as_replaces_only_the_chosen_file_and_switches_conflict_baseline() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("first.md");
    let copy = dir.path().join("second.md");
    fs::write(&path, "初稿").unwrap();
    fs::write(&copy, "旧副本").unwrap();
    let mut doc = Document::open(&path).unwrap();
    doc.save(&copy).unwrap();
    assert_eq!(doc.path.as_deref(), Some(copy.as_path()));
    assert_eq!(fs::read_to_string(&copy).unwrap(), "初稿");
    fs::write(&copy, "其他程序的修改").unwrap();
    doc.source.push('。');
    assert!(doc.save(&copy).unwrap_err().is_conflict());
    assert_eq!(fs::read_to_string(&copy).unwrap(), "其他程序的修改");
    assert_eq!(fs::read_to_string(path).unwrap(), "初稿");
}

#[test]
fn moving_the_parent_directory_is_a_conflict_too() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("original");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("draft.md");
    fs::write(&path, "文本").unwrap();
    let mut doc = Document::open(&path).unwrap();
    doc.source.push('。');
    fs::rename(&folder, dir.path().join("moved")).unwrap();
    assert!(doc.save(&path).unwrap_err().is_conflict());
    assert!(!path.exists());
    assert!(doc.dirty());
}

#[test]
fn missing_original_is_not_silently_recreated() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("draft.md");
    fs::write(&path, "old").unwrap();
    let mut doc = Document::open(&path).unwrap();
    fs::rename(&path, dir.path().join("moved.md")).unwrap();
    doc.source.push_str(" new");
    assert!(doc.save(&path).unwrap_err().is_conflict());
    assert!(!path.exists());
    assert_eq!(doc.source, "old new");
    assert!(doc.dirty());
}

#[test]
fn failed_replacement_keeps_the_path_format_and_saved_text() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("draft.md");
    let original = "一\r\n二\n";
    fs::write(&path, original).unwrap();
    let mut doc = Document::open(&path).unwrap();
    let blocked = dir.path().join("target.md");
    fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("item"), "keep").unwrap();
    doc.source.push('三');
    assert!(doc.save(&blocked).is_err());
    assert_eq!(doc.path.as_deref(), Some(path.as_path()));
    assert_eq!(doc.source, "一\n二\n三");
    assert!(doc.dirty());
    assert!(doc.mixed());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
    assert_eq!(fs::read_to_string(blocked.join("item")).unwrap(), "keep");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn export_rechecks_new_and_existing_targets_after_rendering() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("交付.html");
    for other in ["渲染中创建", "渲染中修改"] {
        let result = super::export(&path, "html", || {
            fs::write(&path, other).unwrap();
            Ok("生成的页面".as_bytes().to_owned())
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), other);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[test]
fn incomplete_staging_never_replaces_a_saved_document_or_recovery_copy() {
    let dir = tempdir().unwrap();
    for name in ["文稿.md", "draft.recovery"] {
        let path = dir.path().join(name);
        fs::write(&path, "上一次成功写入").unwrap();
        let result = super::stage(&path, |temp| {
            temp.write_all(b"partial")?;
            Err(io::ErrorKind::StorageFull.into())
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read_to_string(&path).unwrap(), "上一次成功写入");
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[cfg(windows)]
#[test]
fn read_only_original_keeps_the_draft_editable_and_can_be_saved_as_a_copy() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("只读.md");
    let copy = dir.path().join("副本.md");
    fs::write(&path, "\u{feff}旧稿\r\n").unwrap();
    let mut doc = Document::open(&path).unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    doc.source.push_str("修改");
    let result = doc.save(&path);
    fs::set_permissions(&path, original).unwrap();
    assert!(matches!(result, Err(FileError::Io(_))));
    assert!(doc.dirty());
    assert_eq!(doc.path.as_ref(), Some(&path));
    doc.source.push('。');
    doc.save(&copy).unwrap();
    assert!(!doc.dirty());
    assert_eq!(
        fs::read(&copy).unwrap(),
        "\u{feff}旧稿\r\n修改。".as_bytes()
    );
    assert_eq!(fs::read(&path).unwrap(), "\u{feff}旧稿\r\n".as_bytes());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}
