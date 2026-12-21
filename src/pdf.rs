use std::collections::BTreeSet;
use std::path::Path;

use pdf_writer::types::TextRenderingMode;
use pdf_writer::{Content, Pdf, Rect, Ref, Str};

use crate::document::images;
use crate::file;

use self::fonts::Fonts;
use self::pictures::{Embedded, Pictures};
use super::formula::{Dimensions, Mode};
use super::picture::Part;
use super::{Block, Body, Reader, Run};

#[path = "pdf/fonts.rs"]
mod fonts;
#[path = "pdf/pictures.rs"]
mod pictures;
#[path = "pdf/table.rs"]
mod table;
#[cfg(test)]
#[path = "pdf/tests.rs"]
mod tests;

const WIDTH: f32 = 595.;
const HEIGHT: f32 = 842.;
const MARGIN: f32 = 54.;

#[cfg(test)]
pub(crate) fn export(source: &str, note: Option<&Path>, path: &Path) -> Result<(), String> {
    file::export(path, "pdf", || render(source, note))
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Format {
    formula: Option<u32>,
    bold: bool,
    italic: bool,
    strike: bool,
    marked: bool,
}

#[derive(Clone, Copy)]
struct Letter {
    ch: char,
    format: Format,
}

fn append(text: &mut Vec<Letter>, input: &str, format: Format) {
    for ch in input.chars() {
        match ch {
            '\t' => text.extend([Letter { ch: ' ', format }; 4]),
            '\n' => text.push(Letter { ch, format }),
            '\u{fe0e}' | '\u{fe0f}' | '\u{200d}' => {}
            _ if ch.is_control() => {}
            _ => text.push(Letter { ch, format }),
        }
    }
}

fn prose(text: &mut Vec<Letter>, block: &Block, runs: &[Run], pictures: &Pictures) {
    for run in runs {
        let formula = run
            .math()
            .and_then(|_| pictures.formulas.get(&run.span.start).copied());
        append(
            text,
            if formula.is_some() {
                "\u{fffc}"
            } else {
                &run.text
            },
            Format {
                formula,
                bold: run.bold || matches!(block.body, Body::Prose(Some(_), _)),
                italic: run.italic,
                strike: run.strike,
                marked: run.marked,
            },
        );
    }
}

fn marker(block: &Block) -> Vec<Letter> {
    let mut text = Vec::new();
    if let Some(marker) = &block.marker {
        append(&mut text, marker, Format::default());
        append(&mut text, "  ", Format::default());
    }
    text
}

fn letters(block: &Block, pictures: &Pictures) -> Vec<Letter> {
    let plain = Format::default();
    let mut text = marker(block);
    match &block.body {
        Body::Prose(_, runs) => prose(&mut text, block, runs, pictures),
        Body::Code(code) => {
            let language = &code.language;
            let code = &code.text;
            if !language.is_empty() {
                append(
                    &mut text,
                    language,
                    Format {
                        bold: true,
                        ..plain
                    },
                );
                append(&mut text, "\n", plain);
            }
            append(&mut text, code.strip_suffix('\n').unwrap_or(code), plain);
        }
        Body::Literal(literal) => append(&mut text, literal, plain),
        Body::TableRow(row) => {
            for cell in &row.cells {
                prose(&mut text, block, &cell.runs, pictures);
            }
        }
        Body::Rule => {}
    }
    text
}

enum Segment<'a> {
    Text(Vec<Letter>),
    Image(&'a Embedded, Option<u32>),
}

fn segments<'a>(block: &Block, pictures: &'a Pictures, note: Option<&Path>) -> Vec<Segment<'a>> {
    let Body::Prose(_, runs) = &block.body else {
        return vec![Segment::Text(letters(block, pictures))];
    };
    if block.pictures.is_empty() {
        return vec![Segment::Text(letters(block, pictures))];
    }
    let mut items = Vec::new();
    let mut text = marker(block);
    for part in block.parts(runs) {
        match part {
            Part::Text(runs) => prose(&mut text, block, runs, pictures),
            Part::Image(picture) => {
                if let Some(image) = pictures.get(note, picture) {
                    if !text.is_empty() {
                        items.push(Segment::Text(std::mem::take(&mut text)));
                    }
                    items.push(Segment::Image(image, picture.width));
                } else {
                    let fallback = format!("{}（{}）", picture.alt, picture.target);
                    append(&mut text, &fallback, Format::default());
                }
            }
        }
    }
    if !text.is_empty() {
        items.push(Segment::Text(text));
    }
    items
}

#[cfg(test)]
fn render(source: &str, note: Option<&Path>) -> Result<Vec<u8>, String> {
    generate(source, note, &file::Control::default()).map(|rendered| rendered.bytes)
}

