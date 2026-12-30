use std::ops::Range;

fn position(source: &str, line: usize, column: usize) -> Option<usize> {
    if line == 0 || column == 0 {
        return None;
    }
    let (mut current_line, mut current_column) = (1, 1);
    let mut characters = source.char_indices().peekable();
    while let Some((byte, character)) = characters.next() {
        if (current_line, current_column) == (line, column) {
            return Some(byte);
        }
        if character == '\n' || character == '\r' {
            if character == '\r' && characters.peek().is_some_and(|(_, next)| *next == '\n') {
                characters.next();
            }
            current_line += 1;
            current_column = 1;
        } else {
            current_column += 1;
        }
    }
    ((current_line, current_column) == (line, column)).then_some(source.len())
}

fn select(source: &str, ranges: Vec<Range<usize>>, target: usize) -> Option<Range<usize>> {
    if let Some(range) = ranges.iter().find(|range| range.contains(&target)) {
        return Some(range.clone());
    }
    if let Some(range) = ranges.iter().find(|range| range.end == target) {
        return Some(range.clone());
    }
    // Compute the physical line bounds once. Searching the same long blank
    // line for every candidate makes selection quadratic.
    let line_start = source[..target]
        .rfind(['\n', '\r'])
        .map_or(0, |newline| newline + 1);
    let line_end = source[target..]
        .find(['\n', '\r'])
        .map_or(source.len(), |newline| target + newline);
    if let Some(range) = ranges
        .iter()
        .find(|range| range.start > target && range.start <= line_end)
    {
        return Some(range.clone());
    }
    ranges
        .iter()
        .rev()
        .find(|range| range.end < target && range.end >= line_start)
        .cloned()
}

/// Returns the byte range of the statement at a one-based source position.
/// The native lexer retains invalid tokens so diagnostics can be masked while
/// editing. Line continuation follows the expression parser.
pub fn statement_range(source: &str, line: usize, column: usize) -> Option<Range<usize>> {
    use crate::lexer::{TokenKind, lex_for_editor};
    use crate::parser::begins_expression_continuation;
    let target = position(source, line, column)?;
    let tokens = lex_for_editor(source);
    let mut next_non_newline = vec![None; tokens.len()];
    let mut next = None;
    for index in (0..tokens.len()).rev() {
        next_non_newline[index] = next;
        if !matches!(tokens[index].kind, TokenKind::Newline) {
            next = Some(index);
        }
    }
    let mut ranges = Vec::new();
    let mut start = None;
    let mut end = 0;
    let mut previous: Option<&TokenKind> = None;
    let (mut parentheses, mut brackets, mut braces) = (0usize, 0usize, 0usize);
    for (index, token) in tokens.iter().enumerate() {
        if matches!(token.kind, TokenKind::Eof) {
            break;
        }
        if matches!(token.kind, TokenKind::Newline) {
            let continued = parentheses > 0 || brackets > 0 || braces > 0
                || previous.is_some_and(|kind| begins_expression_continuation(kind)
                    || matches!(kind, TokenKind::Operator(op) if matches!(op.as_str(), "=" | ":=" | "=>"))
                    || matches!(kind, TokenKind::Symbol(':')))
                || next_non_newline[index].is_some_and(|next|
                    begins_expression_continuation(&tokens[next].kind));
            if !continued && let Some(start) = start.take() {
                ranges.push(start..end);
                previous = None;
            }
            continue;
        }
        start.get_or_insert(token.span.start.byte_offset);
        end = token.span.end.byte_offset;
        match token.kind {
            TokenKind::Symbol('(') => parentheses += 1,
            TokenKind::Symbol(')') => parentheses = parentheses.saturating_sub(1),
            TokenKind::Symbol('[') => brackets += 1,
            TokenKind::Symbol(']') => brackets = brackets.saturating_sub(1),
            TokenKind::Symbol('{') => braces += 1,
            TokenKind::Symbol('}') => braces = braces.saturating_sub(1),
            _ => {}
        }
        previous = Some(&token.kind);
    }
    if parentheses != 0 || brackets != 0 || braces != 0 {
        return None;
    }
    if let Some(start) = start {
        ranges.push(start..end);
    }
    select(source, ranges, target)
}
