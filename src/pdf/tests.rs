use std::fs;

use cpui::{Bitmap, ClipboardImage};
use miniz_oxide::inflate::decompress_to_vec_zlib;
use tempfile::tempdir;

use super::{Block, Letter, Pictures, Reader, export, render};

#[test]
fn readme_badges_share_one_centered_pdf_line() {
    let note = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let source = include_str!("../../README.md");
    let row = source
        .split("\n\n")
        .find(|s| s.contains("badge-license.svg"))
        .unwrap();
    let file = render(row, Some(&note)).unwrap();
    let pdf = String::from_utf8_lossy(&file);
    let positions: Vec<Vec<f32>> = pdf
        .lines()
        .filter_map(|line| {
            line.strip_suffix(" cm")?
                .split_ascii_whitespace()
                .map(|s| s.parse().ok())
                .collect()
        })
        .collect();
    assert_eq!(positions.len(), 3);
    assert!(
        positions
            .windows(2)
            .all(|pair| pair[0][4] + pair[0][0] < pair[1][4] && pair[0][5] == pair[1][5])
    );
    assert!((positions[0][4] + positions[2][4] + positions[2][0] - super::WIDTH).abs() < 0.01);
}

#[test]
fn centered_html_uses_searchable_text_and_rasterized_svg() {
    let note = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let raw = "<h1 align='center'>Fenlune</h1>\n\n<p align='center'><img src='docs/images/badges.svg' width='200'></p>";
    let reader = Reader::parse(raw);
    let title: String = letters(&reader.blocks[0]).iter().map(|ch| ch.ch).collect();
    assert_eq!(title, "Fenlune");
    let file = render(raw, Some(&note)).unwrap();
    let pdf = String::from_utf8_lossy(&file);
    assert_eq!(pdf.matches("/Im0 Do").count(), 1);
    assert!(pdf.contains("150 0 0 ") && pdf.contains(" 222.5 "));
}

fn letters(block: &Block) -> Vec<Letter> {
    super::letters(block, &Pictures::default())
}

#[test]
fn inline_display_and_table_math_share_embedded_objects_and_keep_errors_as_text() {
    let raw = concat!(
        "前 $x^2$ 后 $x^2$\n\n$$\\frac{1}{2}$$\n\n",
        "| 名称 | 结果 |\n|---|---|\n| $x^2$ | $\\sqrt{x}$ |\n\n",
        "$\\unknown{a}$\n\n~~~\n$x^2$\n~~~"
    );
    let file = render(raw, None).unwrap();
    let pdf = String::from_utf8_lossy(&file);
    assert_eq!(pdf.matches("/Subtype /Image").count(), 3);
    assert_eq!(pdf.matches("/Im0 Do").count(), 3);
    assert_eq!(pdf.matches("/Im1 Do").count(), 1);
    assert_eq!(pdf.matches("/Im2 Do").count(), 1);
    assert!(!pdf.contains("<FFFC>"));
    assert!(pdf.contains("<005C>") && pdf.contains("<0024>"));
    assert_eq!(pdf.matches("/Type /Page\n").count(), 1);
}

#[test]
fn math_alone_and_tall_table_cells_paginate_without_dropping_objects() {
    let formula = r"$$\begin{pmatrix}a&b\\c&d\end{pmatrix}$$";
    let file = render(formula, None).unwrap();
    assert_eq!(String::from_utf8_lossy(&file).matches("/Im0 Do").count(), 1);
    let table = format!(
        "| 左 | 右 |\n|---|---|\n{}",
        format!("| {formula} | 结果 |\n").repeat(110)
    );
    let file = render(&table, None).unwrap();
    let pdf = String::from_utf8_lossy(&file);
    assert_eq!(pdf.matches("/Subtype /Image").count(), 1);
    assert_eq!(pdf.matches("/Im0 Do").count(), 110);
    assert!(pdf.matches("/Type /Page").count() > 3);
}

