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

#[test]
fn member_completion_handles_other_imports_and_incomplete_source() {
    for source in [
        "use \"outro\"\nuse \"jerimum\"\njogo.",
        "use \"jerimum\"\nx =",
    ] {
        assert!(
            editor_jerimum_members(source, source.chars().count(), "jogo").contains(&"titulo"),
            "{source}"
        );
    }
    for source in [
        "use \"outro\"\nuse \"outro\"\njogo.",
        "escreva \"jerimum\"\nuse \"outro\"\njogo.",
        "def f()\nuse \"jerimum\"\nfim\njogo.",
        "use \"jerimum\\\\\"\njogo.",
    ] {
        assert!(
            editor_jerimum_members(source, source.chars().count(), "jogo").is_empty(),
            "{source}"
        );
    }
}

#[test]
#[ignore = "run in release to measure editor completion scaling"]
fn unrelated_imports_do_not_require_reparsing_each_prefix() {
    use std::{hint::black_box, time::Instant};

    let measure = |count: usize| {
        let source = format!("{}jogo.", "use \"outro\"\n".repeat(count));
        let cursor = source.chars().count();
        let mut samples = Vec::new();
        for _ in 0..5 {
            let start = Instant::now();
            let members = editor_jerimum_members(black_box(&source), cursor, "jogo");
            samples.push(start.elapsed());
            assert!(black_box(members).is_empty());
        }
        samples.sort_unstable();
        eprintln!("{count} imports: {:?}", samples[2]);
        samples[2]
    };
    let small = measure(1_000);
    let large = measure(4_000);
    assert!(large < small * 10, "{large:?} versus {small:?}");
}
