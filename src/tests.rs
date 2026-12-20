use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cpui::{App, Key, Shortcut, Window};
use cpui_test::{Element, Harness, Role};
use tempfile::tempdir;

use super::Fenlune;
use crate::editor::View;
use crate::workflow::Flow;

mod conflict;
mod drops;
mod longform;
mod motion;
mod popup;
mod tabs;
mod titles;
mod views;
mod welcome;

// 检查重绘后的界面时才等待稳定。同帧输入、剪贴板和焦点交接仍直接检查原始帧。
pub(crate) trait SettledInput {
    #[track_caller]
    fn click_and_settle(&mut self, role: Role, name: &str);
    #[track_caller]
    fn key_and_settle(&mut self, key: Key);
    #[track_caller]
    fn shortcut_and_settle(&mut self, shortcut: Shortcut);
    #[track_caller]
    fn type_and_settle(&mut self, text: &str);
    #[track_caller]
    fn click_at_and_settle(&mut self, point: (f32, f32));
    #[track_caller]
    fn pick_and_settle(&mut self, paths: Vec<PathBuf>);
}

impl<A: App> SettledInput for Harness<A> {
    fn click_and_settle(&mut self, role: Role, name: &str) {
        self.click(role, name);
        self.settle();
    }

    fn key_and_settle(&mut self, key: Key) {
        self.key(key);
        self.settle();
    }

    fn shortcut_and_settle(&mut self, shortcut: Shortcut) {
        self.shortcut(shortcut);
        self.settle();
    }

    fn type_and_settle(&mut self, text: &str) {
        self.type_text(text);
        self.settle();
    }

    fn click_at_and_settle(&mut self, point: (f32, f32)) {
        self.click_at(point);
        self.settle();
    }

    fn pick_and_settle(&mut self, paths: Vec<PathBuf>) {
        choose_path(self, paths);
        self.settle();
    }
}

impl View {
    pub(crate) const EDITABLE: [Self; 3] = [Self::Live, Self::Source, Self::Split];
}

impl Fenlune {
    pub(crate) fn with_draft() -> Self {
        let mut app = Self::default();
        app.tabs.new_draft();
        app
    }

    pub(crate) fn with_draft_in(view: View) -> Self {
        let mut app = Self::with_draft();
        app.tabs.current_mut().editor.view = view;
        app
    }

    pub(crate) fn source(&self) -> &str {
        &self.tabs.current().document.source
    }
}

pub(crate) fn draft(source: &str) -> Harness<Fenlune> {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_and_settle(source);
    h
}

pub(crate) fn wait_for_delivery(h: &mut Harness<Fenlune>) {
    let limit = Instant::now() + Duration::from_secs(12);
    while h.app.delivery.busy() {
        assert!(Instant::now() < limit, "等待文稿任务超时");
        h.frame();
        std::thread::yield_now();
    }
    h.settle();
}

pub(crate) fn change_body_size(h: &mut Harness<Fenlune>, steps: i32) {
    let windows = h.click(Role::Button, "设置").open_windows;
    let id = Window::named("settings");
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].0, id);
    // 两个原生窗口各有焦点、布局和输入队列，只有应用状态共享。
    let mut settings = Harness::new(Fenlune::default());
    settings.ctx.set_windows(id, &[Window::MAIN, id]);
    std::mem::swap(&mut settings.app, &mut h.app);
    settings.settle();
    let slider = settings.get(Role::Slider, "正文字号");
    let current = slider.node.numeric_value().unwrap() as i32;
    let rect = slider.rect();
    settings.click_at((
        rect.x + 8. + (rect.w - 16.) * (current + steps - 12) as f32 / 12.,
        slider.center().1,
    ));
    settings.settle();
    assert_eq!(
        settings.get(Role::Slider, "正文字号").node.numeric_value(),
        Some((current + steps) as f64)
    );
    assert!(settings.key(Key::Escape).request_close);
    assert!(settings.app.close_requested(id));
    std::mem::swap(&mut settings.app, &mut h.app);
    h.settle();
}

pub(crate) fn folder_link(h: &Harness<Fenlune>, name: &str) -> Element {
    let top = h.get(Role::Button, "文件夹").rect().bottom();
    h.all(Role::Link)
        .into_iter()
        .find(|link| link.name() == Some(name) && link.rect().y >= top)
        .unwrap_or_else(|| panic!("目录中没有 {name}"))
}

