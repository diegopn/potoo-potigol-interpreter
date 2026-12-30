use potoo_potigol_interpreter::{editor_import_context, editor_jerimum_members};

#[test]
fn completion_recognizes_only_native_import_literals() {
    let source = "use \"jer";
    let context = editor_import_context(source, source.chars().count()).unwrap();
    assert_eq!(context.start, 5);
    assert_eq!(context.prefix, "jer");
    assert!(context.needs_quote);
    let source = "  use \"jerimum\"";
    let context = editor_import_context(source, 9).unwrap();
    assert!(!context.needs_quote);
    for source in [
        "# use \"jer",
        "escreva \"use \\\"jer",
        "use nome",
        "x = \"jer",
    ] {
        assert!(
            editor_import_context(source, source.chars().count()).is_none(),
            "{source}"
        );
    }
}

#[test]
fn member_completion_respects_import_and_parameter_scope() {
    let source = "use \"jerimum\"\ndef desenhe(g: Graphics2D): Nada\n g.\nfim";
    let cursor = source[..source.find("g.").unwrap() + 2].chars().count();
    assert!(editor_jerimum_members(source, cursor, "g").contains(&"drawLine"));
    assert!(editor_jerimum_members(source, cursor, "outro").is_empty());
    for source in [
        "jogo.",
        "# use \"jerimum\"\njogo.",
        "use \"Jerimum\"\njogo.",
    ] {
        assert!(editor_jerimum_members(source, source.chars().count(), "jogo").is_empty());
    }
}
