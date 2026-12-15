use std::ops::Range;

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Inline(&'static str),
    Line(&'static str),
    Heading(&'static str),
}

pub(super) struct Edit {
    pub target: Range<usize>,
    pub text: String,
    pub selection: Range<usize>,
}

impl Mark {
    pub fn apply(self, source: &str, range: Range<usize>) -> Edit {
        match self {
            Self::Inline(marker) => inline(source, range, marker),
            Self::Line(marker) => lines(source, range, marker, |line| {
                if line.starts_with(marker) {
                    marker.len()
                } else {
                    0
                }
            }),
            Self::Heading(marker) => lines(source, range, marker, heading),
        }
    }
}

fn inline(source: &str, range: Range<usize>, marker: &str) -> Edit {
    let text = &source[range.clone()];
    let left = &source[..range.start];
    let right = &source[range.end..];
    let size = marker.len();
    let wrapped = left.ends_with(marker) && right.starts_with(marker);
    let bold =
        marker == "*" && left.ends_with("**") && right.starts_with("**") && !left.ends_with("***");
    if wrapped && !bold {
        return Edit {
            target: range.start - size..range.end + size,
            text: text.into(),
            selection: range.start - size..range.end - size,
        };
    }
    Edit {
        text: format!("{marker}{text}{marker}"),
        selection: range.start + size..range.end + size,
        target: range,
    }
}

fn heading(line: &str) -> usize {
    let n = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&n) && line[n..].starts_with(' ') {
        n + 1
    } else {
        0
    }
}

// 只处理与选区相交的行，选至下一行行首时不改变下一行。
fn lines(source: &str, range: Range<usize>, marker: &str, prefix: impl Fn(&str) -> usize) -> Edit {
    let start = source[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let end = if !range.is_empty() && source[..range.end].ends_with('\n') {
        range.end - 1
    } else {
        source[range.end..]
            .find('\n')
            .map_or(source.len(), |n| n + range.end)
    };
    let block = &source[start..end];
    let add = if block.split('\n').all(|line| line.starts_with(marker)) {
        ""
    } else {
        marker
    };
    let mut text = String::new();
    let mut pos = start;
    let mut selection = range.clone();
    for line in block.split('\n') {
        if pos > start {
            text.push('\n');
        }
        let cut = prefix(line);
        let adjust =
            |index: usize| start + text.len() + add.len() + index.saturating_sub(pos + cut);
        if pos <= range.start {
            selection.start = adjust(range.start);
        }
        selection.end = adjust(range.end);
        text.push_str(add);
        text.push_str(&line[cut..]);
        pos += line.len() + 1;
    }
    Edit {
        target: start..end,
        text,
        selection,
    }
}
