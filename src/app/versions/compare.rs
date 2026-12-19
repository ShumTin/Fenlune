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
                    None => Snapshot::read(&path)?.decode()?.0.into(),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Context,
    Added,
    Removed,
}

pub(super) struct Line {
    pub kind: Kind,
    range: Range<usize>,
}

pub(super) struct Comparison {
    pub old: String,
    pub current: Arc<str>,
    pub lines: Vec<Line>,
    pub added: usize,
    pub removed: usize,
}

impl Comparison {
    pub fn new(old: String, current: Arc<str>) -> Self {
        let before: Vec<_> = old.split_inclusive('\n').collect();
        let after: Vec<_> = current.split_inclusive('\n').collect();
        let mut lines = Vec::with_capacity(before.len().max(after.len()));
        let mut added = 0;
        let mut removed = 0;
        // 极端差异到达时限后可用整段替换，保留两侧的全部内容，避免阻塞后续保存。
        let deadline = Instant::now() + Duration::from_millis(250);
        let ops = capture_diff_slices_deadline(Algorithm::Myers, &before, &after, Some(deadline));
        let mut left = 0;
        let mut right = 0;
        for op in ops {
            let (kind, a, b) = op.as_tag_tuple();
            if kind == DiffTag::Equal {
                for line in &before[a] {
                    let end = left + line.len();
                    lines.push(Line {
                        kind: Kind::Context,
                        range: left..end,
                    });
                    left = end;
                    right += line.len();
                }
            } else {
                removed += a.len();
                added += b.len();
                for line in &before[a] {
                    let end = left + line.len();
                    lines.push(Line {
                        kind: Kind::Removed,
                        range: left..end,
                    });
                    left = end;
                }
                for line in &after[b] {
                    let end = right + line.len();
                    lines.push(Line {
                        kind: Kind::Added,
                        range: right..end,
                    });
                    right = end;
                }
            }
        }
        Self {
            old,
            current,
            lines,
            added,
            removed,
        }
    }

    pub fn text(&self, line: &Line) -> &str {
        match line.kind {
            Kind::Added => &self.current[line.range.clone()],
            Kind::Removed | Kind::Context => &self.old[line.range.clone()],
        }
    }
}
