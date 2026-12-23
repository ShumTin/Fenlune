use std::fs;

use base64::Engine;
use cpui::{Bitmap, ClipboardImage};
use html5gum::{DefaultEmitter, Token, Tokenizer};
use tempfile::tempdir;

use crate::file::Control;

use super::{Html, STANDARD, export, render};

#[test]
fn math_is_embedded_locally_in_both_formats_and_errors_remain_literal() {
    let raw = concat!(
        "前 $x^2$ 后，价格 $5–$10\n\n$$\n\\frac{1}{2}\n$$\n\n",
        "$\\text{\"<script>\"}$ 和 $\\bad{<b>}$\n\n~~~\n$x$\n~~~",
    );
    for kind in [Html::Standard, Html::Offline] {
        let file = kind
            .generate(raw, "公式", None, &Control::default())
            .unwrap();
        let html = String::from_utf8(file.bytes).unwrap();
        assert_eq!(html.matches("class=\"math\"").count(), 3);
        assert_eq!(html.matches("class=\"math-display\"").count(), 1);
        assert_eq!(html.matches("class=\"math-error\"").count(), 1);
        assert!(html.contains("alt=\"$x^2$\"") && html.contains("前 <img"));
        assert!(html.contains("价格 $5–$10"));
        assert!(html.contains("$\\bad{&lt;b&gt;}$") && html.contains("$x$\n</code>"));
        assert!(html.contains("&quot;&lt;script&gt;&quot;") && !html.contains("<script"));
        for image in html.split("src=\"data:image/png;base64,").skip(1) {
            let data = STANDARD.decode(image.split_once('"').unwrap().0).unwrap();
            let bitmap = Bitmap::from_png(&data).unwrap();
            assert!(bitmap.rgba().as_chunks::<4>().0.iter().any(|p| p[3] > 128));
        }
        assert!(file.missing_image.is_none());
    }
}

#[test]
fn plain_breaks_render_in_prose_and_cells_preserving_code_and_attributes() {
    let page = render(
        "段外<br>文字\n\n| 名称 | 内容 |\n|---|---|\n\
         | A<br>B | 甲<BR />乙<br/>丙 |\n| `<br>` | <br data-x='abc'> |",
        "单元格内换行",
        None,
    );
    assert!(page.contains("A<br />\nB"));
    assert!(page.contains("甲<br />\n乙<br />\n丙"));
    assert_eq!(page.matches("<br />").count(), 4);
    assert!(page.contains("<code>&lt;br&gt;</code>"));
    assert!(page.contains("段外<br />\n文字"));
    assert!(page.contains("&lt;br data-x="));
    assert!(!page.contains("<br data-x="));
}

#[test]
fn exported_page_keeps_structure_marks_and_only_safe_links() {
    let page = render(
        "# 月光 笔记\n\n[跳转](#月光-笔记) [站点](https://example.test/?a=1&b=2)\n\n\
         ==前**粗体**后== `==原样==` ~~旧文~~\n下一行\n\n\
         - [x] 完成\n- [ ] 进行中\n\n> 引用\n\n\
         | 甲 | 乙 |\n|---|---|\n|1|2|\n\n```rs\nx < y\n```\n\n\
         ## 月光 笔记\n\n<script>alert(1)</script>\n\n\
         [坏地址](javascript:alert%281%29) [数据](data:text/html,test) <b>字</b>",
        "草稿 & <文档>",
        None,
    );
    for part in [
        "<!doctype html>",
        "<title>草稿 &amp; &lt;文档&gt;</title>",
        "<h1 id=\"月光-笔记\">",
        "<h2 id=\"月光-笔记-1\">",
        "href=\"#%E6%9C%88",
        "https://example.test/?a=1&amp;b=2",
        "<mark>前<strong>粗体</strong>后</mark>",
        "<code>==原样==</code>",
        "<del>旧文</del><br />",
        "type=\"checkbox\" checked",
        "<blockquote>",
        "<table>",
        "<code class=\"language-rs\">x &lt; y",
        "&lt;script&gt;",
        "<b>字</b>",
        "坏地址",
        "数据",
        "</body>\n</html>",
    ] {
        assert!(
            page.contains(part),
            "缺少 {part}，{}",
            page.split("<main>").last().unwrap()
        );
    }
    for forbidden in [
        "<script>",
        "javascript:",
        "data:text/html",
        "<img src=\"http",
    ] {
        assert!(!page.contains(forbidden));
    }
}

