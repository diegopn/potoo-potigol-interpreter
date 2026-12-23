use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn call_text_member(
        &mut self,
        text: &str,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "divida" => self.split_text_member(text, &arguments, span),
            "get" => self.get_text_member(text, &arguments, span),
            "pegue" | "descarte" => self.take_or_discard_text_member(text, name, &arguments, span),
            "junte" => self.join_text_member(text, &arguments, span),
            "posição" | "posicao" | "contém" | "contem" => {
                self.search_text_member(text, name, &arguments, span)
            }
            "ache" | "find" => self.find_text_member(text, &arguments, span),
            "mapeie" | "map" => self.map_text_member(text, &arguments, span),
            "divida_quando" => self.divide_text_when_member(text, &arguments, span),
            "selecione" | "pegue_enquanto" | "descarte_enquanto" => {
                self.filter_text_member(text, name, &arguments, span)
            }
            "injete" => self.inject_text_member(text, name, arguments, span),
            "remova" => self.remove_text_member(text, &arguments, span),
            "insira" => self.insert_text_member(text, &arguments, span),
            _ => Err(vec![
                self.error(format!("Texto não possui método '{name}'"), span),
            ]),
        }
    }

    fn split_text_member(
        &mut self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let separator = match arguments {
            [] => None,
            [Value::Text(separator)] => Some(separator.as_str()),
            [_] => return Err(vec![self.error("o separador deve ser Texto", span)]),
            _ => {
                return Err(vec![
                    self.error("divida aceita no máximo um separador", span),
                ]);
            }
        };
        let normalized = separator
            .is_none()
            .then(|| normalize_default_text_split(text));
        let input = normalized.as_deref().unwrap_or(text);
        let pattern = separator.unwrap_or(" ");
        let pieces = split_text_regex(input, pattern)
            .ok_or_else(|| vec![self.error("expressão regular inválida", span)])?;
        self.reserve_elements(pieces.len(), span)?;
        self.reserve_collection_bytes(text.len(), span)?;
        Ok(Value::List(pieces.into_iter().map(Value::Text).collect()))
    }

    fn get_text_member(
        &self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("get recebe um índice", span)]);
        }
        let index = self.expect_integer(&arguments[0], span)?;
        let characters = utf16_units(text);
        let index = normalize_index(index, characters.len())
            .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
        Ok(Value::Character(characters[index]))
    }

    fn take_or_discard_text_member(
        &self,
        text: &str,
        name: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error(format!("{name} recebe um número"), span)]);
        }
        let count = self.expect_integer(&arguments[0], span)?.max(0);
        let chars = utf16_units(text);
        let count = usize::try_from(count)
            .unwrap_or(usize::MAX)
            .min(chars.len());
        let result: Vec<u16> = if name == "pegue" {
            chars.into_iter().take(count).collect()
        } else {
            chars.into_iter().skip(count).collect()
        };
        let result = text_from_utf16(&result);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }

    fn join_text_member(
        &mut self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let (prefix, separator, suffix) = match arguments {
            [] => ("", "", ""),
            [Value::Text(separator)] => ("", separator.as_str(), ""),
            [
                Value::Text(prefix),
                Value::Text(separator),
                Value::Text(suffix),
            ] => (prefix.as_str(), separator.as_str(), suffix.as_str()),
            _ => {
                return Err(vec![self.error(
                    "junte recebe um separador ou prefixo, separador e sufixo",
                    span,
                )]);
            }
        };
        let units = utf16_units(text);
        self.reserve_elements(units.len(), span)?;
        let joined = join_utf16_units(&units, separator);
        let mut result = String::from(prefix);
        result.push_str(&joined);
        result.push_str(suffix);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }

    fn search_text_member(
        &self,
        text: &str,
        name: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![
                self.error(format!("{name} recebe um caractere ou texto"), span),
            ]);
        }
        let needle = match &arguments[0] {
            Value::Character(character) => vec![*character],
            Value::Text(text) => utf16_units(text),
            other => {
                return Err(vec![
                    self.error(format!("{name} não aceita {}", other.display()), span),
                ]);
            }
        };
        let units = utf16_units(text);
        let position = unit_subslice_position(&units, &needle);
        if matches!(name, "posição" | "posicao") {
            Ok(Value::Integer(position.map_or(0, |index| index as i32 + 1)))
        } else {
            Ok(Value::Logical(position.is_some()))
        }
    }

    fn find_text_member(
        &mut self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("ache recebe uma função", span)]);
        }
        for character in utf16_units(text) {
            self.consume_step(span)?;
            let function = self.copy_value(&arguments[0], span)?;
            let selected = self.apply(function, vec![Value::Character(character)], span)?;
            if self.expect_logical(selected, span)? {
                self.reserve_collection_bytes(std::mem::size_of::<Value>(), span)?;
                return Ok(Value::Option(Some(Box::new(Value::Character(character)))));
            }
        }
        Ok(Value::Option(None))
    }

    fn map_text_member(
        &mut self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("mapeie recebe uma função", span)]);
        }
        let mut mapped = Vec::new();
        for character in utf16_units(text) {
            self.consume_step(span)?;
            let function = self.copy_value(&arguments[0], span)?;
            let value = self.apply(function, vec![Value::Character(character)], span)?;
            let Value::Character(character) = value else {
                return Err(vec![self.error("mapeie deve retornar Caractere", span)]);
            };
            mapped.push(character);
        }
        let result = text_from_utf16(&mapped);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }

    fn divide_text_when_member(
        &mut self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("divida_quando recebe uma função", span)]);
        }
        let mut groups = Vec::<Vec<u16>>::new();
        for character in utf16_units(text) {
            self.consume_step(span)?;
            let split = if let Some(previous) = groups.last().and_then(|group| group.last()) {
                let function = self.copy_value(&arguments[0], span)?;
                let result = self.apply(
                    function,
                    vec![Value::Character(*previous), Value::Character(character)],
                    span,
                )?;
                self.expect_logical(result, span)?
            } else {
                false
            };
            if split || groups.is_empty() {
                groups.push(Vec::new());
            }
            groups.last_mut().unwrap().push(character);
        }
        self.reserve_elements(groups.len(), span)?;
        self.reserve_collection_bytes(text.len(), span)?;
        Ok(Value::List(
            groups
                .into_iter()
                .map(|group| Value::Text(text_from_utf16(&group)))
                .collect(),
        ))
    }

    fn filter_text_member(
        &mut self,
        text: &str,
        name: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error(format!("{name} recebe uma função"), span)]);
        }
        let characters = utf16_units(text);
        if name == "selecione" {
            let mut result = Vec::new();
            for character in characters {
                self.consume_step(span)?;
                let function = self.copy_value(&arguments[0], span)?;
                let selected = self.apply(function, vec![Value::Character(character)], span)?;
                if self.expect_logical(selected, span)? {
                    result.push(character);
                }
            }
            let result = text_from_utf16(&result);
            self.check_string_size(result.len(), span)?;
            return Ok(Value::Text(result));
        }

        let mut count = 0;
        for character in &characters {
            self.consume_step(span)?;
            let function = self.copy_value(&arguments[0], span)?;
            let selected = self.apply(function, vec![Value::Character(*character)], span)?;
            if !self.expect_logical(selected, span)? {
                break;
            }
            count += 1;
        }
        let result: Vec<u16> = if name == "pegue_enquanto" {
            characters.into_iter().take(count).collect()
        } else {
            characters.into_iter().skip(count).collect()
        };
        let result = text_from_utf16(&result);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }

    fn inject_text_member(
        &mut self,
        text: &str,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let [Value::Function(reducer)] = arguments.as_slice() {
            let mut characters = utf16_units(text).into_iter();
            let Some(first) = characters.next() else {
                return Err(vec![
                    self.error("injete sem acumulador exige Texto não vazio", span),
                ]);
            };
            let mut accumulator = Value::Character(first);
            for character in characters {
                self.consume_step(span)?;
                accumulator = self.apply(
                    Value::Function(reducer.clone()),
                    vec![accumulator, Value::Character(character)],
                    span,
                )?;
            }
            return Ok(accumulator);
        }
        if arguments.len() == 1 {
            return Ok(Value::Function(Rc::new(Callable::Partial {
                callable: Rc::new(Callable::Member {
                    receiver: Value::Text(text.to_owned()),
                    name: name.to_owned(),
                }),
                arguments,
            })));
        }
        let [initial, reducer] = arguments.as_slice() else {
            return Err(vec![self.error("injete recebe acumulador e função", span)]);
        };
        let mut accumulator = self.copy_value(initial, span)?;
        for character in utf16_units(text) {
            self.consume_step(span)?;
            accumulator = self.apply(
                reducer.clone(),
                vec![accumulator, Value::Character(character)],
                span,
            )?;
        }
        Ok(accumulator)
    }

    fn remove_text_member(
        &self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("remova recebe uma posição", span)]);
        }
        let mut characters = utf16_units(text);
        let index = self.expect_integer(&arguments[0], span)?;
        if let Some(index) = index
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .filter(|index| *index < characters.len())
        {
            characters.remove(index);
        }
        let result = text_from_utf16(&characters);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }

    fn insert_text_member(
        &self,
        text: &str,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 2 {
            return Err(vec![self.error("insira recebe posição e valor", span)]);
        }
        let position = self.expect_integer(&arguments[0], span)?;
        let mut characters = utf16_units(text);
        let insert_at = usize::try_from(position.wrapping_sub(1))
            .unwrap_or(0)
            .min(characters.len());
        let insertion = match &arguments[1] {
            Value::Character(character) => vec![*character],
            Value::Text(text) => utf16_units(text),
            other => {
                return Err(vec![
                    self.error(format!("insira não aceita {}", other.display()), span),
                ]);
            }
        };
        characters.splice(insert_at..insert_at, insertion);
        let result = text_from_utf16(&characters);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }
}
