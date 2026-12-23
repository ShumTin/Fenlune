use std::fs;
#[cfg(windows)]
use std::io::{Read, Write};
use std::net::TcpListener;
#[cfg(windows)]
use std::net::TcpStream;
use std::path::Path;
#[cfg(windows)]
use std::thread;
use std::time::{Duration, Instant};

use cpui::{App, Bitmap, ClipboardImage, CursorIcon, Key, Rect, Shortcut, TextScale, Ui};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
#[cfg(windows)]
use crate::document::images::RemoteImages;
use crate::document::images::{Settings, resolve};
use crate::reader::Reader;
use crate::style;
use crate::tests::{SettledInput, select_view};
use crate::workflow::Flow;

use super::{Gallery, ImageCache, ImagePreview, Request, View};

struct BadgeRow {
    reader: Reader,
    cache: ImageCache,
    opened: Option<String>,
}

impl App for BadgeRow {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
        self.cache.poll();
        let mut gallery = Gallery::new(&mut self.cache, Some(&path), View::Read);
        let row = self.reader.blocks.iter().find(|b| b.picture_row()).unwrap();
        ui.column().fill().children(|ui| {
            row.show(ui, Default::default(), |ui, images| {
                gallery.show(ui, images);
            });
        });
        if let Some(Request::OpenLink(target)) = gallery.request {
            self.opened = Some(target);
        }
        self.cache.finish_frame();
    }
}

#[test]
fn readme_badges_wrap_and_open_three_independent_links() {
    let mut h = Harness::new(BadgeRow {
        reader: Reader::parse(include_str!("../../../README.md")),
        cache: ImageCache::default(),
        opened: None,
    });
    h.resize(640, 260);
    let badges = [
        (
            "License Apache 2.0",
            "https://github.com/ShumTin/Fenlune/blob/main/LICENSE",
        ),
        (
            "Rust 2024",
            "https://doc.rust-lang.org/edition-guide/rust-2024/index.html",
        ),
        ("UI CPUI", "https://github.com/DEEIX-AI/cpui"),
    ];
    for (name, _) in badges {
        picture(&mut h, name);
    }
    let [license, rust, cpui] = badges.map(|(name, _)| h.get(Role::Image, name).rect());
    assert!(
        (license.x + cpui.right() - 640.).abs() <= 2.,
        "{license:?} {rust:?} {cpui:?}"
    );
    assert!(license.right() < rust.x && rust.right() < cpui.x);
    assert_eq!(license.y, rust.y);
    assert_eq!(rust.y, cpui.y);
    for (name, url) in badges {
        h.click_and_settle(Role::Image, name);
        assert_eq!(h.app.opened.take().as_deref(), Some(url));
    }
    h.resize(190, 240);
    h.settle();
    let first = picture(&mut h, badges[0].0);
    let last = picture(&mut h, badges[2].0);
    assert!(last.y >= first.bottom(), "{first:?} {last:?}");
    for (name, url) in badges {
        let rect = picture(&mut h, name);
        assert!(rect.x >= 0. && rect.right() <= 190.);
        h.click_and_settle(Role::Image, name);
        assert_eq!(h.app.opened.take().as_deref(), Some(url));
    }
}

#[test]
fn html_links_and_centered_pictures_navigate_at_the_drawn_position() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("button.png"), sample(140, 36).png()).unwrap();
    let other = dir.path().join("下载.md");
    fs::write(&other, "下载页").unwrap();
    let raw = concat!(
        "首页\n\n<h1 align='center'>海风</h1>\n\n",
        "<p align='center'><a href='下载.md'>打开下载页</a></p>\n\n",
        "<p align='center'><a href='下载.md'><img src='button.png' alt='下载'></a></p>",
    );
    for view in [View::Live, View::Read, View::Split] {
        for item in ["文字", "按钮"] {
            let mut h = open(dir.path(), raw);
            match view {
                View::Split => select_view(&mut h, "分栏模式"),
                View::Read => select_view(&mut h, "阅读视图"),
                _ => {}
            }
            let r = picture(&mut h, "下载");
            let x = r.x + r.w / 2.;
            let title = h.get(Role::Label, "海风").rect();
            let shot = h.snapshot();
            let ink = (title.y as usize..title.bottom() as usize)
                .flat_map(|y| (title.x as usize..title.right() as usize).map(move |x| (x, y)))
                .filter(|(x, y)| shot.pixels[y * shot.width as usize + x] & 255 < 100)
                .map(|(x, _)| x as f32)
                .collect::<Vec<_>>();
            assert!(
                !ink.is_empty() && ink.iter().all(|p| (*p - x).abs() < 55.),
                "{view:?}"
            );
            let at = if item == "按钮" {
                (x, r.y + r.h / 2.)
            } else {
                let text = h.get(Role::Label, "打开下载页").rect();
                (x, text.y + text.h / 2.)
            };
            if view == View::Live {
                h.hold_command(true);
            }
            h.move_to(at);
            h.click_at(at);
            h.hold_command(false);
            h.settle();
            assert_eq!(
                h.app.tabs.current().document.path.as_ref(),
                Some(&other),
                "{view:?} {item}"
            );
            assert_eq!(h.app.tabs.pages[0].document.source, raw);
        }
    }
}

#[test]
fn editing_a_rendered_html_block_changes_only_the_source_under_the_caret() {
    let dir = tempdir().unwrap();
    let raw = "前言\n\n<p align=\"center\">起风了</p>\n\n尾声";
    let mut h = open(dir.path(), raw);
    let area = h.get(Role::Label, "起风了").rect();
    h.click_at_and_settle((area.x + area.w / 2., area.y + area.h / 2.));
    let input = h.get(Role::MultilineTextInput, "当前段落");
    assert_eq!(input.node.value(), Some("<p align=\"center\">起风了</p>"));
    h.type_and_settle("又");
    let updated = h.app.source().to_owned();
    assert!(
        updated.contains("起又风了") || updated.contains("起风又了"),
        "{updated}"
    );
    assert_eq!(updated.replace('又', ""), raw);
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), raw);
    h.shortcut_and_settle(Shortcut::command(Key::End));
    h.get(Role::Label, "起风了");
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn readme_download_button_navigates_to_the_markdown_section() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("按钮.png"), sample(100, 30).png()).unwrap();
    let raw = "<p align='center'><a href='#开始使用'><img src='按钮.png' alt='下载'></a></p>\n\n## 开始使用\n\n正文";
    let mut h = open(dir.path(), raw);
    select_view(&mut h, "阅读视图");
    picture(&mut h, "下载");
    h.click_and_settle(Role::Image, "下载");
    assert!(matches!(h.app.flow, Flow::Idle));
    select_view(&mut h, "源码视图");
    h.type_and_settle("定位");
    assert_eq!(
        h.app.source(),
        raw.replace("## 开始使用", "定位## 开始使用")
    );
}

#[test]
fn html_picture_uses_the_theme_and_centers_without_changing_the_source() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("图文.md");
    let raw = concat!(
        "<p align='center'><img width='120' src='day.png' alt='题图'></p>\n\n",
        "<h1 align='center'>潮汐</h1>\n\n",
        "<div align='center'><picture>\n",
        "<source media='(prefers-color-scheme: dark)' srcset='night.png 1x, other.png 2x'>\n",
        "<img src='day.png' alt='配图'></picture></div>\n\n结束",
    );
    fs::write(&note, raw).unwrap();
    fs::write(dir.path().join("day.png"), sample(240, 120).png()).unwrap();
    fs::write(dir.path().join("night.png"), sample(180, 60).png()).unwrap();
    for (view, theme, width) in [
        (View::Live, style::light(), 240.),
        (View::Read, style::dark(), 180.),
        (View::Split, style::light(), 240.),
    ] {
        let setup = Setup::new().size(1150, 820).theme(theme);
        let mut h = Harness::with(setup, Fenlune::start(Some(note.clone())));
        h.ctx.set_locale(style::locale());
        match view {
            View::Split => select_view(&mut h, "分栏模式"),
            View::Read => select_view(&mut h, "阅读视图"),
            _ => {}
        }
        let cover = picture(&mut h, "题图");
        let image = picture(&mut h, "配图");
        assert_eq!((cover.w, cover.h), (120., 60.));
        assert_eq!(image.w, width);
        assert!((cover.x + cover.w / 2. - image.x - image.w / 2.).abs() <= 1.);
        h.click_and_settle(Role::Image, "题图");
        assert!(h.find(Role::Button, "替换图片").is_none());
        assert_eq!(h.app.source(), raw);
        assert!(!h.app.tabs.current().document.dirty());
    }
}

