use std::ops::Range;

use super::{Block, Body, Reader, Run, Style};

impl Reader {
    pub(crate) fn try_insert(&mut self, source: &str, inserted: Range<usize>) -> bool {
        let Some(text) = source.get(inserted.clone()) else {
            return false;
        };
        if text.is_empty() || !text.chars().all(char::is_alphanumeric) {
            return false;
        }
        let index = self.block_at(inserted.start);
        let block = &mut self.blocks[index];
        // 引用链接的展开上限取决于全文长度，含有引用定义时保留完整解析。
        if !block.accepts_insert(source, &inserted) || source.contains("]:") {
            return false;
        }
        let Body::Prose(_, runs) = &mut block.body else {
            return false;
        };
        let run = &mut runs[0];
        run.text.insert_str(inserted.start - run.span.start, text);
        run.span.end += text.len();
        block.range.end += text.len();
        for next in &mut self.blocks[index + 1..] {
            next.shift(text.len());
        }
        true
    }
}

impl Block {
    fn plain_run(&self) -> Option<&Run> {
        let Body::Prose(_, runs) = &self.body else {
            return None;
        };
        let [run] = runs.as_slice() else { return None };
        (self.depth == 0
            && self.quotes == 0
            && self.inline.is_empty()
            && run.style == Style::Plain
            && !run.bold
            && !run.italic
            && !run.link
            && run.span.end == self.range.end)
            .then_some(run)
    }

    pub(crate) fn plain_text(&self, source: &str) -> bool {
        self.plain_run().is_some_and(|run| {
            !self.is_heading()
                && run.span == self.range
                && source.get(self.range.clone()) == Some(run.text.as_str())
                && !run.text.contains(['\n', '\r', '\t'])
        })
    }

    // 只复用顶层单行正文和简单的井号标题。未闭合的语法也可能因插字被重新解释。
    fn accepts_insert(&self, source: &str, inserted: &Range<usize>) -> bool {
        let Some(run) = self.plain_run() else {
            return false;
        };
        if !(run.span.start..=run.span.end).contains(&inserted.start) {
            return false;
        }
        let Some(prefix) = source.get(self.range.start..run.span.start) else {
            return false;
        };
        if self.is_heading() {
            if !prefix
                .strip_suffix(' ')
                .is_some_and(|s| (1..=6).contains(&s.len()) && s.bytes().all(|b| b == b'#'))
            {
                return false;
            }
        } else if !prefix.is_empty() {
            return false;
        }
        let Some((left, right)) = run.text.split_at_checked(inserted.start - run.span.start) else {
            return false;
        };
        source.get(run.span.start..inserted.start) == Some(left)
            && source.get(inserted.end..run.span.end + inserted.len()) == Some(right)
            && !run
                .text
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_punctuation())
    }

    fn shift(&mut self, size: usize) {
        let move_range = |range: &mut Range<usize>| {
            range.start += size;
            range.end += size;
        };
        move_range(&mut self.range);
        if let Some(bullet) = &mut self.bullet {
            bullet.marker += size;
            bullet.content += size;
        }
        for mark in &mut self.inline {
            move_range(&mut mark.inner);
            move_range(&mut mark.outer);
        }
        match &mut self.body {
            Body::Prose(_, runs) => {
                for run in runs {
                    move_range(&mut run.span);
                }
            }
            Body::Code { spans, .. } => {
                // visible 是块内位置，只移动对应的全文范围。
                for span in spans {
                    move_range(&mut span.source);
                }
            }
            Body::Literal(_) | Body::Rule => {}
        }
    }
}
