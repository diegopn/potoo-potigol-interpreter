use potoo_potigol_interpreter::{
    EditorConstruct, editor_line, editor_missing_jerimum_import, parse,
};

#[test]
fn describes_input_symbols_and_nested_statements_using_native_types() {
    let source = "x = leia_inteiro\nescreva x\ndef dobro(n: Inteiro): Inteiro = n * 2";
    let program = parse(source).unwrap();
    let binding = editor_line(&program, source, 1).unwrap();
    assert_eq!(binding.construct, EditorConstruct::Input);
    assert_eq!(binding.variables[0].type_name, "Inteiro");
    assert_eq!(
        editor_line(&program, source, 2).unwrap().construct,
        EditorConstruct::Output
    );
    assert_eq!(
        editor_line(&program, source, 3).unwrap().construct,
        EditorConstruct::Function
    );
}

#[test]
fn import_and_receiver_resolution_are_scoped() {
    let source = "def desenhe(g: Graphics2D): Nada\n  g.setColor(Cor.VERDE.color)\nfim";
    let program = parse(source).unwrap();
    let call = editor_line(&program, source, 2).unwrap();
    assert!(editor_missing_jerimum_import(&program, &call));
    let imported = format!("use \"jerimum\"\n{source}");
    let program = parse(&imported).unwrap();
    let call = editor_line(&program, &imported, 3).unwrap();
    assert_eq!(
        call.call.as_ref().unwrap().library.as_deref(),
        Some("jerimum")
    );
    assert!(!editor_missing_jerimum_import(&program, &call));
}
