use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use cpui::Ui;
use pulldown_cmark::{Event, Tag, TagEnd};

use crate::document::images;
use crate::file;
use crate::reader::links::{Reference, References};
use crate::reader::{events, links, outline};
use crate::style::{Palette, popup, tooltip};
use crate::workflow::files::close_button;
use crate::workflow::links::{Destination, destination, document_path};

use super::Control;

pub(super) const DIALOG: &str = "check-document";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    Heading,
    Image,
    Document,
    Link,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Heading => "标题",
            Self::Image => "图片",
            Self::Document => "文稿",
            Self::Link => "链接",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Available,
    Missing,
    Denied,
    Invalid,
    NoBase,
    Unchecked,
    Unreadable,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Available => "可用",
            Self::Missing => "未找到",
            Self::Denied => "无权读取",
            Self::Invalid => "格式不支持或内容损坏",
            Self::NoBase => "需先保存文稿",
            Self::Unchecked => "未检查",
            Self::Unreadable => "无法读取",
        }
    }

    fn group(self) -> usize {
        match self {
            Self::Available => 2,
            Self::Unchecked => 1,
            _ => 0,
        }
    }
}

impl From<io::Error> for State {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => Self::Missing,
            io::ErrorKind::PermissionDenied => Self::Denied,
            io::ErrorKind::InvalidData => Self::Invalid,
            _ => Self::Unreadable,
        }
    }
}

struct Item {
    span: Range<usize>,
    line: usize,
    kind: Kind,
    state: State,
    label: String,
}

pub(crate) struct Report {
    items: Vec<Item>,
    summary: String,
}

#[derive(Default)]
struct Checks {
    anchors: Option<HashSet<String>>,
    files: HashMap<(Kind, PathBuf), State>,
}

fn verify(path: &Path, kind: Kind) -> io::Result<State> {
    if !file::local_reference(path)? {
        return Ok(State::Unchecked);
    }
    match kind {
        Kind::Image => drop(images::try_load(path)?),
        Kind::Document => drop(File::open(path)?),
        _ => return Ok(State::Unchecked),
    }
    Ok(State::Available)
}

impl Checks {
    fn local(&mut self, kind: Kind, path: PathBuf) -> State {
        let key = std::path::absolute(&path).unwrap_or(path);
        *self
            .files
            .entry((kind, key))
            .or_insert_with_key(|(kind, path)| verify(path, *kind).unwrap_or_else(State::from))
    }

    fn heading(&mut self, source: &str, section: &str) -> State {
        let ids = self
            .anchors
            .get_or_insert_with(|| links::anchors(&outline(source)).map(|(_, id)| id).collect());
        if links::fragment(section).is_some_and(|target| ids.contains(&target)) {
            State::Available
        } else {
            State::Missing
        }
    }

    fn link(&mut self, source: &str, note: Option<&Path>, address: &str) -> (Kind, State) {
        match destination(address, note) {
            Ok(Destination::Heading(section)) => (Kind::Heading, self.heading(source, &section)),
            Ok(Destination::Document(path, _)) => {
                (Kind::Document, self.local(Kind::Document, path))
            }
            Err(_)
                if note.is_none()
                    && images::decoded_path(address)
                        .is_some_and(|path| path.is_relative() && document_path(&path)) =>
            {
                (Kind::Document, State::NoBase)
            }
            _ => (Kind::Link, State::Unchecked),
        }
    }

    fn image(&mut self, note: Option<&Path>, address: &str) -> State {
        if let Some(path) = images::resolve(note, address) {
            self.local(Kind::Image, path)
        } else if note.is_none()
            && images::decoded_path(address).is_some_and(|path| path.is_relative())
        {
            State::NoBase
        } else {
            State::Unchecked
        }
    }
}

fn references(source: &str, control: &Control) -> Result<References, String> {
    let mut result = Vec::new();
    let mut inline = Vec::new();
    let mut depth = 0;
    let mut nested = 0;
    for (event, span) in events(source) {
        control.check()?;
        if !inline.is_empty() && !crate::reader::is_inline(&event) {
            if !matches!(event, Event::End(TagEnd::TableCell)) {
                links::inline_targets(source, &inline, &mut result);
            }
            inline.clear();
        }
        match event {
            Event::Start(Tag::Item | Tag::BlockQuote(_)) => nested += 1,
            Event::End(TagEnd::Item | TagEnd::BlockQuote(_)) => nested -= 1,
            Event::Start(Tag::HtmlBlock) if nested == 0 => {
                links::block_targets(source, span, &mut result);
            }
            Event::InlineHtml(_) if depth == 0 => inline.push(span),
            Event::Start(Tag::Image { dest_url, .. }) => {
                depth += 1;
                if depth == 1 {
                    result.push((span, Reference::Image(dest_url.into_string())));
                }
            }
            Event::End(TagEnd::Image) => depth -= 1,
            Event::Start(Tag::Link { dest_url, .. }) if depth == 0 => {
                result.push((span, Reference::Link(dest_url.into_string())));
            }
            _ => {}
        }
    }
    result.sort_by_key(|(span, _)| span.start);
    Ok(result)
}

