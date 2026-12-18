use std::cell::Cell;
use std::fs;

use cpui::{Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;
#[cfg(windows)]
use windows_sys::Win32::Foundation::GlobalFree;
#[cfg(windows)]
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

use crate::app::Fenlune;
use crate::editor::View;
use crate::tests::draft;

use super::{Markdown, clipboard, html, table};

// 离屏用例分别提供 HTML 和输入框收到的文字，绝不访问本机剪贴板。
thread_local! {
    static HTML: Cell<Option<&'static str>> = const { Cell::new(None) };
}

pub(super) fn html() -> Option<String> {
    let fragment = HTML.get()?;
    let header = |a, b| format!("Version:1.0\r\nStartFragment:{a:010}\r\nEndFragment:{b:010}\r\n");
    let before = "<html><body>片段之前<!--StartFragment-->";
    let start = header(0, 0).len() + before.len();
    let header = header(start, start + fragment.len());
    let data = format!("{header}{before}{fragment}<!--EndFragment-->片段之后</body></html>\0");
    #[cfg(windows)]
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, data.len());
        assert!(!handle.is_null());
        let dest = GlobalLock(handle).cast::<u8>();
        assert!(!dest.is_null());
        std::ptr::copy_nonoverlapping(data.as_ptr(), dest, data.len());
        GlobalUnlock(handle);
        let result = clipboard::copy_fragment(handle);
        assert!(GlobalFree(handle).is_null());
        result
    }
    #[cfg(not(windows))]
    clipboard::fragment(data.as_bytes()).map(str::to_owned)
}

pub(in crate::editor) fn with_html(text: &'static str, test: impl FnOnce()) {
    HTML.set(Some(text));
    test();
    HTML.set(None);
}

fn markdown(input: &str) -> String {
    match html::convert(input).unwrap() {
        Markdown::Inline(s) | Markdown::Block(s) => s,
    }
}

#[test]
fn windows_offsets_are_utf8_bytes_and_exclude_context() {
    for eol in ["\r\n", "\n", "\r"] {
        let header = |start, end| {
            format!("Version:1.0{eol}EndFragment:{end:010}{eol}StartFragment:{start:010}{eol}")
        };
        let before = "<html><body>不要复制🌙<!--StartFragment-->";
        let body = "<b>只要这里，🌙</b>";
        let after = "<!--EndFragment-->也不要</body></html>\0";
        let start = header(0, 0).len() + before.len();
        let end = start + body.len();
        let payload = format!("{}{before}{body}{after}", header(start, end));
        assert_eq!(clipboard::fragment(payload.as_bytes()), Some(body));
        for (lo, hi) in [
            (end, start),
            (start, start),
            (0, end),
            (start, end + 200),
            (start + 4, end),
        ] {
            let bad = format!("{}{before}{body}{after}", header(lo, hi));
            assert_eq!(clipboard::fragment(bad.as_bytes()), None);
        }
    }
    assert_eq!(clipboard::fragment(b"Version:1.0\n<b>oops</b>"), None);
}

#[test]
fn web_and_office_styles_become_editable_markdown() {
    let input = r#"<h2>月亮 &amp; 星星 🌙</h2><p><b>粗</b>与<em>斜</em>、<del>删</del>、<mark>高亮</mark>、<code>a`b</code>，<a href="https://example.test/a(b)?x=1&amp;y=2">详情</a></p>"#;
    assert_eq!(
        markdown(input),
        "## 月亮 & 星星 🌙\n\n**粗**与*斜*、~~删~~、==高亮==、``a`b``，[详情](<https://example.test/a(b)?x=1&y=2>)"
    );
    let office = r#"<p class=MsoNormal><b style="font-weight: normal">段落</b> <span style="FONT-WEIGHT: 700">粗体</span><span style='font-style:italic;'>斜体</span><span style='text-decoration:line-through;'>删除</span><o:p></o:p></p>"#;
    assert_eq!(markdown(office), "段落 **粗体***斜体*~~删除~~");
    assert_eq!(
        markdown("<span style='mso-highlight:yellow'>提示</span>"),
        "==提示=="
    );
    assert_eq!(
        markdown("<p><code>甲<script>隐藏</script>乙</code></p>"),
        "`甲乙`"
    );
}

