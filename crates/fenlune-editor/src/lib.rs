use std::collections::VecDeque;
use std::ops::Range;
use std::time::Duration;

pub use indent::{LineEdits, indent, last_selected, outdent};

mod indent;

// 文稿级撤销记录只保留字节差量和编辑前后的有向选区。
const LIMIT: usize = 100;
const BUDGET: usize = 8 * 1024 * 1024;

// 选区的起点是锚点，终点是光标。向前选择时起点可以大于终点，位置都以 UTF-8 字节计。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub target: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
}

impl Edit {
    pub fn changes_text(&self) -> bool {
        !self.target.is_empty() || !self.text.is_empty()
    }
}

pub fn splice(target: Range<usize>, text: &str) -> Edit {
    let caret = target.start.saturating_add(text.len());
    Edit {
        target,
        text: text.to_owned(),
        selection: caret..caret,
    }
}

// 多行编辑和含语法符号的删除保留全量校验。其余修改只影响当前行和后续偏移。
#[derive(Debug, PartialEq, Eq)]
pub enum TextUpdate {
    Line {
        inserted: Range<usize>,
        removed_bytes: usize,
        removed_chars: usize,
    },
    Block {
        inserted: Range<usize>,
        removed_bytes: usize,
    },
    Rebuild,
}

impl TextUpdate {
    pub fn sync_text(&self, target: &mut String, source: &str) {
        match self {
            Self::Line {
                inserted,
                removed_bytes,
                ..
            }
            | Self::Block {
                inserted,
                removed_bytes,
            } => {
                target.replace_range(
                    inserted.start..inserted.start + removed_bytes,
                    &source[inserted.clone()],
                );
            }
            Self::Rebuild => source.clone_into(target),
        }
    }

    fn new(at: usize, removed: &str, inserted: &str) -> Self {
        if removed
            .bytes()
            .any(|b| b.is_ascii_punctuation() || b.is_ascii_control())
            || inserted.contains(['\r', '\n'])
        {
            return Self::Block {
                inserted: at..at + inserted.len(),
                removed_bytes: removed.len(),
            };
        }
        Self::Line {
            inserted: at..at + inserted.len(),
            removed_bytes: removed.len(),
            removed_chars: removed.chars().filter(|c| !c.is_whitespace()).count(),
        }
    }
}

struct Change {
    at: usize,
    removed: String,
    inserted: String,
    before: Range<usize>,
    after: Range<usize>,
}

#[derive(Default)]
pub struct EditorCore {
    selection: Range<usize>,
    steps: VecDeque<Change>,
    done: usize,
    typing: Option<Duration>,
    pending_typing: Option<Duration>,
    composing: bool,
}

impl EditorCore {
    pub fn selection(&self) -> Range<usize> {
        self.selection.clone()
    }

    pub fn select(&mut self, source: &str, range: Range<usize>) {
        self.selection =
            source.floor_char_boundary(range.start)..source.floor_char_boundary(range.end);
    }

    // 首次保存时，若只改变了上次插入的图片地址，把新地址合入原编辑，撤销仍只需一步。
    pub fn relink(&mut self, mut old: String, new: &str) {
        self.split();
        let (span, text) = replacement(&old, new);
        if self.done == self.steps.len()
            && let Some(step) = self.steps.back_mut()
            && step.at <= span.start
            && step.at + step.inserted.len() >= span.end
        {
            step.inserted
                .replace_range(span.start - step.at..span.end - step.at, text);
            let end = step.at + step.inserted.len();
            step.after = end..end;
            self.selection = step.after.clone();
        } else {
            let before = span.end;
            let after = span.start + text.len();
            self.selection = before..before;
            self.reconcile(&mut old, new, after..after);
        }
    }

    pub fn composing(&self) -> bool {
        self.composing
    }

    pub fn can_undo(&self) -> bool {
        self.done > 0
    }

    pub fn can_redo(&self) -> bool {
        self.done < self.steps.len()
    }

    pub fn split(&mut self) {
        self.typing = None;
        self.pending_typing = None;
    }

    pub fn begin_composition(&mut self) {
        self.split();
        self.composing = true;
    }

    pub fn end_composition(&mut self) {
        self.split();
        self.composing = false;
    }

    pub fn typing(&mut self, at: Duration) {
        self.pending_typing = Some(at);
    }

    // 控件只编辑临时文本。由内核比较输入结果，再将一次编辑写入原文。
    pub fn reconcile(
        &mut self,
        old: &mut String,
        new: &str,
        after: Range<usize>,
    ) -> Option<TextUpdate> {
        self.reconcile_range(old, 0..old.len(), new, after)
    }

