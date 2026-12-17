// 纯文字表格需要规则且非空的表头，避免把缩进代码当作表格。
pub(super) fn from_tsv(text: &str) -> Option<String> {
    let mut rows = text.trim_end_matches(['\r', '\n']).lines();
    let header = rows.next()?;
    if !header.contains('\t') || header.split('\t').any(|c| c.trim().is_empty()) {
        return None;
    }
    rows.next()?;
    render(text.trim_end_matches(['\r', '\n']))
}

pub(super) fn render(text: &str) -> Option<String> {
    let mut rows = text.lines();
    let header = rows.next()?;
    let columns = header.split('\t').count();
    let mut out = String::new();
    row(&mut out, header);
    out.push_str("\n|");
    for _ in 0..columns {
        out.push_str(" --- |");
    }
    for cells in rows {
        if cells.split('\t').count() != columns {
            return None;
        }
        out.push('\n');
        row(&mut out, cells);
    }
    Some(out)
}

fn row(out: &mut String, cells: &str) {
    out.push('|');
    for cell in cells.split('\t') {
        out.push(' ');
        out.push_str(&cell.trim().replace('|', "\\|"));
        out.push_str(" |");
    }
}