#[test]
fn readme_exports_three_distinct_links_with_local_badge_images() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw = include_str!("../../../README.md");
    let row = raw
        .split("\n\n")
        .find(|s| s.contains("badge-license.svg"))
        .unwrap();
    let result = Html::Offline
        .generate(
            row,
            "徽章",
            Some(&root.join("README.md")),
            &Control::default(),
        )
        .unwrap();
    let page = String::from_utf8(result.bytes).unwrap();
    let body = page.split_once("<main>").unwrap().1;
    assert_eq!(body.matches("src=\"data:image/png;base64,").count(), 3);
    assert_eq!(body.matches("</a> <a href=").count(), 2);
    for segment in ["main/LICENSE", "rust-2024/index.html", "DEEIX-AI/cpui"] {
        assert!(body.contains(&format!("{segment}\"><img ")));
    }
}

#[test]
fn safe_html_is_rebuilt_for_online_and_offline_export() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let raw = concat!(
        "<h1 align='center' onclick='run()'>测试 &amp; 文字</h1>\n\n",
        "<p style='text-align: center; color:red'><a href='#测试--文字'>",
        "<img src='docs/images/badges.svg' width='142' alt='说明' onerror='run()'></a></p>\n\n",
        "<p><a href='java&#x73;cript:run()'>普通文字</a></p>\n\n",
        "链接 <a href='a.md'>文档</a> 和 <strong>粗体</strong><br>末尾\n\n",
        "<img alt='远程' src='https://example.org/a.svg'>"
    );
    for kind in [Html::Standard, Html::Offline] {
        let file = kind
            .generate(
                raw,
                "样稿",
                Some(&root.join("README.md")),
                &Control::default(),
            )
            .unwrap();
        assert_eq!(file.missing_image, None);
        let page = String::from_utf8(file.bytes).unwrap();
        let body = page.split_once("<main>").unwrap().1;
        for part in [
            "<h1 align=\"center\" id=\"测试--文字\">测试 &amp; 文字</h1>",
            "<p align=\"center\"><a href=\"#",
            "width=\"142\" src=\"data:image/png;base64,",
            "<a href=\"a.md\">文档</a>",
            "<strong>粗体</strong><br />",
            "普通文字",
        ] {
            assert!(body.contains(part), "{part}");
        }
        for bad in [
            "onclick",
            "onerror",
            "javascript:",
            "run()",
            "color:red",
            "<script",
        ] {
            assert!(!body.contains(bad), "{bad}");
        }
        assert_eq!(
            body.contains("src=\"https://example.org/a.svg\""),
            kind == Html::Standard
        );
        assert_eq!(body.contains("查看网络图片"), kind == Html::Offline);
    }
}

#[test]
fn exported_paragraph_indents_survive_html_space_collapsing() {
    let page = render("  **首行**\n  第二行\n\n  - 列表", "测试", None);
    let body = page.split_once("<main>").unwrap().1;
    assert!(
        body.contains("<p>\u{a0}\u{a0}<strong>首行</strong><br />\n\u{a0}\u{a0}第二行</p>"),
        "{body}"
    );
    assert!(body.contains("<li>列表</li>"));
}

