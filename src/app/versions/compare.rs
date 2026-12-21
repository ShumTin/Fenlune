use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc::Sender};
use std::time::{Duration, Instant};

use similar::{Algorithm, DiffTag, capture_diff_slices_deadline};

use crate::file::{self, FileError, Snapshot, json};

use super::policy::Entry;
use super::store::Archive;

pub(super) struct Request {
    pub path: PathBuf,
    pub current: Option<Arc<str>>,
    pub selection: Option<Entry>,
    pub reply: Sender<Result<Report, FileError>>,
}

impl Request {
    pub fn run(self, root: &Path) {
        let result = self.load(root);
        let _ = self.reply.send(result);
    }

    fn load(&self, root: &Path) -> Result<Report, FileError> {
        // 已打开的标签使用保存时解析的路径，即使原件已被移走也能查看历史。
        let path = if self.current.is_some() {
            self.path.clone()
        } else {
            file::resolve(&self.path)?
        };
        let Some(archive) = Archive::open(root, &path)? else {
            return Ok(Report::default());
        };
        let entries = archive.list()?;
        let preview = self
            .selection
            .or_else(|| entries.first().copied())
            .map(|entry| {
                if !entries.contains(&entry) {
                    return Err(json::invalid("这份快照已过期，请选择其他版本。"));
                }
                let old = archive.read(entry)?;
                let current = match &self.current {
                    Some(text) => text.clone(),
                    None => Snapshot::read(&path)?.decode()?.0.as_str().into(),
                };
                Ok(Comparison::new(old, current))
            });
        Ok(Report { entries, preview })
    }
}

#[derive(Default)]
pub(super) struct Report {
    pub entries: Vec<Entry>,
    pub preview: Option<Result<Comparison, FileError>>,
}

struct Hunk {
    first_row: usize,
    before: Range<usize>,
    after: Range<usize>,
    changed: bool,
}

pub(super) struct Line<'a> {
    pub number: usize,
    pub text: &'a str,
}

pub(super) struct Row<'a> {
    pub before: Option<Line<'a>>,
    pub after: Option<Line<'a>>,
    pub changed: bool,
}

pub(super) struct Comparison {
    pub old: String,
    pub current: Arc<str>,
    before: Vec<usize>,
    after: Vec<usize>,
    hunks: Vec<Hunk>,
    pub rows: usize,
    pub added: usize,
    pub removed: usize,
}

fn offsets(lines: &[&str]) -> Vec<usize> {
    let mut offsets = Vec::with_capacity(lines.len() + 1);
    offsets.push(0);
    for line in lines {
        offsets.push(offsets.last().unwrap() + line.len());
    }
    offsets
}

fn line<'a>(source: &'a str, offsets: &[usize], index: usize) -> Line<'a> {
    Line {
        number: index + 1,
        text: &source[offsets[index]..offsets[index + 1]],
    }
}

impl Comparison {
    pub fn new(old: String, current: Arc<str>) -> Self {
        let before: Vec<_> = old.split_inclusive('\n').collect();
        let after: Vec<_> = current.split_inclusive('\n').collect();
        // 极端差异到达时限后可用整段替换，保留两侧的全部内容，避免阻塞后续保存。
        let deadline = Instant::now() + Duration::from_millis(250);
        let ops = capture_diff_slices_deadline(Algorithm::Myers, &before, &after, Some(deadline));
        let mut hunks = Vec::with_capacity(ops.len());
        let mut rows = 0;
        let mut added = 0;
        let mut removed = 0;
        for op in ops {
            let (kind, a, b) = op.as_tag_tuple();
            let changed = kind != DiffTag::Equal;
            if changed {
                removed += a.len();
                added += b.len();
            }
            // 各差异段按较长一侧占行，下一段相同正文从同一高度开始。
            let first_row = rows;
            rows += a.len().max(b.len());
            hunks.push(Hunk {
                first_row,
                before: a,
                after: b,
                changed,
            });
        }
        Self {
            before: offsets(&before),
            after: offsets(&after),
            old,
            current,
            hunks,
            rows,
            added,
            removed,
        }
    }

    // 只为可见行解析正文和行号，空位与原文中的空行严格区分。
    pub fn row(&self, index: usize) -> Row<'_> {
        let i = self.hunks.partition_point(|h| h.first_row <= index);
        let h = &self.hunks[i - 1];
        let offset = index - h.first_row;
        Row {
            before: (offset < h.before.len())
                .then(|| line(&self.old, &self.before, h.before.start + offset)),
            after: (offset < h.after.len())
                .then(|| line(&self.current, &self.after, h.after.start + offset)),
            changed: h.changed,
        }
    }
}
