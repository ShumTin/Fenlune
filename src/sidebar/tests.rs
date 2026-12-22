use std::fs;
use std::path::Path;
use std::time::Duration;

use cpui::{CursorIcon, Font, FontSystem, Key, Shortcut, TextScale};
use cpui_test::{Harness, Role, Setup};
use tempfile::tempdir;

use crate::app::Fenlune;
use crate::launch;
use crate::style;
use crate::tests::{SettledInput, folder_link};

mod files;
mod folders;

#[test]
fn long_path_hints_fit_beside_the_file_and_keep_the_full_accessible_path() {
    let path = format!("笔记/{}正文.md", "沿途见闻/".repeat(72));
    for (scale, theme) in [(1., style::light()), (2.25, style::dark())] {
        let setup = Setup::new()
            .size(440, 300)
            .theme(theme)
            .fonts(style::fonts());
        let mut app = Fenlune::default();
        app.sidebar.opened(Path::new(&path));
        let mut h = Harness::with(setup, app);
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.click_and_settle(Role::Button, "切换侧栏");
        h.hover(Role::Link, "正文.md");
        h.advance(Duration::from_millis(480));
        h.settle();
        let file = h.get(Role::Link, "正文.md");
        assert_eq!(file.node.description(), Some(path.as_str()));
        let tip = h.only(Role::Tooltip).rect();
        let row = file.rect();
        assert!(tip.x >= 0. && tip.right() <= 440., "{tip:?}");
        assert!(tip.y >= 0. && tip.bottom() <= 300., "{tip:?}");
        assert!(
            tip.bottom() <= row.y || tip.y >= row.bottom(),
            "{row:?} {tip:?}"
        );
    }
}

#[test]
fn file_tips_follow_the_appearance_and_keep_normal_size_over_compact_rows() {
    let path = "notes/Fenlune/README.md";
    let fonts = FontSystem::new(&style::fonts()).unwrap();
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new()
            .size(960, 600)
            .scale(1.)
            .fonts(style::fonts())
            .theme(theme);
        let mut app = Fenlune::start(None);
        app.sidebar.opened(Path::new(path));
        let mut h = Harness::with(setup, app);
        h.settle();
        h.hover(Role::Link, "README.md");
        h.advance(Duration::from_millis(480));
        h.settle();
        let link = h.get(Role::Link, "README.md");
        assert_eq!(link.node.description(), Some(path));
        let tip = h.all(Role::Tooltip)[0].rect();
        assert!(tip.y >= link.rect().bottom());
        let width = fonts.measure(Font::ui(theme.font_size), path);
        assert!((tip.w - 16. - width).abs() <= 2., "{tip:?}, {width}");
        let frame = h.snapshot();
        let y = (tip.y + tip.h / 2.) as usize;
        let pixel = |x: usize| frame.pixels[y * frame.width as usize + x] & 255;
        let background = pixel(tip.x as usize + 3);
        assert_eq!(background < 50, theme.is_dark());
        assert_eq!(background > 215, !theme.is_dark());
        let left = tip.x as usize;
        let right = tip.right() as usize;
        // 圆角内侧应与中间的底色一致，不能透出外阴影。
        for x in [left + 3, right - 4] {
            for y in [tip.y as usize + 3, tip.bottom() as usize - 4] {
                let corner = frame.pixels[y * frame.width as usize + x] & 255;
                assert_eq!(corner, background, "路径提示圆角内侧 ({x}, {y})");
            }
        }
        for edge in [left, right - 1] {
            assert!(
                pixel(edge).abs_diff(background) > 25,
                "路径提示边框在 {edge} 处不可见"
            );
        }
        let outside = pixel(right + 8);
        let shadow = pixel(right);
        assert!(
            shadow < outside && outside - shadow < 20,
            "提示框外沿应有淡阴影 {shadow}/{outside}"
        );
        assert!(
            (tip.x as usize..tip.right() as usize).any(|x| pixel(x).abs_diff(background) > 130)
        );
    }
}

#[test]
fn long_path_tip_wraps_inside_a_narrow_window_and_escape_keeps_the_sidebar_open() {
    let path = Path::new(
        "资料整理/十二月/冬夜记录/天文观测与天气资料/原始笔记/现场记录与观测时间/星图.md",
    );
    let setup = Setup::new()
        .size(440, 300)
        .fonts(style::fonts())
        .theme(style::light());
    let mut app = Fenlune::with_draft();
    app.sidebar.opened(path);
    let mut h = Harness::with(setup, app);
    h.ctx.set_text_scale(TextScale::Fixed(1.5));
    h.click_and_settle(Role::Button, "切换侧栏");
    h.hover(Role::Link, "星图.md");
    h.advance(Duration::from_millis(460));
    h.settle();
    let tip = h.all(Role::Tooltip)[0].rect();
    assert!(tip.h > 40. && tip.x >= 0. && tip.right() <= 440., "{tip:?}");
    assert!(tip.y >= 0. && tip.bottom() <= 300., "{tip:?}");
    assert_eq!(
        h.get(Role::Link, "星图.md").node.description(),
        path.to_str()
    );
    h.key_and_settle(Key::Escape);
    assert!(h.all(Role::Tooltip).is_empty());
    h.get(Role::Button, "文件夹");
}

