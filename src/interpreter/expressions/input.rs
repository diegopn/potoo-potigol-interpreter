use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn read_input_list(
        &mut self,
        arguments: &[Expr],
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() > 1 {
            return Err(vec![
                self.error("leitura de lista aceita no máximo um argumento", span),
            ]);
        }
        let argument = if let Some(argument) = arguments.first() {
            Some(self.evaluate_expression(argument)?)
        } else {
            None
        };
        let values = match argument {
            Some(Value::Integer(count)) => {
                if count < 0 {
                    return Err(vec![self.error("a quantidade não pode ser negativa", span)]);
                }
                let count = usize::try_from(count)
                    .map_err(|_| vec![self.error("quantidade inválida", span)])?;
                self.reserve_elements(count, span)?;
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    let value = self.read_scalar(data_type, span)?;
                    self.reserve_value_payload(&value, span)?;
                    values.push(value);
                }
                if count > 0 {
                    self.pending_input_tokens.clear();
                }
                values
            }
            Some(Value::Text(separator)) => {
                let line = self.read_line(DataType::Text, span)?;
                let fields = if separator.is_empty() {
                    utf16_units(&line)
                        .into_iter()
                        .map(|unit| text_from_utf16(&[unit]))
                        .collect::<Vec<_>>()
                } else {
                    line.split(|character| separator.contains(character))
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                };
                let count = fields.len();
                self.reserve_elements(count, span)?;
                let values = fields
                    .into_iter()
                    .map(|field| self.parse_input_value(data_type, &field, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                self.reserve_values_payload(&values, span)?;
                values
            }
            None => {
                let line = self.read_line(DataType::Text, span)?;
                self.reserve_elements(line.split_whitespace().count(), span)?;
                let fields = line
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let values = fields
                    .into_iter()
                    .map(|field| self.parse_input_value(data_type, &field, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                self.reserve_values_payload(&values, span)?;
                values
            }
            Some(other) => {
                return Err(vec![self.error(
                    format!("argumento de leitura incompatível: {}", other.display()),
                    span,
                )]);
            }
        };
        Ok(Value::List(values))
    }

    pub(in crate::interpreter) fn parse_input_value(
        &self,
        data_type: DataType,
        value: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let parsed = match data_type {
            DataType::Integer => parse_integer_input(value.trim())
                .map(Value::Integer)
                .map_err(|_| "entrada contém um valor que não é Inteiro".to_owned()),
            DataType::Real => parse_real_input(value.trim())
                .map(Value::Real)
                .map_err(|_| "entrada contém um valor que não é Real".to_owned()),
            DataType::Text => Ok(Value::Text(value.to_owned())),
            DataType::Character => {
                let mut characters = value.encode_utf16();
                match (characters.next(), characters.next()) {
                    (Some(character), None) => Ok(Value::Character(character)),
                    _ => Err("entrada contém texto onde se esperava Caractere".to_owned()),
                }
            }
            DataType::Logical => match value.trim().to_lowercase().as_str() {
                "verdadeiro" | "true" => Ok(Value::Logical(true)),
                "falso" | "false" => Ok(Value::Logical(false)),
                _ => Err("entrada contém um valor que não é Lógico".to_owned()),
            },
        };
        parsed.map_err(|message| vec![self.error(message, span)])
    }

    pub(in crate::interpreter) fn check_string_size(
        &self,
        size: usize,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        if size > self.options.max_string_bytes {
            Err(vec![
                self.error("limite de tamanho de texto excedido", span),
            ])
        } else {
            Ok(())
        }
    }
}
