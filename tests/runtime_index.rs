use potoo_potigol_interpreter::{InputPrompt, RuntimeIo, execute};

#[derive(Default)]
struct Output {
    text: String,
}

impl RuntimeIo for Output {
    fn write(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn read_line(&mut self, _: &InputPrompt) -> Result<String, String> {
        Err("unexpected input".to_owned())
    }
}

#[test]
fn indexed_lists_preserve_evaluation_order_and_coercion() {
    let cases = [
        (
            "var i := 0\nproximo(): Inteiro\n  i := i + 1\n  retorne i\nfim\nvalores = [10, 20, 30]\nescreva valores[proximo()]\nescreva valores[proximo()]\nescreva i",
            "10\n20\n2\n",
        ),
        (
            "var valores := [10, 20]\nmude(): Inteiro\n  valores := [30, 40]\n  retorne 1\nfim\nescreva valores[mude()]\nescreva valores[1]",
            "10\n30\n",
        ),
        (
            "valores: Lista[Real] = [1, 2, 3]\nescreva valores[1]\nescreva valores[-1]",
            "1.0\n3.0\n",
        ),
    ];
    for (source, expected) in cases {
        let mut output = Output::default();
        execute(source, &mut output).unwrap();
        assert_eq!(output.text, expected, "{source}");
    }
}

#[test]
fn indexed_lists_report_out_of_bounds() {
    for index in [0, 3, -3] {
        let source = format!("valores = [10, 20]\nescreva valores[{index}]");
        let errors = execute(&source, &mut Output::default()).unwrap_err();
        assert!(errors[0].message.contains("índice fora dos limites"));
    }
}
