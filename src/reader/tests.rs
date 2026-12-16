use cpui::{App, Ui};
use cpui_test::{Harness, Role};

use super::{Body, InlineStyle, Reader, Style, outline, source_lines};

#[test]
fn inserting_plain_text_keeps_every_source_range_equal_to_a_full_parse() {
    let mut source = concat!(
        "# 月下手记\n\n普通文字。\n\n- **粗 *斜🌙*** 和 [文档](a(b))\n",
        "  + ![图](a.png) 和 `代码`\n\n~~~rust\n第一行\n\n末行\n~~~\n\n",
        "> 引用\n\n---\n\n| 表头 |\n|---|\n| 内容 |\n\n## 第 2 节\n\n结尾"
    )
    .to_owned();
    let mut reader = Reader::parse(&source);
    for (left, text) in [
        ("手记", "光"),
        ("# ", "新"),
        ("月", "下"),
        ("普通", "汉字"),
        ("第 ", "12"),
        ("结尾", "abc"),
    ] {
        let pos = source.find(left).unwrap() + left.len();
        source.insert_str(pos, text);
        assert!(
            reader.try_insert(&source, pos..pos + text.len()),
            "{source}"
        );
        assert_eq!(reader, Reader::parse(&source));
        assert_eq!(reader.headings(), Some(outline(&source)));
    }
}

#[test]
fn uncertain_edits_leave_the_old_parse_untouched() {
    for (left, insertion, right) in [
        ("# 标题", "\n", "正文"),
        ("#", "汉", " 标题"),
        ("标题", "字", "\n---"),
        ("甲", "乙", "\n正文"),
        ("", "字", "  缩进"),
        ("", "字", ""),
        ("正文", "*", ""),
        ("甲", "乙", " **格式**"),
        ("*未闭合", "字", ""),
        ("- 列表", "字", ""),
        ("> 引用", "字", ""),
        ("~~~\n代码", "字", "\n~~~"),
        ("# 标题", "字", "\n\n[x]\n\n[x]: abc"),
    ] {
        let old = format!("{left}{right}");
        let new = format!("{left}{insertion}{right}");
        let mut reader = Reader::parse(&old);
        assert!(
            !reader.try_insert(&new, left.len()..left.len() + insertion.len()),
            "{old}"
        );
        assert_eq!(reader, Reader::parse(&old));
    }
}

#[test]
fn plain_text_requires_the_same_unstyled_source_and_display() {
    for text in ["普通文字。", "plain 🌙"] {
        assert!(Reader::parse(text).blocks[0].plain_text(text));
    }
    for text in [
        "# 标题",
        "> 引用",
        "- 列表",
        "  缩进",
        "a &amp; b",
        "**粗体**",
        "`代码`",
        "[名称](a)",
    ] {
        assert!(!Reader::parse(text).blocks[0].plain_text(text), "{text}");
    }
}

#[test]
fn outline_uses_heading_lines_and_excludes_fenced_text_and_link_targets() {
    let source = "  # **月光**🌙\n\n~~~\n## 示例\n~~~\n\n[灯塔](a.md) 与 `船`\n----\n\n> ### 引用";
    let headings = outline(source);
    let reader = Reader::parse(source);
    assert_eq!(reader.headings().as_deref(), Some(headings.as_slice()));
    let expected = [
        ("  #", 1, "月光🌙"),
        ("[灯塔]", 2, "灯塔 与 船"),
        ("> ###", 3, "引用"),
    ];
    assert_eq!(headings.len(), expected.len());
    for (heading, (prefix, level, title)) in headings.iter().zip(expected) {
        assert_eq!(heading.offset, source.find(prefix).unwrap());
        assert_eq!(heading.level, level);
        assert_eq!(heading.title, title);
        let block = &reader.blocks[reader.block_at(heading.offset)];
        assert_eq!(block.range.start, heading.offset);
    }
}

