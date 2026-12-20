use std::fs;

use cpui::{Bitmap, ClipboardImage, Key, Shortcut};
use cpui_test::{Harness, Role};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::editor::View;
use crate::style::{BodyWidth, LineSpacing, PageLayout};

use super::select_view;

#[test]
fn opening_a_long_document_accepts_the_first_composition_at_the_start() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("开篇.md");
    let text = "初冬的清晨\n\n这一行有 **加粗** 和表情🌙。\n\n".repeat(1800);
    fs::write(&path, &text).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.frame();
    assert!(h.compose("jiang").ime);
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("江畔");
    assert_eq!(h.app.tabs.current().document.source, format!("江畔{text}"));
    h.key(Key::Undo);
    assert!(!h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.current().document.source, text);
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
fn opening_and_revisiting_an_evicted_tab_keeps_a_backwards_selection() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("末节.md");
    let prefix = "远山映在水面上。\n\n".repeat(300);
    let text = format!("{prefix}桥边的🌙与灯火。");
    fs::write(&path, &text).unwrap();
    let start = prefix.len() + "桥边的".len();
    let end = start + "🌙与灯火".len();
    for view in [View::Live, View::Source, View::Split] {
        let mut app = Fenlune::start(Some(path.clone()));
        let file = app.tabs.current().id;
        app.tabs.current_mut().editor.view = view;
        app.tabs.current_mut().editor.reveal(end..start);
        let mut h = Harness::new(app);
        h.frame();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙与灯火"));

        for content in ["其他甲", "其他乙"] {
            h.shortcut(Shortcut::command('n'));
            h.type_text(content);
        }
        h.app.tabs.activate(file);
        h.frame();
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("🌙与灯火"));
        h.compose("wei");
        h.type_text("微光");
        assert_eq!(
            h.app.tabs.current().document.source,
            format!("{prefix}桥边的微光。")
        );
        h.key(Key::Undo);
        assert_eq!(h.app.tabs.current().document.source, text);
        assert!(!h.app.tabs.current().document.dirty());
    }
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
fn revising_one_chapter_keeps_the_rest_of_two_long_documents_intact() {
    let dir = tempdir().unwrap();
    let primary = dir.path().join("月光 甲.md");
    let reference = dir.path().join("月光 乙.md");
    let image = dir.path().join("桥.png");
    let pixels = Bitmap::from_rgba(24, 16, [17, 63, 144, 255].repeat(24 * 16)).unwrap();
    let png = ClipboardImage::from_bitmap(&pixels).unwrap();
    fs::write(&image, png.png()).unwrap();
    let paragraph =
        "夜风吹过，远处的人群渐渐走散。渡轮停在河心，迎面是一座亮着灯的拱桥。".repeat(8) + "\n\n";
    let long = paragraph.repeat((1024usize * 1024).div_ceil(paragraph.len()));
    let section =
        "月光 **Moon**\n\n- 行程\n  - MOON\n\n| 景点 | 备注 |\n|:---|---:|\n| 桥 | moon |";
    let source = format!(
        "# 第一节\n\n返回原处🌙。\n\n## 路线\n\nMoon\n\n{long}## 路线\n\n{section}\n\n![桥](桥.png)\n\n~~~txt\nMoon\n~~~\n\n# 尾声\n\nMOON"
    );
    let original = format!("\u{feff}{}", source.replace('\n', "\r\n"));
    fs::write(&primary, &original).unwrap();
    fs::write(&reference, &long).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(reference.clone())));
    h.resize(1320, 730);
    h.settle();
    h.app.tabs.open(&primary, View::Live).unwrap();
    h.settle();
    let back = source.find("原处").unwrap();
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(back + "原处🌙".len()..back);
    h.settle();
    h.app.tabs.editing.layout = PageLayout {
        width: BodyWidth::Wide,
        spacing: LineSpacing::Loose,
    };
    h.settle();
    h.click(Role::Tab, "大纲");
    h.settle();
    let second = h
        .all(Role::Link)
        .iter()
        .filter(|r| r.name() == Some("路线"))
        .nth(1)
        .unwrap()
        .center();
    h.click_at(second);
    h.settle();
    h.type_text("修");
    h.settle();
    assert!(
        h.app
            .tabs
            .current()
            .document
            .source
            .contains(&format!("修## 路线\n\n{section}"))
    );
    h.key(Key::Undo);
    h.settle();
    assert!(h.app.tabs.current().document.source == source);
    select_view(&mut h, "分栏模式");
    let begin = source.find(section).unwrap();
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(begin + section.len()..begin);
    h.settle();
    h.shortcut(Shortcut::command('h'));
    h.settle();
    h.click(Role::Button, "仅在选区");
    h.type_text("moon");
    h.settle();
    h.get(Role::Label, "1/1");
    h.click(Role::Button, "区分大小写");
    h.settle();
    h.get(Role::Label, "1/3");
    h.click(Role::TextInput, "替换为");
    h.compose("wan");
    h.type_text("晚月");
    h.click(Role::Button, "全部替换");
    h.settle();
    let changed = section
        .replace("moon", "晚月")
        .replace("Moon", "晚月")
        .replace("MOON", "晚月");
    let expected = source.replace(section, &changed);
    assert!(h.app.tabs.current().document.source == expected);
    h.key(Key::Escape);
    h.settle();
    h.key(Key::Undo);
    h.settle();
    assert!(h.app.tabs.current().document.source == source);
    h.key(Key::Redo);
    h.settle();
    h.shortcut(Shortcut::new(Key::Left).alt());
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("原处🌙"));
    h.shortcut(Shortcut::command('s'));
    h.settle();
    assert!(!h.app.tabs.current().document.dirty());
    assert!(
        fs::read_to_string(&primary).unwrap()
            == format!("\u{feff}{}", expected.replace('\n', "\r\n"))
    );
    assert!(fs::read_to_string(&reference).unwrap() == long);
    assert_eq!(fs::read(&image).unwrap(), png.png());
    h.shortcut(Shortcut::command('w'));
    h.settle();
    assert_eq!(
        h.app.tabs.current().document.path.as_ref(),
        Some(&reference)
    );
    h.app.tabs.open(&primary, View::Read).unwrap();
    h.settle();
    assert!(h.app.tabs.current().document.source == expected);
    assert!(!h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.pages.len(), 2);
}