fn sample(w: u32, h: u32) -> ClipboardImage {
    let pixel = [24, 104, 142, 255];
    let bitmap = Bitmap::from_rgba(w, h, pixel.repeat((w * h) as usize)).unwrap();
    ClipboardImage::from_bitmap(&bitmap).unwrap()
}

// 离屏帧通过 CPUI 的帧内剪贴板提供 PNG，不读取或写入系统剪贴板。
struct Paste {
    app: Fenlune,
    image: ClipboardImage,
}

impl App for Paste {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.copy_image(self.image.clone());
        self.app.ui(ui);
    }
}

impl Paste {
    fn source(&self) -> &str {
        self.app.source()
    }
}

fn draft(root: &Path, view: View) -> Harness<Paste> {
    let mut app = Fenlune::with_draft();
    app.tabs.images = Settings::load(root);
    app.tabs.current_mut().editor.view = view;
    let mut h = Harness::new(Paste {
        app,
        image: sample(104, 52),
    });
    h.ctx.set_locale(style::locale());
    h.resize(980, 720);
    h.settle();
    h
}

fn picture<A: App>(h: &mut Harness<A>, name: &str) -> Rect {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        h.frame();
        if h.find(Role::Image, name).is_some() {
            h.settle();
            return h.get(Role::Image, name).rect();
        }
        assert!(Instant::now() < end, "没有显示图片 {name}");
        std::thread::yield_now();
    }
}

#[track_caller]
fn open_preview(h: &mut Harness<Fenlune>, name: &str) {
    h.click_and_settle(Role::Image, name);
    h.click_and_settle(Role::Image, name);
    h.get(Role::Image, "原始尺寸预览");
}

fn open(root: &Path, source: &str) -> Harness<Fenlune> {
    let path = root.join("图文笔记.md");
    fs::write(&path, source).unwrap();
    let mut app = Fenlune::start(Some(path));
    app.tabs.images = Settings::load(root);
    let mut h = Harness::new(app);
    h.ctx.set_locale(style::locale());
    h.resize(1050, 720);
    h.settle();
    h
}

#[test]
fn clicking_either_margin_never_enters_a_hidden_image_address() {
    let dir = tempdir().unwrap();
    let name = "夜景 #1 (50%)";
    fs::write(dir.path().join("夜景 #1 (50%).png"), sample(220, 110).png()).unwrap();
    let mark = "![夜景 #1 (50%)](<夜景 %231 (50%25).png>)";
    let mut h = open(dir.path(), mark);
    let r = picture(&mut h, name);
    for y in [r.y + 5., r.y + 60., r.bottom() - 1.] {
        h.click_at_and_settle((r.right() + 6., y));
        assert!(h.find(Role::MultilineTextInput, "当前段落").is_none());
        h.key(Key::Enter);
        h.type_and_settle("下文");
        assert_eq!(h.app.source(), format!("{mark}\n下文"));
        let field = h.get(Role::MultilineTextInput, "当前段落");
        assert!(field.rect().y >= h.get(Role::Image, name).rect().bottom());
        assert_eq!(field.node.value(), Some("下文"));
        h.key_and_settle(Key::Undo);
        if h.app.source() != mark {
            h.key_and_settle(Key::Undo);
        }
        assert_eq!(h.app.source(), mark);
    }
    h.click_at_and_settle((r.x - 6., r.y + 18.));
    h.key_and_settle(Key::Enter);
    assert_eq!(h.app.source(), format!("\n{mark}"));
}

#[test]
fn whitespace_above_a_collapsed_picture_keeps_the_caret_before_the_reference() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("山.png"), sample(240, 100).png()).unwrap();
    let name = "湖畔的日落与远山";
    let mark = format!("![{name}](山.png)");
    for prefix in ["", "- "] {
        let raw = format!("{prefix}{mark}\n下方");
        for distance in [1., 4., 5., 10., 18.] {
            let mut h = open(dir.path(), &raw);
            let r = picture(&mut h, name);
            h.click_and_settle(Role::Image, name);
            let point = (r.x + 46., r.y - distance);
            h.press_at(point);
            h.settle();
            assert_eq!(h.get(Role::Image, name).rect(), r);
            h.release_at(point);
            h.settle();
            assert!(
                h.find(Role::MultilineTextInput, "当前段落").is_none(),
                "{raw} {distance}"
            );
            assert!(h.find(Role::Image, "原始尺寸预览").is_none());
            assert_eq!(h.get(Role::Image, name).rect(), r);
            assert!(!h.app.tabs.current().document.dirty());
            h.type_and_settle("前");
            assert_eq!(
                h.app.source(),
                format!("{prefix}前{mark}\n下方"),
                "{distance}"
            );
        }
    }
}

#[test]
fn space_around_pictures_preserves_the_neighbouring_text_rows() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("山.png"), sample(190, 80).png()).unwrap();
    let mark = "![远山](山.png)";
    for before in ["上文\n", "上文\n\n"] {
        let mut h = open(dir.path(), &format!("{before}{mark}"));
        let r = picture(&mut h, "远山");
        h.click_at_and_settle((r.x + 110., r.y - 12.));
        h.type_and_settle("补充");
        assert_eq!(
            h.app.source(),
            format!("{}补充\n{mark}", before.strip_suffix('\n').unwrap())
        );
    }
    let mut h = open(dir.path(), &format!("{mark}\n![湖面](山.png)"));
    let next = picture(&mut h, "湖面");
    h.click_at_and_settle((next.x + 46., next.y - 2.));
    h.key_and_settle(Key::Enter);
    assert_eq!(h.app.source(), format!("{mark}\n\n![湖面](山.png)"));
}

#[test]
fn collapsed_images_are_one_arrow_step_and_the_right_margin_targets_the_correct_row() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("湖.png"), sample(1050, 231).png()).unwrap();
    let top = "![上图](湖.png)";
    let bottom = "![下图|240](湖.png)";
    let raw = format!("{top}\n{bottom}\n下方原文");
    let mut h = open(dir.path(), &raw);
    let a = picture(&mut h, "上图");
    let b = picture(&mut h, "下图");
    assert!(a.bottom() < b.y);
    h.click_at_and_settle((a.right() + 5., a.y + 74.));
    h.key_and_settle(Key::Left);
    assert!(h.find(Role::MultilineTextInput, "当前段落").is_none());
    h.shortcut_and_settle(Shortcut::new(Key::Right).shift());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(top));
    h.click_at_and_settle((b.right() + 74., b.y + 16.));
    h.key(Key::Enter);
    h.type_and_settle("图注");
    assert_eq!(h.app.source(), format!("{top}\n{bottom}\n图注\n下方原文"));
    let field = h.get(Role::MultilineTextInput, "当前段落");
    assert!(field.rect().y >= h.get(Role::Image, "下图").rect().bottom());
    assert_eq!(field.node.value(), Some("图注\n下方原文"));
    h.shortcut_and_settle(Shortcut::command('s'));
    let saved = fs::read_to_string(dir.path().join("图文笔记.md")).unwrap();
    assert_eq!(saved, h.app.source());
    let mut reopened = Harness::new(Fenlune::start(Some(dir.path().join("图文笔记.md"))));
    reopened.resize(1050, 720);
    let image = picture(&mut reopened, "下图");
    assert!(image.bottom() <= reopened.get(Role::Label, "图注\n下方原文").rect().y);
}

