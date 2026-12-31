use crate::lexer::{TokenKind, lex_for_editor};

/// Library completion at a cursor, measured in Unicode characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorImportContext {
    pub start: usize,
    pub prefix: String,
    pub needs_quote: bool,
}

/// Recognizes an unfinished import using native literal regions and tokens.
pub fn editor_import_context(source: &str, cursor: usize) -> Option<EditorImportContext> {
    let chars: Vec<_> = source.chars().collect();
    if cursor > chars.len() {
        return None;
    }
    let region = crate::editor_regions(source, &|| false)?
        .into_iter()
        .find(|region| {
            region.kind == crate::SourceRegionKind::Literal
                && region.range.start < cursor
                && (cursor < region.range.end || (!region.closed && cursor == region.range.end))
                && chars.get(region.range.start) == Some(&'"')
        })?;
    let before: String = chars[..region.range.start].iter().collect();
    let line = before.chars().filter(|c| *c == '\n').count() + 1;
    let tokens = lex_for_editor(&before);
    let mut on_line = tokens.iter().filter(|token| {
        token.span.start.line == line && !matches!(token.kind, TokenKind::Eof | TokenKind::Newline)
    });
    let token = on_line.next()?;
    if !matches!(&token.kind, TokenKind::Identifier(name) if name == "use")
        || on_line.next().is_some()
    {
        return None;
    }
    let start = region.range.start + 1;
    Some(EditorImportContext {
        start,
        prefix: chars[start..cursor].iter().collect(),
        needs_quote: !region.closed,
    })
}

/// Returns members of an imported Jerimum module or a scoped graphics parameter.
pub fn editor_jerimum_members(source: &str, cursor: usize, owner: &str) -> &'static [&'static str] {
    let byte = source
        .char_indices()
        .nth(cursor)
        .map_or(source.len(), |(byte, _)| byte);
    let prefix = &source[..byte];
    let mut imported = false;
    let tokens = lex_for_editor(prefix);
    // A prefix without a possible Jerimum path cannot contain that import.
    // Keep escaped strings as candidates and let the parser decode them.
    let Some(path) = tokens.iter().find(|token| {
        matches!(&token.kind, TokenKind::String(path) if path == "jerimum" || path.contains('\\'))
    }) else {
        return &[];
    };
    // The existing prefix checks end at the next '\n'. Earlier lines cannot
    // include this path, even when a use and its path share a line.
    let first_line = prefix[..path.span.start.byte_offset]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    for token in tokens.iter().filter(|token| {
        token.span.start.byte_offset >= first_line
            && matches!(&token.kind, TokenKind::Identifier(name) if name == "use")
    }) {
        let Some(line_end) = prefix[token.span.start.byte_offset..].find('\n') else {
            continue;
        };
        let end = token.span.start.byte_offset + line_end + 1;
        if let Ok(program) = crate::parse(&prefix[..end])
            && crate::editor_jerimum_imported(&program)
        {
            imported = true;
            break;
        }
    }
    // A complete import can also be the last line before the cursor.
    if !imported {
        imported =
            crate::parse(prefix).is_ok_and(|program| crate::editor_jerimum_imported(&program));
    }
    if !imported {
        return &[];
    }
    let members = crate::jerimum_members(owner);
    if !members.is_empty() {
        return members;
    }
    let start = prefix.rfind('\n').map_or(0, |index| index + 1);
    let end = source[byte..]
        .find('\n')
        .map_or(source.len(), |index| byte + index);
    let line = source[..start]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        + 1;
    let repaired = format!("{}0{}", &source[..start], &source[end..]);
    if crate::parse(&repaired)
        .is_ok_and(|program| crate::editor_graphics_receiver_at_line(&program, line, Some(owner)))
    {
        crate::GRAPHICS_METHODS
    } else {
        &[]
    }
}