pub(crate) fn generate(
    source: &str,
    note: Option<&Path>,
    control: &file::Control,
) -> Result<file::Rendered, String> {
    control.check()?;
    let reader = Reader::parse(source);
    let mut pdf = Pdf::new();
    let mut next = Ref::new(1);
    let catalog = next.bump();
    let tree = next.bump();
    pdf.catalog(catalog).pages(tree);
    let pictures = Pictures::load(&reader, note, &mut pdf, &mut next, control)?;
    let mut missing_image = None;
    let mut chars = BTreeSet::new();
    for block in &reader.blocks {
        control.check()?;
        if missing_image.is_none() {
            missing_image = block
                .pictures
                .iter()
                .find(|image| pictures.get(note, image).is_none())
                .map(|image| image.span.start);
        }
        for item in segments(block, &pictures, note) {
            if let Segment::Text(text) = item {
                chars.extend(
                    text.into_iter()
                        .filter(|l| l.format.formula.is_none())
                        .map(|l| l.ch)
                        .filter(|&ch| ch != '\n'),
                );
            }
        }
    }
    let fonts = Fonts::load(&mut pdf, &mut next, chars, source)?;
    let mut layout = Layout {
        pdf,
        next,
        tree,
        fonts: &fonts,
        pictures: &pictures,
        pages: Vec::new(),
        content: Content::new(),
        y: HEIGHT - MARGIN,
    };
    for (index, block) in reader.blocks.iter().enumerate() {
        control.check()?;
        if let Some(row) = block.table_row() {
            if row.index == 0 {
                layout.table(&reader.blocks[index..]);
            }
        } else {
            layout.block(block, segments(block, &pictures, note));
        }
    }
    Ok(file::Rendered {
        bytes: layout.finish(),
        missing_image,
    })
}

struct Layout<'a> {
    pdf: Pdf,
    next: Ref,
    tree: Ref,
    fonts: &'a Fonts,
    pictures: &'a Pictures,
    pages: Vec<Ref>,
    content: Content,
    y: f32,
}

