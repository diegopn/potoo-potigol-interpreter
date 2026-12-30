use potoo_potigol_interpreter::{SourceRegionKind, editor_regions};

#[test]
fn regions_preserve_unicode_and_unfinished_delimiters() {
    let source = "ação \"x \\\" y\" # nota\n\"a\nb\" 'a' \"aberto";
    let regions = editor_regions(source, &|| false).unwrap();
    let characters = source.chars().collect::<Vec<_>>();
    let actual = regions
        .iter()
        .map(|region| {
            (
                region.kind,
                characters[region.range.clone()].iter().collect::<String>(),
                region.closed,
            )
        })
        .collect::<Vec<_>>();
    let expected = vec![
        (SourceRegionKind::Literal, "\"x \\\" y\"".to_owned(), true),
        (SourceRegionKind::Comment, "# nota".to_owned(), true),
        (SourceRegionKind::Literal, "\"a\nb\"".to_owned(), true),
        (SourceRegionKind::Literal, "'a'".to_owned(), true),
        (SourceRegionKind::Literal, "\"aberto".to_owned(), false),
    ];
    assert_eq!(actual, expected);
}

#[test]
fn regions_can_be_cancelled_during_a_long_line() {
    use std::cell::Cell;
    let count = Cell::new(0);
    let source = "x".repeat(20_000);
    assert!(
        editor_regions(&source, &|| {
            count.set(count.get() + 1);
            count.get() >= 2
        })
        .is_none()
    );
    assert!(editor_regions("", &|| true).is_none());
}

#[test]
fn invalid_escapes_and_character_values_do_not_hide_later_regions() {
    let source = "\"a\\q\" # nota\n'ab' # fim\n\"ok\"";
    let characters = source.chars().collect::<Vec<_>>();
    let regions = editor_regions(source, &|| false).unwrap();
    let actual = regions
        .iter()
        .map(|region| {
            (
                region.kind,
                characters[region.range.clone()].iter().collect::<String>(),
                region.closed,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            (SourceRegionKind::Literal, "\"a\\q\"".into(), true),
            (SourceRegionKind::Comment, "# nota".into(), true),
            (SourceRegionKind::Literal, "'ab'".into(), true),
            (SourceRegionKind::Comment, "# fim".into(), true),
            (SourceRegionKind::Literal, "\"ok\"".into(), true),
        ]
    );
}

#[test]
fn comment_termination_matches_the_execution_lexer() {
    use potoo_potigol_interpreter::editor_unterminated_comment_on_line;
    for (source, line, expected) in [
        ("# comentário", 1, true),
        ("# comentário\r\n", 1, false),
        ("# comentário\r", 1, true),
        ("# comentário\r@\n", 1, true),
        ("escreva \"# literal\"\n# fim", 2, true),
        ("# válido\n# fim", 1, false),
        ("# válido\n# fim", 2, true),
    ] {
        assert_eq!(
            editor_unterminated_comment_on_line(source, line),
            expected,
            "{source:?}"
        );
    }
}
