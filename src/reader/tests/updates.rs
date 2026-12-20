use crate::reader::{Body, Reader, code, outline};

impl Reader {
    pub(crate) fn assert_same_as_full(&self, source: &str) {
        let full = Self::parse(source);
        assert_eq!(self.blocks.len(), full.blocks.len());
        for (i, (actual, expected)) in self.blocks.iter().zip(&full.blocks).enumerate() {
            // 渲染过的代码块才有高亮缓存。对照稿独立计算同一块的高亮后，再逐项比较。
            if let Body::Code { syntax, .. } = &actual.body
                && syntax.get().is_some()
                && let Body::Code {
                    language,
                    text,
                    syntax,
                    ..
                } = &expected.body
            {
                syntax.get_or_init(|| {
                    code::highlight(
                        code::language_name(language),
                        text.strip_suffix('\n').unwrap_or(text),
                    )
                });
            }
            assert_eq!(actual, expected, "第 {i} 个排版块不一致");
        }
    }
}

fn compare_insert(source: &str, at: usize, text: &str) -> bool {
    let mut reader = Reader::parse(source);
    let mut next = source.to_owned();
    next.insert_str(at, text);
    let changed = reader.try_edit(&next, at..at + text.len(), 0);
    let expected = if changed { &next } else { source };
    assert_eq!(reader, Reader::parse(expected), "{source:?} {at} {text:?}");
    if let Some(headings) = reader.headings() {
        assert_eq!(headings, outline(expected));
    }
    changed
}

#[test]
fn appending_a_space_and_the_next_word_only_reparses_an_isolated_paragraph() {
    for line in [
        "普通正文",
        "Hello.",
        "月🌙 ",
        "正文\t",
        "正文  ",
        "中 **重点**",
    ] {
        for suffix in ["", "\n", "\n\n# 后文\n\n- [x] [链接](notes.md)"] {
            let mut left = format!("- 前一项\n\n{line}");
            for text in [" ", "月", "🌙", " ", "a"] {
                assert!(
                    compare_insert(&format!("{left}{suffix}"), left.len(), text),
                    "{left:?} {text:?} {suffix:?}"
                );
                left.push_str(text);
            }
        }
    }
    for (left, right) in [
        ("# 标题", ""),
        ("- 列表", ""),
        ("> 引用", ""),
        ("    代码", ""),
        ("首行\n次行", "\n\n后文"),
        ("正文", "\n下一行"),
        ("正文", "\n\n[x]: notes.md"),
        ("- 列表\n\n", " 正文"),
        ("正文", "中间"),
    ] {
        assert!(!compare_insert(&format!("{left}{right}"), left.len(), " "));
    }
}

#[test]
fn continuing_a_final_paragraph_includes_the_soft_break_without_changing_other_blocks() {
    for tail in [
        "最后一段\n",
        "前文  \n后文",
        "**未闭合\n第二行 ",
        "甲\n乙\n",
    ] {
        let mut raw = format!("# 开篇\n\n- 项目\n\n{tail}");
        for text in ["月", " ", "a", "🌙"] {
            assert!(compare_insert(&raw, raw.len(), text), "{raw:?}");
            raw.push_str(text);
        }
    }
    for raw in [
        "正文\n\n",
        "- 列表\n",
        "> 引用\n",
        "~~~\n代码\n",
        "![图](a.png)\n正文",
        "[引用]: site\n\n正文\n",
    ] {
        assert!(!compare_insert(raw, raw.len(), "字"), "{raw:?}");
    }
}

