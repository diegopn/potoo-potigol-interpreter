use potoo_potigol_interpreter::{
    ast::{ExprKind, StmtKind, StringPart},
    parse,
};

#[test]
fn postfix_chains_keep_their_structure_and_spans() {
    let source = "escreva f(1)[2].campo";
    let program = parse(source).unwrap();
    let StmtKind::Output { value, .. } = &program.statements[0].kind else {
        panic!("expected output");
    };
    assert_eq!(
        &source[value.span.start.byte_offset..value.span.end.byte_offset],
        "f(1)[2].campo"
    );
    let ExprKind::Member { receiver, name } = &value.kind else {
        panic!("expected member");
    };
    assert_eq!(name, "campo");
    let ExprKind::Index { receiver, indices } = &receiver.kind else {
        panic!("expected index");
    };
    assert_eq!(indices.len(), 1);
    assert!(matches!(receiver.kind, ExprKind::Call { .. }));
}

#[test]
fn interpolation_locations_follow_unicode_and_escapes() {
    let source = r#"escreva "ação\\\\{1}á{2 + 3}""#;
    let program = parse(source).unwrap();
    let StmtKind::Output { value, .. } = &program.statements[0].kind else {
        panic!("expected output");
    };
    let ExprKind::Text(parts) = &value.kind else {
        panic!("expected text");
    };
    let expressions: Vec<_> = parts
        .iter()
        .filter_map(|part| match part {
            StringPart::Expression(expression) => Some(expression),
            _ => None,
        })
        .collect();
    assert_eq!(expressions.len(), 2);
    for (expression, expected) in expressions.iter().zip(["1", "2 + 3"]) {
        let span = expression.span;
        assert_eq!(
            &source[span.start.byte_offset..span.end.byte_offset],
            expected
        );
        assert_eq!(
            span.start.column,
            source[..span.start.byte_offset].chars().count() + 1
        );
    }
}

#[test]
fn equals_inside_a_call_does_not_create_a_binding() {
    assert!(parse("escreva f(1 == 2)").is_ok());
    assert!(parse("f(x = 2)").is_err());
    assert!(parse("val f = x => x\nescreva f(1)").is_ok());
}
