use super::{Inline, InlineStyle, Run, Style};

// 等号高亮是 Markdown 扩展。只在原文可逐字映射的普通文字里找定界符，
// 不解释代码、公式、链接目标或转义后的等号。
pub(super) fn highlight(source: &str, runs: &mut Vec<Run>, inline: &mut Vec<Inline>) {
    let mut open = None;
    let mut marks = Vec::new();
    for run in runs.iter() {
        if run.style != Style::Plain || run.text != source[run.span.clone()] {
            continue;
        }
        for (local, _) in run.text.match_indices("==") {
            let at = run.span.start + local;
            let left = &source[..at];
            let right = &source[at + 2..];
            if left.ends_with('=')
                || right.starts_with('=')
                || left.bytes().rev().take_while(|&b| b == b'\\').count() % 2 == 1
            {
                continue;
            }
            if let Some(start) = open.take()
                && !left.ends_with(char::is_whitespace)
                && start + 2 < at
                && !inline
                    .iter()
                    .any(|m| m.outer.contains(&start) != m.outer.contains(&at))
            {
                marks.push(Inline {
                    outer: start..at + 2,
                    inner: start + 2..at,
                    style: InlineStyle::Highlight,
                });
            } else if !right.starts_with(char::is_whitespace) {
                open = Some(at);
            }
        }
    }
    if marks.is_empty() {
        return;
    }
    for mut run in std::mem::take(runs) {
        let first = marks.partition_point(|m| m.outer.end <= run.span.start);
        let mut from = run.span.start;
        for m in marks[first..]
            .iter()
            .take_while(|m| m.outer.start < run.span.end)
        {
            if m.inner.start <= from && run.span.end <= m.inner.end {
                run.marked = true;
                break;
            }
            // 只有包含定界符的普通片段需要切分。内部的粗体、代码等保留原样。
            if from < m.outer.start {
                runs.push(run.slice(source, from..m.outer.start));
            }
            let inner = from.max(m.inner.start)..run.span.end.min(m.inner.end);
            if !inner.is_empty() {
                let mut body = run.slice(source, inner);
                body.marked = true;
                runs.push(body);
            }
            from = m.outer.end;
        }
        if from == run.span.start {
            runs.push(run);
        } else if from < run.span.end {
            runs.push(run.slice(source, from..run.span.end));
        }
    }
    inline.extend(marks);
}
