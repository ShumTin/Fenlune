use std::fs;
use std::num::NonZeroU32;
use std::path::Path;

use chrono::{Local, TimeZone};
use tempfile::tempdir;

use crate::app::config;
use crate::file;

use super::compare::Comparison;
use super::policy::{Entry, Policy, Settings};
use super::store::{self, Archive};

mod workflow;

const MINUTE: i64 = 60_000;
const DAY: i64 = 1440 * MINUTE;

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 1, day, hour, minute, 0)
        .unwrap()
        .timestamp_millis()
}

fn entry(saved: i64) -> Entry {
    Entry {
        start: saved,
        saved,
    }
}

fn archive(root: &Path, path: &Path) -> Archive {
    Archive::open(root, path).unwrap().unwrap()
}

fn versions(root: &Path, path: &Path) -> Vec<(i64, String)> {
    let Some(archive) = Archive::open(root, path).unwrap() else {
        return Vec::new();
    };
    archive
        .list()
        .unwrap()
        .into_iter()
        .map(|e| (e.saved, archive.read(e).unwrap()))
        .collect()
}

#[test]
fn fixed_windows_do_not_slide_and_identical_content_does_not_refresh_time() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("history");
    let a = dir.path().join("甲/月光.md");
    let b = dir.path().join("乙/月光.md");
    let settings = Settings::default();
    for (minute, body) in [(0, "A"), (4, "B"), (5, "C"), (12, "C")] {
        store::save(&root, &a, body, settings, at(4, 10, minute)).unwrap();
    }
    store::save(&root, &b, "", settings, at(4, 10, 4)).unwrap();
    assert_eq!(
        versions(&root, &a),
        [(at(4, 10, 5), "C".into()), (at(4, 10, 4), "B".into())]
    );
    assert_eq!(versions(&root, &b), [(at(4, 10, 4), String::new())]);
    let entries = archive(&root, &a).list().unwrap();
    assert_eq!(entries[1].start, at(4, 10, 0));
    assert!(entries[1].label().ends_with("10:04:00"));
}

#[test]
fn example_from_help_has_three_fixed_snapshots_but_one_tiered_snapshot() {
    for policy in [Policy::Fixed, Policy::Tiered] {
        let dir = tempdir().unwrap();
        let root = dir.path().join("history");
        let path = dir.path().join("心情.md");
        let settings = Settings {
            policy,
            ..Settings::default()
        };
        for minute in [5, 25, 55] {
            store::save(
                &root,
                &path,
                &format!("笔记{minute}"),
                settings,
                at(4, 10, minute),
            )
            .unwrap();
        }
        let off = Settings {
            enabled: false,
            ..settings
        };
        store::clean(&root, off, at(6, 12, 0)).unwrap();
        let kept = versions(&root, &path);
        assert_eq!(kept[0], (at(4, 10, 55), "笔记55".into()));
        assert_eq!(kept.len(), if policy == Policy::Fixed { 3 } else { 1 });
    }
}

#[test]
fn exact_age_cutoffs_use_separate_buckets_and_monday_starts_a_new_week() {
    let settings = Settings::default();
    let now = at(20, 13, 45);
    let keep = |times: &[i64]| {
        let items = times.iter().copied().map(entry).collect::<Vec<_>>();
        let retained = settings.keep(&items, now);
        items
            .into_iter()
            .filter(|e| retained.contains(e))
            .map(|e| e.saved)
            .collect::<Vec<_>>()
    };
    for (days, delta) in [(1, 5 * MINUTE), (7, 120 * MINUTE), (30, DAY)] {
        let mark = now - days * DAY;
        assert_eq!(keep(&[mark + 1, mark, mark - delta]), [mark + 1, mark]);
    }
    let expiry = now - 90 * DAY;
    assert_eq!(keep(&[expiry + 1, expiry]), [expiry + 1]);
    let monday = Local
        .with_ymd_and_hms(2025, 12, 15, 0, 0, 0)
        .unwrap()
        .timestamp_millis();
    assert_eq!(
        keep(&[monday, monday - 1, monday - DAY]),
        [monday, monday - 1]
    );
}