#[test]
fn docked_separator_meets_the_top_edge_and_disappears_with_the_sidebar() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(960, 540).scale(1.).theme(theme);
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.settle();
        let image = h.snapshot();
        let width = image.width as usize;
        let row = &image.pixels[200 * width..201 * width];
        let edge = row.iter().position(|&color| color != row[0]).unwrap();
        let line = row[edge];
        assert_ne!(line, row[edge + 1]);
        assert!((0..200).all(|y| image.pixels[y * width + edge] == line));
        let bottom = h.get(Role::Tab, "文件").rect().bottom() as usize;
        assert!(
            image.pixels[bottom * width..bottom * width + edge]
                .iter()
                .all(|&pixel| pixel == line)
        );
        h.click_and_settle(Role::Button, "切换侧栏");
        assert_ne!(h.snapshot().pixels[edge], line);
    }
}

#[test]
fn hovered_splitters_taper_from_three_pixels_at_the_center_towards_both_ends() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(960, 680).scale(1.).theme(theme);
        let mut h = Harness::with(setup, Fenlune::with_draft());
        h.move_to((700., 400.));
        h.settle();
        let original = h.snapshot().pixels.to_vec();
        for (name, step) in [("最近打开高度", 960), ("侧栏宽度", 1)] {
            let rect = h.get(Role::Splitter, name).rect();
            let center = h.get(Role::Splitter, name).center();
            let offset = center.1 as usize * 960 + center.0 as usize;
            h.move_to(center);
            h.settle();
            assert_eq!(center, h.get(Role::Splitter, name).center());
            let active = h.snapshot();
            for i in 0..7 {
                let pos = offset - 3 * step + i * step;
                assert_eq!(active.pixels[pos] != original[pos], (2..=4).contains(&i));
            }
            // 沿中心线两侧各取一列像素，越靠近端点，灰线覆盖应越少。
            let span = rect.w.max(rect.h) as usize;
            let along = 960 / step;
            let delta = |i: usize| (active.pixels[i] & 255).abs_diff(original[i] & 255);
            for side in [offset - step, offset + step] {
                let mid = span / 4 * along;
                let end = (span / 2 - 3) * along;
                assert!(delta(side) > delta(side - mid) && delta(side - mid) > delta(side - end));
                assert!(delta(side) > delta(side + mid) && delta(side + mid) > delta(side + end));
            }
            h.move_to((700., 400.));
            h.settle();
            assert_eq!(h.snapshot().pixels[offset], original[offset]);
        }
    }
}

#[test]
fn splitters_follow_release_and_restore_sizes_after_a_small_window() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("目录");
    fs::create_dir(&root).unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.app.sidebar.add_folder(root).unwrap();
    h.resize(1024, 700);
    h.settle();
    let edge = h.get(Role::Splitter, "侧栏宽度").center();
    h.press_at((edge.0 + 2., edge.1));
    h.release_at((edge.0 + 152., edge.1));
    h.settle();
    let wide = h.get(Role::Splitter, "侧栏宽度").center().0;
    assert_eq!(wide, edge.0 + 150.);
    let bar = h.get(Role::Splitter, "最近打开高度").center();
    h.drag_at(bar, (bar.0, bar.1 + 90.));
    h.settle();
    let tall = h.get(Role::Splitter, "最近打开高度").center().1;
    assert_eq!(tall, bar.1 + 90.);
    h.resize(700, 300);
    h.settle();
    assert!(h.get(Role::Splitter, "侧栏宽度").center().0 <= 260.);
    assert!(h.get(Role::Link, "目录").rect().bottom() <= 300. - 32.);
    h.resize(1024, 700);
    h.settle();
    assert_eq!(h.get(Role::Splitter, "侧栏宽度").center().0, wide);
    assert_eq!(h.get(Role::Splitter, "最近打开高度").center().1, tall);
    h.resize(440, 300);
    h.click_and_settle(Role::Button, "切换侧栏");
    let floating = h.get(Role::Splitter, "侧栏宽度").center();
    h.drag_at(floating, (430., floating.1));
    h.settle();
    assert!(h.get(Role::Splitter, "侧栏宽度").center().0 <= 392.);
    h.get(Role::Button, "文件夹");
}

#[test]
fn group_headers_fold_independently_and_retain_the_dragged_height() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("文件树");
    fs::create_dir(&root).unwrap();
    let mut app = Fenlune::default();
    for n in 1..=10 {
        let path = dir.path().join(format!("{n}.md"));
        fs::write(&path, "笔记").unwrap();
        app.open(path);
        app.tabs.close_all();
    }
    app.sidebar.add_folder(root).unwrap();
    let mut h = Harness::new(app);
    h.resize(960, 680);
    h.settle();
    let origin = h.get(Role::Splitter, "最近打开高度").center();
    let first = h.get(Role::Link, "10.md").rect();
    let seventh = h.get(Role::Link, "4.md").rect();
    assert!(first.h >= 24. && first.h <= 28.);
    assert_eq!(first.h, h.get(Role::Link, "文件树").rect().h);
    assert!(seventh.y - first.y <= 6. * 28.);
    assert!(seventh.bottom() <= origin.1);
    assert!(origin.1 < seventh.bottom() + first.h);
    assert_eq!(h.move_to(origin).cursor, CursorIcon::ResizeVertical);
    h.drag_at(origin, (origin.0, origin.1 - 80.));
    h.settle();
    let moved = h.get(Role::Splitter, "最近打开高度").center();
    assert!((origin.1 - moved.1 - 80.).abs() < 1.);
    let recent = h.get(Role::Button, "最近打开").rect();
    h.click_at_and_settle((recent.x + 11., recent.y + recent.h / 2.));
    assert!(h.find(Role::Link, "10.md").is_none());
    assert!(h.get(Role::Link, "文件树").rect().y < moved.1);
    assert!(h.find(Role::Splitter, "最近打开高度").is_none());
    h.click_and_settle(Role::Button, "文件夹");
    assert!(h.all(Role::Link).is_empty());
    h.click_and_settle(Role::Button, "最近打开");
    assert!(h.get(Role::Link, "1.md").rect().bottom() < h.get(Role::Button, "文件夹").rect().y);
    h.click_and_settle(Role::Button, "文件夹");
    assert_eq!(h.get(Role::Splitter, "最近打开高度").center(), moved);
    h.get(Role::Link, "文件树");
}

