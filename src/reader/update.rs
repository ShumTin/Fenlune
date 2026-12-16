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

// 复用全文解析得到的链接和样式，只切开合并过换行符的普通文字。
fn split_runs(source: &str, runs: &[Run], at: usize) -> Option<[Vec<Run>; 2]> {
    let mut parts = [Vec::new(), Vec::new()];
    for run in runs {
        if run.span.end <= at {
            parts[0].push(run.clone());
        } else if run.span.start > at {
            parts[1].push(run.clone());
        } else if run.text != "\n" {
            run.origin(source)?;
            let ranges = [run.span.start..at, at + 1..run.span.end];
            for (part, span) in parts.iter_mut().zip(ranges) {
                if !span.is_empty() {
                    part.push(Run {
                        text: source[span.clone()].to_owned(),
                        span,
                        bold: run.bold,
                        italic: run.italic,
                        link: run.link,
                        style: Style::Plain,
                    });
                }
            }
        }
    }
    Some(parts)
}

impl Block {
    // 删除圆点后，Markdown 仍可把顶格的下一行解析为前一项的续行。
    // 即时编辑按实际缩进分开布局，保留显式缩进和跨行格式，阅读和导出仍用原块。
    pub(crate) fn list_parts(&self, source: &str) -> Option<[Block; 2]> {
        let bullet = self.bullet?;
        let Body::Prose(None, runs) = &self.body else {
            return None;
        };
        if self.depth != 1 || self.quotes != 0 {
            return None;
        }
        let at = source[bullet.content..self.range.end]
            .match_indices('\n')
            .map(|(i, _)| bullet.content + i)
            .find(|&pos| !source[pos + 1..].starts_with([' ', '\t']))?;
        if self.inline.iter().any(|m| m.outer.contains(&at)) {
            return None;
        }
        let [head, tail] = split_runs(source, runs, at)?;
        let i = self.inline.partition_point(|m| m.outer.start < at);
        Some([
            Block {
                range: self.range.start..at,
                bullet: self.bullet,
                inline: self.inline[..i].to_vec(),
                body: Body::Prose(None, head),
                depth: self.depth,
                marker: self.marker.clone(),
                quotes: 0,
            },
            Block {
                range: at + 1..self.range.end,
                bullet: None,
                inline: self.inline[i..].to_vec(),
                body: Body::Prose(None, tail),
                depth: 0,
                marker: None,
                quotes: 0,
            },
        ])
    }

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