#[test]
fn enter_after_a_selected_image_keeps_its_markup_and_list_context() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("图.png"), sample(96, 64).png()).unwrap();
    let mark = "![花|80](图.png \"标题\")";
    for (prefix, next) in [("", ""), ("1. ", "2. "), ("- [x] ", "- [ ] "), ("> ", "> ")] {
        let original = format!("{prefix}{mark}");
        let mut h = open(dir.path(), &original);
        picture(&mut h, "花");
        h.click_and_settle(Role::Image, "花");
        assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(mark));
        h.key_and_settle(Key::Enter);
        assert_eq!(h.app.source(), format!("{original}\n{next}"));
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), original);
    }
}

#[test]
fn a_missing_image_in_explorer_leaves_the_document_untouched() {
    let dir = tempdir().unwrap();
    let original = "![缺图](本地.png)";
    let mut h = open(dir.path(), original);
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.find(Role::Label, "缺图 · 图片不可用").is_none() {
        h.frame();
        assert!(Instant::now() < deadline);
    }
    h.settle();
    h.secondary_click(Role::Label, "缺图 · 图片不可用");
    h.settle();
    h.click(Role::MenuItem, "在系统资源管理器中显示");
    while h.app.reveal.is_some() {
        assert!(Instant::now() < deadline);
        h.frame();
    }
    h.settle();
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.source(), original);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn image_clipboard_works_in_all_editors_and_plain_paste_never_writes_a_file() {
    for view in View::EDITABLE {
        let dir = tempdir().unwrap();
        let mut h = draft(dir.path(), view);
        h.type_text("封面");
        h.key_and_settle(Key::SelectAll);
        h.shortcut_and_settle(Shortcut::command('v').shift());
        assert!(dir.path().read_dir().unwrap().next().is_none());
        assert_eq!(h.app.source(), "封面");
        h.shortcut_and_settle(Shortcut::command('v'));
        let body = h.app.source().to_owned();
        assert!(body.starts_with("![封面]("), "{view:?}: {body}");
        let reader = Reader::parse(&body);
        let image = &reader.blocks[0].pictures[0];
        let path = resolve(None, &image.target).unwrap();
        assert_eq!(path.parent().unwrap(), dir.path().join("images"));
        assert_eq!(fs::read(&path).unwrap(), h.app.image.png());
        if view == View::Source {
            assert!(h.find(Role::Image, "封面").is_none());
        } else {
            let rect = picture(&mut h, "封面");
            assert_eq!((rect.w, rect.h), (104., 52.));
        }
        h.key_and_settle(Key::Undo);
        assert_eq!(h.app.source(), "封面");
        h.key_and_settle(Key::Redo);
        assert_eq!(h.app.source(), body);
        h.type_text("尾");
        assert_eq!(h.app.source(), format!("{body}尾"));
        assert!(path.is_file());
    }
}

#[test]
fn context_paste_stages_a_draft_then_relinks_it_on_save_with_one_step_undo() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(dir.path(), serde_json::json!({"image_location":"assets"}));
    let mut h = draft(dir.path(), View::Live);
    for label in ["粘贴为纯文本", "粘贴"] {
        h.secondary_click(Role::MultilineTextInput, "当前段落");
        h.settle();
        h.click_and_settle(Role::MenuItem, label);
        if label == "粘贴为纯文本" {
            assert!(h.app.source().is_empty());
            assert!(!dir.path().join("draft-images").exists());
        }
    }
    let before = h.app.source().to_owned();
    assert!(before.contains("draft-images/shot-"), "{before}");
    let note = dir.path().join("我的草稿.md");
    let tabs = &mut h.app.app.tabs;
    let id = tabs.current().id;
    tabs.save(id, &note).unwrap();
    h.settle();
    let saved = fs::read_to_string(&note).unwrap();
    assert!(saved.starts_with("![图片](assets/shot-"));
    assert_eq!(h.app.source(), saved);
    assert!(!h.app.app.tabs.current().document.dirty());
    assert_eq!(picture(&mut h, "图片").w, 104.);
    h.key_and_settle(Key::Undo);
    assert!(h.app.source().is_empty(), "{}", h.app.source());
    h.key_and_settle(Key::Redo);
    assert_eq!(h.app.source(), saved);
    assert_eq!(dir.path().join("assets").read_dir().unwrap().count(), 1);
}

#[test]
fn first_save_preserves_a_manually_edited_screenshot_address() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(
        dir.path(),
        serde_json::json!({"image_location":"assets","path":"absolute"}),
    );
    let mut h = draft(dir.path(), View::Source);
    h.shortcut_and_settle(Shortcut::new(Key::Insert).shift());
    assert!(h.app.source().contains("draft-images/shot-"));
    let manual = "![截图](<图 集/示例.png> \"手动指定\")";
    h.key(Key::SelectAll);
    h.type_and_settle(manual);
    let note = dir.path().join("正文.md");
    let id = h.app.app.tabs.current().id;
    h.app.app.tabs.save(id, &note).unwrap();
    assert_eq!(fs::read_to_string(&note).unwrap(), manual);
    assert_eq!(h.app.source(), manual);
    assert!(!dir.path().join("assets").exists());
}

#[test]
fn a_failed_screenshot_write_keeps_the_selection_and_document_unchanged() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("images"), "已有文件").unwrap();
    let mut h = draft(dir.path(), View::Live);
    h.type_text("保留");
    h.key(Key::SelectAll);
    h.shortcut_and_settle(Shortcut::new(Key::Insert).shift());
    assert!(matches!(h.app.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.source(), "保留");
    assert_eq!(
        fs::read_to_string(dir.path().join("images")).unwrap(),
        "已有文件"
    );
}

#[test]
fn first_save_when_assets_is_blocked_keeps_the_draft_then_retries_in_a_new_directory() {
    let dir = tempdir().unwrap();
    crate::app::config::seed(dir.path(), serde_json::json!({"image_location":"assets"}));
    let mut h = draft(dir.path(), View::Live);
    h.shortcut_and_settle(Shortcut::new(Key::Insert).shift());
    let initial = h.app.source().to_owned();
    assert!(initial.contains("draft-images/"));
    let blocker = dir.path().join("assets");
    fs::write(&blocker, "保留").unwrap();
    let id = h.app.app.tabs.current().id;
    let first = dir.path().join("测试.md");
    assert!(h.app.app.tabs.save(id, &first).is_err());
    assert!(!first.exists());
    assert_eq!(fs::read_to_string(blocker).unwrap(), "保留");
    assert_eq!(h.app.source(), initial);
    assert!(h.app.app.tabs.current().document.path.is_none());
    assert!(h.app.app.tabs.current().document.dirty());
    let good = dir.path().join("手记");
    fs::create_dir(&good).unwrap();
    let second = good.join("成功.md");
    h.app.app.tabs.save(id, &second).unwrap();
    h.settle();
    assert_eq!(picture(&mut h, "图片").w, 104.);
    let saved = fs::read_to_string(&second).unwrap();
    assert!(saved.starts_with("![图片](assets/"));
    h.type_text("尾");
    assert_eq!(h.app.source(), format!("{saved}尾"));
}

#[test]
fn image_resizes_keep_aspect_across_modes_and_reopening_without_touching_the_file() {
    let dir = tempdir().unwrap();
    let png = sample(240, 120);
    let file = dir.path().join("风景.png");
    fs::write(&file, png.png()).unwrap();
    let original = "![风景](风景.png \"说明\")";
    let mut h = open(dir.path(), original);
    let area = picture(&mut h, "风景");
    assert_eq!((area.w, area.h), (240., 120.));
    let corner = h.get(Role::Splitter, "等比调整图片大小").rect();
    let from = (corner.x + 8., corner.y + 8.);
    let to = (from.0 - 80., from.1 - 40.);
    h.press_at(from);
    h.move_to(to);
    assert_eq!(h.app.source(), original);
    h.release_at(to);
    h.settle();
    let scaled = "![风景|160](风景.png \"说明\")";
    assert_eq!(h.app.source(), scaled);
    let area = picture(&mut h, "风景");
    assert_eq!((area.w, area.h), (160., 80.));
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), original);
    h.key_and_settle(Key::Redo);
    assert_eq!(h.app.source(), scaled);
    h.shortcut_and_settle(Shortcut::command('s'));
    assert_eq!(
        fs::read_to_string(dir.path().join("图文笔记.md")).unwrap(),
        scaled
    );
    let mut h = Harness::new(Fenlune::start(Some(dir.path().join("图文笔记.md"))));
    h.resize(1050, 720);
    h.settle();
    assert_eq!(picture(&mut h, "风景").w, 160.);
    select_view(&mut h, "分栏模式");
    assert_eq!(picture(&mut h, "风景").h, 80.);
    select_view(&mut h, "阅读视图");
    assert_eq!(picture(&mut h, "风景").w, 160.);
    assert!(h.find(Role::Splitter, "等比调整图片大小").is_none());
    assert_eq!(fs::read(file).unwrap(), png.png());
}