#[test]
fn custom_expiry_and_limit_apply_per_document_after_thinning() {
    let now = at(20, 12, 0);
    let mut settings = Settings {
        tiered_days: NonZeroU32::new(3).unwrap(),
        ..Settings::default()
    };
    assert!(settings.keep(&[entry(now - 3 * DAY)], now).is_empty());
    settings.tiered_days = NonZeroU32::new(180).unwrap();
    let old = entry(now - 100 * DAY);
    assert_eq!(
        settings.keep(&[old, entry(old.saved - MINUTE)], now).len(),
        1
    );
    settings.interval_minutes = NonZeroU32::new(1).unwrap();
    for policy in [Policy::Tiered, Policy::Fixed] {
        settings.policy = policy;
        let entries = (0..201)
            .map(|i| entry(now - i * MINUTE))
            .collect::<Vec<_>>();
        let retained = settings.keep(&entries, now);
        assert_eq!(retained.len(), 200);
        assert!(retained.contains(&entries[199]));
        assert!(!retained.contains(&entries[200]));
    }
}

#[test]
fn turning_off_survives_restart_and_does_not_move_the_original_deadline() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("history");
    let path = dir.path().join("关闭.md");
    let settings = Settings {
        policy: Policy::Fixed,
        ..Settings::default()
    };
    let time = at(1, 12, 0);
    store::save(&root, &path, "旧版", settings, time).unwrap();
    config::update(dir.path(), |c| {
        c.history = Settings {
            enabled: false,
            ..settings
        }
    })
    .unwrap();
    let off = config::load(dir.path()).config.history;
    assert!(!off.enabled);
    store::save(&root, &path, "关闭期间", off, time + 28 * DAY).unwrap();
    store::clean(&root, off, time + 30 * DAY - 1).unwrap();
    assert_eq!(versions(&root, &path), [(time, "旧版".into())]);
    store::clean(&root, off, time + 30 * DAY).unwrap();
    assert!(versions(&root, &path).is_empty());
    store::save(&root, &path, "重新启用后", settings, time + 31 * DAY).unwrap();
    assert_eq!(
        versions(&root, &path),
        [(time + 31 * DAY, "重新启用后".into())]
    );
}

#[test]
fn crash_safe_replacement_and_cleanup_leave_unowned_data_untouched() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("history");
    let path = dir.path().join("稿.md");
    let settings = Settings::default();
    let time = at(2, 10, 0);
    let text = "月光🌙\n![图](assets/图.png)\n";
    store::save(&root, &path, text, settings, time).unwrap();
    let folder = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
    let original = folder.join(format!("snapshot-{time}-{time}.md.gz"));
    let raw = fs::read(&original).unwrap();
    assert_eq!(&raw[..2], &[0x1f, 0x8b]);
    let collision = folder.join(format!("snapshot-{time}-{}.md.gz", time + 1));
    fs::create_dir(&collision).unwrap();
    assert!(store::save(&root, &path, "新版", settings, time + 1).is_err());
    assert_eq!(versions(&root, &path), [(time, text.into())]);
    let unowned = folder.join("snapshot-1-1.md.gz");
    let unrelated = root.join("0123456789abcdef");
    fs::create_dir(&unrelated).unwrap();
    let outside = unrelated.join(original.file_name().unwrap());
    fs::copy(&original, &outside).unwrap();
    let protected = [
        path,
        dir.path().join("images"),
        dir.path().join("recovery"),
        dir.path().join("trash"),
        unowned,
    ];
    for file in &protected {
        fs::write(file, "不属于快照").unwrap();
    }
    store::clean(&root, settings, time + 91 * DAY).unwrap();
    assert!(!original.exists());
    assert_eq!(fs::read(outside).unwrap(), raw);
    for file in protected {
        assert_eq!(fs::read_to_string(file).unwrap(), "不属于快照");
    }
}

