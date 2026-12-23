use cpui::{App, Ui};
use cpui_test::{Harness, Role};

use super::{Body, InlineStyle, Reader, Style, outline, source_lines};

mod updates;

#[test]
fn readme_html_keeps_links_pictures_and_heading_positions() {
    for source in [
        include_str!("../../README.md"),
        include_str!("../../README.zh-CN.md"),
    ] {
        let reader = Reader::parse(source);
        let heads = outline(source);
        assert_eq!(heads[0].title, "Fenlune");
        assert_eq!(heads[0].offset, source.find("<h1").unwrap());
        assert_eq!(reader.headings(), Some(heads));
        let pictures = reader
            .blocks
            .iter()
            .flat_map(|b| &b.pictures)
            .take(6)
            .collect::<Vec<_>>();
        assert_eq!(pictures.len(), 6);
        assert_eq!(pictures[0].width, Some(120));
        assert_eq!(pictures[0].target, "assets/fenlune.svg");
        assert_eq!(pictures[5].target, "docs/images/editor.png");
        let badges = &reader.blocks[reader.block_at(pictures[1].span.start)].pictures;
        assert_eq!(badges.len(), 3);
        for (picture, url) in badges.iter().zip([
            "https://github.com/ShumTin/Fenlune/blob/main/LICENSE",
            "https://doc.rust-lang.org/edition-guide/rust-2024/index.html",
            "https://github.com/DEEIX-AI/cpui",
        ]) {
            assert_eq!(picture.html.as_ref().unwrap().link.as_deref(), Some(url));
        }
        for photo in pictures {
            assert!(source[photo.span.clone()].starts_with("<img "));
        }
        let label = source.find("<a href=\"README").unwrap();
        let at = label + source[label..].find('>').unwrap() + 1;
        assert!(
            reader.blocks[reader.block_at(at)]
                .link_at(at)
                .unwrap()
                .address
                .starts_with("README")
        );
    }
}

#[test]
fn inline_html_coexists_with_markdown_and_falls_back_to_source_for_unclosed_tags() {
    let source = "前 <strong>粗 <i>斜</i></strong> <mark>重点</mark> <code>原样</code><br> <a href='路.md'>路</a> 后";
    let reader = Reader::parse(source);
    let block = &reader.blocks[0];
    let Body::Prose(_, runs) = &block.body else {
        panic!()
    };
    assert!(runs.iter().any(|r| r.bold && r.italic && r.text == "斜"));
    assert!(runs.iter().any(|r| r.marked && r.text == "重点"));
    assert!(
        runs.iter()
            .any(|r| r.style == Style::Code && r.text == "原样")
    );
    assert!(runs.iter().any(|r| r.text == "\n"));
    assert_eq!(
        block.link_at(source.rfind('路').unwrap()).unwrap().address,
        "路.md"
    );
    let literal = "示例 <b>未完成";
    let h = Harness::new(Reader::parse(literal));
    h.get(Role::Label, literal);
    let protected = Reader::parse(
        "\x60<img src='x.png'>\x60\n\n~~~html\n<p><img src='a.png'></p>\n~~~\n\n<iframe><img src='b.png'></iframe>",
    );
    assert!(protected.blocks.iter().all(|b| b.pictures.is_empty()));
}

#[test]
fn html_blocks_keep_unicode_offsets_and_ignore_untrusted_targets() {
    let text = "开始\n\n<div align='right'>\n<h2>潮汐 &amp; 月亮</h2>\n<p><b>甲</b> <a href='read.md'>乙🌙</a><br>丙</p>\n</div>\n\n<p><a href='javascript:run()'>坏链接</a></p>\n\n<script>alert(1)</script>";
    let mut reader = Reader::parse(text);
    assert_eq!(reader.headings(), Some(outline(text)));
    assert_eq!(outline(text)[0].title, "潮汐 & 月亮");
    let pos = text.find("乙").unwrap();
    let block = &reader.blocks[reader.block_at(pos)];
    assert_eq!(block.align(), cpui::Align::End);
    assert_eq!(block.link_at(pos).unwrap().address, "read.md");
    assert!(!reader.blocks[reader.block_at(text.find("坏链接").unwrap())].has_links());
    assert!(matches!(
        reader.blocks.last().unwrap().body,
        Body::Literal(_)
    ));
    let mut edited = text.to_owned();
    edited.insert(0, '新');
    assert!(reader.try_edit(&edited, 0.."新".len(), 0));
    assert_eq!(reader, Reader::parse(&edited));
}