    // 控件只编辑文稿中的一段时，在这段内求差量，历史和选区依然使用全文字节位置。
    pub fn reconcile_range(
        &mut self,
        source: &mut String,
        range: Range<usize>,
        new: &str,
        after: Range<usize>,
    ) -> Option<TextUpdate> {
        let old = source.get(range.clone())?;
        let base = range.start;
        let start = self
            .selection
            .start
            .min(self.selection.end)
            .saturating_sub(base);
        let (span, text) = if after.start == after.end {
            replacement_at(old, new, start, after.end.saturating_sub(base))
        } else {
            replacement(old, new)
        };
        self.change(source, base + span.start..base + span.end, text, after)
    }

    // 直接提交程序生成的编辑。原文已变化时拒绝越界或拆开 UTF-8 字符的操作。
    pub fn apply(&mut self, source: &mut String, edit: Edit) -> Option<TextUpdate> {
        self.split();
        self.change(source, edit.target, &edit.text, edit.selection)
    }

    fn change(
        &mut self,
        old: &mut String,
        span: Range<usize>,
        text: &str,
        after: Range<usize>,
    ) -> Option<TextUpdate> {
        let typing = self.pending_typing.take();
        let removed = old.get(span.clone())?;
        if removed == text {
            self.select(old, after);
            return None;
        }
        let before = self.selection.clone();
        let removed = removed.to_owned();
        let update = TextUpdate::new(span.start, &removed, text);
        // 连续输入即使合并为一次撤销，排版和索引也只处理本次修改。
        old.replace_range(span.clone(), text);
        self.select(old, after);
        let consecutive = self
            .typing
            .zip(typing)
            .is_some_and(|(last, now)| now.saturating_sub(last) < Duration::from_secs(1));
        self.steps.truncate(self.done);
        self.typing = typing;
        if consecutive
            && let Some(last) = self.steps.back_mut()
            && last.after == before
            && before.start == before.end
            && span.is_empty()
            && span.start == last.at + last.inserted.len()
        {
            last.inserted.push_str(text);
            last.after = self.selection.clone();
        } else {
            self.steps.push_back(Change {
                at: span.start,
                removed,
                inserted: text.to_owned(),
                before,
                after: self.selection.clone(),
            });
        }
        // 超大粘贴本身仍能撤销，此时仅留最近一步。
        let mut bytes: usize = self
            .steps
            .iter()
            .map(|c| c.inserted.len() + c.removed.len())
            .sum();
        while self.steps.len() > 1 && (self.steps.len() > LIMIT || bytes > BUDGET) {
            let first = self.steps.pop_front().unwrap();
            bytes -= first.removed.len() + first.inserted.len();
        }
        self.done = self.steps.len();
        Some(update)
    }

    pub fn undo(&mut self, source: &mut String) -> Option<TextUpdate> {
        let index = self.done.checked_sub(1)?;
        let step = &self.steps[index];
        let span = step.at..step.at + step.inserted.len();
        if source.get(span.clone())? != step.inserted {
            return None;
        }
        source.replace_range(span, &step.removed);
        self.done = index;
        self.selection = step.before.clone();
        let update = TextUpdate::new(step.at, &step.inserted, &step.removed);
        self.split();
        Some(update)
    }

    pub fn redo(&mut self, source: &mut String) -> Option<TextUpdate> {
        let step = self.steps.get(self.done)?;
        let span = step.at..step.at + step.removed.len();
        if source.get(span.clone())? != step.removed {
            return None;
        }
        source.replace_range(span, &step.inserted);
        self.done += 1;
        self.selection = step.after.clone();
        let update = TextUpdate::new(step.at, &step.removed, &step.inserted);
        self.split();
        Some(update)
    }
}

// 按编辑前的选区左端与编辑后的光标判断替换位置，重复文字中的删除也能定位到正确一处。
pub fn replacement_at<'a>(
    old: &str,
    new: &'a str,
    selection_start: usize,
    caret: usize,
) -> (Range<usize>, &'a str) {
    let start = selection_start.min(caret);
    if let Some(tail) = new.get(caret..)
        && let Some(end) = old.len().checked_sub(tail.len())
        && start <= end
        && let Some(inserted) = new.get(start..caret)
        && old.get(..start) == new.get(..start)
        && old.get(end..) == Some(tail)
    {
        (start..end, inserted)
    } else {
        replacement(old, new)
    }
}

// 从两端按字符查找变化范围，避免在中文或表情的中间截断。
fn replacement<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    (prefix..old.len() - suffix, &new[prefix..new.len() - suffix])
}
