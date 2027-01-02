//! Source text with comments and string contents blanked out.
//!
//! Extractors that search for calls need to skip commented-out code and to
//! match brackets without being misled by the ones inside strings. [`Code`]
//! keeps every byte offset, so a match in `masked` can be read from `text`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Syntax {
    JavaScript,
    Rust,
    Go,
}

pub(crate) struct Code<'a> {
    pub(crate) text: &'a str,
    /// `text` with comments and string contents replaced by spaces. Quotes and
    /// line breaks are kept.
    pub(crate) masked: String,
}

impl<'a> Code<'a> {
    pub(crate) fn new(text: &'a str, syntax: Syntax) -> Self {
        let mut bytes = text.as_bytes().to_vec();
        for (start, end) in hidden_ranges(text.as_bytes(), syntax) {
            for byte in &mut bytes[start..end] {
                if *byte != b'\n' {
                    *byte = b' ';
                }
            }
        }
        let masked = String::from_utf8(bytes).unwrap_or_else(|_| " ".repeat(text.len()));
        Self { text, masked }
    }

    /// The bracket that closes the one at `open`.
    pub(crate) fn matching(&self, open: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (index, byte) in self.masked.bytes().enumerate().skip(open) {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(index);
                    }
                }
                _ if depth == 0 => return None,
                _ => {}
            }
        }
        None
    }

    /// The string literal starting at or after `start`, past white space:
    /// its contents and the offset after the closing quote.
    pub(crate) fn string_at(&self, start: usize) -> Option<(&'a str, usize)> {
        let masked = self.masked.as_bytes();
        let mut open = start;
        while masked.get(open)?.is_ascii_whitespace() {
            open += 1;
        }
        if masked[open] == b'r' {
            open += 1;
            while masked.get(open) == Some(&b'#') {
                open += 1;
            }
        }
        let quote = *masked.get(open)?;
        if !matches!(quote, b'"' | b'\'' | b'`') {
            return None;
        }
        let length = masked[open + 1..].iter().position(|byte| *byte == quote)?;
        let close = open + 1 + length;
        Some((&self.text[open + 1..close], close + 1))
    }

    /// The end of the argument that starts at `start`: its comma, or `close`.
    pub(crate) fn argument_end(&self, start: usize, close: usize) -> usize {
        let mut depth = 0usize;
        for (index, byte) in self.masked.bytes().enumerate().take(close).skip(start) {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => return index,
                _ => {}
            }
        }
        close
    }
}

/// Byte ranges of comments and of string contents, without the quotes.
fn hidden_ranges(bytes: &[u8], syntax: Syntax) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut index = 0usize;
    // The last byte that was not white space, to tell a regular expression
    // from a division.
    let mut previous = b'\n';
    while index < bytes.len() {
        let byte = bytes[index];
        let next = bytes.get(index + 1).copied();
        let start = index;
        match byte {
            b'/' if next == Some(b'/') => {
                index = line_end(bytes, index);
                ranges.push((start, index));
                continue;
            }
            b'/' if next == Some(b'*') => {
                index = find(bytes, index + 2, b"*/").map_or(bytes.len(), |end| end + 2);
                ranges.push((start, index));
                continue;
            }
            b'/' if syntax == Syntax::JavaScript && b"\n(,=:[!&|?{;+".contains(&previous) => {
                if let Some(end) = regex_end(bytes, index) {
                    ranges.push((start + 1, end));
                    index = end;
                }
            }
            b'"' => {
                let raw = (syntax == Syntax::Rust)
                    .then(|| raw_string_hashes(bytes, index))
                    .flatten();
                let end = match raw {
                    Some(hashes) => {
                        let mut close = vec![b'"'];
                        close.resize(hashes + 1, b'#');
                        find(bytes, index + 1, &close).unwrap_or(bytes.len())
                    }
                    None => quoted_end(bytes, index, syntax != Syntax::Rust),
                };
                ranges.push((start + 1, end));
                index = end;
            }
            b'\'' if syntax == Syntax::JavaScript => {
                index = quoted_end(bytes, index, true);
                ranges.push((start + 1, index));
            }
            // A character, as opposed to a Rust lifetime.
            b'\'' => {
                if let Some(end) = character_end(bytes, index) {
                    ranges.push((start, end + 1));
                    index = end;
                }
            }
            b'`' if syntax == Syntax::JavaScript => {
                index = template_end(bytes, index);
                ranges.push((start + 1, index));
            }
            b'`' if syntax == Syntax::Go => {
                index = find(bytes, index + 1, b"`").unwrap_or(bytes.len());
                ranges.push((start + 1, index));
            }
            _ => {}
        }
        if !byte.is_ascii_whitespace() {
            previous = byte;
        }
        index += 1;
    }
    for range in &mut ranges {
        range.1 = range.1.min(bytes.len());
        range.0 = range.0.min(range.1);
    }
    ranges
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| from + position)
}

