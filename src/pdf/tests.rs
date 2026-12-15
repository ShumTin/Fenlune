use std::fs;

use tempfile::tempdir;

use super::{Reader, export, letters, render};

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
fn exports_blank_page_and_wraps_long_text_across_pages() {
    let blank = render("").unwrap();
    let blank = String::from_utf8_lossy(&blank);
    assert_eq!(blank.matches("/Type /Page\n").count(), 1);
    let bytes = render(&"x".repeat(12_000)).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let count = text.matches("/Type /Page\n").count();
    assert!(count >= 2);
    assert!(text.contains(&format!("/Count {count}\n")));
}

#[test]
fn exports_searchable_chinese_and_emoji_with_embedded_fonts() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("中文 预览.PDF");
    export("# 月光 🌙\n\n**中文**、示例。", &path).unwrap();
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
    assert!(export("文本", &source).is_err());
    assert_eq!(fs::read_to_string(&source).unwrap(), "未修改的正文");
    let path = dir.path().join("文稿.pdf");
    fs::write(&path, "旧文件").unwrap();
    assert!(export("\u{10ffff}", &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "旧文件");
    export("A", &path).unwrap();
    assert!(fs::read(&path).unwrap().starts_with(b"%PDF-"));
}