#[test]
fn cached_outline_distinguishes_no_heading_from_a_literal_fallback() {
    let simple = Reader::parse("正文\n\n> 引用");
    assert_eq!(simple.headings(), Some(Vec::new()));
    let raw = Reader::parse("[来源]: file.md");
    assert_eq!(raw.headings(), None);
}

#[test]
fn byte_offsets_point_to_the_whole_item_without_its_children() {
    let source = "  # 月光🌙\n\n3. 甲  \n   - **乙**\n     延续\n4. 丙\n\n正文";
    let reader = Reader::parse(source);
    let lines = [
        "  # 月光🌙",
        "3. 甲  ",
        "   - **乙**\n     延续",
        "4. 丙",
        "正文",
    ];
    assert_eq!(reader.blocks.len(), lines.len());
    for (i, (block, line)) in reader.blocks.iter().zip(lines).enumerate() {
        assert!(block.editable());
        assert_eq!(source.get(block.range.clone()), Some(line));
        assert_eq!(reader.block_at(block.range.start), i);
        assert_eq!(reader.block_at(block.range.end), i);
        if i > 0 {
            assert_eq!(reader.block_at(block.range.start - 1), i - 1);
        }
    }
    assert_eq!(reader.block_at(source.find("🌙").unwrap()), 0);
    assert_eq!(reader.block_at(source.find("乙").unwrap()), 2);
    assert_eq!(reader.blocks[3].marker.as_deref(), Some("4."));
}

#[test]
fn live_list_parts_preserve_document_offsets_links_and_intended_continuations() {
    let source = "前文\n\n- [链接][id]\n**中文**\n\n[id]: example.md";
    let reader = Reader::parse(source);
    let item = &reader.blocks[1];
    let [listed, plain] = item.list_parts(source).unwrap();
    assert_eq!(&source[listed.range.clone()], "- [链接][id]");
    assert_eq!(listed.bullet, item.bullet);
    let Body::Prose(_, runs) = &listed.body else {
        panic!()
    };
    assert!(runs.iter().any(|r| r.link && r.text == "链接"));
    assert_eq!(&source[plain.range.clone()], "**中文**");
    assert_eq!(&source[plain.inline[0].inner.clone()], "中文");
    assert!(plain.bullet.is_none());
    for raw in [
        "- 甲\n  缩进续行",
        "- **跨行\n粗体**",
        "> - 引用\n> 续行",
        "- `跨行\n代码`",
    ] {
        let reader = Reader::parse(raw);
        assert!(reader.blocks[0].list_parts(raw).is_none(), "{raw}");
    }
}

#[test]
fn mapping_rejects_invalid_boundaries_and_keeps_blank_documents_editable() {
    assert!(source_lines("🌙", 1..4).is_none());
    assert!(source_lines("🌙", 0..5).is_none());
    for source in ["", " \n\n"] {
        let reader = Reader::parse(source);
        let block = &reader.blocks[reader.block_at(source.len())];
        assert_eq!(block.range, 0..source.len());
        assert!(block.editable());
    }
}

#[test]
fn nested_emphasis_does_not_leak_into_code_or_following_text() {
    let reader = Reader::parse("> **粗 *斜*** `x` 正文");
    let Body::Prose(_, runs) = &reader.blocks[0].body else {
        panic!("引用正文应能排版")
    };
    assert!(runs.iter().any(|r| r.text == "斜" && r.bold && r.italic));
    assert!(runs.iter().any(|r| r.text == "x" && r.style == Style::Code));
    assert!(
        runs.iter()
            .any(|r| r.text == " 正文" && !r.bold && !r.italic)
    );
}

fn inline_ranges(source: &str) -> Vec<(InlineStyle, &str, &str)> {
    Reader::parse(source)
        .blocks
        .into_iter()
        .flat_map(|block| block.inline)
        .map(|mark| (mark.style, &source[mark.outer], &source[mark.inner]))
        .collect()
}