fn line_end(bytes: &[u8], from: usize) -> usize {
    find(bytes, from, b"\n").unwrap_or(bytes.len())
}

/// The closing quote of the string opened at `open`. Where strings cannot span
/// lines, an unclosed one ends with its line.
fn quoted_end(bytes: &[u8], open: usize, one_line: bool) -> usize {
    let mut index = open + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 1,
            b'\n' if one_line => return index,
            byte if byte == bytes[open] => return index,
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

/// The closing backtick of a template, past any templates nested in `${}`.
fn template_end(bytes: &[u8], open: usize) -> usize {
    // One entry per open template: the brace depth inside its `${}`, or zero
    // while in its text.
    let mut stack = vec![0usize];
    let mut index = open + 1;
    while index < bytes.len() {
        let depth = stack.last().copied().unwrap_or(0);
        match bytes[index] {
            b'\\' => index += 1,
            b'`' if depth == 0 => {
                stack.pop();
                if stack.is_empty() {
                    return index;
                }
            }
            b'`' => stack.push(0),
            b'$' if depth == 0 && bytes.get(index + 1) == Some(&b'{') => {
                index += 1;
                set_last(&mut stack, 1);
            }
            b'\'' | b'"' if depth > 0 => index = quoted_end(bytes, index, true),
            b'{' if depth > 0 => set_last(&mut stack, depth + 1),
            b'}' if depth > 0 => set_last(&mut stack, depth - 1),
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

fn set_last(stack: &mut [usize], value: usize) {
    if let Some(last) = stack.last_mut() {
        *last = value;
    }
}

fn regex_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut in_class = false;
    let mut index = open + 1;
    while index < bytes.len() {
        match bytes[index] {
            b'\\' => index += 1,
            b'\n' => return None,
            b'[' => in_class = true,
            b']' => in_class = false,
            b'/' if !in_class => return Some(index),
            _ => {}
        }
        index += 1;
    }
    None
}

/// The number of `#` in the `r#"` that opens at this quote, if it is raw.
fn raw_string_hashes(bytes: &[u8], quote: usize) -> Option<usize> {
    let before = &bytes[..quote];
    let hashes = before
        .iter()
        .rev()
        .take_while(|byte| **byte == b'#')
        .count();
    (before.get(quote.checked_sub(hashes + 1)?) == Some(&b'r')).then_some(hashes)
}

fn character_end(bytes: &[u8], open: usize) -> Option<usize> {
    if bytes.get(open + 1) == Some(&b'\\') {
        return (open + 3..open + 12).find(|index| bytes.get(*index) == Some(&b'\''));
    }
    // One character of up to four bytes; `'a` without a close is a lifetime.
    let width = match bytes.get(open + 1)? {
        0..=0x7f => 1,
        0x80..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    };
    (bytes.get(open + 1 + width) == Some(&b'\'')).then_some(open + 1 + width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_comments_and_strings_but_keeps_offsets() {
        let text = "a('x)'); // don't (\nb(`${c ? `?${d}` : ')'}/e`, /[)'\"]/, 1 / 2);";
        let code = Code::new(text, Syntax::JavaScript);
        assert_eq!(code.masked.len(), text.len());
        assert_eq!(code.matching(1), text.find("; //").map(|end| end - 1));
        let open = text.find("b(").expect("call") + 1;
        assert_eq!(code.matching(open), Some(text.len() - 2));
        assert_eq!(
            code.string_at(open + 1).map(|found| found.0),
            Some("${c ? `?${d}` : ')'}/e")
        );
    }

    #[test]
    fn tells_rust_lifetimes_from_characters_and_reads_raw_strings() {
        let text = r###"fn f<'a>(x: &'a str) { g('(', '\'', 'é', r#"a"b)"#) } /* é ( */"###;
        let code = Code::new(text, Syntax::Rust);
        let open = text.find("g(").expect("call") + 1;
        assert_eq!(code.matching(open), text.find(" } /*").map(|end| end - 1));
        let raw = text.find("r#").expect("raw");
        assert_eq!(code.text[raw..].find("a\"b"), Some(3));
        assert!(!code.masked.contains('é'));
    }

    #[test]
    fn unclosed_input_never_panics() {
        for text in [
            "'", "\"\\", "`${", "`${`", "/*", "r#\"", "'\\", "é'é", "/[", "f(",
        ] {
            for syntax in [Syntax::JavaScript, Syntax::Rust, Syntax::Go] {
                let code = Code::new(text, syntax);
                for index in 0..=text.len() {
                    let _ = code.matching(index);
                    let _ = code.string_at(index);
                }
            }
        }
    }
}