pub(crate) fn select_view(h: &mut Harness<Fenlune>, label: &str) {
    h.click(Role::Button, "更多操作");
    h.click_and_settle(Role::MenuItemCheckBox, label);
}

#[test]
fn composition_stays_in_source_until_committed() {
    let mut harness = Harness::new(Fenlune::with_draft());
    select_view(&mut harness, "源码视图");
    let composing = harness.compose("yueguang");
    assert!(composing.ime && composing.ime_area.is_some());
    harness.shortcut(Shortcut::command('e'));
    assert_eq!(harness.app.tabs.current().editor.view, View::Source);
    assert!(harness.app.source().is_empty());

    harness.type_text("月光");
    harness.key(Key::Enter);
    harness.type_text("Moon 🌙");
    assert_eq!(harness.app.source(), "月光\nMoon 🌙");
}

#[test]
fn read_only_round_trip_keeps_unicode_selection_and_undo_history() {
    let mut harness = Harness::new(Fenlune::with_draft());
    select_view(&mut harness, "源码视图");
    harness.type_text("Moon 月光🌙");
    harness.shortcut(Shortcut::new(Key::Left).shift());
    harness.shortcut(Shortcut::new(Key::Left).shift());
    harness.shortcut(Shortcut::command('e'));
    harness.type_text("禁止写入");
    harness.key(Key::Backspace);
    assert_eq!(harness.app.source(), "Moon 月光🌙");

    harness.shortcut(Shortcut::command('e'));
    assert_eq!(harness.key(Key::Copy).clipboard.as_deref(), Some("光🌙"));
    harness.key(Key::Undo);
    assert!(harness.app.source().is_empty());
    harness.key(Key::Redo);
    assert_eq!(harness.app.source(), "Moon 月光🌙");
}

#[test]
fn resizing_and_clicking_back_to_source_restore_typing() {
    let mut harness = Harness::new(Fenlune::with_draft());
    select_view(&mut harness, "源码视图");
    harness.type_text("第一行");
    let role = Role::MultilineTextInput;
    let before = harness.get(role, "Markdown 源码").rect();
    harness.click(Role::Button, "阅读视图");
    assert_eq!(harness.app.tabs.current().editor.view, View::Read);
    harness.resize(400, 280);
    assert!(harness.find(role, "Markdown 源码").is_none());
    select_view(&mut harness, "源码视图");
    let after = harness.get(role, "Markdown 源码").rect();
    assert!(after.w < before.w && after.h < before.h);
    harness.key(Key::Enter);
    harness.type_text("第二行");
    assert_eq!(harness.app.source(), "第一行\n第二行");
}

#[track_caller]
pub(crate) fn prompt_on_quit(h: &mut Harness<Fenlune>) {
    assert!(!h.app.close_requested(Window::MAIN));
    h.settle();
    assert!(matches!(h.app.flow, Flow::Unsaved(_)));
}

#[track_caller]
pub(crate) fn choose_path(h: &mut Harness<impl App>, paths: Vec<PathBuf>) {
    let id = h
        .output()
        .file_dialog
        .as_ref()
        .expect("应等待用户选择路径")
        .0;
    h.ctx.input.file_dialog = Some((id, paths));
    h.frame();
}

#[test]
fn cancelling_close_or_its_save_picker_keeps_the_draft() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("未命名草稿");
    prompt_on_quit(&mut h);
    h.click(Role::Button, "取消");
    assert!(matches!(h.app.flow, Flow::Idle));
    prompt_on_quit(&mut h);
    h.click(Role::Button, "保存");
    choose_path(&mut h, vec![]);
    assert!(!h.output().close_window);
    assert_eq!(h.app.source(), "未命名草稿");
    assert!(h.app.tabs.current().document.dirty());
    assert!(h.app.tabs.current().document.path.is_none());
}

#[test]
fn bad_open_preserves_the_draft_without_prompting_to_discard() {
    let dir = tempdir().unwrap();
    let bad = dir.path().join("无效.md");
    fs::write(&bad, [0xff]).unwrap();
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("保留原文");
    h.shortcut(Shortcut::command('o'));
    h.pick_and_settle(vec![bad]);
    assert_eq!(h.app.tabs.pages.len(), 1);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.source(), "保留原文");
    assert!(h.app.tabs.current().document.dirty());
}

