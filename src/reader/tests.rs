use cpui::{App, Ui};
use cpui_test::{Harness, Role};

use super::{Body, Reader, Style, outline, source_lines};

#[test]
fn outline_uses_heading_lines_and_excludes_fenced_text_and_link_targets() {
    let source = "  # **月光**🌙\n\n~~~\n## 示例\n~~~\n\n[灯塔](a.md) 与 `船`\n----\n\n> ### 引用";
    let headings = outline(source);
    let reader = Reader::parse(source);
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

#[test]
fn unclosed_fence_keeps_the_remaining_source_literal() {
    let source = "首段\n\n~~~rust\n# 标题\n*未结束";
    let reader = Reader::parse(source);
    let block = &reader.blocks[reader.block_at(source.len())];
    let Body::Code { language, text } = &block.body else {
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