#[test]
fn context_menu_resets_copies_and_replaces_without_losing_the_title_or_alt() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("A.png"), sample(180, 90).png()).unwrap();
    let next = dir.path().join("第二 张.png");
    fs::write(&next, sample(232, 116).png()).unwrap();
    let mut h = open(dir.path(), "![说明|120](A.png \"标题\")");
    picture(&mut h, "说明");
    h.secondary_click(Role::Image, "说明");
    h.settle();
    let path = h.click(Role::MenuItem, "复制图片路径").clipboard.unwrap();
    assert_eq!(Path::new(&path), dir.path().join("A.png"));
    h.settle();
    h.secondary_click(Role::Image, "说明");
    h.settle();
    h.click_and_settle(Role::MenuItem, "恢复原始尺寸");
    assert_eq!(h.app.source(), "![说明](A.png \"标题\")");
    assert_eq!(picture(&mut h, "说明").w, 180.);
    h.secondary_click(Role::Image, "说明");
    h.settle();
    h.click(Role::MenuItem, "替换图片…");
    h.pick_and_settle(vec![next]);
    assert_eq!(h.app.source(), "![说明](<第二 张.png> \"标题\")");
    assert_eq!(picture(&mut h, "说明").w, 232.);
    h.click_and_settle(Role::Image, "说明");
    assert_eq!(h.get(Role::Image, "说明").rect().w, 232.);
    assert!(h.find(Role::MultilineTextInput, "当前段落").is_none());
    h.click_and_settle(Role::Button, "编辑图片标记");
    assert_eq!(h.get(Role::Image, "说明").rect().w, 232.);
    assert!(h.find(Role::MultilineTextInput, "当前段落").is_some());
}

#[test]
fn selected_pictures_have_a_white_inner_ring_and_gray_outer_frame_in_all_views() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("湖.md");
    let raw = "![湖](湖.png)";
    fs::write(&note, raw).unwrap();
    fs::write(dir.path().join("湖.png"), sample(192, 112).png()).unwrap();
    for (view, scale, theme) in [
        (View::Live, 1., style::light()),
        (View::Split, 1.25, style::dark()),
        (View::Read, 1.5, style::light()),
        (View::Live, 2., style::dark()),
    ] {
        let setup = Setup::new().size(1050, 720).scale(scale).theme(theme);
        let mut h = Harness::with(setup, Fenlune::start(Some(note.clone())));
        h.ctx.set_locale(style::locale());
        match view {
            View::Split => select_view(&mut h, "分栏模式"),
            View::Read => select_view(&mut h, "阅读视图"),
            _ => {}
        }
        let r = picture(&mut h, "湖");
        let px = |v: f32| (v * scale).round() as usize;
        let (left, top, right, bottom) = (px(r.x), px(r.y), px(r.right()), px(r.bottom()));
        let (cx, cy) = ((left + right) / 2, (top + bottom) / 2);
        let pixel = |h: &Harness<Fenlune>, x: usize, y: usize| {
            let snapshot = h.snapshot();
            snapshot.pixels[y * snapshot.width as usize + x] & 0xffffff
        };
        let paper = pixel(&h, left - 8, cy);
        let photo = pixel(&h, cx, cy);
        assert_ne!(photo, paper);
        for x in [left, right - 1] {
            for y in [top, bottom - 1] {
                assert_eq!(pixel(&h, x, y), paper, "{view:?} ({x}, {y})");
            }
        }
        h.click(Role::Image, "湖");
        h.move_to((2., 2.));
        h.settle();
        assert_eq!(h.get(Role::Image, "湖").rect(), r);
        let sample_edges = |offset: usize| {
            [
                pixel(&h, left - offset, cy),
                pixel(&h, right - 1 + offset, cy),
                pixel(&h, cx, top - offset),
                pixel(&h, cx, bottom - 1 + offset),
            ]
        };
        assert_eq!(sample_edges(0), [photo; 4], "{view:?}");
        let thickness = px(4.);
        let white_width = (2. * scale).floor() as usize;
        for offset in 1..=white_width {
            assert_eq!(sample_edges(offset), [0xffffff; 4], "{view:?} {offset}");
        }
        let border = sample_edges(thickness)[0];
        assert_ne!(border, paper);
        assert_ne!(border, 0xffffff);
        assert_eq!(border >> 16, border & 255);
        assert_eq!((border >> 8) & 255, border & 255);
        for offset in white_width + 1..=thickness {
            assert_eq!(sample_edges(offset), [border; 4], "{view:?} {offset}");
        }
        assert_eq!(sample_edges(thickness + 1), [paper; 4]);
        assert_eq!(h.app.source(), raw);
        assert!(!h.app.tabs.current().document.dirty());
    }
}

#[test]
fn selecting_then_editing_an_image_keeps_it_visible_and_preserves_the_reference() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("山.png"), sample(640, 320).png()).unwrap();
    let mark = "![远山|256](山.png \"题注\")";
    let original = format!("上文\n\n{mark}\n\n下文");
    let mut h = open(dir.path(), &original);
    let initial = picture(&mut h, "远山");
    h.hover(Role::Image, "远山");
    h.settle();
    assert!(h.find(Role::Button, "查看原始尺寸").is_none());
    let edit = h.get(Role::Button, "编辑图片标记").rect();
    let grip = h.get(Role::Splitter, "等比调整图片大小").rect();
    assert!(
        initial.right() - edit.right() <= 12. && edit.y - initial.y <= 12.,
        "{initial:?} {edit:?}"
    );
    assert!(edit.bottom() < grip.y);
    assert_eq!(
        (grip.right(), grip.bottom()),
        (initial.right(), initial.bottom())
    );
    h.click(Role::Image, "远山");
    h.move_to((1., 1.));
    h.settle();
    assert_eq!(h.get(Role::Image, "远山").rect(), initial);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(mark));
    assert!(!h.app.tabs.current().document.dirty());
    h.click_and_settle(Role::Button, "编辑图片标记");
    let field = h.get(Role::MultilineTextInput, "当前段落").rect();
    let editing = h.get(Role::Image, "远山").rect();
    assert!(field.bottom() <= editing.y && editing.w == initial.w);
    h.type_and_settle("青");
    assert_eq!(h.app.source(), original.replace("远山", "青远山"));
    assert_eq!(h.get(Role::Image, "青远山").rect().w, initial.w);
    h.move_to((1., 1.));
    h.key_and_settle(Key::Escape);
    assert!(h.find(Role::MultilineTextInput, "当前段落").is_none());
    assert!(h.find(Role::Button, "编辑图片标记").is_none());
    assert_eq!(h.get(Role::Image, "青远山").rect(), initial);
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), original);
}

