use potoo_potigol_interpreter::{editor_identifiers, parse};

#[test]
fn identifiers_keep_first_occurrence_order_across_scopes() {
    let source = "a = 1\nf(a: Inteiro): Inteiro\n  b = a\n  retorne b\nfim\nc = 3";
    let program = parse(source).unwrap();
    assert_eq!(editor_identifiers(&program), ["a", "f", "b", "c"]);
}