#[test]
fn resizing_the_sidebar_keeps_the_title_and_editor_aligned_and_preserves_text() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    h.type_and_settle("已有文字");
    let start = h.get(Role::Splitter, "侧栏宽度").center();
    let tab = h.get(Role::Tab, "未命名").rect();
    let body = h.get(Role::MultilineTextInput, "当前段落").rect();
    assert_eq!(h.move_to(start).cursor, CursorIcon::ResizeHorizontal);
    assert_eq!(h.get(Role::MultilineTextInput, "当前段落").rect(), body);
    h.drag_at(start, (start.0 + 90., start.1));
    h.settle();
    let moved = h.get(Role::Splitter, "侧栏宽度").center();
    assert!((moved.0 - start.0 - 90.).abs() < 1.);
    assert_eq!(h.get(Role::Tab, "未命名").rect().x, tab.x + 90.);
    assert!(h.get(Role::MultilineTextInput, "当前段落").rect().x > moved.0);
    h.click_and_settle(Role::Button, "切换侧栏");
    assert!(h.find(Role::Splitter, "侧栏宽度").is_none());
    h.click_and_settle(Role::Button, "切换侧栏");
    assert_eq!(h.get(Role::Splitter, "侧栏宽度").center(), moved);
    h.type_text("。");
    assert_eq!(h.app.source(), "已有文字。");
}

#[test]
fn folder_picker_cancel_preserves_individual_directory_states() {
    let dir = tempdir().unwrap();
    let mut app = Fenlune::with_draft();
    app.sidebar.opened(&dir.path().join("最近.md"));
    for root in ["一", "二"] {
        let folder = dir.path().join(root);
        let nested = folder.join("子目录").join("笔记");
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join(format!("{root}.md")), "文字").unwrap();
        fs::write(nested.join("忽略.txt"), "").unwrap();
        app.sidebar.add_folder(folder).unwrap();
    }
    let mut h = Harness::new(app);
    h.resize(960, 840);
    h.settle();
    let group = h.get(Role::Button, "文件夹").rect();
    let open = h.get(Role::Button, "打开文件夹").rect();
    assert!(open.x >= group.right() && open.y >= group.y && open.bottom() <= group.bottom());
    assert!(h.find(Role::Button, "全部展开").is_none());
    assert!(h.find(Role::Button, "全部折叠").is_none());
    assert!(h.find(Role::Link, "一.md").is_none());
    let first = h
        .all(Role::Link)
        .into_iter()
        .find(|e| e.name() == Some("子目录"))
        .unwrap();
    h.click_at_and_settle(first.center());
    h.click_and_settle(Role::Link, "笔记");
    h.get(Role::Link, "一.md");
    assert!(h.find(Role::Link, "二.md").is_none());
    assert!(h.find(Role::Link, "忽略.txt").is_none());
    h.click(Role::Button, "打开文件夹");
    h.pick_and_settle(vec![]);
    h.get(Role::Link, "一.md");
    h.click_and_settle(Role::Link, "一");
    assert!(h.find(Role::Button, "全部展开").is_none());
    assert!(h.find(Role::Button, "全部折叠").is_none());
    assert!(h.find(Role::Link, "一.md").is_none());
    for name in ["一", "二", "最近.md", "子目录"] {
        h.get(Role::Link, name);
    }
    h.click_and_settle(Role::Link, "二");
    assert!(h.find(Role::Link, "子目录").is_none());
    assert!(h.find(Role::Button, "全部展开").is_none());
    assert!(h.find(Role::Button, "全部折叠").is_none());
}

#[test]
fn opening_from_the_folder_heading_keeps_the_current_draft_and_restores_the_group() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("山行");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("山路.md"), "山中").unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    h.type_and_settle("未保存的草稿");
    assert!(!h.get(Role::Button, "打开文件夹").node.is_disabled());
    h.click_and_settle(Role::Button, "文件夹");
    h.click(Role::Button, "打开文件夹");
    h.pick_and_settle(vec![root]);
    h.get(Role::Link, "山行");
    h.get(Role::Link, "山路.md");
    assert_eq!(h.app.source(), "未保存的草稿");
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn hovering_group_titles_does_not_change_the_sidebar_background() {
    for theme in [style::light(), style::dark()] {
        let setup = Setup::new().size(960, 600).theme(theme);
        let mut h = Harness::with(setup, Fenlune::default());
        h.settle();
        for name in ["最近打开", "文件夹"] {
            let rect = h.get(Role::Button, name).rect();
            let x = (rect.right() - 10.) as usize;
            let y = (rect.y + rect.h / 2.) as usize;
            let frame = h.snapshot();
            let at = y * frame.width as usize + x;
            let background = frame.pixels[at];
            h.hover(Role::Button, name);
            h.advance(Duration::from_millis(480));
            h.settle();
            assert_eq!(h.snapshot().pixels[at], background, "{name}");
        }
    }
}