#[test]
fn inserting_plain_text_keeps_every_source_range_equal_to_a_full_parse() {
    let mut source = concat!(
        "# 月下手记\n\n普通文字。\n\n- **粗 *斜🌙*** 和 [文档](a(b))\n",
        "  + [X] ![图](a.png) 和 `代码`、==重点==、~~旧版~~\n\n~~~rust\n第一行\n\n末行\n~~~\n\n",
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
            reader.try_edit(&source, pos..pos + text.len(), 0),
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
        ("甲", "乙", " **格式**\n下一行"),
        ("*未闭合", "字", "标记"),
        ("- 列表", "字", ""),
        ("> 引用", "字", ""),
        ("~~~\n代码", "字", "\n~~~"),
        ("# 标题", "字", "\n\n[x]\n\n[x]: abc"),
    ] {
        let old = format!("{left}{right}");
        let new = format!("{left}{insertion}{right}");
        let mut reader = Reader::parse(&old);
        assert!(
            !reader.try_edit(&new, left.len()..left.len() + insertion.len(), 0),
            "{old}"
        );
        assert_eq!(reader, Reader::parse(&old));
    }
}

#[test]
fn ordinary_indent_keeps_source_offsets_and_does_not_shift_list_or_quote_markers() {
    let raw = "  **首行**\n  第二行\n\n  - 列表\n\n> 引用";
    let parsed = Reader::parse(raw);
    let Body::Prose(_, runs) = &parsed.blocks[0].body else {
        panic!()
    };
    let visible: String = runs.iter().map(|run| run.text.as_str()).collect();
    assert_eq!(visible, "  首行\n  第二行", "{runs:?}");
    for run in runs {
        assert_eq!(run.text, raw[run.span.clone()]);
    }
    let h = Harness::new(parsed);
    h.get(Role::Label, "列表");
    h.get(Role::Label, "引用");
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
fn live_picture_lines_keep_offsets_formatting_and_reference_definitions() {
    let source =
        "前文与 **粗体**\n![远景][图]\n![近景](图.png)  \n下文与 [链接](a.md)\n\n[图]: 山.png";
    let reader = Reader::parse(source);
    let block = &reader.blocks[0];
    let parts = block.picture_parts(source).unwrap();
    assert_eq!(parts.len(), 4);
    for (part, raw) in parts.iter().zip(source.lines()) {
        assert_eq!(&source[part.range.clone()], raw);
        assert!(
            part.inline.iter().all(
                |mark| part.range.start <= mark.outer.start && mark.outer.end <= part.range.end
            )
        );
    }
    assert_eq!(&source[parts[0].inline[0].inner.clone()], "粗体");
    assert!(parts[1].images_only(source) && parts[2].images_only(source));
    assert_eq!(parts[1].pictures[0].target, "山.png");
    assert_eq!(&source[parts[3].inline[0].inner.clone()], "链接");
    for raw in [
        "**前文\n![湖](a.png)\n下文**",
        "![跨行\n图片](a.png)",
        "文字![湖](a.png)文末",
    ] {
        let reader = Reader::parse(raw);
        assert!(reader.blocks[0].picture_parts(raw).is_none(), "{raw}");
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
fn task_and_inline_ranges_map_to_the_original_markdown() {
    let source = "前言\n\n> * [X] 甲==**重点🌙**、`代码`==乙，~~旧版~~，==末尾==。";
    let reader = Reader::parse(source);
    let block = &reader.blocks[1];
    let task = block.bullet.unwrap().task().unwrap();
    assert!(task.checked);
    assert_eq!(&source[task.at..task.at + 1], "X");
    assert_eq!(block.content_range().start, source.find('甲').unwrap());
    assert_eq!(
        inline_ranges(source),
        [
            (
                InlineStyle::Highlight,
                "==**重点🌙**、`代码`==",
                "**重点🌙**、`代码`"
            ),
            (InlineStyle::Bold, "**重点🌙**", "重点🌙"),
            (InlineStyle::Code, "`代码`", "代码"),
            (InlineStyle::Strike, "~~旧版~~", "旧版"),
            (InlineStyle::Highlight, "==末尾==", "末尾"),
        ]
    );
    let Body::Prose(_, runs) = &block.body else {
        panic!("任务应按正文排版")
    };
    let visible: String = runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(visible, "甲重点🌙、代码乙，旧版，末尾。");
    for run in runs {
        assert_eq!(
            run.marked,
            matches!(run.text.as_str(), "重点🌙" | "、" | "代码" | "末尾")
        );
        assert_eq!(run.strike, run.text == "旧版");
        assert_eq!(run.bold, run.text == "重点🌙");
    }
}

#[test]
fn highlight_delimiters_must_be_plain_text_with_matching_boundaries() {
    for source in [
        r"\==转义==",
        "== 空白 ==",
        "===三等号===",
        "`==代码==` 和 $a==b==c$",
        "[链接](https://example.org/?q==a==)",
        "==未结束\n\n另一个段落==",
        "**==交叉**文字==",
        "&#61;&#61;实体==",
        "~~~\n==代码==\n~~~",
    ] {
        assert!(
            !inline_ranges(source)
                .iter()
                .any(|m| m.0 == InlineStyle::Highlight),
            "{source}"
        );
    }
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
fn scaled_images_hide_width_in_labels_and_keep_escaped_pipes_and_titles() {
    let raw = r#"前![图\|20|320](<图 集/a.png> "标题")后"#;
    let reader = Reader::parse(raw);
    let block = &reader.blocks[0];
    let picture = &block.pictures[0];
    assert_eq!(picture.alt, "图|20");
    assert_eq!(picture.width, Some(320));
    assert_eq!(&raw[picture.width_range()], "|320");
    assert_eq!(&raw[block.inline[0].inner.clone()], r"图\|20");
    assert_eq!(
        picture.replace(raw, "b.png"),
        r#"![图\|20|320](b.png "标题")"#
    );
    let Body::Prose(_, runs) = &block.body else {
        panic!("混排段落")
    };
    let visible: String = runs
        .iter()
        .filter(|r| r.visible())
        .map(|r| r.text.as_str())
        .collect();
    assert_eq!(visible, "前图|20后");
    for label in ["图|0", "图|100000", r"图\|320", "图|320px"] {
        let reader = Reader::parse(&format!("![{label}](a.png)"));
        assert_eq!(reader.blocks[0].pictures[0].width, None);
    }
}

#[test]
fn resizing_reference_images_does_not_change_the_definition_or_lose_the_target() {
    for label in ["![山景]", "![山景][]", "![图][山景]"] {
        let mut source = format!("{label}\n\n[山景]: <目录/a (1).png> \"标题\"");
        let reader = Reader::parse(&source);
        let picture = &reader.blocks[0].pictures[0];
        let (range, width) = picture.width_change(Some(360));
        source.replace_range(range, &width);
        let saved = Reader::parse(&source);
        let resized = &saved.blocks[0].pictures[0];
        assert_eq!(resized.target, "目录/a (1).png");
        assert_eq!(resized.width, Some(360));
        assert_eq!(resized.alt, picture.alt);
        assert!(source.ends_with("[山景]: <目录/a (1).png> \"标题\""));
    }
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
    let Body::Code(block_code) = &block.body else {
        panic!("未闭合围栏应延续至文末")
    };
    assert_eq!(block_code.language, "rust");
    assert_eq!(block_code.text, "# 标题\n*未结束");
    assert_eq!(&source[block.range.clone()], "~~~rust\n# 标题\n*未结束");
    assert!(!block.editable());
}

impl App for Reader {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().children(|ui| {
            for block in &self.blocks {
                block.show(ui, Default::default(), |ui, pictures| {
                    for picture in pictures {
                        ui.text(format_args!("{}（{}）", picture.alt, picture.target));
                    }
                });
            }
        });
    }
}

#[test]
fn tables_require_real_cells_and_preserve_ambiguous_rows_in_full() {
    for last in ["| 只有一列 |", "一列", "|甲|乙|不能丢|", "| 甲 |||", "甲|"] {
        for end in ["", "\n", "\n\n## 末段"] {
            let raw = format!("|甲|乙|\n|---|---|\n{last}");
            let source = format!("{raw}{end}");
            let parsed = Reader::parse(&source);
            assert!(
                matches!(&parsed.blocks[0].body, Body::Literal(text) if text == &raw),
                "{source:?} {parsed:?}"
            );
            assert_eq!(parsed.blocks[0].range, 0..raw.len());
            if end.contains("末段") {
                assert!(parsed.blocks[1].is_heading());
            }
        }
    }
    for last in ["|甲||", "||乙|", "|||", "| | |", "甲 | 乙"] {
        let source = format!("甲|乙\n---|---\n{last}");
        let parsed = Reader::parse(&source);
        assert_eq!(parsed.blocks.len(), 2, "{source:?}");
        assert_eq!(parsed.blocks[1].table_row().unwrap().cells.len(), 2);
    }
}

#[test]
fn table_cell_runs_keep_escapes_inline_styles_and_header_only_tables() {
    let source = "| 名称 | 别名 |\n|:---|---:|\n| **甲** | A\\|B |\n| ==乙== | `C\\|D` |\n\n| 末列 |\n| --- |";
    let parsed = Reader::parse(source);
    assert_eq!(parsed.blocks.len(), 4);
    let cells = |i: usize| &parsed.blocks[i].table_row().unwrap().cells;
    assert!(cells(0)[1].runs[0].bold);
    assert!(cells(1)[0].runs[0].bold);
    assert!(cells(2)[0].runs[0].marked);
    assert_eq!(&source[cells(1)[1].content.clone()], "A\\|B");
    assert_eq!(cells(2)[1].runs[0].text, "C|D");
    assert_eq!(parsed.blocks[3].table_row().unwrap().index, 0);
    let fenced = format!("~~~md\n{source}\n~~~");
    let parsed = Reader::parse(&fenced);
    assert_eq!(parsed.blocks.len(), 1);
    assert!(parsed.blocks[0].is_code());
}

#[test]
fn reading_tables_distinguish_escaped_pipes_empty_cells_and_the_next_paragraph() {
    let source =
        "名称 | 别名 | 数量\n:--- | :---: | ---:\n**月光** | A\\|B | 12\n晚风 || 7\n\n后文";
    let h = Harness::new(Reader::parse(source));
    let rect = |label| h.get(Role::Label, label).rect();
    assert!(rect("名称").x < rect("别名").x);
    assert!(rect("别名").x < rect("数量").x);
    assert_eq!(rect("月光").x, rect("名称").x);
    assert_eq!(rect("A|B").x, rect("别名").x);
    assert_eq!(rect("7").x, rect("12").x);
    assert_eq!(rect("7").y, rect("晚风").y);
    for [first, second] in [["名称", "月光"], ["月光", "7"], ["7", "后文"]] {
        assert!(
            rect(second).y > rect(first).bottom(),
            "{:?}",
            [first, second].map(rect)
        );
    }
}

#[test]
fn reading_table_wraps_inside_the_column_without_overlapping_the_next_row() {
    let name = "蜿蜒曲折的河岸与遥远的灯塔".repeat(4);
    let source = format!("| 地点 | 编号 |\n| --- | --- |\n| {name} | 42 |\n| 第二行 | 3 |");
    let mut h = Harness::new(Reader::parse(&source));
    h.resize(290, 600);
    let rect = |label| h.get(Role::Label, label).rect();
    assert!(rect(&name).h > rect("42").h * 2.);
    assert!(
        rect("第二行").y > rect(&name).bottom(),
        "{:?}",
        [rect(&name), rect("第二行")]
    );
    assert_eq!(rect("编号").x, rect("42").x);
    assert!(rect("42").right() < 290.);
}

#[test]
fn reading_preserves_script_source_without_activating_it() {
    let table = "| 甲 |\n|---|\n| **乙** |";
    let html = "<script>alert(1)</script>";
    let source =
        format!("{table}\n\n{html}\n\n$x^2$\n\n[文档](https://example.org) ![月光](a.png)");
    let h = Harness::new(Reader::parse(&source));
    for text in [
        "甲",
        "乙",
        html,
        "$x^2$",
        "文档（https://example.org）",
        "月光（a.png）",
    ] {
        h.get(Role::Label, text);
    }
    let links = h.all(Role::Link);
    assert_eq!(
        links
            .iter()
            .filter_map(|link| link.name())
            .collect::<Vec<_>>(),
        ["文档", "（https://example.org）"]
    );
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
