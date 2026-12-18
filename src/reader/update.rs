use std::ops::Range;

use super::{Block, Body, ListMarker, Reader, Run, Style};

impl Reader {
    pub(crate) fn try_insert(&mut self, source: &str, inserted: Range<usize>) -> bool {
        let Some(text) = source.get(inserted.clone()) else {
            return false;
        };
        // 中文标点和表情本身不会引入 Markdown 定界符，空白和 ASCII 符号仍走完整解析。
        if text.is_empty()
            || !text.chars().all(|ch| {
                ch.is_ascii_alphanumeric()
                    || !ch.is_ascii() && !ch.is_whitespace() && !ch.is_control()
            })
        {
            return false;
        }
        // 引用链接的展开上限取决于全文长度，含有引用定义时保留完整解析。
        if source.contains("]:") {
            return false;
        }
        let index = self.block_at(inserted.start);
        let block = &mut self.blocks[index];
        if block.accepts_insert(source, &inserted) {
            let Body::Prose(_, runs) = &mut block.body else {
                return false;
            };
            let run = &mut runs[0];
            run.text.insert_str(inserted.start - run.span.start, text);
            run.span.end += text.len();
            block.range.end += text.len();
        } else if let Some(updated) = block.reparse_paragraph(source, &inserted) {
            *block = updated;
        } else {
            return false;
        }
        for next in &mut self.blocks[index + 1..] {
            next.shift(text.len());
        }
        true
    }
}

impl Block {
    // 紧邻强调标记时，标点和汉字可能改变配对。仅对空行隔开的完整单行正文重新解析。
    fn reparse_paragraph(&self, source: &str, inserted: &Range<usize>) -> Option<Self> {
        if self.inline.is_empty()
            || !matches!(self.body, Body::Prose(None, _))
            || self.depth != 0
            || self.quotes != 0
            || !(self.range.start..=self.range.end).contains(&inserted.start)
        {
            return None;
        }
        let start = self.range.start;
        let end = self.range.end.checked_add(inserted.len())?;
        let line = source.get(start..end)?;
        let after = &source[end..];
        if line.contains(['\n', '\r'])
            || start > 0 && !source[..start].ends_with("\n\n")
            || !matches!(after, "" | "\n") && !after.starts_with("\n\n")
        {
            return None;
        }
        let mut parsed = Reader::parse_blocks(line)?;
        let mut block = parsed.pop()?;
        if !parsed.is_empty()
            || block.range != (0..line.len())
            || !matches!(block.body, Body::Prose(None, _))
            || block.depth != 0
            || block.quotes != 0
        {
            return None;
        }
        block.shift(start);
        Some(block)
    }

    // 即时视图复用全文解析出的样式和引用定义，只在段落边界裁切合并过的普通文字。
    fn prose_part(&self, source: &str, range: Range<usize>) -> Option<Self> {
        let Body::Prose(None, runs) = &self.body else {
            return None;
        };
        let mut body = Vec::new();
        let first = runs.partition_point(|r| r.span.end <= range.start);
        for run in runs[first..]
            .iter()
            .take_while(|r| r.span.start < range.end)
        {
            if run.span.start >= range.start && run.span.end <= range.end {
                body.push(run.clone());
            } else if run.text != "\n" {
                run.origin(source)?;
                let span = run.span.start.max(range.start)..run.span.end.min(range.end);
                body.push(run.slice(source, span));
            }
        }
        let marks = self.inline.partition_point(|m| m.outer.start < range.start)
            ..self.inline.partition_point(|m| m.outer.start < range.end);
        let photos = self
            .pictures
            .partition_point(|p| p.span.start < range.start)
            ..self.pictures.partition_point(|p| p.span.start < range.end);
        let first = range.start == self.range.start;
        Some(Self {
            range,
            bullet: if first { self.bullet } else { None },
            inline: self.inline[marks].to_vec(),
            pictures: self.pictures[photos].to_vec(),
            body: Body::Prose(None, body),
            depth: if first { self.depth } else { 0 },
            marker: if first { self.marker.clone() } else { None },
            quotes: self.quotes,
        })
    }

    // Markdown 会合并一次回车两侧的正文。单独排版图片行，避免后续输入被挤到图上方。
    pub(crate) fn picture_parts(&self, source: &str) -> Option<Vec<Self>> {
        if self.pictures.is_empty() || self.depth != 0 {
            return None;
        }
        let mut cuts = Vec::new();
        for pic in &self.pictures {
            let before = source[self.range.start..pic.span.start].trim_end_matches([' ', '\t']);
            if before.ends_with('\n') {
                cuts.push(self.range.start + before.len() - 1);
            }
            let after = source[pic.span.end..self.range.end].trim_start_matches([' ', '\t']);
            if after.starts_with('\n') {
                cuts.push(self.range.end - after.len());
            }
        }
        cuts.dedup();
        let mut marks = self.inline.iter().peekable();
        let mut end = self.range.start;
        let mut start = self.range.start;
        let mut parts = Vec::new();
        for cut in cuts {
            while let Some(mark) = marks.next_if(|m| m.outer.start <= cut) {
                end = end.max(mark.outer.end);
            }
            if cut < end {
                continue;
            }
            parts.push(self.prose_part(source, start..cut)?);
            start = cut + 1;
        }
        if parts.is_empty() {
            return None;
        }
        parts.push(self.prose_part(source, start..self.range.end)?);
        Some(parts)
    }
    // 删除列表标记后，Markdown 仍可把顶格的下一行解析为前一项的续行。
    // 即时编辑按实际缩进分开布局，保留显式缩进和跨行格式，阅读和导出仍用原块。
    pub(crate) fn list_parts(&self, source: &str) -> Option<[Block; 2]> {
        let bullet = self.bullet?;
        if self.depth != 1 || self.quotes != 0 {
            return None;
        }
        let at = source[bullet.content..self.range.end]
            .match_indices('\n')
            .map(|(i, _)| bullet.content + i)
            .find(|&pos| !source[pos + 1..].starts_with([' ', '\t']))?;
        if self.inline.iter().any(|m| m.outer.contains(&at))
            || self.pictures.iter().any(|p| p.span.contains(&at))
        {
            return None;
        }
        Some([
            self.prose_part(source, self.range.start..at)?,
            self.prose_part(source, at + 1..self.range.end)?,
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
            && !run.strike
            && !run.marked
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
            if let ListMarker::Task(task) = &mut bullet.kind {
                task.at += size;
            }
        }
        for mark in &mut self.inline {
            move_range(&mut mark.inner);
            move_range(&mut mark.outer);
        }
        for picture in &mut self.pictures {
            move_range(&mut picture.span);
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
            Body::TableRow(row) => {
                for cell in &mut row.cells {
                    move_range(&mut cell.span);
                    move_range(&mut cell.content);
                    for run in &mut cell.runs {
                        move_range(&mut run.span);
                    }
                }
                for span in &mut row.separator {
                    move_range(span);
                }
            }
            Body::Literal(_) | Body::Rule => {}
        }
    }
}