#[test]
fn save_then_new_writes_once_and_does_not_carry_undo_across_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("月光 草稿.md");
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("旧稿");
    h.shortcut(Shortcut::command('s'));
    choose_path(&mut h, vec![path.clone()]);
    h.shortcut_and_settle(Shortcut::command('n'));
    h.key(Key::Undo);
    assert_eq!(fs::read_to_string(path).unwrap(), "旧稿");
    assert!(h.app.source().is_empty());
    assert!(!h.app.tabs.current().document.dirty());
    assert!(h.app.tabs.current().document.path.is_none());
}

#[test]
fn external_change_blocks_save_before_close_until_a_copy_succeeds() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("已有文件.md");
    let copy = dir.path().join("副本.md");
    fs::write(&path, "原文").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.type_text("编辑");
    let local = h.app.source().to_owned();
    fs::write(&path, "外部更新").unwrap();
    prompt_on_quit(&mut h);
    h.click_and_settle(Role::Button, "保存");
    assert!(!h.output().close_window);
    assert!(h.app.tabs.current().document.dirty());
    h.click(Role::Button, "另存为…");
    choose_path(&mut h, vec![copy.clone()]);
    assert!(h.output().close_window);
    assert_eq!(fs::read_to_string(path).unwrap(), "外部更新");
    assert_eq!(fs::read_to_string(copy).unwrap(), local);
}

#[test]
fn mixed_endings_need_explicit_confirmation_and_undo_clears_dirty() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("混合.md");
    fs::write(&path, "甲\r\n乙\n").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.settle();
    h.click_and_settle(Role::Button, "知道了");
    h.type_text("丙");
    h.shortcut_and_settle(Shortcut::command('s'));
    h.key(Key::Escape);
    assert_eq!(fs::read_to_string(&path).unwrap(), "甲\r\n乙\n");
    h.settle();
    h.key(Key::Undo);
    assert!(!h.app.tabs.current().document.dirty());
    h.key(Key::Redo);
    h.shortcut_and_settle(Shortcut::command('s'));
    h.click(Role::Button, "统一并保存");
    let saved = fs::read_to_string(path).unwrap();
    assert!(!saved.contains('\r') && saved.contains('丙'));
    assert_eq!(saved, h.app.source());
    assert!(!h.app.close_requested(Window::MAIN));
    h.frame();
    assert!(h.output().close_window);
}

#[test]
fn reading_uses_unsaved_markdown_and_does_not_rewrite_the_file() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("中文 标题.md");
    let original = "# 草稿\r\n\r\n- 任务\r\n  - **子任务**";
    fs::write(&path, original).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    select_view(&mut h, "源码视图");
    h.key(Key::End);
    h.type_text(" 🌙");
    h.key(Key::SelectAll);
    let edited = "# 草稿 🌙\n\n- 任务\n  - **子任务**\n\n~~~rust\nlet a = 1;";
    h.type_text(edited);
    for width in [900, 440, 1150] {
        h.shortcut(Shortcut::command('e'));
        h.resize(width, 500);
        h.get(Role::Label, "草稿 🌙");
        h.get(Role::Label, "子任务");
        h.get(Role::Label, "let a = 1;");
        h.key(Key::Delete);
        select_view(&mut h, "源码视图");
        assert_eq!(h.app.source(), edited);
        assert!(h.app.tabs.current().document.dirty());
    }
    h.key(Key::SelectAll);
    h.type_text("## 再次编辑");
    h.shortcut(Shortcut::command('e'));
    h.get(Role::Label, "再次编辑");
    assert!(h.find(Role::Label, "子任务").is_none());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn reading_reveals_the_caret_paragraph_and_preserves_the_source_selection() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    let source = (0..120)
        .map(|i| format!("行 {i} 月光\n\n"))
        .collect::<String>();
    h.type_text(&source);
    h.key(Key::Up);
    h.key(Key::Up);
    h.key(Key::End);
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.scroll_at((300.0, 260.0), 0.0, -16.0);
    h.settle();
    let copied = h.key(Key::Copy);
    let original_y = copied.ime_area.expect("源码光标可见").y;
    let before = copied.clipboard;
    assert_eq!(before.as_deref(), Some("光"));
    h.shortcut_and_settle(Shortcut::command('e'));
    let row = h.get(Role::Label, "行 119 月光").rect();
    assert!(row.y > 40.0 && row.y + row.h < 580.0, "{row:?}");
    h.scroll_at((300.0, 260.0), 0.0, -360.0);
    select_view(&mut h, "源码视图");
    let restored = h.key(Key::Copy);
    assert_eq!(restored.clipboard, before);
    let restored_y = restored.ime_area.expect("源码光标应恢复").y;
    assert!(
        (restored_y - original_y).abs() < 1.,
        "{original_y} -> {restored_y}"
    );
    assert_eq!(h.app.source(), source);
}

