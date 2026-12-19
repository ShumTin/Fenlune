use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};
use tempfile::tempdir;

use super::{NAME, TrashSettings};

fn index(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(root.join(NAME)).unwrap()).unwrap()
}

fn modified_ns(path: &Path) -> u128 {
    fs::metadata(path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

#[test]
fn records_survive_switching_bins_and_restore_to_their_own_locations() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut settings = TrashSettings::for_root(root);
    let bin = root.join("另一个目录");
    fs::create_dir(&bin).unwrap();
    let stored = root.join("trash/笔记 (2).md");
    let original = root.join("笔记.md");
    let other = bin.join("笔记.md");
    let bytes = "\u{feff}原始\r\n正文\r\n".as_bytes();
    fs::write(&stored, bytes).unwrap();
    fs::write(&other, "其他内容").unwrap();
    settings.remember(&stored, &original).unwrap();
    settings.choose_directory(bin).unwrap();
    let second = root.join("其他稿件/笔记.md");
    settings.remember(&other, &second).unwrap();
    assert_eq!(settings.list().unwrap()[0].original.as_ref(), Some(&second));
    let saved = index(root);
    assert_eq!(saved["version"], 1);
    let entries = saved["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    let entry = entries
        .iter()
        .find(|record| record["stored_path"] == json!(stored))
        .unwrap();
    assert_eq!(entry["original_path"], json!(original));
    assert_eq!(entry["modified_ns"], json!(modified_ns(&stored)));
    let settings = TrashSettings::for_root(root);
    let items = settings.list().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].original.as_ref(), Some(&original));
    items[0].select().unwrap().restore(&original).unwrap();
    settings.forget(&stored).unwrap();
    assert_eq!(fs::read(original).unwrap(), bytes);
    let updated = index(root);
    assert_eq!(updated["entries"].as_array().unwrap().len(), 1);
    assert_eq!(updated["entries"][0]["stored_path"], json!(other));
    assert_eq!(updated["entries"][0]["original_path"], json!(second));
}

#[test]
fn new_metadata_distinguishes_the_renamed_copy_and_never_stores_the_body() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let settings = TrashSettings::for_root(root);
    assert!(!root.join(NAME).exists());
    let stored = root.join("trash/周报.最终 (3).md");
    let original = root.join("原文件/周报.最终.md");
    let body = "正文不进入回收站索引";
    fs::write(&stored, body).unwrap();
    let meta = fs::metadata(&stored).unwrap();
    settings.remember(&stored, &original).unwrap();
    let saved = index(root);
    let item = &saved["entries"][0];
    assert_eq!(item["stored_name"], "周报.最终 (3).md");
    assert_eq!(item["original_name"], "周报.最终.md");
    assert_eq!(item["extension"], "md");
    assert_eq!(item["readonly"], meta.permissions().readonly());
    assert_eq!(item["size_bytes"], body.len());
    assert_eq!(item["modified_ns"], json!(modified_ns(&stored)));
    assert!(item["removed_ns"].as_u64().unwrap() > 0);
    if let Ok(created) = meta.created() {
        assert_eq!(
            item["created_ns"],
            json!(created.duration_since(UNIX_EPOCH).unwrap().as_nanos())
        );
    }
    assert!(!saved.to_string().contains(body));
    assert!(!root.join("trash-index.txt").exists());
    let mut changed = saved;
    changed["entries"][0]["created_ns"] = json!(123);
    fs::write(root.join(NAME), changed.to_string()).unwrap();
    assert!(settings.list().unwrap()[0].original.is_none());
}

#[test]
fn an_unindexed_document_requires_a_manual_destination_even_with_a_text_index() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let settings = TrashSettings::for_root(root);
    let stored = root.join("trash/旧文.md");
    let original = root.join("旧文.md");
    fs::write(&stored, "正文").unwrap();
    let line = format!(
        "{}\t{}\t6\t{}\t5\n",
        stored.display(),
        original.display(),
        modified_ns(&stored)
    );
    let ignored = root.join("trash-index.txt");
    fs::write(&ignored, &line).unwrap();
    let items = settings.list().unwrap();
    assert!(items[0].original.is_none());
    assert!(items[0].select().is_ok());
    assert!(!root.join(NAME).exists());
    let new_item = root.join("trash/新文.md");
    fs::write(&new_item, "新文").unwrap();
    settings.remember(&new_item, &root.join("新文.md")).unwrap();
    assert_eq!(index(root)["entries"].as_array().unwrap().len(), 1);
    assert_eq!(index(root)["entries"][0]["stored_path"], json!(new_item));
    assert_eq!(fs::read_to_string(ignored).unwrap(), line);
}

#[test]
fn broken_duplicate_or_future_records_do_not_get_rewritten() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let settings = TrashSettings::for_root(root);
    let stored = root.join("trash/文稿.txt");
    let original = root.join("文稿原位置/文稿.txt");
    fs::write(&stored, "原文").unwrap();
    settings.remember(&stored, &original).unwrap();
    let saved = index(root);
    let row = &saved["entries"][0];
    let duplicate = json!({"version":1,"entries":[row,row]}).to_string();
    let mut inconsistent = saved;
    inconsistent["entries"][0]["original_name"] = json!("其他文件.md");
    for bad in [
        "{",
        r#"{"version":999,"entries":[]}"#,
        r#"{"version":1,"entries":[{}]}"#,
        &duplicate,
        &inconsistent.to_string(),
    ] {
        fs::write(root.join(NAME), bad).unwrap();
        let items = settings.list().unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].original.is_none());
        assert!(settings.remember(&stored, &original).is_err());
        assert!(settings.forget(&stored).is_err());
        assert_eq!(fs::read_to_string(root.join(NAME)).unwrap(), bad);
    }
}
