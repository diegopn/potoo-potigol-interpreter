use crate::lexer::{TokenKind, lex_for_editor};

/// Source context that can make a parser diagnostic more helpful in an editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorDiagnosticContext {
    FieldAssignment,
    MissingOutputArgument {
        command: String,
        line: usize,
        column: usize,
    },
}

/// Identifies supported diagnostic contexts using the native lexer.
pub fn editor_diagnostic_context(
    source: &str,
    message: &str,
    line: usize,
    column: usize,
) -> Option<EditorDiagnosticContext> {
    if !matches!(
        message,
        "esperava '=' na declaração de valor" | "esperava uma expressão"
    ) {
        return None;
    }
    let tokens = lex_for_editor(source);
    if message == "esperava '=' na declaração de valor" {
        let start = tokens.iter().position(|token| {
            (token.span.start.line, token.span.start.column) == (line, column)
                && matches!(token.kind, TokenKind::Symbol('.'))
        })?;
        let mut remaining = tokens[start..].iter();
        while let Some(token) = remaining.next() {
            match &token.kind {
                TokenKind::Symbol('.') => {
                    if !matches!(remaining.next()?.kind, TokenKind::Identifier(_)) {
                        return None;
                    }
                }
                TokenKind::Operator(operator) if operator == "=" => {
                    return Some(EditorDiagnosticContext::FieldAssignment);
                }
                _ => return None,
            }
        }
    } else if message == "esperava uma expressão" {
        let before = tokens
            .iter()
            .take_while(|token| (token.span.start.line, token.span.start.column) < (line, column))
            .collect::<Vec<_>>();
        let index = before
            .iter()
            .rposition(|token| !matches!(token.kind, TokenKind::Newline))?;
        let token = before[index];
        let TokenKind::Identifier(command) = &token.kind else {
            return None;
        };
        if !matches!(command.as_str(), "escreva" | "imprima")
            || (index > 0 && before[index - 1].span.start.line == token.span.start.line)
        {
            return None;
        }
        return Some(EditorDiagnosticContext::MissingOutputArgument {
            command: command.clone(),
            line: token.span.start.line,
            column: token.span.start.column,
        });
    }
    None
}

/// Returns an output command at the start of a line, when present.
pub fn editor_output_command(source: &str, line: usize) -> Option<String> {
    let tokens = lex_for_editor(source);
    let mut on_line = tokens.iter().filter(|token| {
        token.span.start.line == line && !matches!(token.kind, TokenKind::Newline | TokenKind::Eof)
    });
    let token = on_line.next()?;
    let TokenKind::Identifier(command) = &token.kind else {
        return None;
    };
    (matches!(command.as_str(), "escreva" | "imprima") && on_line.next().is_none())
        .then(|| command.clone())
}