#[test]
fn word_list_paragraphs_keep_markers_and_spacing_like_browser_lists() {
    // 从桌面 Word 复制的片段精简而来，编号与正文分属不同的 span。
    let input = r#"<p>开头</p>
        <p class=MsoListBulletCxSpFirst style='text-indent:-18pt;mso-list:l1 level1 lfo1;tab-stops:list 18pt'><![if !supportLists]><span
        style='font-family:Symbol'><span style='mso-list:Ignore'>·<span>&nbsp;&nbsp;
        </span></span></span><![endif]><span>准备资料</span><o:p></o:p></p>
        <p class=MsoListBulletCxSpLast style='mso-list:l1 level1 lfo1'><span style='mso-list:Ignore'>·&nbsp;</span><b>核对清单</b></p>
        <p class=MsoListNumberCxSpFirst style='mso-list:l0 level1 lfo2'><span style='mso-list:Ignore'>8.<span>&nbsp;&nbsp;</span></span>撰写初稿</p>
        <p class=MsoListNumberCxSpLast style='mso-list:l0 level1 lfo2'><span style='mso-list:Ignore'>9.&nbsp;</span>校订成稿</p>
        <p>末行</p>"#;
    let browser = "<p>开头</p><ul><li>准备资料</li><li><b>核对清单</b></li></ul><ol start='8'><li>撰写初稿</li><li>校订成稿</li></ol><p>末行</p>";
    assert_eq!(markdown(input), markdown(browser));
}

#[test]
fn wingdings_bullets_from_word_use_markdown_list_markers() {
    let input = r#"<p class=MsoListParagraphCxSpFirst style='mso-list:l0 level1 lfo1'><![if !supportLists]><span
        lang=EN-US style='font-family:Wingdings;mso-bidi-font-family:Wingdings'><span
        style='mso-list:Ignore'>l<span style='font:7.0pt "Times New Roman"'>&nbsp; </span></span></span><![endif]>准备资料</p>
        <p style="mso-list:l0 level1 lfo1"><span style="FONT-FAMILY:'Wingdings',Arial; MSO-LIST:IGNORE">l&nbsp;</span><b>核对清单</b></p>"#;
    assert_eq!(markdown(input), "- 准备资料\n- **核对清单**");
    with_html(input, || {
        let plain = "●\t准备资料\n●\t核对清单";
        let mut h = draft("");
        paste(&mut h, Shortcut::command('v').shift(), plain);
        assert_eq!(h.app.tabs.current().document.source, plain);
    });
}

#[test]
fn a_letter_l_needs_a_leading_word_marker_and_the_matching_font() {
    for input in [
        "<p>l 原文</p>",
        "<p><span style='font-family:Wingdings;mso-list:Ignore'>l </span>原文</p>",
        "<p style='mso-list:l0 level1 lfo1'><span style='font-family:Wingdings'>l </span>原文</p>",
        "<p style='mso-list:l0 level1 lfo1'><span style='mso-list:Ignore'>l </span>原文</p>",
        "<p style='mso-list:l0 level1 lfo1'><span style='font-family:Arial,Wingdings;mso-list:Ignore'>l </span>原文</p>",
        "<p style='mso-list:l0 level1 lfo1'><span style='font-family:Wingdings'><span style='font-family:Arial;mso-list:Ignore'>l </span></span>原文</p>",
    ] {
        assert_eq!(markdown(input), "l 原文", "{input}");
    }
    let middle = "<p style='mso-list:l0 level1 lfo1'>开头 <span style='font-family:Wingdings;mso-list:Ignore'>l </span>原文</p>";
    assert_eq!(markdown(middle), "开头 l 原文");
}

#[test]
fn word_list_boundaries_do_not_consume_paragraphs_or_change_plain_text() {
    let input = r#"<p style='mso-list:l0 level1 lfo1'><span style='mso-list:Ignore'>•&nbsp;</span>甲</p>
        <p style='mso-list:l0 level1 lfo2'><span style='mso-list:Ignore'>•&nbsp;</span>乙</p>
        <p class=MsoNormal>· 正文</p>
        <p style='mso-list:l0 level1 lfo2'><span style='mso-list:Ignore'>•&nbsp;</span>丙</p>
        <p style='mso-list:l0 level1 lfo3'>1.25 元</p>"#;
    assert_eq!(markdown(input), "- 甲\n\n- 乙\n\n· 正文\n\n- 丙\n\n1.25 元");
    let items = r#"<p style='mso-list:l1 level1 lfo1'><span style='mso-list:Ignore'>·&nbsp;</span>甲</p>
        <p style='mso-list:l1 level1 lfo1'><span style='mso-list:Ignore'>·&nbsp;</span>乙</p>"#;
    assert!(matches!(html::convert(items), Some(Markdown::Block(_))));
    with_html(items, || {
        let plain = "•\t甲\n•\t乙\n";
        let mut h = draft("");
        paste(&mut h, Shortcut::command('v').shift(), plain);
        assert_eq!(h.app.tabs.current().document.source, plain);
    });
}

