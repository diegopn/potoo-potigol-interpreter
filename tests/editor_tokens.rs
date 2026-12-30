use potoo_potigol_interpreter::{EditorTokenKind, editor_tokens};

#[test]
fn highlights_native_tokens_without_matching_inside_identifiers_or_literals() {
    let source = "ação2 se verdadeiro 12 3.14 \"se 42\" # se 9\n";
    let characters: Vec<_> = source.chars().collect();
    let tokens = editor_tokens(source, &|| false).unwrap();
    let values: Vec<_> = tokens
        .iter()
        .map(|token| {
            (
                characters[token.range.clone()].iter().collect::<String>(),
                token.kind,
            )
        })
        .collect();
    assert_eq!(
        values,
        vec![
            ("ação2".into(), EditorTokenKind::Identifier),
            ("se".into(), EditorTokenKind::Keyword),
            ("verdadeiro".into(), EditorTokenKind::Keyword),
            ("12".into(), EditorTokenKind::Number),
            ("3.14".into(), EditorTokenKind::Number),
        ]
    );
    assert!(editor_tokens(source, &|| true).is_none());
}
