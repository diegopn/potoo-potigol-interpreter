use std::ops::Range;

/// A literal or comment in the source, measured in Unicode characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRegion {
    pub range: Range<usize>,
    pub kind: SourceRegionKind,
    /// Whether the lexer accepted the closing delimiter or line ending.
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceRegionKind {
    Literal,
    Comment,
}

/// Returns source regions for presentation, including unfinished literals.
/// Cancellation returns `None`.
pub fn editor_regions(source: &str, cancelled: &dyn Fn() -> bool) -> Option<Vec<SourceRegion>> {
    let mut regions = Vec::new();
    let (mut previous_byte, mut previous_character) = (0, 0);
    let complete = crate::lexer::visit_regions(source, cancelled, |range, literal, closed| {
        let start = previous_character + source[previous_byte..range.start].chars().count();
        let end = start + source[range.clone()].chars().count();
        previous_byte = range.end;
        previous_character = end;
        regions.push(SourceRegion {
            range: start..end,
            closed,
            kind: if literal {
                SourceRegionKind::Literal
            } else {
                SourceRegionKind::Comment
            },
        });
    });
    complete.then_some(regions)
}

/// Whether a comment starting on this physical line lacks the required line ending.
pub fn editor_unterminated_comment_on_line(source: &str, line: usize) -> bool {
    if line == 0 {
        return false;
    }
    let mut found = false;
    crate::lexer::visit_regions(source, &|| false, |range, literal, closed| {
        if !literal
            && !closed
            && source[..range.start]
                .bytes()
                .filter(|b| *b == b'\n')
                .count()
                + 1
                == line
        {
            found = true;
        }
    });
    found
}