#[test]
fn two_clicks_open_the_original_centered_with_only_a_decoded_filename() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("素材");
    fs::create_dir(&folder).unwrap();
    let name = "夜景 #1 (50%).png";
    fs::write(folder.join(name), sample(400, 400).png()).unwrap();
    let raw = "![说明|160](<素材/夜景 %231 (50%25).png>)";
    let mut h = open(dir.path(), raw);
    h.resize(1244, 800);
    let initial = picture(&mut h, "说明");
    h.click_and_settle(Role::Image, "说明");
    h.click_at_and_settle((initial.right() + 10., initial.y + 35.));
    h.click_and_settle(Role::Image, "说明");
    assert!(matches!(h.app.flow, Flow::Idle));
    h.move_to((8., 5.));
    h.settle();
    h.click_and_settle(Role::Image, "说明");
    let original = h.get(Role::Image, "原始尺寸预览").rect();
    assert_eq!(original, Rect::new(422., 200., 400., 400.));
    let title = h.get(Role::Label, name).rect();
    assert!((title.x + title.w / 2. - 622.).abs() < 1. && title.bottom() <= 36.);
    let close = h.get(Role::Button, "关闭原图预览").rect();
    assert!(close.x > 1190. && close.bottom() <= 36.);
    let frame = h.snapshot();
    let color = |x: usize, y: usize| frame.pixels[y * frame.width as usize + x] & 0xffffff;
    assert_eq!(color(622, 400), 0x18688e);
    assert!(
        [color(420, 400), color(826, 400)]
            .iter()
            .all(|rgb| *rgb < 0x222222)
    );
    h.click_at_and_settle((1100., 480.));
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.get(Role::Image, "说明").rect(), initial);
    assert_eq!(h.app.source(), raw);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn preview_refits_the_entire_image_on_window_resize_without_upscaling() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("图.png"), sample(960, 720).png()).unwrap();
    let raw = "![示例|240](图.png)";
    let mut h = open(dir.path(), raw);
    picture(&mut h, "示例");
    open_preview(&mut h, "示例");
    for (width, height, wanted) in [
        (968, 681, (812., 609.)),
        (440, 300, (304., 228.)),
        (440, 600, (440., 330.)),
        (1300, 900, (960., 720.)),
        (960, 680, (811., 608.)),
    ] {
        h.resize(width, height);
        h.settle();
        let r = h.get(Role::Image, "原始尺寸预览").rect();
        let title = h.get(Role::Label, "图.png").rect();
        let close = h.get(Role::Button, "关闭原图预览").rect();
        assert!(
            r.x >= 0. && r.right() <= width as f32 && r.bottom() <= height as f32,
            "{r:?}"
        );
        assert!(r.y >= title.bottom() && r.y >= close.bottom(), "{r:?}");
        assert!((r.x + r.right() - width as f32).abs() <= 1., "{r:?}");
        assert!((r.y + r.bottom() - height as f32).abs() <= 1., "{r:?}");
        assert!(
            (r.w - wanted.0).abs() <= 1. && (r.h - wanted.1).abs() <= 1.,
            "{r:?}"
        );
        assert!((r.w * 0.75 - r.h).abs() <= 1., "{r:?}");
    }
    h.key_and_settle(Key::Escape);
    assert_eq!(h.get(Role::Image, "示例").rect().w, 240.);
    assert_eq!(h.app.source(), raw);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn a_thin_preview_keeps_at_least_one_physical_pixel_across() {
    for scale in [1., 1.25, 1.5, 2.] {
        for (width, height) in [(4000, 1), (1, 4000)] {
            let bitmap = Bitmap::from_png(sample(width, height).png()).unwrap();
            let mut app = Fenlune::with_draft();
            app.flow = Flow::Preview(ImagePreview::new(bitmap, Path::new("细线.png")));
            let mut h = Harness::with(Setup::new().size(440, 300).scale(scale), app);
            h.settle();
            let r = h.get(Role::Image, "原始尺寸预览").rect();
            let ink = h
                .snapshot()
                .pixels
                .iter()
                .filter(|&&p| p & 0xffffff == 0x18688e)
                .count();
            let length = (r.w.max(r.h) * scale).round() as usize;
            assert_eq!(ink, length, "{scale} {r:?}");
        }
    }
}

#[test]
fn portrait_preview_shows_all_four_corners_below_the_title_at_large_text_scale() {
    let dir = tempdir().unwrap();
    let mut pixels = vec![255_u8; 400 * 1200 * 4];
    let corners = [
        (0, 0, [224, 28, 72, 255]),
        (360, 0, [28, 106, 224, 255]),
        (0, 1160, [40, 180, 72, 255]),
        (360, 1160, [232, 144, 24, 255]),
    ];
    for (left, top, color) in corners {
        for y in top..top + 40 {
            for x in left..left + 40 {
                let i = (y * 400 + x) * 4;
                pixels[i..i + 4].copy_from_slice(&color);
            }
        }
    }
    let png = ClipboardImage::from_bitmap(&Bitmap::from_rgba(400, 1200, pixels).unwrap()).unwrap();
    fs::write(dir.path().join("长图.png"), png.png()).unwrap();
    let note = dir.path().join("正文.md");
    fs::write(&note, "![图|80](长图.png)").unwrap();
    let setup = Setup::new().size(960, 680).scale(1.5);
    let mut h = Harness::with(setup, Fenlune::start(Some(note)));
    picture(&mut h, "图");
    open_preview(&mut h, "图");
    h.ctx.set_text_scale(TextScale::Fixed(1.5));
    h.resize(440, 300);
    h.settle();
    let rect = h.get(Role::Image, "原始尺寸预览").rect();
    assert_eq!(rect, Rect::new(188., 54., 64., 192.));
    assert!(h.get(Role::Button, "关闭原图预览").rect().bottom() <= rect.y);
    assert!(h.get(Role::Label, "长图.png").rect().bottom() <= rect.y);
    let frame = h.snapshot();
    for (x, y, [r, g, b, _]) in corners {
        let col = if x == 0 {
            rect.x + 1.
        } else {
            rect.right() - 1.
        };
        let row = if y == 0 {
            rect.y + 1.
        } else {
            rect.bottom() - 1.
        };
        let pos = (row * 1.5) as usize * frame.width as usize + (col * 1.5) as usize;
        assert_eq!(
            frame.pixels[pos] & 0xffffff,
            u32::from_be_bytes([0, r, g, b])
        );
    }
    h.click_and_settle(Role::Image, "原始尺寸预览");
    assert!(matches!(h.app.flow, Flow::Preview(_)));
    h.click_and_settle(Role::Button, "关闭原图预览");
    assert!(matches!(h.app.flow, Flow::Idle));
}

#[test]
fn only_the_selected_image_body_uses_the_zoom_cursor() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("图.png"), sample(180, 100).png()).unwrap();
    for view in [View::Live, View::Read, View::Split] {
        let mut h = open(dir.path(), "![山](图.png)\n\n![水](图.png)");
        match view {
            View::Read => select_view(&mut h, "阅读视图"),
            View::Split => select_view(&mut h, "分栏模式"),
            _ => {}
        }
        let first = picture(&mut h, "山");
        picture(&mut h, "水");
        assert_eq!(h.hover(Role::Image, "山").cursor, CursorIcon::Pointer);
        h.click_and_settle(Role::Image, "山");
        assert_eq!(h.frame().cursor, CursorIcon::ZoomIn, "{view:?}");
        if view != View::Read {
            assert_ne!(
                h.hover(Role::Button, "编辑图片标记").cursor,
                CursorIcon::ZoomIn
            );
            assert_eq!(
                h.move_to((first.right() - 6., first.bottom() - 6.)).cursor,
                CursorIcon::ResizeNwse
            );
        }
        assert_eq!(h.hover(Role::Image, "水").cursor, CursorIcon::Pointer);
        assert_ne!(
            h.move_to((first.right() + 4., first.y + 40.)).cursor,
            CursorIcon::ZoomIn
        );
        assert_eq!(h.hover(Role::Image, "山").cursor, CursorIcon::ZoomIn);
        h.click_and_settle(Role::Image, "山");
        assert_ne!(h.frame().cursor, CursorIcon::ZoomIn);
        h.key_and_settle(Key::Escape);
        assert!(!h.app.tabs.current().document.dirty());
    }
}

