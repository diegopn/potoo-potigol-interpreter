use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Name,
    Dot,
    Open(char),
    Close(char),
    Comma,
    Other,
}

struct Token {
    line: usize,
    column: usize,
    range: Range<usize>,
    kind: Kind,
}

// The language lexer keeps literals and comments opaque. Only delimiters
// between the call's arguments participate in the grouping below.
fn arguments(
    source: &str,
    line: usize,
    column: usize,
    tokens: impl IntoIterator<Item = Token>,
) -> Vec<String> {
    let mut tokens = tokens
        .into_iter()
        .skip_while(|token| (token.line, token.column) != (line, column));
    let Some(first) = tokens.next() else {
        return Vec::new();
    };
    if first.kind != Kind::Name {
        return Vec::new();
    }
    let open = loop {
        let Some(token) = tokens.next() else {
            return Vec::new();
        };
        match token.kind {
            Kind::Name | Kind::Dot => {}
            Kind::Open('(') => break token,
            _ => return Vec::new(),
        }
    };
    let mut start = open.range.end;
    let mut stack = Vec::new();
    let mut result = Vec::new();
    for token in tokens {
        match token.kind {
            Kind::Open(c) => stack.push(c),
            Kind::Close(')') if stack.is_empty() => {
                let Some(last) = source.get(start..token.range.start) else {
                    return Vec::new();
                };
                if !last.trim().is_empty() {
                    result.push(last.trim().to_owned());
                }
                return result;
            }
            Kind::Close(c) => {
                let expected = match c {
                    ')' => '(',
                    ']' => '[',
                    '}' => '{',
                    _ => return Vec::new(),
                };
                if stack.pop() != Some(expected) {
                    return Vec::new();
                }
            }
            Kind::Comma if stack.is_empty() => {
                let Some(argument) = source.get(start..token.range.start) else {
                    return Vec::new();
                };
                result.push(argument.trim().to_owned());
                start = token.range.end;
            }
            _ => {}
        }
    }
    Vec::new()
}

/// Returns the original argument text of a call at a one-based source position.
pub fn call_arguments(source: &str, line: usize, column: usize) -> Vec<String> {
    use crate::lexer::{TokenKind as T, lex_for_editor};
    let tokens = lex_for_editor(source).into_iter().map(|token| {
        let kind = match token.kind {
            T::Identifier(_) => Kind::Name,
            T::Symbol('.') => Kind::Dot,
            T::Symbol('(') => Kind::Open('('),
            T::Symbol(')') => Kind::Close(')'),
            T::Symbol('[') => Kind::Open('['),
            T::Symbol(']') => Kind::Close(']'),
            T::Symbol('{') => Kind::Open('{'),
            T::Symbol('}') => Kind::Close('}'),
            T::Symbol(',') => Kind::Comma,
            _ => Kind::Other,
        };
        Token {
            line: token.span.start.line,
            column: token.span.start.column,
            range: token.span.start.byte_offset..token.span.end.byte_offset,
            kind,
        }
    });
    arguments(source, line, column, tokens)
}
