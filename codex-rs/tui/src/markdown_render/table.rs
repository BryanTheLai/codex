use pulldown_cmark::Alignment;
use ratatui::text::Line;
use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

#[derive(Debug)]
pub(super) struct TableState {
    alignments: Vec<Alignment>,
    header: Option<Vec<TableCell>>,
    rows: Vec<Vec<TableCell>>,
    current_row: Option<Vec<TableCell>>,
    current_cell: Option<TableCell>,
    in_head: bool,
}

impl TableState {
    pub(super) fn new(alignments: Vec<Alignment>) -> Self {
        Self {
            alignments,
            header: None,
            rows: Vec::new(),
            current_row: None,
            current_cell: None,
            in_head: false,
        }
    }

    pub(super) fn start_head(&mut self) {
        self.in_head = true;
    }

    pub(super) fn end_head(&mut self) {
        self.in_head = false;
    }

    pub(super) fn start_row(&mut self) {
        self.current_row = Some(Vec::new());
    }

    pub(super) fn end_row(&mut self) {
        self.end_cell();
        if let Some(row) = self.current_row.take() {
            if self.in_head && self.header.is_none() {
                self.header = Some(row);
            } else {
                self.rows.push(row);
            }
        }
    }

    pub(super) fn start_cell(&mut self) {
        self.current_cell = Some(TableCell::default());
    }

    pub(super) fn end_cell(&mut self) {
        if let Some(cell) = self.current_cell.take()
            && let Some(row) = self.current_row.as_mut()
        {
            row.push(cell.finish());
        }
    }

    pub(super) fn push_span(&mut self, span: Span<'static>) {
        if let Some(cell) = self.current_cell.as_mut() {
            cell.push_span(span);
        }
    }

    pub(super) fn push_line_break(&mut self) {
        if let Some(cell) = self.current_cell.as_mut() {
            cell.push_line_break();
        }
    }

    pub(super) fn render(mut self, wrap_width: Option<usize>) -> Vec<Line<'static>> {
        self.end_row();
        let column_count = self.column_count();
        if column_count == 0 {
            return Vec::new();
        }

        let widths = self.column_widths(column_count);
        let table_width = rendered_table_width(&widths);
        if wrap_width.is_some_and(|width| table_width > width)
            && self.header.is_some()
            && !self.rows.is_empty()
        {
            return self.render_vertical(column_count);
        }

        self.render_grid(column_count, &widths)
    }

    fn column_count(&self) -> usize {
        self.alignments
            .len()
            .max(self.header.as_ref().map(Vec::len).unwrap_or_default())
            .max(self.rows.iter().map(Vec::len).max().unwrap_or_default())
    }

    fn column_widths(&self, column_count: usize) -> Vec<usize> {
        let mut widths = vec![3; column_count];
        if let Some(header) = &self.header {
            update_widths(&mut widths, header);
        }
        for row in &self.rows {
            update_widths(&mut widths, row);
        }
        widths
    }

    fn render_grid(&self, column_count: usize, widths: &[usize]) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        if let Some(header) = &self.header {
            lines.extend(render_row(header, column_count, widths, &self.alignments));
            lines.push(render_separator(widths, &self.alignments));
        }
        for row in &self.rows {
            lines.extend(render_row(row, column_count, widths, &self.alignments));
        }
        lines
    }

    fn render_vertical(&self, column_count: usize) -> Vec<Line<'static>> {
        let Some(header) = &self.header else {
            return self.render_grid(column_count, &self.column_widths(column_count));
        };

        let labels = header
            .iter()
            .enumerate()
            .map(|(index, cell)| {
                let label = cell.plain_text();
                if label.is_empty() {
                    format!("Column {}", index + 1)
                } else {
                    label
                }
            })
            .collect::<Vec<_>>();

        let mut lines = Vec::new();
        for (row_index, row) in self.rows.iter().enumerate() {
            for column_index in 0..column_count {
                let fallback_label = format!("Column {}", column_index + 1);
                let label = labels
                    .get(column_index)
                    .map(String::as_str)
                    .unwrap_or(fallback_label.as_str());
                let label_width = UnicodeWidthStr::width(label);
                let empty_line = Line::default();
                let cell_lines = row
                    .get(column_index)
                    .map(|cell| cell.lines.as_slice())
                    .unwrap_or_else(|| std::slice::from_ref(&empty_line));

                for (line_index, cell_line) in cell_lines.iter().enumerate() {
                    let mut spans = Vec::new();
                    if line_index == 0 {
                        spans.push(Span::from(format!("{label}: ")));
                    } else {
                        spans.push(Span::from(" ".repeat(label_width + 2)));
                    }
                    spans.extend(cell_line.spans.iter().cloned());
                    lines.push(Line::from(spans));
                }
            }

            if row_index + 1 != self.rows.len() {
                lines.push(Line::default());
            }
        }

        lines
    }
}