#[test]
fn large_preview_stays_centered_and_protects_the_editor() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("山.png"), sample(1600, 1000).png()).unwrap();
    let original = "![远山|240](山.png \"题注\")";
    let mut h = open(dir.path(), original);
    let initial = picture(&mut h, "远山");
    h.click_and_settle(Role::Image, "远山");
    assert!(matches!(h.app.flow, Flow::Idle));
    h.click_and_settle(Role::Image, "远山");
    assert!(matches!(h.app.flow, Flow::Preview(_)));
    h.get(Role::Label, "山.png");
    let first = h.get(Role::Image, "原始尺寸预览").rect();
    assert!(first.x >= 0. && first.right() <= 1050.);
    assert!(first.y >= 36. && first.bottom() <= 684.);
    assert!((first.w - first.h * 1.6).abs() <= 1.);
    assert!((first.y + first.bottom() - 720.).abs() <= 1.);
    h.drag_at((510., 360.), (440., 310.));
    h.settle();
    assert_eq!(h.get(Role::Image, "原始尺寸预览").rect(), first);
    h.scroll_at((480., 350.), 0., 60.);
    h.settle();
    assert_eq!(h.get(Role::Image, "原始尺寸预览").rect(), first);
    h.key(Key::Tab);
    h.key(Key::Delete);
    h.type_text("预览时不写入");
    h.shortcut_and_settle(Shortcut::command('t'));
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert_eq!(h.app.source(), original);
    h.key_and_settle(Key::Escape);
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.get(Role::Image, "远山").rect(), initial);
    assert!(h.find(Role::Image, "原始尺寸预览").is_none());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(original));
    h.click_and_settle(Role::Image, "远山");
    h.click_and_settle(Role::Button, "关闭原图预览");
    assert!(matches!(h.app.flow, Flow::Idle));
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn preview_during_an_edit_restores_the_caret_and_never_enters_undo_history() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("空说明.png");
    let image = sample(840, 560);
    fs::write(&file, image.png()).unwrap();
    let original = "![](空说明.png)";
    let mut h = open(dir.path(), original);
    picture(&mut h, "图片");
    h.hover(Role::Image, "图片");
    h.settle();
    h.click_and_settle(Role::Button, "编辑图片标记");
    h.type_and_settle("湖光");
    h.key_and_settle(Key::Left);
    let before = h.get(Role::Image, "湖光").rect();
    h.click_and_settle(Role::Image, "湖光");
    h.key(Key::Undo);
    h.shortcut(Shortcut::command('s'));
    h.shortcut_and_settle(Shortcut::command('e'));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.app.source(), "![湖光](空说明.png)");
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(
        fs::read_to_string(dir.path().join("图文笔记.md")).unwrap(),
        original
    );
    h.key_and_settle(Key::Escape);
    assert_eq!(h.get(Role::Image, "湖光").rect(), before);
    h.get(Role::MultilineTextInput, "当前段落");
    h.type_and_settle("上");
    assert_eq!(h.app.source(), "![湖上光](空说明.png)");
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), "![湖光](空说明.png)");
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), original);
    assert_eq!(fs::read(file).unwrap(), image.png());
}

#[test]
fn closing_the_preview_preserves_a_scrolled_page_even_when_the_pointer_is_over_the_backdrop() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("小.png"), sample(300, 180).png()).unwrap();
    let text = "正文段落\n\n".repeat(10);
    let original = format!("{text}![小图](小.png)\n\n{text}");
    let mut h = open(dir.path(), &original);
    h.scroll_at((480., 310.), 0., 450.);
    h.settle();
    let before = picture(&mut h, "小图");
    assert!(before.y > 90. && before.bottom() < 680., "{before:?}");
    open_preview(&mut h, "小图");
    h.scroll_at((850., 490.), 0., 225.);
    h.settle();
    h.click_at_and_settle((850., 490.));
    assert!(matches!(h.app.flow, Flow::Idle));
    assert_eq!(h.get(Role::Image, "小图").rect(), before);
    assert_eq!(h.app.source(), original);
}

#[test]
fn two_images_in_one_paragraph_keep_distinct_selections_and_edits() {
    let dir = tempdir().unwrap();
    let png = sample(200, 100);
    let path = dir.path().join("双图.png");
    fs::write(&path, png.png()).unwrap();
    let first = "![山](双图.png)";
    let second = "![水|160](双图.png)";
    let original = format!("左{first}中{second}右");
    let mut h = open(dir.path(), &original);
    picture(&mut h, "山");
    picture(&mut h, "水");
    h.click_and_settle(Role::Image, "山");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(first));
    h.click(Role::Image, "水");
    h.move_to((2., 2.));
    h.settle();
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(second));
    let edit = h.get(Role::Button, "编辑图片标记").rect();
    assert!(edit.y > h.get(Role::Image, "山").rect().bottom());
    h.click_and_settle(Role::Button, "编辑图片标记");
    h.type_and_settle("湖");
    assert_eq!(h.app.source(), original.replace("水", "湖水"));
    assert_eq!(h.get(Role::Image, "山").rect().w, 200.);
    assert_eq!(h.get(Role::Image, "湖水").rect().w, 160.);
    h.click_and_settle(Role::Image, "山");
    h.key_and_settle(Key::Delete);
    assert_eq!(
        h.app.source(),
        original.replace("水", "湖水").replace(first, "")
    );
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), original.replace("水", "湖水"));
    assert_eq!(fs::read(path).unwrap(), png.png());
}

#[test]
fn tiny_images_can_open_in_read_and_split_without_covering_the_next_line() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("图标.png"), sample(18, 12).png()).unwrap();
    let original = "![图标](图标.png)\n\n下一段";
    let mut h = open(dir.path(), original);
    for view in ["阅读视图", "分栏模式"] {
        select_view(&mut h, view);
        let small = picture(&mut h, "图标");
        h.move_to((small.x + 2., small.y + 2.));
        h.settle();
        assert!(h.find(Role::Button, "查看原始尺寸").is_none());
        if let Some(button) = h.find(Role::Button, "编辑图片标记") {
            assert!(button.rect().x >= small.right());
            assert!(button.rect().bottom() < h.get(Role::Label, "下一段").rect().y);
        }
        assert_eq!(
            h.find(Role::Button, "编辑图片标记").is_some(),
            view == "分栏模式"
        );
        h.click_at_and_settle((small.x + 2., small.y + 2.));
        assert!(matches!(h.app.flow, Flow::Idle));
        h.click_at_and_settle((small.x + 2., small.y + 2.));
        let image = h.get(Role::Image, "原始尺寸预览").rect();
        assert_eq!((image.w, image.h), (18., 12.));
        assert!(image.x > 400. && image.y > 250.);
        h.click_at_and_settle((20., 300.));
        assert!(matches!(h.app.flow, Flow::Idle));
    }
    assert_eq!(h.app.source(), original);
    assert!(!h.app.tabs.current().document.dirty());
    let small = h.get(Role::Image, "图标").rect();
    h.move_to((small.x + 2., small.y + 2.));
    h.settle();
    h.click_and_settle(Role::Button, "编辑图片标记");
    h.type_and_settle("小");
    assert_eq!(h.app.source(), original.replace("![图标]", "![小图标]"));
    assert_eq!(h.get(Role::Image, "小图标").rect().w, 18.);
}

#[test]
fn a_wide_banner_fits_the_window_on_a_scaled_display() {
    let dir = tempdir().unwrap();
    let note = dir.path().join("图文笔记.md");
    fs::write(&note, "![横幅](横幅.png)").unwrap();
    fs::write(dir.path().join("横幅.png"), sample(1800, 90).png()).unwrap();
    let mut app = Fenlune::start(Some(note));
    app.tabs.images = Settings::load(dir.path());
    let mut h = Harness::with(Setup::new().size(440, 450).scale(1.5), app);
    let banner = picture(&mut h, "横幅");
    assert!(banner.w < 440. && banner.h < 22.);
    h.hover(Role::Image, "横幅");
    h.settle();
    let edit = h.get(Role::Button, "编辑图片标记").rect();
    assert!(edit.right() <= h.get(Role::Splitter, "等比调整图片大小").rect().x);
    open_preview(&mut h, "横幅");
    let image = h.get(Role::Image, "原始尺寸预览").rect();
    assert_eq!((image.w, image.h), (440., 22.));
    h.key_and_settle(Key::Right);
    assert_eq!(h.get(Role::Image, "原始尺寸预览").rect(), image);
    h.key_and_settle(Key::Escape);
    assert_eq!(h.get(Role::Image, "横幅").rect(), banner);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn dropping_existing_files_links_without_copying_and_deletes_only_the_reference() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("湖岸.png");
    fs::write(&file, sample(80, 40).png()).unwrap();
    let mut h = open(dir.path(), "前\n\n尾");
    let row = h.get(Role::Label, "尾").rect();
    h.move_to((row.x + 80., row.y + 8.));
    h.ctx.input.dropped = vec![file.clone(), dir.path().join("图文笔记.md")];
    h.frame();
    h.settle();
    assert_eq!(h.app.source(), "前\n\n尾![湖岸](湖岸.png)");
    picture(&mut h, "湖岸");
    h.key_and_settle(Key::Backspace);
    assert_eq!(h.app.source(), "前\n\n尾");
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    assert!(file.is_file());
}