#[test]
fn live_heading_keeps_ime_preedit_out_of_saved_markdown() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("即时.md");
    fs::write(&path, "# 草稿\r\n\r\n**正文**").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path.clone())));
    h.key(Key::End);
    h.get(Role::Label, "正文");
    h.get(Role::MultilineTextInput, "当前段落");
    let frame = h.compose("yueguang");
    assert!(frame.ime && frame.ime_area.is_some());
    h.shortcut(Shortcut::command('e'));
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert!(!h.app.tabs.current().document.dirty());
    h.type_text("月光🌙");
    assert_eq!(h.app.source(), "# 草稿月光🌙\n\n**正文**");
    h.shortcut(Shortcut::command('s'));
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "# 草稿月光🌙\r\n\r\n**正文**"
    );
    h.shortcut(Shortcut::command('e'));
    h.get(Role::Label, "草稿月光🌙");
    h.shortcut(Shortcut::command('e'));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "# 草稿\n\n**正文**");
    h.key(Key::Redo);
    assert!(!h.app.tabs.current().document.dirty());
}

#[test]
fn live_nested_list_and_previous_paragraph_share_one_undo_stack() {
    let mut h = Harness::new(Fenlune::with_draft());
    let original = "# 标题\n\n- 父项\n  - **子项**\n\n末尾";
    h.type_text(original);
    h.type_text("。");
    h.click(Role::Label, "子项");
    h.key(Key::End);
    h.type_text("🌙");
    assert_eq!(h.app.source(), "# 标题\n\n- 父项\n  - **子项**🌙\n\n末尾。");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), format!("{original}。"));
    h.key(Key::Undo);
    assert_eq!(h.app.source(), original);
    h.key(Key::Redo);
    h.key(Key::Redo);
    assert_eq!(h.app.source(), "# 标题\n\n- 父项\n  - **子项**🌙\n\n末尾。");
    select_view(&mut h, "源码视图");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), format!("{original}。"));
}

#[test]
fn live_cross_block_selection_keeps_the_view_and_all_source_bytes() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    let source = "中文🌙\n\n## 标题";
    h.type_text(source);
    h.key(Key::SelectAll);
    select_view(&mut h, "源码视图");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.get(Role::Label, "标题");
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    h.key_and_settle(Key::Right);
    h.hold_shift(true);
    let first = h.get(Role::Label, "中文🌙").rect();
    h.click_at((first.x + 1., first.y + 5.));
    h.hold_shift(false);
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    assert_eq!(h.app.source(), source);
}

#[test]
fn live_fence_edits_only_its_own_source_without_roundtripping_rendered_text() {
    let mut h = Harness::new(Fenlune::with_draft());
    select_view(&mut h, "源码视图");
    let source = "正文\n\n~~~html\n<a href='x'>";
    h.type_text(source);
    select_view(&mut h, "源码视图");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.get(Role::Label, "正文");
    assert_eq!(
        h.get(Role::MultilineTextInput, "当前段落").node.value(),
        Some("~~~html\n<a href='x'>")
    );
    h.type_text("继续写");
    assert_eq!(h.app.source(), format!("{source}继续写"));
}

#[test]
fn live_blank_lines_and_character_edits_do_not_split_unicode() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("月亮🌙");
    h.key(Key::Backspace);
    h.type_text("🌜");
    h.key(Key::Enter);
    h.key(Key::Enter);
    h.type_text("第二段");
    h.get(Role::Label, "月亮🌜");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    h.shortcut(Shortcut::new(Key::Left).shift());
    h.type_text("行");
    assert_eq!(h.app.source(), "月亮🌜\n\n第二行");
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "月亮🌜\n\n第二段");
}

#[test]
fn drag_to_another_block_selects_source_up_to_the_destination() {
    let mut h = Harness::new(Fenlune::with_draft());
    let source = "前文\n\n第二段";
    h.type_text(source);
    let active = h.get(Role::MultilineTextInput, "当前段落").rect();
    let target = h.get(Role::Label, "前文").rect();
    h.drag_at(
        (active.x + active.w - 20., active.y + active.h / 2.),
        (target.x + 5., target.y + 5.),
    );
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    assert_eq!(h.key(Key::Copy).clipboard.as_deref(), Some(source));
    h.click(Role::Label, "未保存");
    assert!(!h.output().ime);
    h.key(Key::Delete);
    assert_eq!(h.app.source(), source);
}