#[test]
fn lists_quotes_and_code_keep_structure() {
    let lists = "<ol start='8'><li>日程<ul><li><input type=checkbox checked> 完成</li><li><input type=checkbox> 待办</li></ul></li><li>归档</li></ol>";
    assert_eq!(
        markdown(lists),
        "8. 日程\n   - [x] 完成\n   - [ ] 待办\n9. 归档"
    );
    let code = "<blockquote><p>甲</p><p>乙</p></blockquote><pre><code class='language-rust'>if a &lt; b {\n    // ```\n}\n</code></pre>";
    assert_eq!(
        markdown(code),
        "> 甲\n> \n> 乙\n\n````rust\nif a < b {\n    // ```\n}\n````"
    );
}

#[test]
fn table_formats_share_the_same_columns_and_escape_pipes() {
    let input = "<table><thead><tr><th>名称</th><th>值</th></tr></thead>\n<tbody><tr><td>A|B</td><td>8</td></tr><tr><td>C</td><td></td></tr></tbody></table>";
    let expected = "| 名称 | 值 |\n| --- | --- |\n| A\\|B | 8 |\n| C |  |";
    assert_eq!(markdown(input), expected);
    assert_eq!(
        table::from_tsv("名称\t值\r\nA|B\t8\r\nC\t\r\n").as_deref(),
        Some(expected)
    );
    for text in [
        "x\ty",
        "x\ny",
        "a\tb\nc\td\te",
        "\t代码\n\t缩进",
        "名称\t \nC\t6",
    ] {
        assert_eq!(table::from_tsv(text), None);
    }
}

#[test]
fn code_wrappers_and_malformed_or_empty_html_fall_back_to_text() {
    for input in [
        "<div><span style='color:#080'>if</span> x</div>",
        "<pre><code><span style='font-weight: bold'>fn</span> main()</code></pre>",
        "<p> &nbsp; </p>",
        "<script><b>隐藏</b></script>",
        "<p>前文<style>未结束",
        "<table><tr><td>甲</td></tr><tr><td>1</td><td>2</td></tr></table>",
    ] {
        assert!(html::convert(input).is_none(), "{input}");
    }
    assert!(html::convert(&format!("{}<b>文字</b>", "<span>".repeat(1000))).is_none());
    let input = "<p>前<script>bad()</script><style>b{}</style><a href='javascript:bad()'>文</a><img alt='图' src='data:image/png,xxx'></p>";
    assert_eq!(markdown(input), "前文图");
}

fn paste(h: &mut Harness<Fenlune>, key: Shortcut, plain: &str) {
    h.ctx.input.text.push_str(plain);
    h.shortcut(key);
    h.settle();
}

#[test]
fn obsolete_paste_setting_cannot_disable_conversion_or_change_plain_paste() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("settings.ini");
    fs::write(&path, "rich_paste=false\n").unwrap();
    let mut app = Fenlune::with_draft();
    app.restore_local(dir.path());
    let mut h = Harness::new(app);
    with_html("<b>冬</b>", || {
        paste(&mut h, Shortcut::command('v'), "冬");
        assert_eq!(h.app.tabs.current().document.source, "**冬**");
        h.key(Key::Undo);
        paste(&mut h, Shortcut::command('v').shift(), "冬");
        assert_eq!(h.app.tabs.current().document.source, "冬");
    });
    assert_eq!(fs::read_to_string(path).unwrap(), "rich_paste=false\n");
}

