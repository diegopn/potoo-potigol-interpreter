use potoo_potigol_interpreter::{check, parse};

#[test]
fn immutable_bindings_remain_polymorphic_and_mutable_bindings_do_not() {
    let immutable = "id = x => x\na = id(1)\nb = id(\"texto\")";
    assert!(check(&parse(immutable).unwrap()).is_ok());

    let mutable = "var id := x => x\na = id(1)\nb = id(\"texto\")";
    let errors = check(&parse(mutable).unwrap()).unwrap_err();
    assert!(errors[0].message.contains("tipos incompatíveis"));
}

#[test]
fn empty_lists_can_be_instantiated_at_different_types() {
    let immutable = "lista = []\na: Lista[Inteiro] = lista\nb: Lista[Texto] = lista";
    assert!(check(&parse(immutable).unwrap()).is_ok());

    let mutable = "var lista := []\na: Lista[Inteiro] = lista\nb: Lista[Texto] = lista";
    assert!(check(&parse(mutable).unwrap()).is_err());
}

#[test]
#[ignore = "run in release to measure type checking scaling"]
fn concrete_bindings_do_not_rescan_the_environment() {
    use std::{hint::black_box, time::Instant};

    let measure = |count: usize| {
        let source: String = (0..count).map(|i| format!("valor{i} = {i}\n")).collect();
        let program = parse(&source).unwrap();
        let mut samples = Vec::new();
        for _ in 0..5 {
            let start = Instant::now();
            let info = check(black_box(&program)).unwrap();
            samples.push(start.elapsed());
            black_box(&info);
        }
        samples.sort_unstable();
        eprintln!("{count} bindings: {:?}", samples[2]);
        samples[2]
    };
    let small = measure(1_000);
    let large = measure(4_000);
    assert!(large < small * 10, "{large:?} versus {small:?}");
}
