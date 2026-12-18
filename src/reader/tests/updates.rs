use crate::reader::{Reader, outline};

fn compare_insert(source: &str, at: usize, text: &str) -> bool {
    let mut reader = Reader::parse(source);
    let mut next = source.to_owned();
    next.insert_str(at, text);
    let changed = reader.try_insert(&next, at..at + text.len());
    let expected = if changed { &next } else { source };
    assert_eq!(reader, Reader::parse(expected), "{source:?} {at} {text:?}");
    if let Some(headings) = reader.headings() {
        assert_eq!(headings, outline(expected));
    }
    changed
}

#[test]
fn punctuation_and_formatting_use_the_local_update_when_isolated() {
    for (left, insert, right) in [
        ("秋夜里", "，", "微风拂过。"),
        ("# 日记", "。", "\n\n正文"),
        ("甲", "乙", " **格式**"),
        (
            "# 开篇\n\n秋夜里，",
            "月",
            "微风吹过，**月光**洒下。\n\n- [ ] 任务",
        ),
        ("开篇\n\n**重点", "！", "**随后是[链接](abc.md)\n\n## 结尾"),
        ("第一段\n\n==重点==和", "月🌙", "~~旧字~~\n"),
    ] {
        assert!(
            compare_insert(&format!("{left}{right}"), left.len(), insert),
            "{left}{right}"
        );
    }
}

#[test]
fn changes_near_delimiters_match_full_markdown_including_following_blocks() {
    let before = "引言\n\n";
    let after = "\n\n## 下节\n\n[后续](file.md)\n\n|表头|\n|---|\n|值|\n\n- [x] ![图](art.png)\n\n~~~\n代码\n~~~\n";
    for line in [
        "秋夜里，**月光**下的树",
        "前言 ***加粗与斜体***，_单下划线_ 后文",
        "甲**乙**丙 ==高亮== 和 ~~删除线~~",
        "图 ![题注](a.png) 和 [站点](https://example.test/p?q=1)",
        "反斜线 \\* 与 `**原样**` 以及 **末尾**",
        "一 **有格式** | 二 `|`",
        "未闭合 [链接 和 **加粗**",
        "HTML &amp; **短文** <b>甲</b>",
        "-- **普通** $x+y$",
    ] {
        let raw = format!("{before}{line}{after}");
        for at in line
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([line.len()])
        {
            for text in ["光", "，", "。", "🌙", "e\u{301}", "123", "*", " ", "\n"] {
                compare_insert(&raw, before.len() + at, text);
            }
        }
    }
}

#[test]
fn mixed_edits_keep_ranges_consistent_and_fallback_without_mutation() {
    let mut source = concat!(
        "# 标题\n\n秋夜，**月光**照在 [文稿](note.md) 上。\n\n",
        "第二段文字。\n\n- [x] **列表**\n\n> 引用\n\n",
        "| 甲 | 乙 |\n|---|---|\n| `值` | 文字 |\n\n",
        "==段落== ![图片](img.png) 与 ~~旧字~~\n\n",
        "```\n未闭合的代码围栏"
    )
    .to_owned();
    let mut reader = Reader::parse(&source);
    let mut seed = 0x5f36_b371_u32;
    let mut pick = |len: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as usize % len
    };
    let samples = [
        "字", "，", "。", "、", "月光", "🌙", "…", "a", "*", "|", "[", "\n", "`", "\\", "中",
    ];
    let mut accepted = 0;
    for _ in 0..240 {
        let at = source.floor_char_boundary(pick(source.len() + 1));
        let text = samples[pick(samples.len())];
        let mut next = source.clone();
        next.insert_str(at, text);
        let expected = Reader::parse(&next);
        if reader.try_insert(&next, at..at + text.len()) {
            accepted += 1;
            assert_eq!(reader, expected, "{source:?} {at} {text:?}");
        } else {
            assert_eq!(reader, Reader::parse(&source));
            reader = expected;
        }
        source = next;
    }
    assert!(accepted > 0 && accepted < 240);
}

#[test]
fn reference_definitions_and_shared_lines_keep_complete_parsing() {
    for (left, right) in [
        ("**开头** [引用", "]\n\n[引用]: note.md"),
        ("**格式**", "\n不隔行"),
        ("> **引用**", "\n\n结尾"),
        ("- **列表**", "\n\n第二段"),
        ("```\n**代码**", "\n未闭合"),
        ("| **标题**", " | 内容 |\n|---|---|\n| 甲 | 乙 |"),
        ("**正文**", "\n---"),
    ] {
        assert!(!compare_insert(&format!("{left}{right}"), left.len(), "。"));
    }
}