#[test]
fn inline_ranges_keep_document_offsets_and_nesting_inside_a_list() {
    let source = "首段🌙\n\n- **粗 *斜🌙*** 和 __加粗__ 与 _斜体_";
    assert_eq!(
        inline_ranges(source),
        [
            (InlineStyle::Bold, "**粗 *斜🌙***", "粗 *斜🌙*"),
            (InlineStyle::Italic, "*斜🌙*", "斜🌙"),
            (InlineStyle::Bold, "__加粗__", "加粗"),
            (InlineStyle::Italic, "_斜体_", "斜体"),
        ]
    );
}

#[test]
fn inline_code_keeps_spaces_and_does_not_parse_its_contents() {
    let source = "# 标题 `` a`b *c* `` 和 `月光`";
    assert_eq!(
        inline_ranges(source),
        [
            (InlineStyle::Code, "`` a`b *c* ``", " a`b *c* "),
            (InlineStyle::Code, "`月光`", "月光"),
        ]
    );
}

#[test]
fn inline_links_keep_the_label_even_when_it_contains_delimiters() {
    let source = r#"[**灯塔**](a(b) "标题") 和 ![月🌙](a.png) 及 [`a](b`](c)"#;
    assert_eq!(
        inline_ranges(source),
        [
            (InlineStyle::Link, r#"[**灯塔**](a(b) "标题")"#, "**灯塔**"),
            (InlineStyle::Bold, "**灯塔**", "灯塔"),
            (InlineStyle::Link, "![月🌙](a.png)", "月🌙"),
            (InlineStyle::Link, "[`a](b`](c)", "`a](b`"),
            (InlineStyle::Code, "`a](b`", "a](b"),
        ]
    );
}

#[test]
fn only_unambiguous_inline_markup_can_be_folded() {
    for source in [
        r"\*你好\* 与 \_正文\_",
        "未闭合 *星号 和 `代码",
        "文_本_中",
        "[](/url) ![](image.png) [   ](url)",
        "<https://example.org> 和 [文档][id]\n\n[id]: a.md",
        "~~~\n**示例**\n~~~",
    ] {
        assert!(inline_ranges(source).is_empty(), "{source}");
    }
}

#[test]
fn unclosed_fence_keeps_the_remaining_source_literal() {
    let source = "首段\n\n~~~rust\n# 标题\n*未结束";
    let reader = Reader::parse(source);
    let block = &reader.blocks[reader.block_at(source.len())];
    let Body::Code { language, text, .. } = &block.body else {
        panic!("未闭合围栏应延续至文末")
    };
    assert_eq!(language, "rust");
    assert_eq!(text, "# 标题\n*未结束");
    assert_eq!(&source[block.range.clone()], "~~~rust\n# 标题\n*未结束");
    assert!(!block.editable());
}

impl App for Reader {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().children(|ui| {
            for block in &self.blocks {
                block.show(ui);
            }
        });
    }
}

#[test]
fn unsupported_markup_and_link_targets_remain_visible_without_active_content() {
    let table = "| 甲 |\n|---|\n| **乙** |";
    let html = "<script>alert(1)</script>";
    let source =
        format!("{table}\n\n{html}\n\n$x^2$\n\n[文档](https://example.org) ![月光](a.png)");
    let h = Harness::new(Reader::parse(&source));
    for text in [
        table,
        html,
        "$x^2$",
        "文档（https://example.org） 月光（a.png）",
    ] {
        h.get(Role::Label, text);
    }
    assert!(h.all(Role::Link).is_empty());
    assert!(h.all(Role::Image).is_empty());
}

#[test]
fn nested_lists_and_quotes_stay_indented_in_a_narrow_window() {
    let mut h = Harness::new(Reader::parse(
        "# 标题\n\n正文\n\n- 一级\n  - 二级\n\n> 引用",
    ));
    h.resize(400, 520);
    let label = |name| h.get(Role::Label, name).rect();
    assert!(label("标题").h > label("正文").h);
    assert!(label("引用").x > label("正文").x);
    assert!(label("二级").x > label("一级").x);
    assert!(label("二级").x + label("二级").w <= 400.0);
}
