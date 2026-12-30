use potoo_potigol_interpreter::{
    EditorDiagnosticContext, editor_diagnostic_context, editor_output_command,
};

#[test]
fn distinguishes_field_assignment_from_operators_and_literals() {
    let message = "esperava '=' na declaração de valor";
    assert_eq!(
        editor_diagnostic_context("jogo.titulo = \"teste\"", message, 1, 5),
        Some(EditorDiagnosticContext::FieldAssignment)
    );
    for source in [
        "jogo.titulo := 1",
        "jogo.titulo == 1",
        "jogo.titulo >= 1",
        "jogo.titulo \"texto = valor\"",
        "jogo.titulo # comentário =",
    ] {
        assert_eq!(
            editor_diagnostic_context(source, message, 1, 5),
            None,
            "{source}"
        );
    }
}

#[test]
fn locates_only_an_output_without_an_argument() {
    assert_eq!(
        editor_diagnostic_context("  escreva\nescreva 2", "esperava uma expressão", 2, 1),
        Some(EditorDiagnosticContext::MissingOutputArgument {
            command: "escreva".into(),
            line: 1,
            column: 3,
        })
    );
    assert_eq!(
        editor_output_command("  imprima # comentário", 1).as_deref(),
        Some("imprima")
    );
    assert_eq!(editor_output_command("escreva 1", 1), None);
}

#[test]
fn missing_output_argument_does_not_consume_the_next_statement() {
    use potoo_potigol_interpreter::parse;
    for source in ["escreva\nescreva 2", "imprima\nimprima 2", "escreva"] {
        let diagnostic = parse(source).unwrap_err().remove(0);
        assert_eq!(diagnostic.message, "esperava uma expressão");
        assert_eq!(diagnostic.span.start.line, 1);
        assert_eq!(
            editor_diagnostic_context(
                source,
                &diagnostic.message,
                diagnostic.span.start.line,
                diagnostic.span.start.column,
            ),
            Some(EditorDiagnosticContext::MissingOutputArgument {
                command: source.split_whitespace().next().unwrap().to_owned(),
                line: 1,
                column: 1,
            })
        );
    }
    assert!(parse("escreva\n2").is_ok());
}