#[test]
fn local_pictures_keep_order_and_scale_and_are_embedded_once() {
    let dir = tempdir().unwrap();
    let doc = dir.path().join("笔记.md");
    let pic = dir.path().join("示例 图.png");
    let bitmap = Bitmap::from_rgba(2, 1, vec![255, 10, 30, 255, 0, 0, 0, 0]).unwrap();
    fs::write(pic, ClipboardImage::from_bitmap(&bitmap).unwrap().png()).unwrap();
    let bytes = render(
        "前![图|120](<示例 图.png>)后\n\n![](<示例 图.png>)",
        Some(&doc),
    )
    .unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert_eq!(pdf.matches("/Subtype /Image").count(), 1);
    assert_eq!(pdf.matches("/Im0 Do").count(), 2);
    assert!(pdf.contains("90 0 0 45 54 "));
    assert!(pdf.contains("1.5 0 0 0.75 54 "));
    let first = pdf.find("/Im0 Do").unwrap();
    assert_eq!(pdf[..first].matches(" Tj").count(), 1);
    assert_eq!(pdf[first..].matches(" Tj").count(), 1);
    assert!(pdf.contains("<524D>") && pdf.contains("<540E>"));
    assert!(!pdf.contains("<56FE>"));
    let start = bytes.windows(7).position(|w| w == b"stream\n").unwrap() + 7;
    let count = bytes[start..]
        .windows(10)
        .position(|w| w == b"\nendstream")
        .unwrap();
    let rgb = decompress_to_vec_zlib(&bytes[start..start + count]).unwrap();
    assert_eq!(rgb, [255, 10, 30, 255, 255, 255]);
}

#[test]
fn missing_and_remote_images_export_their_labels_without_loading_a_file() {
    let bytes = render(
        "![缺](missing.png)\n\n![远](https://invalid/fake.png)",
        None,
    )
    .unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(!pdf.contains("/Subtype /Image"));
    assert!(pdf.contains("<7F3A>") && pdf.contains("<8FDC>"));
}

#[test]
fn tall_pictures_fit_inside_the_page_without_empty_leading_pages() {
    let dir = tempdir().unwrap();
    let doc = dir.path().join("文稿.md");
    let bitmap = Bitmap::from_rgba(20, 2000, vec![255; 20 * 2000 * 4]).unwrap();
    fs::write(
        dir.path().join("tall.png"),
        ClipboardImage::from_bitmap(&bitmap).unwrap().png(),
    )
    .unwrap();
    let pdf = render("![](tall.png)\n\n![](tall.png)\n\n末段", Some(&doc)).unwrap();
    let content = String::from_utf8_lossy(&pdf);
    assert_eq!(content.matches("/Type /Page\n").count(), 3);
    assert_eq!(content.matches("/Im0 Do").count(), 2);
    assert_eq!(content.matches(" 734 54 54 cm").count(), 2);
}

#[test]
fn markdown_is_printed_as_reader_content() {
    let reader =
        Reader::parse("# **月光**\n\n- *湖面*与[小船](boat.md)\n\n~~~rs\n\tlet a = 1;\n~~~");
    let [title, list, code] = reader.blocks.as_slice() else {
        panic!("未识别标题、列表和代码块");
    };
    let title = letters(title);
    assert!(title.iter().all(|l| l.format.bold));
    assert_eq!(title.iter().map(|l| l.ch).collect::<String>(), "月光");
    let list = letters(list);
    assert!(list.iter().any(|l| l.ch == '湖' && l.format.italic));
    assert_eq!(
        list.iter().map(|l| l.ch).collect::<String>(),
        "•  湖面与小船（boat.md）"
    );
    assert_eq!(
        letters(code).iter().map(|l| l.ch).collect::<String>(),
        "rs\n    let a = 1;"
    );
}

#[test]
fn code_language_stays_with_the_first_line_at_a_page_break() {
    // 正文之后剩两行代码的空间，加上分隔线后只剩一行。
    let prefix = "正文\n\n".repeat(25);
    let wrapped = format!("~~~{}\nlet n = 1;\n~~~", "长".repeat(60));
    for (code, expected) in [
        ("---\n\n~~~rust\nlet n = 1;\n~~~", &[0, 2][..]),
        ("~~~rust\n\nlet n = 1;\n~~~", &[0, 3]),
        (&wrapped, &[0, 3]),
        ("---\n\n~~~\nlet n = 1;\n~~~", &[1]),
    ] {
        let bytes = render(&format!("{prefix}{code}"), None).unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        let rows: Vec<_> = pdf
            .split("/Type /Page\n")
            .skip(1)
            .map(|page| page.matches("0.95 g\n").count())
            .collect();
        assert_eq!(rows, expected, "{code}");
    }
}

#[test]
fn task_status_and_text_decorations_reach_the_pdf() {
    let source = "- [X] ==重点==与~~旧稿~~\n- [ ] 继续";
    let reader = Reader::parse(source);
    let first = letters(&reader.blocks[0]);
    assert_eq!(
        first.iter().map(|l| l.ch).collect::<String>(),
        "[x]  重点与旧稿"
    );
    assert!(
        first
            .iter()
            .all(|l| l.format.marked == "重点".contains(l.ch))
    );
    assert!(
        first
            .iter()
            .all(|l| l.format.strike == "旧稿".contains(l.ch))
    );
    let second = letters(&reader.blocks[1]);
    assert_eq!(second.iter().map(|l| l.ch).collect::<String>(), "[ ]  继续");
    let bytes = render(source, None).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.contains("1 0.93 0.62 rg"));
}