#[test]
fn folder_contents_appear_only_after_selection_and_subfolders_load_on_demand() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("沿海笔记");
    let subfolder = folder.join("随手记");
    fs::create_dir_all(&subfolder).unwrap();
    let first = folder.join("潮汐.md");
    fs::write(&first, "旧稿").unwrap();
    fs::write(folder.join("岛屿.MD"), "来信").unwrap();
    fs::write(folder.join("图.png"), []).unwrap();

    let mut h = Harness::new(Fenlune::start(Some(first)));
    h.resize(960, 680);
    let original = h.app.tabs.current().id;
    h.type_text("改动");
    assert!(h.find(Role::Link, "岛屿.MD").is_none());
    assert!(h.find(Role::Button, "添加文件夹").is_none());
    h.click(Role::Button, "文件");
    h.click(Role::MenuItem, "打开文件夹…");
    let id = h.output().file_dialog.as_ref().unwrap().0;
    h.ctx.input.file_dialog = Some((id, vec![folder]));
    h.frame();
    h.settle();
    assert!(h.find(Role::Link, "图.png").is_none());
    h.click(Role::Link, "岛屿.MD");
    assert_eq!(h.app.source(), "来信");

    fs::write(subfolder.join("新稿.markdown"), "内容").unwrap();
    assert!(h.find(Role::Link, "新稿.markdown").is_none());
    h.click_and_settle(Role::Link, "随手记");
    h.click(Role::Link, "新稿.markdown");
    assert_eq!(h.app.source(), "内容");
    h.click_at(folder_link(&h, "潮汐.md").center());
    assert_eq!(h.app.tabs.current().id, original);
    assert!(h.app.tabs.current().document.dirty());
    assert_eq!(h.app.tabs.pages.len(), 3);
    h.click_and_settle(Role::Link, "沿海笔记");
    assert!(h.find(Role::Link, "随手记").is_none());
    h.get(Role::Link, "潮汐.md");
}

fn assert_file_at_folder_icon(h: &Harness<Fenlune>, file: &str, folder: &str) {
    let file = folder_link(h, file).rect();
    let folder = folder_link(h, folder).rect();
    let frame = h.snapshot();
    let ink = |rect: cpui::Rect, x: usize| {
        (rect.y.ceil() as usize..rect.bottom().floor() as usize).any(|y| {
            let row = &frame.pixels[y * frame.width as usize..];
            (row[x] & 255).abs_diff(row[0] & 255) > 35
        })
    };
    // 从文件夹名称向左找最近的连续图形，跳过空白，避免把箭头当成文件夹。
    let icon = (0..folder.x as usize)
        .rev()
        .skip_while(|&x| !ink(folder, x))
        .take_while(|&x| ink(folder, x))
        .last()
        .unwrap();
    let text = (file.x as usize..file.right() as usize)
        .find(|&x| ink(file, x))
        .unwrap();
    assert!(icon.abs_diff(text) <= 2, "图标左缘 {icon}，首字左缘 {text}");
}

#[test]
fn tree_files_align_with_sibling_folder_icons_and_keep_the_whole_row_active() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("项目");
    let docs = root.join("docs");
    fs::create_dir_all(docs.join("bench")).unwrap();
    fs::write(root.join("README.md"), "首页").unwrap();
    fs::write(docs.join("开发文档.md"), "说明").unwrap();

    let mut app = Fenlune::start(None);
    app.sidebar.opened(Path::new("历史.md"));
    app.sidebar.add_folder(root).unwrap();
    let setup = Setup::new()
        .size(960, 680)
        .scale(1.)
        .fonts(style::fonts())
        .theme(style::light());
    let mut h = Harness::with(setup, app);
    h.move_to((700., 400.));
    h.settle();
    let recent = h.get(Role::Link, "历史.md").rect().x;
    let first = folder_link(&h, "docs").rect().x;
    assert_file_at_folder_icon(&h, "README.md", "docs");
    h.click(Role::Link, "docs");
    h.move_to((700., 400.));
    h.settle();
    assert_eq!(folder_link(&h, "docs").rect().x, first);
    assert_file_at_folder_icon(&h, "README.md", "docs");
    assert_file_at_folder_icon(&h, "开发文档.md", "bench");
    let edge = h.get(Role::Splitter, "侧栏宽度").center();
    h.drag_at(edge, (120., edge.1));
    h.move_to((700., 400.));
    for scale in [1., 1.5, 2.] {
        h.ctx.set_text_scale(TextScale::Fixed(scale));
        h.settle();
        let parent = folder_link(&h, "docs").rect();
        let child = folder_link(&h, "bench").rect();
        let file = folder_link(&h, "开发文档.md").rect();
        assert_file_at_folder_icon(&h, "README.md", "docs");
        assert_file_at_folder_icon(&h, "开发文档.md", "bench");
        assert!(child.x > parent.x && parent.x > folder_link(&h, "项目").rect().x);
        let width = h.get(Role::Splitter, "侧栏宽度").center().0;
        assert!(h.get(Role::Tab, "大纲").rect().right() <= width);
        assert!(
            file.w > 0. && file.right() < width,
            "{scale} {width} {file:?}"
        );
        assert_eq!(h.get(Role::Link, "历史.md").rect().x, recent);
    }

    let file = folder_link(&h, "开发文档.md");
    let gutter = (file.rect().x - 12., file.center().1);
    h.secondary_click_at(gutter);
    h.settle();
    h.get(Role::MenuItem, "重命名");
    h.key_and_settle(Key::Escape);
    h.click_at_and_settle(gutter);
    assert_eq!(h.app.source(), "说明");
}

