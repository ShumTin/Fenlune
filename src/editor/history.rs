use std::collections::VecDeque;
use std::ops::Range;
use std::time::Duration;

use cpui::{Key, Response, Ui};

// CPUI 只通过按键提供撤销。按钮和按键共用文稿级历史，每步只保留变化的字节和两端选区。
const LIMIT: usize = 100;
const BUDGET: usize = 8 * 1024 * 1024;

// 多行编辑和含语法符号的删除保留全量校验。其余修改只影响当前行和后续偏移。
pub(crate) enum TextUpdate {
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
pub(super) struct History {
    steps: VecDeque<Change>,
    done: usize,
    typing: Option<Duration>,
    pending_typing: Option<Duration>,
    composing: bool,
}

impl History {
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
        } else {
            let before = span.end;
            let after = span.start + text.len();
            self.record(&mut old, new, before..before, after..after);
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

    // 即时段落到下一轮布局才写回全文，需在真正接收输入的控件上识别这次编辑。
    pub fn observe(&mut self, ui: &Ui<'_>, field: &Response) {
        let input = ui.input();
        if input.pressed || input.keys.iter().any(|key| *key != Key::Space) {
            self.split();
        }
        if !field.focused() {
            return;
        }
        let composing = !input.preedit.is_empty();
        if self.composing != composing {
            self.composing = composing;
            self.split();
            return;
        }
        if field.changed()
            && !composing
            && !field.pasted()
            && !input.text.is_empty()
            && !input.text.contains('\n')
        {
            self.pending_typing = Some(ui.elapsed());
        }
    }

    pub fn record(
        &mut self,
        old: &mut String,
        new: &str,
        before: Range<usize>,
        after: Range<usize>,
    ) -> TextUpdate {
        let typing = self.pending_typing.take();
        // 常规输入仅比较光标两侧，避免逐字符解码整篇文稿。
        let start = before.start.min(before.end).min(after.end);
        let end = before.start.max(before.end);
        let (span, text) = if after.start == after.end
            && old.get(..start) == new.get(..start)
            && old.get(end..) == new.get(after.end..)
            && let Some(text) = new.get(start..after.end)
        {
            (start..end, text)
        } else {
            replacement(old, new)
        };
        if &old[span.clone()] == text {
            return TextUpdate::Rebuild;
        }
        self.steps.truncate(self.done);
        let consecutive = self
            .typing
            .zip(typing)
            .is_some_and(|(last, now)| now.saturating_sub(last) < Duration::from_secs(1));
        self.typing = typing;
        if consecutive
            && let Some(last) = self.steps.back_mut()
            && last.after == before
            && before.start == before.end
            && span.is_empty()
            && span.start == last.at + last.inserted.len()
        {
            last.inserted.push_str(text);
            last.after = after;
        } else {
            self.steps.push_back(Change {
                at: span.start,
                removed: old[span.clone()].to_owned(),
                inserted: text.to_owned(),
                before,
                after,
            });
        }
        // 连续输入即使合并为一次撤销，排版和索引也只处理本次修改。
        let update = TextUpdate::new(span.start, &old[span.clone()], text);
        old.replace_range(span, text);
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
        update
    }

    pub fn undo(&mut self, source: &mut String) -> Option<(Range<usize>, TextUpdate)> {
        let index = self.done.checked_sub(1)?;
        let step = &self.steps[index];
        source.replace_range(step.at..step.at + step.inserted.len(), &step.removed);
        self.done = index;
        self.typing = None;
        Some((
            step.before.clone(),
            TextUpdate::new(step.at, &step.inserted, &step.removed),
        ))
    }

    pub fn redo(&mut self, source: &mut String) -> Option<(Range<usize>, TextUpdate)> {
        let step = self.steps.get(self.done)?;
        source.replace_range(step.at..step.at + step.removed.len(), &step.inserted);
        self.done += 1;
        self.typing = None;
        Some((
            step.after.clone(),
            TextUpdate::new(step.at, &step.removed, &step.inserted),
        ))
    }
}

// 只将实际变化的字符送入全文撤销栈，不能拆开共享前缀字节的中文或表情。
pub(super) fn replacement<'a>(old: &str, new: &'a str) -> (Range<usize>, &'a str) {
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
