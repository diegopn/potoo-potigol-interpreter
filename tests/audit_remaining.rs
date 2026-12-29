use potoo_potigol_interpreter::{InputPrompt, RuntimeIo, execute};
use std::collections::VecDeque;

#[derive(Default)]
struct TestIo {
    input: VecDeque<String>,
    output: String,
}
impl RuntimeIo for TestIo {
    fn write(&mut self, text: &str) {
        self.output.push_str(text);
    }
    fn read_line(&mut self, _: &InputPrompt) -> Result<String, String> {
        self.input.pop_front().ok_or_else(|| "sem entrada".into())
    }
}

#[test]
fn update_uses_one_based_indices() {
    let mut io = TestIo::default();
    execute("escreva [1, 2, 3].atualize(3, 5)", &mut io).unwrap();
    assert_eq!(io.output, "[1, 2, 5]\n");
    for index in [0, 4] {
        assert!(
            execute(
                &format!("escreva [1, 2, 3].atualize({index}, 5)"),
                &mut TestIo::default()
            )
            .is_err()
        );
    }
}

#[test]
fn numeric_input_rejects_suffixes_and_nonfinite_values() {
    for (source, input) in [
        ("x = leia_inteiro", "12abc"),
        ("x = leia_real", "1.5xyz"),
        ("x = leia_real", "NaN"),
        ("x = leia_real", "1e999"),
    ] {
        let mut io = TestIo {
            input: [input.into()].into(),
            ..Default::default()
        };
        assert!(execute(source, &mut io).is_err());
    }
}

#[test]
fn empty_top_level_function_without_def_is_accepted() {
    let mut io = TestIo::default();
    execute("f()\nfim\nescreva \"ok\"", &mut io).unwrap();
    assert_eq!(io.output, "ok\n");
}
