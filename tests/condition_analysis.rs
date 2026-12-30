use potoo_potigol_interpreter::{ConstantCondition, constant_conditions};

#[test]
fn reports_nested_direct_decisions_only() {
    let source = "se verdadeiro então\n  se falso então 1 senão 2 fim\nsenão\n  3\nfim\nse 1 < 2 então 4 senão 5 fim";
    assert_eq!(
        constant_conditions(source),
        vec![
            ConstantCondition {
                value: true,
                line: 1,
                column: 4
            },
            ConstantCondition {
                value: false,
                line: 2,
                column: 6
            },
        ]
    );
    assert!(constant_conditions("se verdadeiro então").is_empty());
}