#[test]
fn same_clipboard_pastes_formatted_or_plain_once_and_undoes_separately() {
    with_html("<h2>月光</h2><p><b>亮</b> 🌙</p>", || {
        let plain = "月光\n亮 🌙";
        let rich = "## 月光\n\n**亮** 🌙";
        for view in [View::Live, View::Source, View::Split] {
            for (key, expected) in [
                (Shortcut::command('v'), rich),
                (Shortcut::new(Key::Insert).shift(), rich),
                (Shortcut::command('v').shift(), plain),
            ] {
                let mut app = Fenlune::with_draft();
                app.tabs.current_mut().editor.view = view;
                let mut h = Harness::new(app);
                let original = "旧文\n\n尾段";
                h.type_text(original);
                h.key(Key::SelectAll);
                paste(&mut h, key, plain);
                assert_eq!(
                    h.app.tabs.current().document.source,
                    expected,
                    "{view:?} {key:?}"
                );
                h.type_text("续");
                assert_eq!(
                    h.app.tabs.current().document.source,
                    format!("{expected}续")
                );
                h.key(Key::Undo);
                assert_eq!(h.app.tabs.current().document.source, expected);
                h.key(Key::Undo);
                assert_eq!(h.app.tabs.current().document.source, original);
                assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(original));
                h.key(Key::Redo);
                assert_eq!(h.app.tabs.current().document.source, expected);
            }
        }
    });
}

#[test]
fn html_without_text_and_partial_live_selections_keep_surrounding_markup() {
    let mut h = draft("*甲乙* 与 **丙丁**");
    h.key(Key::Home);
    h.key(Key::Right);
    for _ in 0..5 {
        h.shortcut(Shortcut::new(Key::Right).shift());
    }
    with_html("<s>换</s>", || paste(&mut h, Shortcut::command('v'), ""));
    assert_eq!(h.app.tabs.current().document.source, "*甲*~~换~~**丁**");
    h.key(Key::Undo);
    assert_eq!(h.app.tabs.current().document.source, "*甲乙* 与 **丙丁**");
}

#[test]
fn title_and_code_do_not_interpret_clipboard_styles() {
    with_html("<b>新</b>", || {
        let mut h = draft("保留正文");
        h.click(Role::TextInput, "文件名");
        h.key(Key::SelectAll);
        paste(&mut h, Shortcut::command('v'), "新");
        assert_eq!(h.get(Role::TextInput, "文件名").node.value(), Some("新"));
        assert_eq!(h.app.tabs.current().document.source, "保留正文");
        let mut h = draft("```rust\nfn");
        paste(&mut h, Shortcut::command('v'), "新");
        assert_eq!(h.app.tabs.current().document.source, "```rust\nfn新");
        let mut h = draft("`ab`");
        h.key(Key::Left);
        paste(&mut h, Shortcut::command('v'), "新");
        assert_eq!(h.app.tabs.current().document.source, "`a新b`");
        let mut h = draft("| 名称 | 值 |\n| --- | --- |\n| 甲 | 2 |");
        h.key(Key::Left);
        paste(&mut h, Shortcut::command('v'), "新");
        assert!(
            h.app
                .tabs
                .current()
                .document
                .source
                .ends_with("| 甲 | 2 新|")
        );
    });
}

#[test]
fn paste_in_search_link_and_reading_does_not_edit_the_document() {
    with_html("<b>原</b>", || {
        let mut h = draft("原文");
        h.shortcut(Shortcut::command('f'));
        h.settle();
        paste(&mut h, Shortcut::command('v'), "原");
        assert_eq!(h.get(Role::TextInput, "查找内容").node.value(), Some("原"));
        h.key(Key::Escape);
        h.settle();
        h.shortcut(Shortcut::command('k'));
        h.settle();
        h.click(Role::TextInput, "链接地址");
        paste(&mut h, Shortcut::command('v'), "https://example.org/");
        assert_eq!(
            h.get(Role::TextInput, "链接地址").node.value(),
            Some("https://example.org/")
        );
        h.key(Key::Escape);
        h.settle();
        h.shortcut(Shortcut::command('e'));
        h.settle();
        assert_eq!(h.app.tabs.current().editor.view, View::Read);
        paste(&mut h, Shortcut::command('v'), "原");
        assert_eq!(h.app.tabs.current().document.source, "原文");
    });
}