#[test]
fn dark_file_selection_is_distinct_from_the_hovered_neighbor() {
    let dir = tempdir().unwrap();
    let mut app = Fenlune::default();
    for name in ["未命名2.md", "未命名.md"] {
        let path = dir.path().join(name);
        fs::write(&path, "正文").unwrap();
        app.open(path);
    }
    let setup = Setup::new()
        .size(960, 640)
        .theme(style::dark())
        .motion(true);
    let mut h = Harness::with(setup, app);
    let brightness = |h: &Harness<Fenlune>, name: &str| {
        let rect = h.get(Role::Link, name).rect();
        let frame = h.snapshot();
        let x = rect.right() as usize - 12;
        let y = rect.y as usize + 8;
        frame.pixels[y * frame.width as usize + x] & 255
    };
    h.settle();
    let base = brightness(&h, "未命名2.md");
    let selected = brightness(&h, "未命名.md");
    h.hover(Role::Link, "未命名2.md");
    h.settle();
    let hover = brightness(&h, "未命名2.md");
    assert!(selected > hover && hover > base);
    assert!(selected - hover > hover - base);
    assert_eq!(brightness(&h, "未命名.md"), selected);
}

#[test]
fn large_file_names_keep_the_folder_readable_and_the_selection_aligned() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("随笔");
    fs::create_dir(&root).unwrap();
    let path = root.join("未命名.md");
    fs::write(&path, "正文").unwrap();
    let mut app = Fenlune::start(Some(path));
    app.sidebar.add_folder(root).unwrap();
    let setup = Setup::new()
        .size(960, 640)
        .scale(1.)
        .fonts(style::fonts())
        .theme(style::light());
    let mut h = Harness::with(setup, app);
    let edge = h.get(Role::Splitter, "侧栏宽度").center();
    h.drag_at(edge, (120., edge.1));
    h.ctx.set_text_scale(TextScale::Fixed(2.25));
    h.settle();
    h.hover(Role::Link, "随笔");
    h.settle();
    let folder = h.get(Role::Link, "随笔");
    let create = h.get(Role::Button, "在随笔中新建文件");
    assert!((create.center().1 - folder.center().1).abs() <= 1.);
    let file = folder_link(&h, "未命名.md").rect();
    let frame = h.snapshot();
    let pixel = |x: usize, y: usize| frame.pixels[y * frame.width as usize + x] & 255;
    // 只剩省略号时，名称的上半部分没有笔画。
    let label = folder.rect();
    assert!(
        (label.y.ceil() as usize..folder.center().1 as usize).any(|y| {
            (label.x.ceil() as usize..label.right() as usize).any(|x| pixel(x, y) < 128)
        })
    );
    // 缩进区的选中底色应和文件名一样高。
    let x = file.x as usize - 5;
    let y = file.y as usize + 6;
    assert_ne!(pixel(x, y), pixel(1, y));
    assert_eq!(pixel(x, y), pixel(x, file.bottom() as usize - 6));
}

