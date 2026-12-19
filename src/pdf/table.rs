use std::ops::Range;

use pulldown_cmark::Alignment;

use super::{Block, HEIGHT, Layout, Letter, LineMetrics, MARGIN, WIDTH, prose};

const SIZE: f32 = 10.5;
const ADVANCE: f32 = 16.;
const PADDING: f32 = 5.;
const PAGE: f32 = HEIGHT - 2. * MARGIN;
const WIDTH_AVAILABLE: f32 = WIDTH - 2. * MARGIN;
const MAX_COLUMNS: usize = 12;

struct Row<'a> {
    index: usize,
    columns: &'a [Alignment],
    cells: Vec<Cell>,
    lines: Vec<LineMetrics>,
}

struct Cell {
    text: Vec<Letter>,
    lines: Vec<Range<usize>>,
}

impl Row<'_> {
    fn height(&self) -> f32 {
        self.lines.iter().map(|l| l.height()).sum::<f32>() + PADDING * 2.
    }
}

impl Layout<'_> {
    pub(super) fn table(&mut self, blocks: &[Block]) {
        let Some(head) = blocks[0].table_row() else {
            return;
        };
        // 超宽表按列分组，避免为了塞进一页把字缩得无法阅读。
        for start in (0..head.columns.len()).step_by(MAX_COLUMNS) {
            let columns = start..(start + MAX_COLUMNS).min(head.columns.len());
            let mut rows = blocks
                .iter()
                .enumerate()
                .skip(1)
                .take_while(|(i, block)| block.table_row().is_some_and(|row| row.index == *i));
            let header = self.table_row(&blocks[0], columns.clone());
            let first = rows
                .next()
                .map(|(_, block)| self.table_row(block, columns.clone()));
            let keep = first.as_ref().map_or(0., |row| {
                if header.height() + row.height() <= PAGE {
                    row.height()
                } else {
                    ADVANCE + PADDING * 2.
                }
            });
            if header.height() + keep <= PAGE {
                self.reserve(header.height() + keep);
            }
            self.draw_row(&header, None);
            let repeat = (header.height() <= PAGE / 2.).then_some(&header);
            if let Some(row) = first {
                self.draw_row(&row, repeat);
            }
            for (_, block) in rows {
                let row = self.table_row(block, columns.clone());
                self.draw_row(&row, repeat);
            }
            self.y -= 9.;
        }
    }

    fn table_row<'a>(&self, block: &'a Block, columns: Range<usize>) -> Row<'a> {
        let row = block.table_row().expect("表格范围中只包含表格行");
        let width = WIDTH_AVAILABLE / columns.len() as f32 - PADDING * 2.;
        let mut lines = vec![LineMetrics::new(SIZE, ADVANCE)];
        let mut cells = Vec::with_capacity(columns.len());
        for cell in &row.cells[columns.clone()] {
            let mut text = Vec::new();
            prose(&mut text, block, &cell.runs, self.pictures);
            let cell = self.wrap_cell(text, width);
            lines.resize(
                lines.len().max(cell.lines.len()),
                LineMetrics::new(SIZE, ADVANCE),
            );
            for (line, range) in lines.iter_mut().zip(&cell.lines) {
                let metrics = self.metrics(&cell.text[range.clone()], SIZE, width, ADVANCE);
                line.asc = line.asc.max(metrics.asc);
                line.desc = line.desc.max(metrics.desc);
            }
            cells.push(cell);
        }
        Row {
            index: row.index,
            columns: &row.columns[columns],
            cells,
            lines,
        }
    }

    // 字符实体也可能产生换行。先分行再量宽，换行符本身没有字形。
    fn wrap_cell(&self, text: Vec<Letter>, width: f32) -> Cell {
        let mut lines = Vec::new();
        let mut start = 0;
        for line in text.split(|letter| letter.ch == '\n') {
            let end = start + line.len();
            loop {
                let next = start + self.wrap(&text[start..end], SIZE, width);
                lines.push(start..next);
                start = next;
                if start == end {
                    break;
                }
            }
            start += 1;
        }
        Cell { text, lines }
    }

    // 能整行放下就不拆行。单行超过一页时按文字行分页，短单元格不会重复打印。
    fn draw_row(&mut self, row: &Row<'_>, header: Option<&Row<'_>>) {
        let space = PAGE - header.map_or(0., Row::height);
        let mut start = 0;
        while start < row.lines.len() {
            let available = self.y - MARGIN;
            if available < row.lines[start].height() + PADDING * 2.
                || start == 0 && row.height() <= space && row.height() > available
            {
                self.end_page();
                if let Some(header) = header {
                    self.draw_cells(header, 0..header.lines.len());
                }
            }
            let mut free = self.y - MARGIN - 2. * PADDING;
            let mut end = start;
            while end < row.lines.len() && row.lines[end].height() <= free {
                free -= row.lines[end].height();
                end += 1;
            }
            let end = end.max(start + 1);
            self.draw_cells(row, start..end);
            start = end;
        }
    }

    fn draw_cells(&mut self, row: &Row<'_>, lines: Range<usize>) {
        let top = self.y;
        let height = row.lines[lines.clone()]
            .iter()
            .map(|l| l.height())
            .sum::<f32>()
            + 2. * PADDING;
        let bottom = top - height;
        let width = WIDTH_AVAILABLE / row.cells.len() as f32;
        if row.index == 0 {
            self.content
                .set_fill_gray(0.95)
                .rect(MARGIN, bottom, WIDTH_AVAILABLE, height)
                .fill_nonzero();
        }
        self.content
            .set_stroke_gray(0.77)
            .set_line_width(0.55)
            .rect(MARGIN, bottom, WIDTH_AVAILABLE, height)
            .stroke();
        for i in 1..row.cells.len() {
            let x = MARGIN + width * i as f32;
            self.content.move_to(x, top).line_to(x, bottom).stroke();
        }
        for (i, cell) in row.cells.iter().enumerate() {
            let mut y = top - PADDING;
            for (j, range) in cell
                .lines
                .iter()
                .skip(lines.start)
                .take(lines.len())
                .enumerate()
            {
                let line = &cell.text[range.clone()];
                let ink = line
                    .iter()
                    .map(|ch| self.advance(ch, SIZE, width - 2. * PADDING))
                    .sum::<f32>();
                let extra = (width - PADDING * 2. - ink).max(0.);
                let offset = match row.columns[i] {
                    Alignment::Right => extra,
                    Alignment::Center => extra / 2.,
                    _ => 0.,
                };
                let metrics = row.lines[lines.start + j];
                y -= metrics.height();
                self.line(
                    line,
                    MARGIN + i as f32 * width + PADDING + offset,
                    SIZE,
                    width - 2. * PADDING,
                    y + metrics.desc,
                );
            }
        }
        self.y = bottom;
    }
}
