use potoo_potigol_interpreter::call_arguments;

#[test]
fn arguments_keep_original_text_and_nested_delimiters() {
    let source = "@\n  foo(bar(1, 2), [3, 4], \"a, b\", x[1])";
    assert_eq!(
        call_arguments(source, 2, 3),
        ["bar(1, 2)", "[3, 4]", "\"a, b\"", "x[1]"]
    );
}

#[test]
fn rejects_incomplete_or_non_call_positions() {
    assert!(call_arguments("foo(1, bar(2)", 1, 1).is_empty());
    assert!(call_arguments("foo + bar(2)", 1, 1).is_empty());
    assert!(call_arguments("foo()", 1, 9).is_empty());
}
