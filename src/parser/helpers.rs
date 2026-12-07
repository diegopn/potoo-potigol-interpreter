use super::*;

pub(super) fn is_assignment_target(kind: &ExprKind) -> bool {
    match kind {
        ExprKind::Identifier(_) | ExprKind::Member { .. } => is_qualified_identifier(kind),
        ExprKind::Index { receiver, indices } => {
            indices.len() == 1
                && (is_qualified_identifier(&receiver.kind) || is_assignment_target(&receiver.kind))
        }
        _ => false,
    }
}

pub(super) fn is_qualified_identifier(kind: &ExprKind) -> bool {
    match kind {
        ExprKind::Identifier(_) => true,
        ExprKind::Member { receiver, .. } => is_qualified_identifier(&receiver.kind),
        _ => false,
    }
}

pub(super) fn decode_string_escapes(raw: &str) -> String {
    let mut result = String::with_capacity(raw.len());
    let mut characters = raw.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            if let Some(escaped) = characters.next() {
                result.push(escaped);
            }
        } else {
            result.push(character);
        }
    }
    result
}

pub(super) fn is_reserved_keyword(word: &str) -> bool {
    matches!(
        word,
        "abstrato"
            | "até"
            | "ate"
            | "caso"
            | "de"
            | "def"
            | "div"
            | "e"
            | "em"
            | "enquanto"
            | "então"
            | "entao"
            | "escolha"
            | "escreva"
            | "faca"
            | "faça"
            | "falso"
            | "fim"
            | "formato"
            | "gere"
            | "imprima"
            | "mod"
            | "nao"
            | "não"
            | "ou"
            | "para"
            | "passo"
            | "retorne"
            | "se"
            | "senao"
            | "senaose"
            | "senão"
            | "senãose"
            | "tipo"
            | "isto"
            | "use"
            | "val"
            | "var"
            | "verdadeiro"
    )
}

pub(super) fn string_content_location(
    opening_quote: SourceLocation,
    quote_count: usize,
    prefix: &str,
) -> SourceLocation {
    let mut location = SourceLocation {
        line: opening_quote.line,
        column: opening_quote.column + quote_count,
        byte_offset: opening_quote.byte_offset + quote_count,
    };
    for character in prefix.chars() {
        location.byte_offset += character.len_utf8();
        if character == '\n' {
            location.line += 1;
            location.column = 1;
        } else {
            location.column += 1;
        }
    }
    location
}

pub(super) fn shift_span(span: SourceSpan, base: SourceLocation) -> SourceSpan {
    SourceSpan {
        start: shift_location(span.start, base),
        end: shift_location(span.end, base),
    }
}

pub(super) fn shift_location(location: SourceLocation, base: SourceLocation) -> SourceLocation {
    SourceLocation {
        line: base.line + location.line.saturating_sub(1),
        column: if location.line == 1 {
            base.column + location.column.saturating_sub(1)
        } else {
            location.column
        },
        byte_offset: base.byte_offset + location.byte_offset,
    }
}