#[test]
fn embedded_picture_can_be_decoded_without_the_original_folder() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("月 光.png");
    let bitmap = Bitmap::from_rgba(2, 1, vec![32, 10, 30, 255, 100, 25, 10, 255]).unwrap();
    fs::write(path, ClipboardImage::from_bitmap(&bitmap).unwrap().png()).unwrap();
    let page = render(
        "![风景 & 图|320](月%20光.png \"图示\")\n\n![缺图](无.png)\n\n![网络|200](https://example.test/1000?a=1&b=2)",
        "图集",
        Some(&dir.path().join("稿.md")),
    );
    assert_eq!(page.matches("<img ").count(), 2);
    assert!(page.contains("alt=\"风景 &amp; 图\" title=\"图示\" width=\"320\""));
    assert!(page.contains("缺图（无.png）"));
    assert!(page.contains(
        "alt=\"网络\" width=\"200\" loading=\"lazy\" src=\"https://example.test/1000?a=1&amp;b=2\""
    ));
    let encoded = page
        .split_once("data:image/png;base64,")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let decoded = Bitmap::from_png(&STANDARD.decode(encoded).unwrap()).unwrap();
    assert_eq!(decoded.rgba(), bitmap.rgba());
}

#[test]
fn export_validates_extension_before_writing() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("保留.md");
    fs::write(&note, "原稿").unwrap();
    assert!(export("新稿", "标题", None, &note).is_err());
    assert_eq!(fs::read_to_string(&note).unwrap(), "原稿");
    let target = dir.path().join("稿.HTML");
    export("正文", "标题", None, &target).unwrap();
    assert!(fs::read_to_string(target).unwrap().contains("<p>正文</p>"));
}

#[test]
fn offline_page_embeds_local_pixels_and_leaves_remote_targets_only_as_safe_links() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("原文.md");
    let bitmap = Bitmap::from_rgba(2, 1, vec![247, 121, 97, 255, 19, 55, 201, 255]).unwrap();
    let png = ClipboardImage::from_bitmap(&bitmap).unwrap();
    fs::write(dir.path().join("本地图.png"), png.png()).unwrap();
    let raw = r#"# 月光

![封面|200](本地图.png "第一幅")

![封面副本|80](本地图.png)

![远景 & 星](https://example.test/1000?a=1&b=2)

[![图标](https://example.test/icon)](https://example.test/original)

[原文](https://example.test/text)

![后续图片](https://example.test/after-link)

![缺图](缺图.png)

<img src="https://example.test/raw"><script>alert(1)</script>

[不安全](javascript:alert(1))

~~~md
![示例](https://example.test/in-code)
~~~"#;
    let result = Html::Offline
        .generate(raw, "月光", Some(&note), &Control::default())
        .unwrap();
    assert_eq!(result.missing_image, raw.find("![缺图]"));
    let page = String::from_utf8(result.bytes).unwrap();
    assert!(page.contains("img-src data:;"));
    assert!(page.contains("&lt;img src="));
    let mut emitter = DefaultEmitter::default();
    emitter.naively_switch_states(true);
    let mut images = 0;
    for token in Tokenizer::new_with_emitter(page.as_str(), emitter).flatten() {
        if let Token::StartTag(tag) = token
            && tag.name.as_slice() == b"img"
        {
            images += 1;
            assert!(
                tag.attributes
                    .get(b"src".as_slice())
                    .is_some_and(|value| value.starts_with(b"data:image/png;base64,"))
            );
        }
    }
    assert_eq!(images, 2);
    assert!(page.contains("href=\"https://example.test/1000?a=1&amp;b=2\""));
    assert!(page.contains("远景 &amp; 星 · 查看网络图片"));
    assert!(page.contains("<a href=\"https://example.test/original\">图标（网络图片）</a>"));
    assert!(page.contains("href=\"https://example.test/text\""));
    assert!(page.contains("href=\"https://example.test/after-link\">后续图片 · 查看网络图片</a>"));
    for forbidden in [
        "href=\"javascript:",
        "<script",
        "loading=\"lazy\"",
        "<iframe",
        "@import",
        "@font-face",
    ] {
        assert!(!page.contains(forbidden), "{forbidden}");
    }
    let data = page
        .split_once("data:image/png;base64,")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_eq!(
        Bitmap::from_png(&STANDARD.decode(data).unwrap())
            .unwrap()
            .rgba(),
        bitmap.rgba()
    );
    let regular = render(raw, "月光", Some(&note));
    assert!(regular.contains("loading=\"lazy\" src=\"https://example.test/1000?a=1&amp;b=2\""));
}