#[test]
fn deep_tree_keeps_space_for_file_names_when_the_sidebar_is_narrowed() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("资料");
    let nested = root.join("甲/乙/丙/丁/戊/己");
    fs::create_dir_all(nested.join("参考")).unwrap();
    let path = nested.join("一份很长的工作笔记.md");
    fs::write(&path, "原稿").unwrap();
    let mut app = Fenlune::start(Some(path));
    app.sidebar.add_folder(root).unwrap();
    let setup = Setup::new()
        .size(960, 720)
        .fonts(style::fonts())
        .theme(style::dark());
    let mut h = Harness::with(setup, app);
    h.settle();
    h.type_text("修改");
    h.click(Role::Button, "最近打开");
    for folder in ["甲", "乙", "丙", "丁", "戊", "己"] {
        h.click_and_settle(Role::Link, folder);
    }
    let name = "一份很长的工作笔记.md";
    let wide = folder_link(&h, name).rect();
    let edge = h.get(Role::Splitter, "侧栏宽度").center();
    h.drag_at(edge, (120., edge.1));
    h.ctx.set_text_scale(TextScale::Fixed(2.));
    h.settle();
    let narrow = folder_link(&h, name).rect();
    let width = h.get(Role::Splitter, "侧栏宽度").center().0;
    assert!(narrow.x < folder_link(&h, "参考").rect().x);
    assert!(narrow.x < wide.x && narrow.right() < width, "{narrow:?}");
    assert!(narrow.w > 2. * h.ctx.theme().font_size, "{narrow:?}");
    h.click_at_and_settle(folder_link(&h, "己").center());
    assert!(h.find(Role::Link, name).is_none());
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn hovered_folders_create_distinct_files_without_toggling_or_overwriting() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("笔记");
    let child = root.join("随记");
    fs::create_dir_all(&child).unwrap();
    fs::write(child.join("未命名.md"), "已有文件").unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.resize(960, 600);
    h.app.sidebar.add_folder(root.clone()).unwrap();
    h.settle();
    let create = "在随记中新建文件";
    assert!(h.find(Role::Button, create).is_none());
    h.hover(Role::Link, "随记");
    h.settle();
    let button = h.get(Role::Button, create).rect();
    assert!(button.x > h.get(Role::Link, "随记").center().0);
    let row = h.get(Role::Link, "随记").rect();
    assert!(button.y >= row.y && button.bottom() <= row.bottom());
    assert!((button.y + button.h / 2. - row.y - row.h / 2.).abs() <= 0.5);
    h.click_and_settle(Role::Button, create);
    let path = child.join("未命名 2.md");
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&path));
    assert!(fs::read(&path).unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(child.join("未命名.md")).unwrap(),
        "已有文件"
    );
    assert_eq!(h.app.tabs.pages.len(), 1);
    folder_link(&h, "未命名 2.md");
    h.type_text("新文档");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(fs::read_to_string(&path).unwrap(), "新文档");
    h.move_to(folder_link(&h, "未命名 2.md").center());
    h.settle();
    assert!(h.find(Role::Button, create).is_none());
    h.hover(Role::Link, "笔记");
    h.settle();
    h.click_and_settle(Role::Button, "在笔记中新建文件");
    assert!(root.join("未命名.md").is_file());
    assert_eq!(h.app.tabs.pages.len(), 2);
    folder_link(&h, "未命名 2.md");
}

#[test]
fn outline_follows_document_and_edits_and_jumps_by_utf8_byte_offset() {
    let first = "# 夜航🌙\n\n正文\n\n## 港口";
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 680);
    h.type_text(first);
    h.shortcut(Shortcut::command('n'));
    h.type_text("# 第二稿");
    h.click(Role::Tab, "大纲");
    h.get(Role::Link, "第二稿");
    h.click(Role::Link, "第二稿");
    h.type_and_settle("新");
    assert!(h.find(Role::Link, "第二稿").is_none());
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    h.click_and_settle(Role::Link, "港口");
    h.type_text("定位");
    assert_eq!(h.app.source(), first.replace("##", "定位##"));
}

#[test]
fn composing_prevents_sidebar_navigation() {
    let dir = tempdir().unwrap();
    let original = dir.path().join("原稿.md");
    fs::write(&original, "旧稿").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(original)));
    h.resize(960, 680);
    h.type_text("草稿");
    h.shortcut(Shortcut::command('n'));
    let id = h.app.tabs.current().id;
    h.compose("mingyue");
    h.click(Role::Tab, "大纲");
    h.click(Role::Link, "原稿.md");
    assert_eq!(h.app.tabs.current().id, id);
    h.type_text("明月");
    assert_eq!(h.app.source(), "明月");
}

#[test]
fn drafts_only_enter_recent_files_after_a_successful_first_save() {
    let dir = tempdir().unwrap();
    let mut h = Harness::new(Fenlune::start(None));
    h.resize(960, 600);
    h.settle();
    let recent = h.get(Role::Button, "最近打开").rect();
    let folders = h.get(Role::Button, "文件夹").rect();
    assert!(recent.bottom() < folders.y);
    assert!(h.all(Role::Link).is_empty());
    h.click(Role::Button, "新建文件");
    assert!(h.all(Role::Link).is_empty());
    h.type_text("随手记");
    h.get(Role::Tab, "未命名");
    assert!(h.all(Role::Link).is_empty());
    h.shortcut(Shortcut::command('s'));
    h.pick_and_settle(vec![]);
    assert!(h.all(Role::Link).is_empty());
    h.shortcut(Shortcut::command('s'));
    h.pick_and_settle(vec![dir.path().join("不存在").join("笔记.md")]);
    h.click_and_settle(Role::Button, "知道了");
    assert!(h.all(Role::Link).is_empty());
    h.shortcut(Shortcut::command('s'));
    h.pick_and_settle(vec![dir.path().join("笔记.md")]);
    assert!(h.find(Role::Link, "未命名").is_none());
    assert_eq!(h.all(Role::Link).len(), 1);
    let saved = h.get(Role::Link, "笔记.md").rect();
    assert!(recent.bottom() <= saved.y && saved.bottom() <= h.get(Role::Button, "文件夹").rect().y);
    h.type_text("。");
    h.shortcut_and_settle(Shortcut::command('n'));
    assert_eq!(h.all(Role::Link).len(), 1);
    assert!(h.find(Role::Link, "未命名").is_none());
    h.click(Role::Link, "笔记.md");
    assert_eq!(h.app.source(), "随手记。");
}