#[test]
fn a_damaged_snapshot_does_not_block_reading_the_rest() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("history");
    let path = file::resolve(&dir.path().join("对照.md")).unwrap();
    let settings = Settings::default();
    let t = at(2, 10, 0);
    store::save(&root, &path, "完整", settings, t).unwrap();
    store::save(&root, &path, "旧文", settings, t + DAY).unwrap();
    let folder = fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
    fs::write(
        folder.join(format!("snapshot-{}-{}.md.gz", t + DAY, t + DAY)),
        b"broken",
    )
    .unwrap();
    let archive = archive(&root, &path);
    let entries = archive.list().unwrap();
    assert!(archive.read(entries[0]).is_err());
    assert_eq!(archive.read(entries[1]).unwrap(), "完整");
}

#[test]
fn line_diff_is_lossless_for_blank_lines_unicode_and_missing_final_newline() {
    for (old, current) in [
        ("月光\n旧段落\n\n末行", "开头\n月光\n新段落\n\n末行\n"),
        ("", "只有新增\n"),
        ("只删除", ""),
        ("", ""),
        ("原文\n", "原文\n"),
    ] {
        let diff = Comparison::new(old.into(), current.into());
        let mut before = String::new();
        let mut after = String::new();
        let mut added = 0;
        let mut removed = 0;
        for index in 0..diff.rows {
            let row = diff.row(index);
            assert!(row.before.is_some() || row.after.is_some());
            if !row.changed {
                assert_eq!(
                    row.before.as_ref().unwrap().text,
                    row.after.as_ref().unwrap().text
                );
            }
            if let Some(line) = row.before {
                before.push_str(line.text);
                removed += usize::from(row.changed);
            }
            if let Some(line) = row.after {
                after.push_str(line.text);
                added += usize::from(row.changed);
            }
        }
        assert_eq!(before, old);
        assert_eq!(after, current);
        assert_eq!((diff.added, diff.removed), (added, removed));
        assert_eq!(diff.added == 0 && diff.removed == 0, old == current);
    }
}

#[test]
fn comparison_aligns_replacements_and_resumes_independent_line_numbers() {
    let diff = Comparison::new(
        "旧行\n不再保留\n正文\n\n末尾".into(),
        "新行\n正文\n\n插入一\n插入二\n末尾".into(),
    );
    let rows = (0..diff.rows)
        .map(|i| {
            let row = diff.row(i);
            (
                row.before.map(|l| l.number),
                row.after.map(|l| l.number),
                row.changed,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            (Some(1), Some(1), true),
            (Some(2), None, true),
            (Some(3), Some(2), false),
            (Some(4), Some(3), false),
            (None, Some(4), true),
            (None, Some(5), true),
            (Some(5), Some(6), false),
        ]
    );
    assert_eq!((diff.added, diff.removed), (3, 2));
}

#[test]
fn the_201st_saved_version_prunes_only_this_documents_oldest_file() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("history");
    let path = dir.path().join("卷一.md");
    let other = dir.path().join("卷二.md");
    let settings = Settings::default();
    let start = at(6, 0, 0);
    store::save(&root, &other, "另一篇", settings, start).unwrap();
    for number in 1..=201 {
        let body = format!("第 {number} 份");
        store::save(&root, &path, &body, settings, start + number * 5 * MINUTE).unwrap();
    }
    let kept = versions(&root, &path);
    assert_eq!(kept.len(), 200);
    assert_eq!(kept.first().unwrap().1, "第 201 份");
    assert_eq!(kept.last().unwrap().1, "第 2 份");
    assert_eq!(versions(&root, &other), [(start, "另一篇".to_owned())]);
}
