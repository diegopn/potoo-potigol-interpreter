use potoo_potigol_interpreter::editor_expression;

#[test]
fn original_text_and_targets_follow_native_spans() {
    let source =
        "var nota := 1\nnota := (2 + 3) * 4 escreva \"ação\"\nse verdadeiro então 1 senão 2 fim";
    let assignment = editor_expression(source, 2, 1).unwrap();
    assert_eq!(assignment.text.as_deref(), Some("(2 + 3) * 4"));
    assert_eq!(assignment.target.as_deref(), Some("nota"));
    let column = source
        .lines()
        .nth(1)
        .unwrap()
        .split("escreva")
        .next()
        .unwrap()
        .chars()
        .count()
        + 1;
    assert_eq!(
        editor_expression(source, 2, column)
            .unwrap()
            .text
            .as_deref(),
        Some("\"ação\"")
    );
    assert_eq!(
        editor_expression(source, 3, 1).unwrap().text.as_deref(),
        Some("verdadeiro")
    );
}

#[test]
fn invalid_source_and_unknown_positions_are_omitted() {
    assert!(editor_expression("se verdadeiro então", 1, 1).is_none());
    assert!(editor_expression("escreva 1", 1, 99).is_none());
}