#[test]
fn recent_files_reopen_closed_documents_and_reuse_dirty_tabs_in_open_order() {
    let dir = tempdir().unwrap();
    let one = dir.path().join("甲.md");
    let two = dir.path().join("乙.md");
    fs::write(&one, "旧稿").unwrap();
    fs::write(&two, "第二篇").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(one.clone())));
    h.resize(960, 600);
    h.type_text("编辑");
    let id = h.app.tabs.current().id;
    h.app.open(two.clone());
    h.settle();
    assert!(h.get(Role::Link, "乙.md").rect().y < h.get(Role::Link, "甲.md").rect().y);
    h.shortcut_and_settle(Shortcut::command('w'));
    assert_eq!(h.app.tabs.current().id, id);
    fs::write(&two, "磁盘上的新内容").unwrap();
    h.click_and_settle(Role::Link, "乙.md");
    assert_eq!(h.app.source(), "磁盘上的新内容");
    h.click_and_settle(Role::Link, "甲.md");
    assert_eq!(h.app.tabs.current().id, id);
    assert_eq!(h.app.source(), "编辑旧稿");
    assert_eq!(h.app.tabs.pages.len(), 2);
    assert_eq!(h.all(Role::Link).len(), 2);
    assert!(h.get(Role::Link, "甲.md").rect().y < h.get(Role::Link, "乙.md").rect().y);
    h.shortcut(Shortcut::command('s').shift());
    h.pick_and_settle(vec![dir.path().join("副本.md")]);
    assert!(h.get(Role::Link, "副本.md").rect().y < h.get(Role::Link, "甲.md").rect().y);
    h.click_and_settle(Role::Link, "甲.md");
    assert_eq!(h.app.source(), "旧稿");
}

#[test]
fn first_save_updates_the_open_folder_and_keeps_same_names_distinct() {
    let dir = tempdir().unwrap();
    let folder = dir.path().join("海边");
    fs::create_dir(&folder).unwrap();
    let first = dir.path().join("笔记.md");
    fs::write(&first, "第一篇").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(first)));
    h.resize(960, 600);
    h.app.sidebar.add_folder(folder.clone()).unwrap();
    h.shortcut(Shortcut::command('n'));
    h.type_text("另一篇");
    h.shortcut(Shortcut::command('s'));
    h.pick_and_settle(vec![folder.join("笔记.md")]);
    let top = h.get(Role::Button, "文件夹").rect().y;
    let mut recent: Vec<_> = h
        .all(Role::Link)
        .into_iter()
        .filter(|link| link.rect().bottom() < top)
        .collect();
    recent.sort_by(|a, b| a.rect().y.total_cmp(&b.rect().y));
    assert_eq!(recent.len(), 2);
    let expected = Path::new("海边").join("笔记.md");
    assert_eq!(recent[0].name(), expected.to_str());
    let other = dir.path().file_name().unwrap();
    assert_eq!(recent[1].name(), Path::new(other).join("笔记.md").to_str());
    h.click_at_and_settle(recent[1].center());
    assert_eq!(h.app.source(), "第一篇");
    h.click_at_and_settle(folder_link(&h, "笔记.md").center());
    assert_eq!(h.app.source(), "另一篇");
    assert_eq!(h.app.tabs.pages.len(), 2);
}

#[test]
fn long_recent_list_and_folder_tree_scroll_independently() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("笔记");
    fs::create_dir(&root).unwrap();
    let mut app = Fenlune::start(None);
    for index in 1..=24 {
        let path = dir.path().join(format!("历史 {index:02}.md"));
        fs::write(&path, index.to_string()).unwrap();
        app.open(path);
        app.tabs.close_all();
        fs::write(root.join(format!("文稿 {index:02}.md")), "内容").unwrap();
    }
    app.sidebar.add_folder(root).unwrap();
    let mut h = Harness::new(app);
    h.resize(960, 480);
    h.settle();
    let recent = h.get(Role::Button, "最近打开").rect();
    let folders = h.get(Role::Button, "文件夹").rect();
    let first = h.get(Role::Link, "历史 24.md").rect();
    let root = h.get(Role::Link, "笔记").rect();
    assert!(recent.bottom() <= first.y && first.bottom() < folders.y && folders.bottom() <= root.y);
    h.scroll_at((first.x + 10., first.y + 10.), 0., 1000.);
    h.settle();
    let oldest = h.get(Role::Link, "历史 05.md").center();
    assert!(oldest.1 > recent.bottom() && oldest.1 < folders.y);
    assert_eq!(h.get(Role::Link, "笔记").rect(), root);
    h.scroll_at((root.x + 10., root.y + 10.), 0., 1000.);
    h.settle();
    assert_eq!(h.get(Role::Link, "历史 05.md").center(), oldest);
    let last = h.get(Role::Link, "文稿 24.md").rect();
    assert!(last.y > folders.bottom() && last.bottom() <= 480.);
    h.click_at_and_settle(oldest);
    assert_eq!(h.app.source(), "5");
    assert_eq!(h.get(Role::Link, "历史 05.md").rect().y, first.y);
    assert_eq!(h.get(Role::Link, "文稿 24.md").rect(), last);
}