#[test]
fn tsv_forms_a_separate_block_only_for_ordinary_paste() {
    let tsv = "列一\t列二\n甲\t乙\n";
    let mut h = draft("上下");
    h.key(Key::Left);
    paste(&mut h, Shortcut::command('v'), tsv);
    assert_eq!(
        h.app.tabs.current().document.source,
        "上\n\n| 列一 | 列二 |\n| --- | --- |\n| 甲 | 乙 |\n\n下"
    );
    h.key(Key::Undo);
    paste(&mut h, Shortcut::command('v').shift(), tsv);
    assert_eq!(h.app.tabs.current().document.source, format!("上{tsv}下"));
}

#[test]
fn ordinary_paste_preserves_literal_source_and_falls_back_without_html() {
    let literal = "  <strong>字面 HTML</strong> 🌙\n\n\t**源码**  \n";
    let mut h = draft("旧文");
    h.key(Key::SelectAll);
    paste(&mut h, Shortcut::command('v'), literal);
    assert_eq!(h.app.tabs.current().document.source, literal);
    h.key(Key::SelectAll);
    with_html("<div><span style='color:green'>let</span> x</div>", || {
        paste(
            &mut h,
            Shortcut::command('v'),
            "  let x = 1;\n\tlet y = 2;\n",
        );
    });
    assert_eq!(
        h.app.tabs.current().document.source,
        "  let x = 1;\n\tlet y = 2;\n"
    );
}

#[test]
fn deleting_a_line_in_pasted_prose_keeps_the_blank_line_visible_in_place() {
    let mut h = draft("");
    with_html(
        "<p><strong>开头</strong><br>要清空<br>下文</p>",
        || {
            paste(&mut h, Shortcut::command('v'), "开头\n要清空\n下文");
        },
    );
    h.key(Key::Up);
    h.key(Key::End);
    h.shortcut(Shortcut::new(Key::Home).shift());
    h.settle();
    let y = h.output().ime_area.unwrap().y;
    h.key(Key::Delete);
    h.settle();
    assert_eq!(h.app.tabs.current().document.source, "**开头**  \n\n下文");
    assert!((h.output().ime_area.unwrap().y - y).abs() < 2.);
    h.key(Key::Undo);
    assert_eq!(
        h.app.tabs.current().document.source,
        "**开头**  \n要清空  \n下文"
    );
}

#[test]
fn browser_clipboard_round_trips_with_the_original_file_encoding() {
    let page = r#"<h2>月光笔记</h2><p><strong>粗体</strong>、<em>斜体</em>、<s>删除线</s>、<mark>重点</mark>和<a href="https://example.org/notes">链接</a> 🌙</p><ul><li>第一项</li><li>第二项</li></ul><blockquote>这是引用</blockquote><table><tbody><tr><th>名称</th><th>值</th></tr><tr><td>月光</td><td>42</td></tr></tbody></table>"#;
    let text = "月光笔记\n粗体、斜体、删除线、重点和链接 🌙\n\n第一项\n第二项\n这是引用\n名称\t值\n月光\t42\n";
    let formatted = "## 月光笔记\n\n**粗体**、*斜体*、~~删除线~~、==重点==和[链接](https://example.org/notes) 🌙\n\n- 第一项\n- 第二项\n\n> 这是引用\n\n| 名称 | 值 |\n| --- | --- |\n| 月光 | 42 |";
    let dir = tempdir().unwrap();
    with_html(page, || {
        for view in [View::Live, View::Source, View::Split] {
            for (key, label, expected) in [
                (Shortcut::command('v'), "粘贴", formatted),
                (Shortcut::command('v').shift(), "粘贴为纯文本", text),
            ] {
                let file = format!("{view:?}-{label}.md");
                let path = dir.path().join(&file);
                fs::write(&path, "\u{feff}原文\r\n第二行").unwrap();
                let mut app = Fenlune::start(Some(path.clone()));
                app.tabs.current_mut().editor.view = view;
                let mut h = Harness::new(app);
                h.settle();
                h.key(Key::SelectAll);
                paste(&mut h, key, text);
                assert_eq!(h.app.tabs.current().document.source, expected);
                h.shortcut(Shortcut::command('s'));
                h.settle();
                let bytes = fs::read(&path).unwrap();
                assert_eq!(
                    bytes,
                    format!("\u{feff}{}", expected.replace('\n', "\r\n")).as_bytes()
                );
                if let Some(records) = std::env::var_os("FENLUNE_PASTE_RECORDS") {
                    fs::copy(path, std::path::Path::new(&records).join(file)).unwrap();
                }
            }
        }
    });
}
