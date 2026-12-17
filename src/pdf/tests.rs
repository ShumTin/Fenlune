use std::fs;

use cpui::{Bitmap, ClipboardImage};
use miniz_oxide::inflate::decompress_to_vec_zlib;
use tempfile::tempdir;

use super::{Reader, export, letters, render};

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
    assert!(export("\u{10ffff}", None, &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "旧文件");
    export("A", None, &path).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(b"%PDF-"));
}
