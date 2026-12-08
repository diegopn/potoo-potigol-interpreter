use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn write_output(
        &mut self,
        text: &str,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        self.output_bytes = self.output_bytes.saturating_add(text.len());
        if self.output_bytes > self.options.max_output_bytes {
            return Err(vec![self.error("limite de saída excedido", span)]);
        }
        self.io.write(text);
        Ok(())
    }

    pub(in crate::interpreter) fn read_scalar(
        &mut self,
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if matches!(data_type, DataType::Integer | DataType::Real) {
            let token = self.read_input_token(data_type, span)?;
            return self.parse_input_value(data_type, &token, span);
        }
        let line = self.read_line(data_type, span)?;
        self.parse_input_value(data_type, &line, span)
    }

    pub(in crate::interpreter) fn read_input_token(
        &mut self,
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<String> {
        while self.pending_input_tokens.is_empty() {
            let line = self.read_line(data_type, span)?;
            self.pending_input_tokens
                .extend(line.split_whitespace().map(str::to_owned));
        }
        Ok(self.pending_input_tokens.pop_front().unwrap())
    }

    pub(in crate::interpreter) fn read_line(
        &mut self,
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<String> {
        if self.io.should_stop() {
            return Err(vec![self.error("execução interrompida", span)]);
        }
        let prompt = InputPrompt {
            data_type,
            source: span.start,
        };
        let line = match self.io.read_line(&prompt) {
            Ok(line) => line,
            Err(message) => {
                self.eof = true;
                return Err(vec![self.error(message, span)]);
            }
        };
        let line = line.trim_end_matches(['\r', '\n']).to_owned();
        self.check_string_size(line.len(), span)?;
        Ok(line)
    }

    pub(in crate::interpreter) fn expect_integer(
        &self,
        value: &Value,
        span: SourceSpan,
    ) -> RuntimeResult<i32> {
        if let Value::Integer(value) = value {
            Ok(*value)
        } else {
            Err(vec![self.error("esperava um Inteiro", span)])
        }
    }

    pub(in crate::interpreter) fn expect_logical(
        &self,
        value: Value,
        span: SourceSpan,
    ) -> RuntimeResult<bool> {
        if let Value::Logical(value) = value {
            Ok(value)
        } else {
            Err(vec![self.error("esperava um Lógico", span)])
        }
    }

    pub(in crate::interpreter) fn resolve_field_reference(
        &mut self,
        value: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let Value::FieldReference(object, field) = value {
            let object = object.borrow();
            if let Some(value) = object.fields.get(&field) {
                self.copy_value(value, span)
            } else {
                Ok(Value::Nothing)
            }
        } else {
            Ok(value)
        }
    }

    pub(in crate::interpreter) fn error(
        &self,
        message: impl Into<String>,
        span: SourceSpan,
    ) -> Diagnostic {
        Diagnostic::new(DiagnosticKind::Runtime, message, span)
    }
}