impl Layout<'_> {
    fn finish(mut self) -> Vec<u8> {
        let pictures = self.pictures;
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
            drop(names);
            if !pictures.entries.is_empty() {
                let mut objects = resources.x_objects();
                for image in &pictures.entries {
                    objects.pair(image.name(), image.id);
                }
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

    fn block(&mut self, block: &Block, items: Vec<Segment<'_>>) {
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
            Body::Code(_) | Body::Literal(_) => 10.,
            Body::TableRow(_) => return,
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
        for (index, item) in items.into_iter().enumerate() {
            if index > 0 {
                self.y -= 6.;
            }
            match item {
                Segment::Text(text) => self.lines(block, &text, left, size),
                Segment::Image(image, requested) => self.picture(image, requested, left),
            }
        }
        self.y -= if block.depth > 0 { 3. } else { 9. };
    }

    fn picture(&mut self, image: &Embedded, requested: Option<u32>, left: f32) {
        let (w, h) = images::fitted(image.size, requested, (WIDTH - MARGIN - left) / 0.75);
        let scale = 0.75_f32.min((HEIGHT - MARGIN * 2.) / h);
        let (w, h) = (w * scale, h * scale);
        self.reserve(h);
        self.y -= h;
        self.content
            .save_state()
            .transform([w, 0., 0., h, left, self.y])
            .x_object(image.name())
            .restore_state();
    }

    // 按实际折行给语言名和首行代码留位，开头的空行也占高度。
    fn reserve_code_start(&mut self, text: &[Letter], size: f32, width: f32, step: f32) {
        let mut height = 0.;
        'lines: for (index, mut line) in text.split(|l| l.ch == '\n').enumerate() {
            loop {
                height += step;
                if height > HEIGHT - 2. * MARGIN {
                    return;
                }
                let (row, rest) = line.split_at(self.wrap(line, size, width));
                if index > 0 && row.iter().any(|l| !l.ch.is_whitespace()) {
                    break 'lines;
                }
                if rest.is_empty() {
                    break;
                }
                line = rest;
            }
        }
        self.reserve(height);
    }

    fn lines(&mut self, block: &Block, text: &[Letter], left: f32, size: f32) {
        let width = WIDTH - MARGIN - left;
        let line_height = size * 1.65;
        if let Body::Code(code) = &block.body
            && !code.language.is_empty()
        {
            self.reserve_code_start(text, size, width, line_height);
        }
        for line in text.split(|l| l.ch == '\n') {
            let mut remaining = line;
            loop {
                let count = self.wrap(remaining, size, width);
                let (row, rest) = remaining.split_at(count);
                let metrics = self.metrics(row, size, width, line_height);
                let height = metrics.height();
                self.reserve(height);
                self.y -= height;
                if block.quotes > 0 {
                    self.content
                        .set_fill_gray(0.45)
                        .rect(left - 11., self.y, 2., height)
                        .fill_nonzero();
                }
                if matches!(block.body, Body::Code(_)) {
                    self.content
                        .set_fill_gray(0.95)
                        .rect(left - 5., self.y, width + 10., height)
                        .fill_nonzero();
                }
                let x = if let [letter] = row
                    && self.display(letter)
                {
                    left + (width - self.advance(letter, size, width)) / 2.
                } else {
                    left
                };
                self.line(row, x, size, width, self.y + metrics.desc);
                if rest.is_empty() {
                    break;
                }
                remaining = rest;
            }
        }
    }

    fn display(&self, letter: &Letter) -> bool {
        letter.format.formula.is_some_and(|i| {
            matches!(
                self.pictures.entries[i as usize].math,
                Some((Mode::Display, _))
            )
        })
    }

    fn dimensions(&self, index: u32, size: f32, width: f32) -> Dimensions {
        let (_, dims) = self.pictures.entries[index as usize]
            .math
            .expect("公式具有排版尺寸");
        let scale = size
            .min(width / dims.width)
            .min((HEIGHT - 2. * MARGIN) / 3. / dims.height);
        Dimensions {
            width: dims.width * scale,
            height: dims.height * scale,
            below: dims.below * scale,
        }
    }

    fn advance(&self, letter: &Letter, size: f32, width: f32) -> f32 {
        match letter.format.formula {
            Some(index) => self.dimensions(index, size, width).width,
            None => self.fonts.glyphs[&letter.ch].width * size,
        }
    }

    fn metrics(&self, row: &[Letter], size: f32, width: f32, height: f32) -> LineMetrics {
        let mut line = LineMetrics::new(size, height);
        for index in row.iter().filter_map(|l| l.format.formula) {
            let dims = self.dimensions(index, size, width);
            line.asc = line.asc.max(dims.height - dims.below);
            line.desc = line.desc.max(dims.below);
        }
        line
    }

    // 优先在词间及中文标点允许的位置换行，长网址也不能伸出页面。
    fn wrap(&self, text: &[Letter], size: f32, width: f32) -> usize {
        let mut end = 0;
        let mut used = 0.;
        for (i, letter) in text.iter().enumerate() {
            if self.display(letter) {
                return i.max(1);
            }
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
            used += self.advance(letter, size, width);
            if used > width {
                return if end > 0 { end } else { i.max(1) };
            }
        }
        text.len()
    }

    fn line(&mut self, row: &[Letter], mut left: f32, size: f32, max_width: f32, baseline: f32) {
        let fonts = &self.fonts.glyphs;
        let groups = row.chunk_by(|a, b| {
            a.format.formula.is_none()
                && a.format == b.format
                && fonts[&a.ch].font == fonts[&b.ch].font
        });
        for group in groups {
            let first = group[0];
            if let Some(index) = first.format.formula {
                let image = &self.pictures.entries[index as usize];
                let dims = self.dimensions(index, size, max_width);
                self.content
                    .save_state()
                    .transform([dims.width, 0., 0., dims.height, left, baseline - dims.below])
                    .x_object(image.name())
                    .restore_state();
                left += dims.width;
                continue;
            }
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
            let width = group.iter().map(|c| fonts[&c.ch].width * size).sum::<f32>();
            if first.format.marked {
                self.content
                    .set_fill_rgb(1., 0.93, 0.62)
                    .rect(left, baseline - size * 0.24, width, size * 1.16)
                    .fill_nonzero();
            }
            self.content
                .set_fill_gray(0.12)
                .set_stroke_gray(0.12)
                .set_line_width(size * 0.027)
                .begin_text()
                .set_font(fonts[&first.ch].font, size)
                .set_text_rendering_mode(mode)
                .set_text_matrix([1., 0., skew, 1., left, baseline])
                .show(Str(&codes))
                .end_text();
            if first.format.strike {
                self.content
                    .rect(left, baseline + size * 0.32, width, size * 0.055)
                    .fill_nonzero();
            }
            left += width;
        }
    }
}

#[derive(Clone, Copy)]
struct LineMetrics {
    asc: f32,
    desc: f32,
}

impl LineMetrics {
    fn new(size: f32, height: f32) -> Self {
        let desc = size * 0.48;
        Self {
            asc: height - desc,
            desc,
        }
    }

    fn height(self) -> f32 {
        self.asc + self.desc
    }
}