#[test]
fn punctuation_and_formatting_use_the_local_update_when_isolated() {
    for (left, insert, right) in [
        ("秋夜里", "，", "微风拂过。"),
        ("*未闭合", "字", ""),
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
        if reader.try_edit(&next, at..at + text.len(), 0) {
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

#[test]
fn deleting_and_replacing_text_keeps_following_source_ranges_and_links() {
    let suffix = "\n\n# 标题\n\n- [x] [说明](note.md) ![图](a.png)\n\n| 甲 | 乙 |\n|---|---|\n| `行` | 数 |\n\n~~~rust\nfn main() {}\n~~~";
    let mut updates = 0;
    for line in [
        "甲 **月光** _星辰_ ~~夜空~~",
        "甲**粗**，**乙**末段",
        "未闭合 `代码、\\*和 *星",
        "外部[链接](x.md)与![月](pic.png)",
        "甲 `inline` | 管道",
        " ***甲🌙乙***",
        "a<pre>中",
        "甲 # 标题",
        "甲---",
        "甲> 引用",
        "甲~~~",
        "最后一行",
    ] {
        let original = format!("开篇\n\n{line}{suffix}");
        for (offset, ch) in line.char_indices() {
            if ch.is_ascii_punctuation() {
                continue;
            }
            let start = "开篇\n\n".len() + offset;
            for replacement in ["", "。", "更长的文本", "🌙", "e\u{301}"] {
                let mut reader = Reader::parse(&original);
                let mut changed = original.clone();
                changed.replace_range(start..start + ch.len_utf8(), replacement);
                let range = start..start + replacement.len();
                let updated = reader.try_edit(&changed, range, ch.len_utf8());
                let expected = if updated { &changed } else { &original };
                assert_eq!(
                    reader,
                    Reader::parse(expected),
                    "{line:?} {offset} {replacement:?}"
                );
                if updated {
                    updates += 1;
                    assert_eq!(reader.headings(), Some(outline(expected)));
                }
            }
        }
    }
    assert!(updates > 100);
}

#[test]
fn seeded_inline_replacements_match_full_blocks_after_each_edit() {
    let mut seed = 0x0a71_f519_u32;
    let mut pick = |len: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((u64::from(seed) * len as u64) >> 32) as usize
    };
    let fragments = [
        "", "中文", "！", "🌙", "e\u{301}", "1", "→", " ", "*", "~~", "[", "]", "|", "\\", "`",
    ];
    let mut accepted = 0;
    for paragraph in [
        "开头，**星号**、`代码` 与转义 \\*。末尾",
        "还未 [闭合](文稿.md 与 **粗体**",
        "段落 ==高亮== 和 图片 ![说明](pic.png)",
        "文字 | 列 | 乙 | 与 ~~删除线~~",
        "# 标题与中文标点",
    ] {
        let mut source = format!("文章开始\n\n{paragraph}\n\n# 结尾\n\n~~~\n未闭合的代码");
        let mut reader = Reader::parse(&source);
        for _ in 0..120 {
            let start = "文章开始\n\n".len();
            let end = source.find("\n\n# 结尾").unwrap();
            let at = source.floor_char_boundary(start + pick(end - start + 1));
            let mut removed = 0;
            for ch in source[at..end].chars().take(pick(4)) {
                if ch.is_ascii_punctuation() || ch.is_ascii_control() {
                    break;
                }
                removed += ch.len_utf8();
            }
            let text = fragments[pick(fragments.len())];
            let mut edited = source.clone();
            edited.replace_range(at..at + removed, text);
            let expected = Reader::parse(&edited);
            if reader.try_edit(&edited, at..at + text.len(), removed) {
                accepted += 1;
                assert_eq!(reader, expected, "{source:?} {at} {removed} {text:?}");
            } else {
                assert_eq!(reader, Reader::parse(&source));
                reader = expected;
            }
            source = edited;
        }
    }
    assert!(accepted > 30 && accepted < 600);
}

#[test]
fn reversing_a_heading_edit_reuses_only_unambiguous_text() {
    for (before, after, reusable) in [
        ("## 新春", "## 春", true),
        ("## 中文，段落", "## 中文🌙段落", true),
        ("## 标 题", "##  题", false),
        ("## 标 题", "## 标 ", false),
        ("## 标题", "## ", false),
        ("## 标题", "## **标题**", false),
    ] {
        let old = format!("{before}\n\n[链接](note.md)\n\n## 以后");
        let new = format!("{after}\n\n[链接](note.md)\n\n## 以后");
        let mut reader = Reader::parse(&old);
        let start = "## ".len();
        let changed = reader.try_edit(&new, start..after.len(), before.len() - start);
        assert_eq!(changed, reusable, "{before} 到 {after}");
        assert_eq!(reader, Reader::parse(if changed { &new } else { &old }));
    }
}

#[test]
fn deleting_between_a_bracket_and_colon_can_define_links_elsewhere() {
    let old = "[引文]\n\n[引文]甲: other.md\n\n末段";
    let mut reader = Reader::parse(old);
    let mut changed = old.to_owned();
    let at = changed.find('甲').unwrap();
    changed.remove(at);
    assert!(!reader.try_edit(&changed, at..at, '甲'.len_utf8()));
    assert_eq!(reader, Reader::parse(old));
    let parsed = Reader::parse(&changed);
    assert_ne!(parsed.blocks[0], reader.blocks[0]);
    assert!(!compare_insert(&changed, changed.len(), "，"));
}