impl Report {
    pub(super) fn scan(
        source: &str,
        note: Option<&Path>,
        control: &Control,
    ) -> Result<Self, String> {
        let mut checks = Checks::default();
        let mut items = Vec::new();
        let mut last = 0;
        let mut line = 1;
        for (span, reference) in references(source, control)? {
            control.check()?;
            let (kind, state, target) = match reference {
                Reference::Image(dest_url) => {
                    (Kind::Image, checks.image(note, &dest_url), dest_url)
                }
                Reference::Link(dest_url) => {
                    let (kind, state) = checks.link(source, note, &dest_url);
                    (kind, state, dest_url)
                }
            };
            // 同一路径只访问一次，重复引用仍各自提供行号和定位入口。
            line += source[last..span.start]
                .bytes()
                .filter(|&ch| ch == b'\n')
                .count();
            last = span.start;
            let label = if matches!(state, State::Unchecked) {
                if images::remote_url(&target).is_some() {
                    "网络地址".to_owned()
                } else {
                    "外部或不支持的地址".to_owned()
                }
            } else {
                target
                    .split('?')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(200)
                    .collect()
            };
            items.push(Item {
                span,
                line,
                kind,
                state,
                label,
            });
        }
        items.sort_by_key(|item| item.state.group());
        let problems = items.partition_point(|item| item.state.group() == 0);
        let available = items.len() - items.partition_point(|item| item.state.group() < 2);
        let summary = if items.is_empty() {
            "没有可检查的图片或链接".to_owned()
        } else {
            format!(
                "问题 {problems} · 未检查 {} · 可用 {available}",
                items.len() - problems - available
            )
        };
        Ok(Self { items, summary })
    }

    pub(super) fn show(&self, ui: &mut Ui<'_>) -> Option<Choice> {
        if !ui.is_dialog_open(DIALOG) {
            ui.open_dialog(DIALOG);
        }
        let scale = ui.theme().text_scale;
        let extra = (scale - 1.).max(0.);
        let row = 56. + 34. * extra;
        let height = (ui.window_size().1 - 148. - 52. * extra).clamp(row, 440.);
        popup::dialog(ui, DIALOG, "检查当前文稿")
            .children(|ui| {
                if close_button(ui, "关闭检查结果") {
                    return Some(Choice::Close);
                }
                let summary = ui.text(&self.summary).w_fill().truncate().response();
                tooltip(ui, &summary, &self.summary);
                let mut action = None;
                if !self.items.is_empty() {
                    ui.list(self.items.len())
                        .h(height.min(self.items.len() as f32 * row))
                        .row_height(row)
                        .show(|ui, i| {
                            let item = &self.items[i];
                            if item.row(ui) {
                                action = Some(Choice::Go(item.span.clone()));
                            }
                        });
                }
                action
            })
            .flatten()
    }
}

pub(super) enum Choice {
    Close,
    Go(Range<usize>),
}