#[derive(Clone, Debug, Default)]
struct TableCell {
    lines: Vec<Line<'static>>,
    current_line: Line<'static>,
}

impl TableCell {
    fn push_span(&mut self, span: Span<'static>) {
        self.current_line.push_span(span);
    }

    fn push_line_break(&mut self) {
        self.finish_current_line();
    }

    fn finish(mut self) -> Self {
        if !self.current_line.spans.is_empty() || self.lines.is_empty() {
            self.finish_current_line();
        }
        self
    }

    fn finish_current_line(&mut self) {
        self.lines.push(std::mem::take(&mut self.current_line));
    }

    fn plain_text(&self) -> String {
        self.lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.content.as_ref())
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string()
    }
}

fn update_widths(widths: &mut [usize], row: &[TableCell]) {
    for (column_index, cell) in row.iter().enumerate() {
        if let Some(width) = widths.get_mut(column_index) {
            *width = (*width).max(cell_width(cell));
        }
    }
}

fn cell_width(cell: &TableCell) -> usize {
    cell.lines.iter().map(line_width).max().unwrap_or_default()
}

fn line_width(line: &Line<'_>) -> usize {
    line.spans
        .iter()
        .map(|span| UnicodeWidthStr::width(span.content.as_ref()))
        .sum()
}

fn rendered_table_width(widths: &[usize]) -> usize {
    widths.iter().sum::<usize>() + widths.len() * 3 + 1
}

fn render_row(
    row: &[TableCell],
    column_count: usize,
    widths: &[usize],
    alignments: &[Alignment],
) -> Vec<Line<'static>> {
    let row_height = row.iter().map(|cell| cell.lines.len()).max().unwrap_or(1);
    (0..row_height)
        .map(|line_index| {
            let mut spans = Vec::new();
            for column_index in 0..column_count {
                spans.push(Span::from("| "));
                let line = row
                    .get(column_index)
                    .and_then(|cell| cell.lines.get(line_index));
                spans.extend(padded_cell_line(
                    line,
                    widths[column_index],
                    alignment_for_column(alignments, column_index),
                ));
                spans.push(Span::from(" "));
            }
            spans.push(Span::from("|"));
            Line::from(spans)
        })
        .collect()
}

fn padded_cell_line(
    line: Option<&Line<'static>>,
    width: usize,
    alignment: Alignment,
) -> Vec<Span<'static>> {
    let content_width = line.map(line_width).unwrap_or_default();
    let extra = width.saturating_sub(content_width);
    let (left_padding, right_padding) = match alignment {
        Alignment::Right => (extra, 0),
        Alignment::Center => {
            let left = extra / 2;
            (left, extra - left)
        }
        Alignment::None | Alignment::Left => (0, extra),
    };

    let mut spans = Vec::new();
    if left_padding > 0 {
        spans.push(Span::from(" ".repeat(left_padding)));
    }
    if let Some(line) = line {
        spans.extend(line.spans.iter().cloned());
    }
    if right_padding > 0 {
        spans.push(Span::from(" ".repeat(right_padding)));
    }
    spans
}

fn render_separator(widths: &[usize], alignments: &[Alignment]) -> Line<'static> {
    let mut spans = Vec::new();
    for (column_index, width) in widths.iter().enumerate() {
        spans.push(Span::from("| "));
        spans.push(Span::from(separator_cell(
            *width,
            alignment_for_column(alignments, column_index),
        )));
        spans.push(Span::from(" "));
    }
    spans.push(Span::from("|"));
    Line::from(spans)
}

fn separator_cell(width: usize, alignment: Alignment) -> String {
    let width = width.max(3);
    let mut chars = vec!['-'; width];
    match alignment {
        Alignment::Left => chars[0] = ':',
        Alignment::Right => chars[width - 1] = ':',
        Alignment::Center => {
            chars[0] = ':';
            chars[width - 1] = ':';
        }
        Alignment::None => {}
    }
    chars.into_iter().collect()
}

fn alignment_for_column(alignments: &[Alignment], column_index: usize) -> Alignment {
    alignments
        .get(column_index)
        .copied()
        .unwrap_or(Alignment::None)
}
