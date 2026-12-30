use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn call_list_member(
        &mut self,
        receiver: Value,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let values = self.copy_list_values(&receiver, span)?;
        match name {
            "mapeie" | "map" => self.map_list_member(&receiver, values, &arguments, span),
            "selecione" | "filtre" | "filter" => {
                self.select_list_member(&receiver, values, &arguments, span)
            }
            "pegue_enquanto" | "descarte_enquanto" | "takeWhile" | "dropWhile" => {
                self.slice_while_list_member(&receiver, name, values, &arguments, span)
            }
            "ache" | "find" => self.find_list_member(values, &arguments, span),
            "get" => self.get_list_member(values, &arguments, span),
            "zip" => self.zip_list_member(&receiver, values, &arguments, span),
            "reduza" | "reduce" | "injete" => {
                self.fold_list_member(receiver, name, values, arguments, span)
            }
            "ordene" => {
                if arguments.len() > 1 {
                    return Err(vec![self.error("ordene aceita no máximo uma função", span)]);
                }
                let sorted = self.sort_values(values, arguments.first(), span)?;
                self.collection_value_like(&receiver, sorted)
            }
            "posição" | "posicao" | "contém" | "contem" => {
                self.search_list_member(name, &values, &arguments, span)
            }
            "remova" | "insira" | "atualize" => {
                self.mutate_list_member(receiver, name, values, &arguments, span)
            }
            "junte" => self.join_list_member(&values, &arguments, span),
            "divida_quando" => self.divide_list_member(values, &arguments, span),
            "pegue" | "descarte" => {
                self.take_or_discard_list_member(name, values, &arguments, span)
            }
            _ => Err(vec![
                self.error(format!("lista não possui método '{name}'"), span),
            ]),
        }
    }

    fn map_list_member(
        &mut self,
        receiver: &Value,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("mapeie recebe uma função", span)]);
        }
        self.reserve_elements(values.len(), span)?;
        let mut result = Vec::with_capacity(values.len());
        for value in values {
            self.consume_step(span)?;
            let function = self.copy_value(&arguments[0], span)?;
            let mapped = self.apply(function, vec![value], span)?;
            self.reserve_value_payload(&mapped, span)?;
            result.push(mapped);
        }
        self.collection_value_like(receiver, result)
    }

    fn select_list_member(
        &mut self,
        receiver: &Value,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("selecione recebe uma função", span)]);
        }
        let mut result = Vec::new();
        for value in values {
            self.consume_step(span)?;
            let value_copy = self.copy_value(&value, span)?;
            let function = self.copy_value(&arguments[0], span)?;
            let selected = self.apply(function, vec![value_copy], span)?;
            if self.expect_logical(selected, span)? {
                self.reserve_elements(1, span)?;
                result.push(value);
            }
        }
        self.collection_value_like(receiver, result)
    }

    fn slice_while_list_member(
        &mut self,
        receiver: &Value,
        name: &str,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error(format!("{name} recebe uma função"), span)]);
        }
        let mut count = 0;
        for value in &values {
            self.consume_step(span)?;
            let value_copy = self.copy_value(value, span)?;
            let function = self.copy_value(&arguments[0], span)?;
            let predicate = self.apply(function, vec![value_copy], span)?;
            if !self.expect_logical(predicate, span)? {
                break;
            }
            count += 1;
        }
        let result = if matches!(name, "pegue_enquanto" | "takeWhile") {
            self.reserve_elements(count, span)?;
            values.into_iter().take(count).collect()
        } else {
            self.reserve_elements(values.len().saturating_sub(count), span)?;
            values.into_iter().skip(count).collect()
        };
        self.collection_value_like(receiver, result)
    }

    fn find_list_member(
        &mut self,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("ache recebe uma função", span)]);
        }
        for value in values {
            self.consume_step(span)?;
            let predicate = self.copy_value(&arguments[0], span)?;
            let candidate = self.copy_value(&value, span)?;
            let selected = self.apply(predicate, vec![candidate], span)?;
            if self.expect_logical(selected, span)? {
                return Ok(Value::Option(Some(Box::new(value))));
            }
        }
        Ok(Value::Option(None))
    }

    fn get_list_member(
        &mut self,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("get recebe um índice", span)]);
        }
        let index = self.expect_integer(&arguments[0], span)?;
        let index = normalize_index(index, values.len())
            .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
        values
            .into_iter()
            .nth(index)
            .ok_or_else(|| vec![self.error("índice fora dos limites", span)])
    }

    fn zip_list_member(
        &mut self,
        receiver: &Value,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("zip recebe uma coleção", span)]);
        }
        let right = match &arguments[0] {
            Value::List(_) | Value::MutableList(_) => self.copy_list_values(&arguments[0], span)?,
            Value::Text(text) => {
                let characters = utf16_units(text);
                self.reserve_elements(characters.len(), span)?;
                characters.into_iter().map(Value::Character).collect()
            }
            Value::Tuple(values) => self.copy_value_vec(values, span)?,
            other => {
                return Err(vec![
                    self.error(format!("zip não aceita {}", other.display()), span),
                ]);
            }
        };
        let count = values.len().min(right.len());
        self.reserve_elements(count.saturating_mul(3), span)?;
        let zipped = values
            .into_iter()
            .zip(right)
            .take(count)
            .map(|(left, right)| Value::Tuple(vec![left, right]))
            .collect();
        self.collection_value_like(receiver, zipped)
    }

    fn fold_list_member(
        &mut self,
        receiver: Value,
        name: &str,
        values: Vec<Value>,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() == 1 && !matches!(arguments[0], Value::Function(_)) {
            return Ok(Value::Function(Rc::new(Callable::Partial {
                callable: Rc::new(Callable::Member {
                    receiver,
                    name: name.to_owned(),
                }),
                arguments,
            })));
        }
        let inject = name == "injete";
        let (mut accumulator, reducer, remaining) = match (inject, arguments.as_slice()) {
            (false, [Value::Function(reducer)]) => {
                let Some(first) = values.first() else {
                    return Err(vec![self.error("reduza não aceita lista vazia", span)]);
                };
                (
                    self.copy_value(first, span)?,
                    Value::Function(reducer.clone()),
                    values.into_iter().skip(1).collect::<Vec<_>>(),
                )
            }
            (true, [Value::Function(_)]) => {
                let Some(first) = values.first() else {
                    return Err(vec![
                        self.error("injete sem acumulador exige lista não vazia", span),
                    ]);
                };
                let first = self.copy_value(first, span)?;
                self.reserve_elements(values.len().saturating_sub(1), span)?;
                let reducer = self.copy_value(&arguments[0], span)?;
                (
                    first,
                    reducer,
                    values.into_iter().skip(1).collect::<Vec<_>>(),
                )
            }
            (_, [initial, Value::Function(reducer)]) => (
                self.copy_value(initial, span)?,
                Value::Function(reducer.clone()),
                values,
            ),
            (false, _) => {
                return Err(vec![self.error("reduza recebe acumulador e função", span)]);
            }
            (true, _) => {
                return Err(vec![self.error("injete recebe acumulador e função", span)]);
            }
        };
        for value in remaining {
            self.consume_step(span)?;
            accumulator = self.apply(reducer.clone(), vec![accumulator, value], span)?;
        }
        Ok(accumulator)
    }

    fn search_list_member(
        &self,
        name: &str,
        values: &[Value],
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            let message = if matches!(name, "posição" | "posicao") {
                "posição recebe um valor"
            } else {
                "contém recebe um valor"
            };
            return Err(vec![self.error(message, span)]);
        }
        if matches!(name, "posição" | "posicao") {
            let position = values
                .iter()
                .position(|value| value == &arguments[0])
                .map_or(0, |index| index as i32 + 1);
            Ok(Value::Integer(position))
        } else {
            Ok(Value::Logical(values.contains(&arguments[0])))
        }
    }

    fn mutate_list_member(
        &mut self,
        receiver: Value,
        name: &str,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "remova" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("remova recebe uma posição", span)]);
                }
                let index = self.expect_integer(&arguments[0], span)?;
                let mut result = values;
                if let Some(index) = index
                    .checked_sub(1)
                    .and_then(|index| usize::try_from(index).ok())
                    .filter(|index| *index < result.len())
                {
                    result.remove(index);
                }
                self.collection_value_like(&receiver, result)
            }
            "insira" | "atualize" => {
                if arguments.len() != 2 {
                    return Err(vec![
                        self.error(format!("{name} recebe posição e valor"), span),
                    ]);
                }
                let index = self.expect_integer(&arguments[0], span)?;
                if name == "insira" {
                    self.reserve_elements(1, span)?;
                    self.reserve_cloned_value_payload(&arguments[1], 1, span)?;
                    let mut result = values;
                    let insert_at = usize::try_from(index.wrapping_sub(1))
                        .unwrap_or(0)
                        .min(result.len());
                    result.insert(insert_at, arguments[1].clone());
                    return self.collection_value_like(&receiver, result);
                }
                let index = index
                    .checked_sub(1)
                    .and_then(|index| usize::try_from(index).ok())
                    .filter(|index| *index < values.len())
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                let replacement = if matches!(arguments[1], Value::Function(_)) {
                    let current = self.copy_value(&values[index], span)?;
                    self.apply(arguments[1].clone(), vec![current], span)?
                } else {
                    self.copy_value(&arguments[1], span)?
                };
                let mut result = values;
                result[index] = replacement;
                if let Value::MutableList(target) = receiver {
                    *target.borrow_mut() = result;
                    Ok(Value::MutableList(target))
                } else {
                    Ok(Value::List(result))
                }
            }
            _ => unreachable!("only list mutation methods enter this function"),
        }
    }

    fn join_list_member(
        &self,
        values: &[Value],
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() > 3 || arguments.len() == 2 {
            return Err(vec![
                self.error("junte recebe zero, um ou três argumentos", span),
            ]);
        }
        let (prefix, separator, suffix) = match arguments {
            [] => ("", "", ""),
            [Value::Text(separator)] => ("", separator.as_str(), ""),
            [
                Value::Text(prefix),
                Value::Text(separator),
                Value::Text(suffix),
            ] => (prefix.as_str(), separator.as_str(), suffix.as_str()),
            _ => {
                return Err(vec![
                    self.error("argumentos de junte devem ser Texto", span),
                ]);
            }
        };
        let mut result = String::from(prefix);
        result.push_str(
            &values
                .iter()
                .map(Value::display)
                .collect::<Vec<_>>()
                .join(separator),
        );
        result.push_str(suffix);
        self.check_string_size(result.len(), span)?;
        Ok(Value::Text(result))
    }

    fn divide_list_member(
        &mut self,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error("divida_quando recebe uma função", span)]);
        }
        let mut groups = Vec::<Vec<Value>>::new();
        for value in values {
            self.consume_step(span)?;
            let split = if let Some(previous) = groups.last().and_then(|group| group.last()) {
                let previous = self.copy_value(previous, span)?;
                let value_copy = self.copy_value(&value, span)?;
                let function = self.copy_value(&arguments[0], span)?;
                let split_result = self.apply(function, vec![previous, value_copy], span)?;
                self.expect_logical(split_result, span)?
            } else {
                false
            };
            if split || groups.is_empty() {
                groups.push(Vec::new());
            }
            groups.last_mut().unwrap().push(value);
        }
        self.reserve_elements(groups.len(), span)?;
        Ok(Value::List(groups.into_iter().map(Value::List).collect()))
    }

    fn take_or_discard_list_member(
        &mut self,
        name: &str,
        values: Vec<Value>,
        arguments: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() != 1 {
            return Err(vec![self.error(format!("{name} recebe um número"), span)]);
        }
        let count = self.expect_integer(&arguments[0], span)?.max(0) as usize;
        let result = if name == "pegue" {
            values.into_iter().take(count).collect()
        } else {
            values.into_iter().skip(count).collect()
        };
        Ok(Value::List(result))
    }
}
