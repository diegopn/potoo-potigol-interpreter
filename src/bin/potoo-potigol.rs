use std::{
    fs,
    io::{self, BufRead, Write},
    process::ExitCode,
};

use potoo_potigol_interpreter::RuntimeIo;

#[derive(Default)]
struct ConsoleIo {
    output_error: Option<io::Error>,
}

impl ConsoleIo {
    fn flush_output(&mut self) -> io::Result<()> {
        if let Some(error) = self.output_error.take() {
            return Err(error);
        }
        io::stdout().flush()
    }
}

impl RuntimeIo for ConsoleIo {
    fn write(&mut self, text: &str) {
        if self.output_error.is_none() {
            self.output_error = io::stdout().write_all(text.as_bytes()).err();
        }
    }

    fn read_line(
        &mut self,
        prompt: &potoo_potigol_interpreter::InputPrompt,
    ) -> Result<String, String> {
        self.flush_output().map_err(|error| error.to_string())?;
        eprint!(
            "entrada ({}:{}): ",
            prompt.source.line, prompt.source.column
        );
        read_console_line()
    }
}

fn read_console_line() -> Result<String, String> {
    let mut input = String::new();
    if io::stdin()
        .lock()
        .read_line(&mut input)
        .map_err(|error| error.to_string())?
        == 0
    {
        return Err("entrada padrão encerrada".to_owned());
    }
    Ok(input.trim_end_matches(['\r', '\n']).to_owned())
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os();
    let program = arguments.next().unwrap_or_default();
    let Some(source_path) = arguments.next() else {
        eprintln!(
            "Uso: {} <arquivo-fonte>",
            std::path::Path::new(&program).display()
        );
        return ExitCode::FAILURE;
    };
    if arguments.next().is_some() {
        eprintln!(
            "Uso: {} <arquivo-fonte>",
            std::path::Path::new(&program).display()
        );
        return ExitCode::FAILURE;
    }

    let source = match fs::read_to_string(&source_path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!(
                "não foi possível ler {}: {error}",
                std::path::Path::new(&source_path).display()
            );
            return ExitCode::FAILURE;
        }
    };

    let mut console = ConsoleIo::default();
    let execution = potoo_potigol_interpreter::execute(&source, &mut console);
    let flush_result = console.flush_output();
    match execution {
        Ok(_) => match flush_result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("falha na saída: {error}");
                ExitCode::FAILURE
            }
        },
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprintln!("{diagnostic}");
            }
            ExitCode::FAILURE
        }
    }
}
