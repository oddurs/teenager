use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

impl Span {
    pub fn new(start: usize, end: usize, line: usize, col: usize) -> Self {
        Self {
            start,
            end,
            line,
            col,
        }
    }

    pub fn merge(self, other: Self) -> Self {
        if self.line == 0 {
            return other;
        }
        if other.line == 0 {
            return self;
        }
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
            line: self.line,
            col: self.col,
        }
    }
}

pub fn render_snippet(source: &str, span: Span) -> String {
    if span.line == 0 || source.is_empty() {
        return String::new();
    }
    let Some(line_text) = source.lines().nth(span.line.saturating_sub(1)) else {
        return String::new();
    };
    let line_label = span.line.to_string();
    let gutter = " ".repeat(line_label.len());
    let col_offset = span.col.saturating_sub(1);
    let raw_width = span.end.saturating_sub(span.start).max(1);
    let remaining_on_line = line_text.len().saturating_sub(col_offset).max(1);
    let underline_len = raw_width.min(remaining_on_line).max(1);
    let pad = " ".repeat(col_offset);
    let carets = if underline_len == 1 {
        "^".to_string()
    } else {
        format!("^{}", "~".repeat(underline_len - 1))
    };

    format!(" {gutter} |\n {line_label} | {line_text}\n {gutter} | {pad}{carets}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_single_line_caret() {
        let src = "ugh homework = 42\nsay homework";
        let rendered = render_snippet(src, Span::new(4, 12, 1, 5));
        assert!(rendered.contains("1 | ugh homework = 42"));
        assert!(rendered.contains("^~~~~~~~"));
    }
}
