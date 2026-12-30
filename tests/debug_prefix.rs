use potoo_potigol_interpreter::{complete_debug_prefix, parse};

#[test]
fn closes_only_nested_conditionals_without_executing() {
    let prefix = "se verdadeiro entao\nse falso entao\nescreva 1\n";
    let completed = complete_debug_prefix(prefix).unwrap();
    assert!(completed.ends_with("fim\nfim\n"));
    assert!(parse(&completed).is_ok());
}

#[test]
fn rejects_open_loops_functions_and_incomplete_expressions() {
    for prefix in [
        "para i de 1 ate 2 faca\nescreva i\n",
        "enquanto verdadeiro faca\nescreva 1\n",
        "def f(x)\nescreva x\n",
        "se verdadeiro entao\nescreva 1 +",
    ] {
        assert!(complete_debug_prefix(prefix).is_none(), "{prefix}");
    }
}

#[test]
fn literals_and_completed_blocks_do_not_add_closures() {
    let prefix = "escreva \"se fim\"\nse verdadeiro entao\nescreva 1\nfim\n";
    assert_eq!(complete_debug_prefix(prefix).as_deref(), Some(prefix));
    assert!(parse(prefix).is_ok());
    assert_eq!(complete_debug_prefix(""), Some(String::new()));
}

#[test]
fn incomplete_expression_is_also_rejected_by_strict_parser() {
    assert!(parse("escreva 1 +").is_err());
}
