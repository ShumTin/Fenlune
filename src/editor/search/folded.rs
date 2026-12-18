use std::ops::Range;

fn letters(ch: char) -> impl Iterator<Item = char> {
    // 大小写转换可能展开为多个字符。无点小写 i 不和普通 i 混用。
    ch.to_lowercase()
        .flat_map(char::to_uppercase)
        .map(move |letter| if ch == 'ı' { ch } else { letter })
}

fn prefix_lengths(pattern: &[char]) -> Vec<usize> {
    let mut lengths = vec![0; pattern.len()];
    let mut matched = 0;
    for i in 1..pattern.len() {
        while matched > 0 && pattern[matched] != pattern[i] {
            matched = lengths[matched - 1];
        }
        if pattern[matched] == pattern[i] {
            matched += 1;
        }
        lengths[i] = matched;
    }
    lengths
}

// 流式匹配只记录查找词长度内的起点，避免为长文复制整份小写文本或逐字索引。
pub(super) fn scan(text: &str, query: &str, mut found: impl FnMut(Range<usize>)) {
    if query.is_empty() {
        return;
    }
    let pattern: Vec<_> = query.chars().flat_map(letters).collect();
    let prefix = prefix_lengths(&pattern);
    let mut starts = vec![None; pattern.len()];
    let mut next = 0;
    let mut matched = 0;
    for (at, ch) in text.char_indices() {
        let mut folded = letters(ch).peekable();
        let mut start = Some(at);
        while let Some(letter) = folded.next() {
            starts[next] = start.take();
            next = (next + 1) % pattern.len();
            while matched > 0 && pattern[matched] != letter {
                matched = prefix[matched - 1];
            }
            if pattern[matched] == letter {
                matched += 1;
            }
            if matched == pattern.len() {
                // 起点和终点必须同时落在原字符边界，不能把 ß 的一半当成一次命中。
                if let Some(first) = starts[next]
                    && folded.peek().is_none()
                {
                    found(first..at + ch.len_utf8());
                    matched = 0;
                } else {
                    matched = prefix[matched - 1];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::scan;

    #[test]
    fn mixed_widths_keep_original_byte_ranges_and_complete_characters() {
        for (source, query, matched) in [
            ("甲KKk", "k", vec!["K", "K", "k"]),
            ("aİx i\u{307}y i", "İ", vec!["İ", "i\u{307}"]),
            ("iİıI", "i", vec!["i", "I"]),
            (
                "Straße / STRASSE / straẞe",
                "strasse",
                vec!["Straße", "STRASSE", "straẞe"],
            ),
            ("ßsß", "s", vec!["s"]),
            ("sßßsss", "ss", vec!["ß", "ß", "ss"]),
            ("σςΣΣσ", "σΣ", vec!["σς", "ΣΣ"]),
            ("aaaaaaAab", "aaab", vec!["aAab"]),
            ("中a🌙中A🌙", "中A🌙", vec!["中a🌙", "中A🌙"]),
            ("文稿", "", vec![]),
        ] {
            let mut ranges = Vec::new();
            scan(source, query, |range| ranges.push(range));
            assert!(ranges.windows(2).all(|pair| pair[0].end <= pair[1].start));
            let actual: Vec<_> = ranges.iter().map(|range| &source[range.clone()]).collect();
            assert_eq!(actual, matched, "{source} {query}");
        }
    }
}
