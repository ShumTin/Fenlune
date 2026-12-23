use std::ops::Range;

use super::{Block, Body, ListMarker, Reader, Run, Style};

impl Reader {
    // 传入本次修改后的范围，以及同一行中被替换的原文字节数。
    pub(crate) fn try_edit(
        &mut self,
        source: &str,
        inserted: Range<usize>,
        removed: usize,
    ) -> bool {
        let Some(text) = source.get(inserted.clone()) else {
            return false;
        };
        let index = self.block_at(inserted.start);
        let block = &mut self.blocks[index];
        let append_space = text == " " && removed == 0 && inserted.start == block.range.end;
        // 中文标点和表情不会引入 Markdown 定界符。空格仅在段尾尝试局部重解析。
        if text.is_empty() && removed == 0
            || !append_space
                && !text.chars().all(|ch| {
                    ch.is_ascii_alphanumeric()
                        || !ch.is_ascii() && !ch.is_whitespace() && !ch.is_control()
                })
        {
            return false;
        }
        // 引用链接的展开上限取决于全文长度，含有引用定义时保留完整解析。
        // 允许插入的字符不包含方括号和冒号，只有删除可能把两侧拼成新的定义。
        if self.has_reference_marker
            || text.is_empty()
                && source[..inserted.start].ends_with(']')
                && source[inserted.end..].starts_with(':')
        {
            return false;
        }
        // 解析器会略去段尾空白，不能把空格直接拼进可见文字片段。
        if !append_space && block.accepts_edit(source, &inserted, removed) {
            let Body::Prose(_, runs) = &mut block.body else {
                return false;
            };
            let run = &mut runs[0];
            let at = inserted.start - run.span.start;
            run.text.replace_range(at..at + removed, text);
            run.span.end = run.span.end - removed + text.len();
            block.range.end = run.span.end;
        } else if let Some(updated) = block.reparse_paragraph(source, &inserted, removed) {
            *block = updated;
        } else {
            return false;
        }
        if removed != text.len() {
            for next in &mut self.blocks[index + 1..] {
                next.shift(removed, text.len());
            }
        }
        true
    }
}

impl Block {
    // 紧邻强调标记时，标点和汉字可能改变配对。只有空行隔开的完整正文才能独立重解析。
    fn reparse_paragraph(
        &self,
        source: &str,
        inserted: &Range<usize>,
        removed: usize,
    ) -> Option<Self> {
        if !matches!(self.body, Body::Prose(None, _))
            || self.html_align.is_some()
            || self.depth != 0
            || self.quotes != 0
            || inserted.start < self.range.start
        {
            return None;
        }
        // 单次换行后的第一个字可能并入上一段。若产生新块，交给全文解析。
        let appending = removed == 0
            && !self.range.is_empty()
            && matches!(source.get(self.range.end..inserted.start), Some("" | "\n"));
        let start = self.range.start;
        let end = if appending {
            inserted.end
        } else if (removed > 0 || !self.inline.is_empty())
            && inserted.start.checked_add(removed)? <= self.range.end
        {
            self.range.end - removed + inserted.len()
        } else {
            return None;
        };
        let paragraph = source.get(start..end)?;
        let after = &source[end..];
        // 跨行只允许在文末续写。图片独立分行，不能复用原来的行索引。
        let multiline = paragraph.contains('\n');
        if paragraph.contains('\r')
            || multiline && (!appending || !after.is_empty() || !self.pictures.is_empty())
            || start > 0 && !source[..start].ends_with("\n\n")
            || !matches!(after, "" | "\n") && !after.starts_with("\n\n")
        {
            return None;
        }
        let mut parsed = Reader::parse_blocks(paragraph)?;
        let mut block = parsed.pop()?;
        if !parsed.is_empty()
            || block.range != (0..paragraph.len())
            || multiline && !block.pictures.is_empty()
            || !matches!(block.body, Body::Prose(None, _))
            || block.depth != 0
            || block.quotes != 0
        {
            return None;
        }
        block.shift(0, start);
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
            html_align: self.html_align,
            depth: if first { self.depth } else { 0 },
            marker: if first { self.marker.clone() } else { None },
            quotes: self.quotes,
        })
    }

    // Markdown 会合并一次回车两侧的正文。单独排版图片行，避免后续输入被挤到图上方。
    pub(crate) fn picture_parts(&self, source: &str) -> Option<Vec<Self>> {
        if self.pictures.is_empty() || self.depth != 0 || self.html_align.is_some() {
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
            && self.html_align.is_none()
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

    pub(crate) fn plain_body<'a>(&self, source: &'a str) -> Option<&'a str> {
        let run = self.plain_run()?;
        let text = source.get(self.range.clone())?;
        (!self.is_heading() && run.span == self.range && text == run.text).then_some(text)
    }

    pub(crate) fn plain_text(&self, source: &str) -> bool {
        self.plain_body(source)
            .is_some_and(|text| !text.contains(['\n', '\r', '\t']))
    }

    // 只复用顶层普通正文和简单的井号标题。未闭合的语法也可能因插字被重新解释。
    fn accepts_edit(&self, source: &str, inserted: &Range<usize>, removed: usize) -> bool {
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
        // 连续软换行可合并为很长的普通段落。只在文末续写无语法标记的最后一行时
        // 复用前文，缩进、转义及其他显示内容与原文不同的情况仍交给解析器。
        if removed == 0
            && inserted.start == run.span.end
            && inserted.end == source.len()
            && !self.is_heading()
            && let Some((_, line)) = run.text.rsplit_once('\n')
            && !line.is_empty()
            && line
                .bytes()
                .all(|b| !b.is_ascii_control() && (!b.is_ascii_punctuation() || b == b'.'))
            && source.get(run.span.clone()) == Some(run.text.as_str())
        {
            return true;
        }
        let Some((left, rest)) = run.text.split_at_checked(inserted.start - run.span.start) else {
            return false;
        };
        let Some(right) = rest.get(removed..) else {
            return false;
        };
        let end = run.span.end - removed + inserted.len();
        // 行首缩进、末尾空格及删空标题都可能改变块的语义。
        if removed > 0
            && !source.get(run.span.start..end).is_some_and(|line| {
                !line.is_empty() && !line.starts_with(' ') && !line.ends_with(' ')
            })
        {
            return false;
        }
        source.get(run.span.start..inserted.start) == Some(left)
            && source.get(inserted.end..end) == Some(right)
            && !run
                .text
                .bytes()
                .any(|b| b.is_ascii_control() || b.is_ascii_punctuation())
    }

    pub(crate) fn shift(&mut self, removed: usize, added: usize) {
        let offset = |at: usize| at - removed + added;
        let move_range = |range: &mut Range<usize>| {
            range.start = offset(range.start);
            range.end = offset(range.end);
        };
        move_range(&mut self.range);
        if let Some(bullet) = &mut self.bullet {
            bullet.marker = offset(bullet.marker);
            bullet.content = offset(bullet.content);
            if let ListMarker::Task(task) = &mut bullet.kind {
                task.at = offset(task.at);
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
            Body::Code(code) => {
                // visible 是块内位置，只移动对应的全文范围。
                for span in &mut code.spans {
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
