use std::collections::BTreeSet;
use std::path::{Path, absolute};

use pdf_writer::types::TextRenderingMode;
use pdf_writer::{Content, Pdf, Rect, Ref, Str};

use crate::file;

use self::fonts::Fonts;
use super::{Block, Body, Reader};

#[path = "pdf/fonts.rs"]
mod fonts;
#[cfg(test)]
#[path = "pdf/tests.rs"]
mod tests;

const WIDTH: f32 = 595.;
const HEIGHT: f32 = 842.;
const MARGIN: f32 = 54.;

pub(crate) fn export(source: &str, path: &Path) -> Result<(), String> {
    let path = absolute(path).map_err(|e| e.to_string())?;
    let target = file::resolve(&path).map_err(|e| e.to_string())?;
    for name in [&path, &target] {
        if !name
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
            || name
                .file_name()
                .is_some_and(|name| name.as_encoded_bytes().contains(&b':'))
        {
            return Err("请选择扩展名为 .pdf 的文件。".into());
        }
    }
    let original = match file::Snapshot::read(&target) {
        Ok(snapshot) => Some(snapshot),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let bytes = render(source)?;
    if original.is_none() && target.try_exists().map_err(|e| e.to_string())? {
        return Err("导出期间已创建同名文件，请选择其他路径。".into());
    }
    file::write(target, bytes, original.as_ref())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Format {
    bold: bool,
    italic: bool,
}

#[derive(Clone, Copy)]
struct Letter {
    ch: char,
    format: Format,
}

fn letters(block: &Block) -> Vec<Letter> {
    let plain = Format::default();
    let mut text = Vec::new();
    let mut append = |input: &str, format: Format| {
        for ch in input.chars() {
            match ch {
                '\t' => text.extend([Letter { ch: ' ', format }; 4]),
                '\n' => text.push(Letter { ch, format }),
                '\u{fe0e}' | '\u{fe0f}' | '\u{200d}' => {}
                _ if ch.is_control() => {}
                _ => text.push(Letter { ch, format }),
            }
        }
    };
    if let Some(marker) = &block.marker {
        append(marker, plain);
        append("  ", plain);
    }
    match &block.body {
        Body::Prose(level, runs) => {
            for run in runs {
                append(
                    &run.text,
                    Format {
                        bold: run.bold || level.is_some(),
                        italic: run.italic,
                    },
                );
            }
        }
        Body::Code { language, text, .. } => {
            if !language.is_empty() {
                append(
                    language,
                    Format {
                        bold: true,
                        ..plain
                    },
                );
                append("\n", plain);
            }
            append(text.strip_suffix('\n').unwrap_or(text), plain);
        }
        Body::Literal(text) => append(text, plain),
        Body::Rule => {}
    }
    text
}

fn render(source: &str) -> Result<Vec<u8>, String> {
    let reader = Reader::parse(source);
    let mut chars = BTreeSet::new();
    for block in &reader.blocks {
        chars.extend(
            letters(block)
                .into_iter()
                .map(|l| l.ch)
                .filter(|&ch| ch != '\n'),
        );
    }
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let catalog = next.bump();
    let tree = next.bump();
    pdf.catalog(catalog).pages(tree);
    let fonts = Fonts::load(&mut pdf, &mut next, chars)?;
    let mut layout = Layout {
        pdf,
        next,
        tree,
        fonts: &fonts,
        pages: Vec::new(),
        content: Content::new(),
        y: HEIGHT - MARGIN,
    };
    for block in &reader.blocks {
        layout.block(block);
    }
    Ok(layout.finish())
}

struct Layout<'a> {
    pdf: Pdf,
    next: Ref,
    tree: Ref,
    fonts: &'a Fonts,
    pages: Vec<Ref>,
    content: Content,
    y: f32,
}

impl Layout<'_> {
    fn finish(mut self) -> Vec<u8> {
        self.end_page();
        {
            let mut root = self.pdf.pages(self.tree);
            root.media_box(Rect::new(0., 0., WIDTH, HEIGHT))
                .count(self.pages.len() as i32)
                .kids(self.pages);
            let mut resources = root.resources();
            let mut names = resources.fonts();
            for &(name, id) in &self.fonts.ids {
                names.pair(name, id);
            }
        }
        self.pdf.finish()
    }

    fn end_page(&mut self) {
        let page = self.next.bump();
        let stream = self.next.bump();
        let content = std::mem::replace(&mut self.content, Content::new());
        self.pdf.page(page).parent(self.tree).contents(stream);
        self.pdf.stream(stream, &content.finish());
        self.pages.push(page);
        self.y = HEIGHT - MARGIN;
    }

    fn reserve(&mut self, height: f32) {
        if self.y - height < MARGIN {
            self.end_page();
        }
    }

    fn block(&mut self, block: &Block) {
        let inset = block.depth.saturating_sub(1) + block.quotes;
        let left = MARGIN + inset.min(6) as f32 * 16.;
        let width = WIDTH - MARGIN - left;
        let size = match &block.body {
            Body::Prose(Some(level), _) => {
                self.y -= 7.;
                self.reserve(66.);
                [23., 18., 15., 14., 13., 12.][*level as usize - 1]
            }
            Body::Prose(None, _) => 11.5,
            Body::Code { .. } | Body::Literal(_) => 10.,
            Body::Rule => {
                self.reserve(14.);
                self.content
                    .set_fill_gray(0.75)
                    .rect(left, self.y - 4., width, 0.7)
                    .fill_nonzero();
                self.y -= 14.;
                return;
            }
        };
        let height = size * 1.65;
        let text = letters(block);
        for line in text.split(|l| l.ch == '\n') {
            let mut remaining = line;
            loop {
                let count = self.wrap(remaining, size, width);
                let (row, rest) = remaining.split_at(count);
                self.reserve(height);
                self.y -= height;
                if block.quotes > 0 {
                    self.content
                        .set_fill_gray(0.45)
                        .rect(left - 11., self.y, 2., height)
                        .fill_nonzero();
                }
                if matches!(block.body, Body::Code { .. }) {
                    self.content
                        .set_fill_gray(0.95)
                        .rect(left - 5., self.y, width + 10., height)
                        .fill_nonzero();
                }
                self.line(row, left, size);
                if rest.is_empty() {
                    break;
                }
                remaining = rest;
            }
        }
        self.y -= if block.depth > 0 { 3. } else { 9. };
    }

    // 优先在词间及中文标点允许的位置换行，长网址也不能伸出页面。
    fn wrap(&self, text: &[Letter], size: f32, width: f32) -> usize {
        let mut end = 0;
        let mut used = 0.;
        for (i, letter) in text.iter().enumerate() {
            let c = letter.ch;
            if i > 0 {
                let prev = text[i - 1].ch;
                if !("（【《“‘".contains(prev)
                    || "。，！？：；、）】》”’.,!:;?".contains(c)
                    || prev.is_ascii_alphanumeric() && c.is_ascii_alphanumeric())
                {
                    end = i;
                }
            }
            used += self.fonts.glyphs[&c].width * size;
            if used > width {
                return if end > 0 { end } else { i.max(1) };
            }
        }
        text.len()
    }

    fn line(&mut self, row: &[Letter], mut left: f32, size: f32) {
        let fonts = &self.fonts.glyphs;
        let groups =
            row.chunk_by(|a, b| a.format == b.format && fonts[&a.ch].font == fonts[&b.ch].font);
        for group in groups {
            let first = group[0];
            let skew = if first.format.italic { 0.2 } else { 0. };
            let mode = if first.format.bold {
                TextRenderingMode::FillStroke
            } else {
                TextRenderingMode::Fill
            };
            let codes: Vec<_> = group
                .iter()
                .flat_map(|c| fonts[&c.ch].code.to_be_bytes())
                .collect();
            self.content
                .set_fill_gray(0.12)
                .set_stroke_gray(0.12)
                .set_line_width(size * 0.027)
                .begin_text()
                .set_font(fonts[&first.ch].font, size)
                .set_text_rendering_mode(mode)
                .set_text_matrix([1., 0., skew, 1., left, self.y + size * 0.48])
                .show(Str(&codes))
                .end_text();
            left += group.iter().map(|c| fonts[&c.ch].width * size).sum::<f32>();
        }
    }
}