#[test]
fn saving_a_copy_in_another_folder_preserves_local_image_targets_but_leaves_examples_alone() {
    let dir = tempdir().unwrap();
    let png = sample(132, 44);
    let file = dir.path().join("图 1.png");
    fs::write(&file, png.png()).unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = server.local_addr().unwrap();
    let original = format!(
        "![一|99](<图 1.png> \"说明\")\n\n`![示意](<图 1.png>)`\n\n[文档](a.md)\n\n![二](missing.png)\n\n![三](http://{host}/test.png)"
    );
    let mut h = open(dir.path(), &original);
    let folder = dir.path().join("另存");
    fs::create_dir(&folder).unwrap();
    let copy = folder.join("拷贝.md");
    h.shortcut(Shortcut::command('s').shift());
    h.pick_and_settle(vec![copy.clone()]);
    let expected = original.replacen("<图 1.png>", "<../图 1.png>", 1);
    assert_eq!(fs::read_to_string(&copy).unwrap(), expected);
    assert_eq!(h.app.source(), expected);
    assert_eq!(
        fs::read_to_string(dir.path().join("图文笔记.md")).unwrap(),
        original
    );
    assert_eq!(fs::read(file).unwrap(), png.png());
    assert_eq!(folder.read_dir().unwrap().count(), 1);
    let mut reopened = Harness::new(Fenlune::start(Some(copy)));
    let r = picture(&mut reopened, "一");
    assert_eq!((r.w, r.h), (99., 33.));
}

#[test]
fn window_reflow_caps_oversized_images_and_zoom_uses_the_visible_width() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("wide.png"), sample(1680, 420).png()).unwrap();
    let original = "![宽幅](wide.png)";
    let mut h = open(dir.path(), original);
    h.resize(1440, 850);
    let large = picture(&mut h, "宽幅");
    assert_eq!((large.w, large.h), (700., 175.));
    h.resize(580, 620);
    h.settle();
    let narrow = picture(&mut h, "宽幅");
    assert!(
        narrow.w > 40. && narrow.w < 580. && narrow.right() <= 580.,
        "{narrow:?}"
    );
    assert!((narrow.w - 4. * narrow.h).abs() <= 2.);
    assert_eq!(h.app.source(), original);
    assert!(!h.app.tabs.current().document.dirty());
    h.secondary_click(Role::Image, "宽幅");
    h.settle();
    assert!(h.get(Role::MenuItem, "放大图片").node.is_disabled());
    h.click_and_settle(Role::MenuItem, "缩小图片");
    let small = picture(&mut h, "宽幅");
    assert!(
        (small.w - narrow.w * 0.8).abs() <= 1.,
        "{narrow:?} → {small:?}"
    );
    h.secondary_click(Role::Image, "宽幅");
    h.settle();
    h.click_and_settle(Role::MenuItem, "恢复原始尺寸");
    assert_eq!(h.app.source(), original);
    h.resize(1050, 720);
    h.settle();
    select_view(&mut h, "分栏模式");
    let split = picture(&mut h, "宽幅");
    assert!(split.w < 525. && split.right() <= 1050., "{split:?}");
    assert!((split.w - 4. * split.h).abs() <= 2.);
    assert_eq!(h.app.source(), original);
}

#[test]
fn clipboard_image_does_not_write_in_a_code_block_reading_mode_or_search() {
    let dir = tempdir().unwrap();
    let mut h = draft(dir.path(), View::Live);
    let code = "~~~\nabc\n~~~";
    h.type_text(code);
    h.app.app.tabs.current_mut().editor.jump(5);
    h.settle();
    h.shortcut_and_settle(Shortcut::command('v'));
    assert_eq!(h.app.source(), code);
    h.shortcut_and_settle(Shortcut::command('f'));
    h.shortcut_and_settle(Shortcut::command('v'));
    assert_eq!(h.app.source(), code);
    let mut h = draft(dir.path(), View::Read);
    h.shortcut_and_settle(Shortcut::command('v'));
    assert_eq!(h.app.source(), "");
    assert!(!dir.path().join("images").exists());
}

#[test]
fn missing_or_unsupported_images_keep_clickable_labels_and_never_dirty_the_source() {
    let dir = tempdir().unwrap();
    let original = "![远图](ftp://invalid/1.png)\n\n![缺图](空白.png)";
    let mut h = open(dir.path(), original);
    let deadline = Instant::now() + Duration::from_secs(3);
    while h.find(Role::Label, "缺图 · 图片不可用").is_none() {
        h.frame();
        assert!(Instant::now() < deadline, "损坏或丢失的图片不应一直加载");
        std::thread::yield_now();
    }
    h.settle();
    h.click_and_settle(Role::Label, "远图 · 图片不可用");
    assert!(h.find(Role::MultilineTextInput, "当前段落").is_some());
    assert_eq!(h.app.source(), original);
    assert!(!h.app.tabs.current().document.dirty());
}

#[cfg(windows)]
fn serve_image(listener: &TcpListener, data: &[u8]) {
    let (mut socket, _) = listener.accept().unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut buf = [0u8; 2048];
    let n = socket.read(&mut buf).unwrap();
    let request = String::from_utf8_lossy(&buf[..n]);
    assert!(request.starts_with("GET /1000?size=large "), "{request}");
    write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len()).unwrap();
    socket.write_all(data).unwrap();
}

#[cfg(windows)]
#[test]
fn only_rendered_markdown_images_start_a_download() {
    let dir = tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = server.local_addr().unwrap();
    let url = format!("http://{host}/1000?size=large");
    let raw = format!(
        "`![示例](http://{host}/inline)`\n\n```md\n![代码](http://{host}/code)\n```\n\n{}![末图]({url})",
        "正文\n\n".repeat(250)
    );
    let mut h = open(dir.path(), &raw);
    assert!(h.find(Role::Label, "末图 · 正在载入").is_none());
    select_view(&mut h, "源码视图");
    h.shortcut_and_settle(Shortcut::command(Key::End));
    server.set_nonblocking(true).unwrap();
    assert!(
        server.accept().is_err(),
        "代码、远处的图片和源码视图不应发起下载"
    );
    server.set_nonblocking(false).unwrap();
    let service = thread::spawn(move || serve_image(&server, sample(84, 42).png()));
    select_view(&mut h, "源码视图");
    h.shortcut(Shortcut::command(Key::End));
    let actual = picture(&mut h, "末图");
    assert_eq!((actual.w, actual.h), (84., 42.));
    assert_eq!(h.app.source(), raw);
    service.join().unwrap();
}

#[cfg(windows)]
#[test]
fn a_visible_remote_image_loads_once_across_views_and_supports_preview_resize_and_undo() {
    let dir = tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/1000?size=large", server.local_addr().unwrap());
    let raw = format!("![远图]({url})\n\n![缩略图|120]({url})");
    let service = thread::spawn(move || {
        serve_image(&server, sample(320, 160).png());
        server
    });
    let mut h = open(dir.path(), &raw);
    let actual = picture(&mut h, "远图");
    let thumb = picture(&mut h, "缩略图");
    assert_eq!(
        (actual.w, actual.h, thumb.w, thumb.h),
        (320., 160., 120., 60.)
    );
    let server = service.join().unwrap();
    for view in ["阅读视图", "分栏模式", "分栏模式"] {
        select_view(&mut h, view);
        h.get(Role::Image, "远图");
        h.get(Role::Image, "缩略图");
    }
    open_preview(&mut h, "远图");
    h.key_and_settle(Key::Escape);
    assert_eq!(h.app.source(), raw);
    assert!(!h.app.tabs.current().document.dirty());
    h.secondary_click(Role::Image, "远图");
    h.settle();
    assert!(
        h.get(Role::MenuItem, "在系统资源管理器中显示")
            .node
            .is_disabled()
    );
    h.click_and_settle(Role::MenuItem, "缩小图片");
    assert_eq!(h.app.source(), raw.replacen("远图", "远图|256", 1));
    h.key_and_settle(Key::Undo);
    assert_eq!(h.app.source(), raw);
    assert!(!dir.path().join("images").exists() && !dir.path().join("assets").exists());
    server.set_nonblocking(true).unwrap();
    assert!(server.accept().is_err(), "同一地址在多个视图中不应重复下载");
}