#[test]
fn paginated_tables_repeat_only_headers_and_keep_searchable_cells() {
    let rows = format!(
        "| 名称 | 分数 |\n|:---|---:|\n{}| **末尾** | 99 |\n\n后记",
        "| A\\|B | ==42== |\n".repeat(60)
    );
    let tall = format!(
        "内容 | 备注\n---|---\n{} | ==短==\n结束 | 完",
        "湖面".repeat(950)
    );
    for (source, highlights, text) in [(rows, 60, "名末|后"), (tall, 1, "短完")] {
        let bytes = render(&source, None).unwrap();
        let pdf = String::from_utf8_lossy(&bytes);
        let pages = pdf.matches("/Type /Page\n").count();
        assert!(pages >= 3);
        assert_eq!(pdf.matches("0.95 g\n").count(), pages);
        assert_eq!(pdf.matches("1 0.93 0.62 rg").count(), highlights);
        for ch in text.chars() {
            assert!(pdf.contains(&format!("<{:04X}>", ch as u32)), "缺少 {ch}");
        }
        for ch in ['\\', '*', '=', '-'] {
            assert!(
                !pdf.contains(&format!("<{:04X}>", ch as u32)),
                "导出了 Markdown 标记 {ch}"
            );
        }
    }
}

#[test]
fn table_break_tags_export_the_same_lines_as_newline_entities() {
    let source = "| 时间 | 安排 |\n|---|---|\n| 早 | 甲<br>乙 |";
    let lines = render(source, None).unwrap();
    let entity = render(&source.replace("<br>", "&#10;"), None).unwrap();
    let single = render(&source.replace("<br>", ""), None).unwrap();
    assert!(lines == entity);
    assert!(lines != single);
}

#[test]
fn wide_tables_keep_all_columns_and_handle_line_break_entities_in_cells() {
    let names = (1..=14).map(|i| format!("第{i}列")).collect::<Vec<_>>();
    let source = format!(
        "|{}|\n|{}\n|甲&#10;乙|{} ==末== |\n\n后文",
        names.join("|"),
        "---|".repeat(names.len()),
        " |".repeat(names.len() - 2)
    );
    let bytes = render(&source, None).unwrap();
    let pdf = String::from_utf8_lossy(&bytes);
    assert_eq!(pdf.matches("0.95 g\n").count(), 2);
    assert_eq!(pdf.matches("1 0.93 0.62 rg").count(), 1);
    for glyph in ["<7532>", "<4E59>", "<672B>", "<540E>"] {
        assert!(pdf.contains(glyph), "缺少 {glyph}");
    }
}

#[test]
fn exports_blank_page_and_wraps_long_text_across_pages() {
    let blank = render("", None).unwrap();
    let blank = String::from_utf8_lossy(&blank);
    assert_eq!(blank.matches("/Type /Page\n").count(), 1);
    let bytes = render(&"x".repeat(12_000), None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let count = text.matches("/Type /Page\n").count();
    assert!(count >= 2);
    assert!(text.contains(&format!("/Count {count}\n")));
}

#[test]
fn exports_searchable_chinese_and_emoji_with_embedded_fonts() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("中文 预览.PDF");
    export("# 月光 🌙\n\n**中文**、示例。", None, &path).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"%PDF-") && bytes.ends_with(b"%%EOF"));
    let pdf = String::from_utf8_lossy(&bytes);
    assert!(pdf.contains("/FontFile2") && pdf.contains("/ToUnicode"));
    for ch in ["<6708>", "<D83CDF19>", "<4E2D>", "<3001>"] {
        assert!(pdf.contains(ch), "缺少字符对应的 Unicode 映射 {ch}");
    }
}

#[test]
fn wrong_extension_and_missing_glyph_leave_original_intact() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("草稿.md");
    fs::write(&source, "未修改的正文").unwrap();
    assert!(export("文本", None, &source).is_err());
    assert_eq!(fs::read_to_string(&source).unwrap(), "未修改的正文");
    let path = dir.path().join("文稿.pdf");
    fs::write(&path, "旧文件").unwrap();
    let message = export("第一段\n\n\u{10ffff}", None, &path).unwrap_err();
    assert!(
        message.contains("第 3 行") && message.contains("U+10FFFF"),
        "{message}"
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "旧文件");
    export("A", None, &path).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(b"%PDF-"));
}