#[test]
fn restarting_restores_twenty_paths_without_opening_tabs_or_storing_content() {
    let dir = tempdir().unwrap();
    let data = dir.path().join("本机数据");
    let history = data.join("Fenlune/settings.json");
    let mut app = launch(None, Some(data.clone()));
    assert!(!history.exists());
    let mut paths = Vec::new();
    for index in 1..=24 {
        let path = dir.path().join(format!("文稿 {index:02}.md"));
        fs::write(&path, "不写入历史的正文").unwrap();
        app.open(path.clone());
        paths.insert(0, path);
        app.tabs.close_all();
    }
    drop(app);
    paths.truncate(20);
    let stored = fs::read_to_string(&history).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(saved["recent"], serde_json::json!(paths));
    assert!(!stored.contains("不写入历史的正文") && !stored.contains("只在编辑器里的草稿"));

    let mut h = Harness::new(launch(None, Some(data.clone())));
    h.resize(960, 600);
    h.settle();
    assert!(h.app.tabs.current().is_start());
    assert_eq!(h.app.tabs.pages.len(), 1);
    h.click_and_settle(Role::Link, "文稿 23.md");
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&paths[1]));
    paths.swap(0, 1);
    h.shortcut(Shortcut::command('n'));
    h.type_text("只在编辑器里的草稿");
    drop(h);

    let first = paths.remove(9);
    let app = launch(Some(first.clone()), Some(data.clone()));
    paths.insert(0, first);
    assert_eq!(app.sidebar.recent.paths, paths);
    drop(app);
    assert_eq!(launch(None, Some(data)).sidebar.recent.paths, paths);
    let stored = fs::read_to_string(history).unwrap();
    let saved: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(saved["recent"], serde_json::json!(paths));
    assert!(!stored.contains("不写入历史的正文") && !stored.contains("只在编辑器里的草稿"));
}

#[test]
fn unavailable_history_storage_does_not_block_documents() {
    let dir = tempdir().unwrap();
    let blocked = dir.path().join("Fenlune");
    fs::write(&blocked, "已有文件").unwrap();
    let path = dir.path().join("文章.md");
    fs::write(&path, "内容").unwrap();
    let mut h = Harness::new(launch(Some(path.clone()), Some(dir.path().to_owned())));
    h.resize(960, 600);
    h.type_text("新");
    h.shortcut_and_settle(Shortcut::command('s'));
    h.get(Role::Link, "文章.md");
    assert_eq!(fs::read_to_string(path).unwrap(), "新内容");
    assert_eq!(fs::read_to_string(blocked).unwrap(), "已有文件");
}

#[test]
fn outline_filter_reaches_folded_descendants_and_remembers_each_document() {
    let text = "# 大章\n\n## 小节\n\n### 月光 Moon\n\n## 星星\n\n# 尾声";
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(1060, 710);
    h.type_text(text);
    let id = h.app.tabs.current().id;
    let revision = h.app.tabs.current().revision;
    h.click_and_settle(Role::Tab, "大纲");
    h.click_and_settle(Role::Button, "收起 小节 的子标题");
    assert!(h.find(Role::Link, "月光 Moon").is_none());
    h.click_and_settle(Role::Button, "收起 大章 的子标题");
    assert!(h.find(Role::Link, "星星").is_none());
    h.get(Role::Link, "尾声");
    h.click(Role::TextInput, "筛选标题");
    h.compose("yue");
    assert_eq!(h.app.source(), text);
    h.type_and_settle("月光 moon");
    h.get(Role::Link, "月光 Moon");
    assert!(h.find(Role::Link, "尾声").is_none());
    h.shortcut_and_settle(Shortcut::command('n'));
    h.type_and_settle("# 第二篇");
    h.get(Role::Link, "第二篇");
    h.shortcut_and_settle(Shortcut::command(Key::Tab));
    assert_eq!(h.app.tabs.current().id, id);
    h.get(Role::Link, "月光 Moon");
    h.click_and_settle(Role::Button, "清除筛选");
    h.click_and_settle(Role::Button, "展开 大章 的子标题");
    h.get(Role::Link, "星星");
    assert!(h.find(Role::Link, "月光 Moon").is_none());
    assert_eq!(h.app.tabs.current().revision, revision);
    h.click(Role::Button, "展开 小节 的子标题");
    h.click(Role::TextInput, "筛选标题");
    h.type_and_settle("moon");
    h.key_and_settle(Key::Enter);
    h.type_text("跳到");
    assert_eq!(h.app.source(), text.replace("###", "跳到###"));
}

#[test]
fn outline_navigation_restores_the_selection_after_inserting_text_before_it() {
    let text = "第一行\n\n# 甲\n\n要返回的位置。\n\n# 乙\n\n末段";
    let mut h = Harness::new(Fenlune::with_draft());
    h.resize(960, 640);
    h.type_text(text);
    let at = text.find("返回").unwrap();
    h.app
        .tabs
        .current_mut()
        .editor
        .reveal(at + "返回".len()..at);
    h.settle();
    h.click(Role::Tab, "大纲");
    h.click_and_settle(Role::Link, "乙");
    h.shortcut(Shortcut::command(Key::Home));
    h.type_and_settle("插入🌙\n\n");
    let revision = h.app.tabs.current().revision;
    h.shortcut_and_settle(Shortcut::new(Key::Left).alt());
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some("返回"));
    h.click_and_settle(Role::Button, "更多操作");
    h.click_and_settle(Role::Button, "前进");
    assert_eq!(h.app.tabs.current().revision, revision);
    h.type_text("首行");
    assert_eq!(h.app.source(), format!("插入🌙\n\n首行{text}"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), format!("插入🌙\n\n{text}"));
}