#[cfg(windows)]
#[test]
fn failed_remote_image_waits_for_retry_while_local_images_and_typing_still_work() {
    let dir = tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/1000?size=large", server.local_addr().unwrap());
    let raw = format!("![网络]({url})\n\n![本地](小图.png)\n\n正文");
    fs::write(dir.path().join("小图.png"), sample(48, 24).png()).unwrap();
    let mut h = open(dir.path(), &raw);
    picture(&mut h, "本地");
    h.get(Role::Label, "网络 · 正在载入");
    h.shortcut(Shortcut::command(Key::End));
    h.type_and_settle("续写");
    assert_eq!(h.app.source(), format!("{raw}续写"));
    let service = thread::spawn(move || {
        serve_image(&server, b"<html>not an image</html>");
        serve_image(&server, sample(90, 30).png());
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.find(Role::Button, "加载失败，重试 · 网络").is_none() {
        assert!(Instant::now() < deadline);
        h.frame();
        thread::yield_now();
    }
    h.settle();
    h.click(Role::Button, "加载失败，重试 · 网络");
    let result = picture(&mut h, "网络");
    assert_eq!((result.w, result.h), (90., 30.));
    assert_eq!(h.app.source(), format!("{raw}续写"));
    service.join().unwrap();
}

#[cfg(windows)]
fn accept_picture(server: &TcpListener, h: &mut Harness<Fenlune>) -> (TcpStream, String) {
    let end = Instant::now() + Duration::from_secs(6);
    loop {
        match server.accept() {
            Ok((mut socket, _)) => {
                // Windows 的连接会继承监听器的非阻塞设置，握手完成时请求头可能尚未送达。
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut buffer = [0; 2048];
                let mut length = 0;
                while !buffer[..length].ends_with(b"\r\n\r\n") {
                    let read = socket.read(&mut buffer[length..]).unwrap();
                    assert!(read > 0, "未收到完整的图片请求头");
                    length += read;
                }
                let request = String::from_utf8_lossy(&buffer[..length]);
                let path = request.split_ascii_whitespace().nth(1).unwrap().to_owned();
                return (socket, path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < end, "没有收到预期的图片请求");
                h.frame();
                thread::yield_now();
            }
            Err(e) => panic!("{e}"),
        }
    }
}

#[cfg(windows)]
fn send_picture(mut socket: TcpStream, data: &[u8]) {
    write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", data.len()).unwrap();
    socket.write_all(data).unwrap();
}

#[cfg(windows)]
#[test]
fn manual_images_need_one_click_per_url_and_require_it_again_after_cache_release() {
    let dir = tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let url = format!("http://{}/photo?q=1", server.local_addr().unwrap());
    let raw = format!(
        "前言\n\n![远图]({url})\n\n![第二处|90]({url}#角落)\n\n![本地](近景.png)\n\n{}",
        "风景\n\n".repeat(85)
    );
    crate::app::config::seed(dir.path(), serde_json::json!({"remote_images":"click"}));
    fs::write(dir.path().join("近景.png"), sample(80, 40).png()).unwrap();
    let mut h = open(dir.path(), &raw);
    picture(&mut h, "本地");
    let label = "加载网络图片 · 远图";
    h.get(Role::Button, label);
    for view in ["阅读视图", "分栏模式", "源码视图", "源码视图"] {
        select_view(&mut h, view);
    }
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.shortcut_and_settle(Shortcut::command(Key::End));
    h.shortcut_and_settle(Shortcut::command(Key::Home));
    h.shortcut_and_settle(Shortcut::command('n'));
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    assert!(server.accept().is_err());
    h.click(Role::Button, label);
    let (socket, request) = accept_picture(&server, &mut h);
    assert_eq!(request, "/photo?q=1");
    send_picture(socket, sample(160, 80).png());
    assert_eq!(picture(&mut h, "远图").w, 160.);
    assert_eq!(picture(&mut h, "第二处").w, 90.);
    select_view(&mut h, "阅读视图");
    picture(&mut h, "远图");
    assert!(server.accept().is_err());
    assert_eq!(h.app.source(), raw);
    assert!(!h.app.tabs.current().document.dirty());
    h.shortcut_and_settle(Shortcut::command('w'));
    h.shortcut_and_settle(Shortcut::command('w'));
    h.app
        .tabs
        .open(&dir.path().join("图文笔记.md"), View::Read)
        .unwrap();
    h.settle();
    h.get(Role::Button, label);
    assert!(server.accept().is_err());
    for _ in 0..48 {
        if h.focused().is_some_and(|item| item.name() == Some(label)) {
            break;
        }
        h.key(Key::Tab);
    }
    assert_eq!(h.focused().unwrap().name(), Some(label));
    h.key(Key::Enter);
    let (socket, request) = accept_picture(&server, &mut h);
    assert_eq!(request, "/photo?q=1");
    send_picture(socket, sample(160, 80).png());
    picture(&mut h, "远图");
    assert!(server.accept().is_err());
    assert_eq!(h.app.source(), raw);
}

#[cfg(windows)]
#[test]
fn switching_to_manual_retracts_queued_downloads_and_ignores_late_results() {
    let dir = tempdir().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    let host = server.local_addr().unwrap();
    let raw = (0..7)
        .map(|n| format!("![图{n}](http://{host}/photo{n})\n\n"))
        .collect::<String>();
    let mut h = open(dir.path(), &raw);
    let (one, first) = accept_picture(&server, &mut h);
    let (two, second) = accept_picture(&server, &mut h);
    assert_ne!(first, second);
    h.get(Role::Label, "图6 · 正在载入");
    assert!(server.accept().is_err());
    h.app.tabs.images.remote = RemoteImages::Click;
    h.settle();
    for n in 0..7 {
        h.get(Role::Button, &format!("加载网络图片 · 图{n}"));
    }
    let data = sample(240, 120);
    send_picture(one, data.png());
    send_picture(two, data.png());
    h.click(Role::Button, "加载网络图片 · 图6");
    let (socket, request) = accept_picture(&server, &mut h);
    assert_eq!(request, "/photo6");
    send_picture(socket, data.png());
    picture(&mut h, "图6");
    assert!(server.accept().is_err());
    for n in 0..6 {
        h.get(Role::Button, &format!("加载网络图片 · 图{n}"));
    }
    assert_eq!(h.app.source(), raw);
}

#[test]
fn dropping_an_image_during_a_rename_does_not_insert_it_into_the_draft() {
    let dir = tempdir().unwrap();
    let image = dir.path().join("相片.png");
    fs::write(&image, sample(80, 40).png()).unwrap();
    let mut h = open(dir.path(), "前\n\n尾");
    let row = h.get(Role::Label, "尾").rect();
    h.secondary_click(Role::Link, "图文笔记.md");
    h.settle();
    h.click_and_settle(Role::MenuItem, "重命名");
    h.type_text("取消这次改名");
    h.move_to((row.x + 80., row.y + 8.));
    h.ctx.input.dropped = vec![image];
    h.frame();
    h.settle();
    assert_eq!(h.app.source(), "前\n\n尾");
    assert_eq!(h.focused().unwrap().name(), Some("新文件名"));
    h.key_and_settle(Key::Escape);
    assert!(dir.path().join("图文笔记.md").exists());
}