#[test]
fn save_as_keeps_the_original_path_until_the_copy_is_written() {
    let dir = tempdir().unwrap();
    let original = dir.path().join("书稿.md");
    let copy = dir.path().join("新 稿.md");
    fs::write(&original, "初稿").unwrap();
    let mut h = Harness::new(Fenlune::start(Some(original.clone())));
    h.key(Key::End);
    h.type_text("修订");
    let save_as = Shortcut::command('s').shift();
    h.shortcut(save_as);
    choose_path(&mut h, vec![]);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&original));
    h.shortcut(save_as);
    choose_path(&mut h, vec![dir.path().join("不存在").join("新稿.md")]);
    assert!(matches!(h.app.flow, Flow::Notice(_)));
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&original));
    assert!(h.app.tabs.current().document.dirty());
    h.settle();
    h.click_and_settle(Role::Button, "知道了");
    h.shortcut(save_as);
    choose_path(&mut h, vec![copy.clone()]);
    assert_eq!(h.app.tabs.current().document.path.as_ref(), Some(&copy));
    assert!(!h.app.tabs.current().document.dirty());
    assert_eq!(fs::read_to_string(copy).unwrap(), "初稿修订");
    assert_eq!(fs::read_to_string(original).unwrap(), "初稿");
}

#[test]
fn live_edit_far_from_the_original_caret_returns_to_the_new_line() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("散文.md");
    let source = (0..120)
        .map(|i| format!("行 {i} 月光"))
        .collect::<Vec<_>>()
        .join("\n\n");
    fs::write(&path, &source).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path)));
    h.scroll_at((300.0, 260.0), 0.0, 12000.0);
    h.settle();
    h.click(Role::Label, "行 119 月光");
    h.key(Key::End);
    h.type_text("。");
    assert_eq!(h.app.source(), format!("{source}。"));
    h.shortcut_and_settle(Shortcut::command('e'));
    h.shortcut_and_settle(Shortcut::command('e'));
    let caret = h.output().ime_area.expect("光标应在刚编辑的末段");
    assert!(caret.y > 40.0 && caret.y + caret.h < 580.0, "{caret:?}");
    h.type_text("🌙");
    assert_eq!(h.app.source(), format!("{source}。🌙"));
}

#[test]
fn unfocused_live_field_does_not_receive_destructive_keys() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("保留原稿");
    h.click(Role::Label, "未保存");
    assert!(!h.output().ime);
    h.key(Key::Backspace);
    assert_eq!(h.app.source(), "保留原稿");
}

#[test]
fn inserting_many_paragraphs_keeps_the_last_one_editable() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("新稿");
    let pages = "\n\n一段中文文字".repeat(80);
    h.type_and_settle(&pages);
    h.type_text("🌙");
    assert_eq!(h.app.source(), format!("新稿{pages}🌙"));
}

#[test]
fn confirmation_protects_the_current_paragraph_from_editor_shortcuts() {
    let mut h = Harness::new(Fenlune::with_draft());
    h.type_text("书稿");
    h.shortcut_and_settle(Shortcut::command('w'));
    h.key(Key::Backspace);
    h.key(Key::Undo);
    assert_eq!(h.app.source(), "书稿");
    h.click_and_settle(Role::Button, "取消");
    assert_eq!(h.app.source(), "书稿");
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
}

#[test]
fn dragging_from_a_heading_into_the_next_paragraph_leaves_later_blocks_untouched() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("标题.md");
    let source = "# 月光笔记\n\n第一段 **重点**\n\n> 引文";
    fs::write(&path, source).unwrap();
    let mut h = Harness::new(Fenlune::start(Some(path)));
    h.key(Key::End);
    let heading = h.get(Role::MultilineTextInput, "当前段落").rect();
    let target = h.get(Role::Label, "第一段 重点").rect();
    h.drag_at(
        (heading.x + 14., heading.y + heading.h / 2.),
        (target.x + 32., target.y + target.h / 2.),
    );
    assert_eq!(h.app.tabs.current().editor.view, View::Live);
    let selected = h.key(Key::Copy).clipboard.unwrap();
    assert!(selected.ends_with("月光笔记\n\n第一"), "{selected}");
    assert_eq!(h.app.source(), source);
    assert!(!h.app.tabs.current().document.dirty());
}
