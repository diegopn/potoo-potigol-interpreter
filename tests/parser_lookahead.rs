use potoo_potigol_interpreter::{
    ast::{FunctionBody, StmtKind},
    lex, parse,
};
use std::{hint::black_box, time::Instant};

#[test]
fn consecutive_calls_without_a_following_end_are_expressions() {
    let program = parse("abs(-2)\nabs(-2)\n# fim\nescreva \"fim\"\n").unwrap();
    assert_eq!(program.statements.len(), 3);
    assert!(matches!(
        program.statements[0].kind,
        StmtKind::Expression(_)
    ));
    assert!(matches!(
        program.statements[1].kind,
        StmtKind::Expression(_)
    ));
    assert!(matches!(
        program.statements[2].kind,
        StmtKind::Output { .. }
    ));
}

#[test]
fn function_bodies_keep_their_forms_and_return_types() {
    let program = parse(
        "vazia(x: Inteiro)\nfim\n\
         uma(x: Inteiro) x + 1 fim\n\
         varias(x: Inteiro): Inteiro\n  x + 2\nfim\n\
         expressao(x: Inteiro): Inteiro = x + 3\n",
    )
    .unwrap();
    let functions: Vec<_> = program
        .statements
        .iter()
        .map(|statement| match &statement.kind {
            StmtKind::Function(function) => function,
            _ => panic!("esperava uma função"),
        })
        .collect();
    assert_eq!(functions.len(), 4);
    assert!(
        matches!(&functions[0].body, FunctionBody::Block(block) if block.statements.is_empty())
    );
    assert!(
        matches!(&functions[1].body, FunctionBody::Block(block) if block.statements.len() == 1)
    );
    assert!(
        matches!(&functions[2].body, FunctionBody::Block(block) if block.statements.len() == 1)
    );
    assert!(functions[2].return_type.is_some());
    assert!(matches!(functions[3].body, FunctionBody::Expression(_)));
    assert!(functions[3].return_type.is_some());
}

#[test]
fn nested_blocks_and_incomplete_declarations_keep_their_diagnostics() {
    let nested = "externa(n: Inteiro): Inteiro\n\
                    interna(x: Inteiro): Inteiro\n x + 1\nfim\n\
                    retorne interna(n)\nfim\n";
    assert!(parse(nested).is_ok());
    assert!(parse("se verdadeiro então\nf(1)\nfim\n").is_ok());
    assert!(parse("f(").is_err());
    assert!(parse("def f(x: Inteiro)\n1\n").is_err());

    // A later end token still triggers the existing declaration lookahead.
    let errors = parse("abs(-2)\nse verdadeiro então 1 fim\n").unwrap_err();
    assert_eq!(errors[0].message, "esperava um identificador");
}

#[test]
#[ignore = "run in release to measure parser scaling"]
fn consecutive_calls_scale_without_repeated_suffix_scans() {
    let measure = |count: usize| {
        let source = "abs(-2)\n".repeat(count);
        let start = Instant::now();
        let tokens = lex(black_box(&source)).unwrap();
        let lex_time = start.elapsed();
        black_box(&tokens);
        drop(tokens);

        let mut samples = Vec::new();
        for _ in 0..3 {
            let start = Instant::now();
            let program = parse(black_box(&source)).unwrap();
            samples.push(start.elapsed());
            black_box(&program);
            assert_eq!(program.statements.len(), count);
        }
        samples.sort_unstable();
        eprintln!("{count} calls, lex {lex_time:?}, parse {:?}", samples[1]);
        samples[1]
    };
    let small = measure(2_000);
    let large = measure(8_000);
    assert!(
        large < small * 9,
        "four times the input took {large:?} versus {small:?}"
    );
    for count in [1_000, 4_000, 16_000, 32_000] {
        measure(count);
    }
}