impl Item {
    fn row(&self, ui: &mut Ui<'_>) -> bool {
        let colors = Palette::get(ui);
        ui.column().fill().children(|ui| {
            ui.row().w_fill().h(1).bg(colors.line);
            ui.row().fill().pr(8).gap(8).items_center().children(|ui| {
                ui.column().w_fill().gap(3).children(|ui| {
                    let name = format!(
                        "第 {} 行 · {} · {}",
                        self.line,
                        self.kind.name(),
                        self.state.label()
                    );
                    let status = ui.text(&name).w_fill().font_medium().truncate().response();
                    tooltip(ui, &status, &name);
                    let label = ui
                        .text(&self.label)
                        .w_fill()
                        .muted()
                        .text_size(12)
                        .truncate()
                        .response();
                    tooltip(ui, &label, &self.label);
                });
                ui.button("定位")
                    .aria_label(format_args!(
                        "定位第 {} 行的{} · {}",
                        self.line,
                        self.kind.name(),
                        self.label
                    ))
                    .small()
                    .outline()
                    .clicked()
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io;
    use std::net::TcpListener;

    use cpui::{Bitmap, ClipboardImage};
    use tempfile::tempdir;

    use super::{Checks, Control, Kind, Report, State};

    #[test]
    fn html_checks_cover_image_links_and_theme_sources_but_skip_literal_examples() {
        let dir = tempdir().unwrap();
        let note = dir.path().join("文稿.md");
        let input = concat!(
            "<h1>标题</h1>\n\n",
            "<p><a href='#标题'><img src='missing.svg'></a></p>\n\n",
            "<picture>\n<source media='(prefers-color-scheme: dark)' srcset='night.png'>\n",
            "<img src='day.png'>\n</picture>\n\n",
            "正文 <a href='second.md'>下一页</a>\n\n",
            "<script><img src='private.png'></script>"
        );
        let report = Report::scan(input, Some(&note), &Control::default()).unwrap();
        assert_eq!(report.items.len(), 5);
        assert!(
            report
                .items
                .iter()
                .any(|i| i.kind == Kind::Heading && i.state == State::Available)
        );
        assert_eq!(
            report
                .items
                .iter()
                .filter(|i| i.state == State::Missing)
                .count(),
            4
        );
        assert!(
            report
                .items
                .iter()
                .any(|i| i.label == "missing.svg" && i.line == 3)
        );
    }

    #[test]
    fn each_reference_keeps_its_location_but_a_shared_file_is_only_read_once() {
        let dir = tempdir().unwrap();
        let note = dir.path().join("文稿.md");
        let target = dir.path().join("另一 篇.md");
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let host = server.local_addr().unwrap();
        fs::write(&target, "[不要检查](嵌套文件.md)").unwrap();
        fs::write(dir.path().join("记录.TXT"), "只读").unwrap();
        let image = dir.path().join("海.png");
        let bitmap = Bitmap::from_rgba(1, 1, vec![1, 2, 3, 255]).unwrap();
        fs::write(&image, ClipboardImage::from_bitmap(&bitmap).unwrap().png()).unwrap();
        fs::write(dir.path().join("坏图.png"), "无效内容").unwrap();
        let raw = format!(
            "# 晚风\n\n## 晚风\n\n[晚风](#%E6%99%9A%E9%A3%8E-1)\n\n[无](#晚风-2)\n\n[一](另一%20篇.md#序)\n[二](./另一%20篇.md)\n[三](记录.TXT)\n\n![海|300](海.png)\n\n![坏图](坏图.png)\n\n![无](找不到.png)\n\n[外](http://{host}/a?private=123)\n\n![远](http://{host}/b)\n\n[共享](//example.test/share/a.md)\n\n[外部](程序.exe)\n\n`[例](x.md)`\n\n~~~md\n![示例](x.png)\n~~~"
        );
        let report = Report::scan(&raw, Some(&note), &Control::default()).unwrap();
        assert_eq!(report.items.len(), 12);
        for (where_, expected) in [
            ("[晚风]", State::Available),
            ("[无]", State::Missing),
            ("[一]", State::Available),
            ("[二]", State::Available),
            ("[三]", State::Available),
            ("![海|300]", State::Available),
            ("![坏图]", State::Invalid),
            ("![无]", State::Missing),
            ("[外]", State::Unchecked),
            ("![远]", State::Unchecked),
            ("[共享]", State::Unchecked),
            ("[外部]", State::Unchecked),
        ] {
            let item = report
                .items
                .iter()
                .find(|it| raw[it.span.clone()].starts_with(where_))
                .unwrap();
            assert_eq!(item.state, expected, "{where_}");
            assert!(!item.label.contains("private"));
            assert_eq!(item.line, 1 + raw[..item.span.start].matches('\n').count());
        }
        assert_eq!(report.items[0].state, State::Missing);
        let mut cache = Checks::default();
        assert_eq!(cache.local(Kind::Image, image.clone()), State::Available);
        fs::write(&image, "改成无效内容").unwrap();
        assert_eq!(cache.local(Kind::Image, image.clone()), State::Available);
        assert_eq!(cache.files.len(), 1);
        assert_eq!(Checks::default().local(Kind::Image, image), State::Invalid);
        assert_eq!(
            server.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            fs::read_to_string(target).unwrap(),
            "[不要检查](嵌套文件.md)"
        );
    }

    #[test]
    fn drafts_distinguish_missing_base_external_and_missing_anchors() {
        let raw = "[文件](未命名.md) ![示例](文稿.png) [标题](#未知) [网页](https://example.test) [软件](工具.exe)";
        let signal = Control::default();
        let report = Report::scan(raw, None, &signal).unwrap();
        let count = |s| report.items.iter().filter(|it| it.state == s).count();
        assert_eq!(count(State::NoBase), 2);
        assert_eq!(count(State::Unchecked), 2);
        assert_eq!(count(State::Missing), 1);
        assert_eq!(
            State::from(io::Error::from(io::ErrorKind::PermissionDenied)),
            State::Denied
        );
        signal.cancel();
        assert!(Report::scan(raw, None, &signal).is_err());
    }
}
