use potoo_potigol_interpreter::statement_range;

#[test]
fn selects_continued_expression_with_invalid_token() {
    let source = "escreva 1\n+ @\nescreva 2";
    let range = statement_range(source, 2, 3).unwrap();
    assert_eq!(&source[range], "escreva 1\n+ @");
    let source = "escreva \"ação # literal\"\r\n@\r\nescreva 2";
    let range = statement_range(source, 2, 1).unwrap();
    assert_eq!(&source[range], "@");
}

#[test]
fn groups_nested_arguments_and_rejects_unbalanced_source() {
    let source = "escreva (1 + @)\nescreva 2";
    let range = statement_range(source, 1, 14).unwrap();
    assert_eq!(&source[range], "escreva (1 + @)");
    assert!(statement_range("escreva (\n  1", 2, 3).is_none());
    assert!(statement_range(source, 0, 1).is_none());
}

#[test]
fn long_comment_runs_do_not_break_continuations() {
    let source = format!(
        "escreva 1\n{}+ @\nescreva 2",
        "# comentário\n".repeat(24_000)
    );
    let range = statement_range(&source, 24_002, 3).unwrap();
    assert!(source[range].starts_with("escreva 1\n"));
}

#[test]
fn long_blank_lines_do_not_rescan_for_every_later_statement() {
    let source = format!("{}\n{}", " ".repeat(80_000), "escreva 1\n".repeat(20_000));
    assert!(statement_range(&source, 1, 1).is_none());
    let range = statement_range(&source, 2, 1).unwrap();
    assert_eq!(&source[range], "escreva 1");
}

#[test]
fn selects_only_statements_on_the_target_physical_line() {
    let source = "escreva 1\r\n   \r\n  escreva ação";
    assert!(statement_range(source, 2, 2).is_none());
    let range = statement_range(source, 3, 1).unwrap();
    assert_eq!(&source[range], "escreva ação");
}
