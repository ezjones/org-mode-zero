//! The fade's lit paragraph: the lines around the caret up to the nearest blank lines.
use std::ops::Range;

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// Byte range of the paragraph holding `caret` (first line start to last line end, no trailing newline),
/// or `None` when the caret's line is blank. Work is proportional to the paragraph.
pub fn lit_range(text: &str, caret: usize) -> Option<Range<usize>> {
    let mut caret = caret.min(text.len());
    while !text.is_char_boundary(caret) {
        caret -= 1;
    }
    let line_start = |at: usize| text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |i| at + i);
    let (mut start, mut end) = (line_start(caret), line_end(caret));
    if is_blank(&text[start..end]) {
        return None;
    }
    while start > 0 {
        let prev = line_start(start - 1);
        if is_blank(&text[prev..start - 1]) {
            break;
        }
        start = prev;
    }
    while end < text.len() {
        let next = line_end(end + 1);
        if is_blank(&text[end + 1..next]) {
            break;
        }
        end = next;
    }
    Some(start..end)
}

#[cfg(test)]
mod tests {
    use super::lit_range;

    #[test]
    fn paragraph_between_blank_lines() {
        let t = "aa\n\nbb\ncc\n\ndd";
        assert_eq!(lit_range(t, 4), Some(4..9));
        assert_eq!(lit_range(t, 9), Some(4..9));
        assert_eq!(lit_range(t, 0), Some(0..2));
        assert_eq!(lit_range(t, 3), None);
        assert_eq!(lit_range(t, 13), Some(11..13));
        assert_eq!(lit_range("", 0), None);
        assert_eq!(lit_range("x\r\n\r\ny", 0), Some(0..2));
    }
}
