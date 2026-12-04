impl<'a> Interpreter<'a> {
    fn evaluate_unary(
        &self,
        operator: &str,
        value: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match (operator, value) {
            ("+", Value::Character(value)) => Ok(Value::Integer(i32::from(value))),
            ("+", value @ (Value::Integer(_) | Value::Real(_) | Value::BigInteger(_))) => Ok(value),
            ("-", Value::Character(value)) => Ok(Value::Integer(-i32::from(value))),
            ("-", Value::Integer(value)) => Ok(Value::Integer(value.wrapping_neg())),
            ("-", Value::Real(value)) => Ok(Value::Real(-value)),
            ("-", Value::BigInteger(value)) => Ok(Value::BigInteger(bigint::negate(&value))),
            ("não" | "nao", Value::Logical(value)) => Ok(Value::Logical(!value)),
            _ => Err(vec![
                self.error("operando inválido para operador unário", span),
            ]),
        }
    }

    fn evaluate_binary(
        &mut self,
        left: &Expr,
        operator: &str,
        right: &Expr,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left = self.evaluate_expression(left)?;
        if operator == "e" {
            let left = self.expect_logical(left, span)?;
            return if left {
                self.evaluate_expression(right)
            } else {
                Ok(Value::Logical(false))
            };
        }
        if operator == "ou" {
            let left = self.expect_logical(left, span)?;
            return if left {
                Ok(Value::Logical(true))
            } else {
                self.evaluate_expression(right)
            };
        }
        let right = self.evaluate_expression(right)?;
        match operator {
            "==" => Ok(Value::Logical(left == right)),
            "<>" => Ok(Value::Logical(left != right)),
            "<" | "<=" | ">" | ">=" => {
                let order = compare_values(&left, &right)
                    .ok_or_else(|| vec![self.error("valores não podem ser ordenados", span)])?;
                Ok(Value::Logical(match operator {
                    "<" => order.is_lt(),
                    "<=" => order.is_le(),
                    ">" => order.is_gt(),
                    _ => order.is_ge(),
                }))
            }
            "::" => {
                let values = match right {
                    Value::List(mut values) => {
                        self.reserve_elements(1, span)?;
                        self.reserve_value_payload(&left, span)?;
                        values.insert(0, left);
                        values
                    }
                    Value::MutableList(values) => {
                        let values = values.borrow();
                        self.reserve_value_vec_copy(&values, span)?;
                        self.reserve_elements(1, span)?;
                        self.reserve_value_payload(&left, span)?;
                        let mut copy = values.clone();
                        copy.insert(0, left);
                        copy
                    }
                    _ => {
                        return Err(vec![
                            self.error("o lado direito de '::' deve ser lista", span),
                        ]);
                    }
                };
                Ok(Value::List(values))
            }
            "formato" => {
                let Value::Text(format) = right else {
                    return Err(vec![self.error("formato espera um Texto", span)]);
                };
                let result = format_value(&left, &format, self.options.max_string_bytes)
                    .map_err(|()| vec![self.error("limite de tamanho de texto excedido", span)])?
                    .ok_or_else(|| vec![self.error("formato inválido para este valor", span)])?;
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "+" => self.add_values(left, right, span),
            "-" => self.subtract_values(left, right, span),
            "*" => self.multiply_values(left, right, span),
            "/" => {
                let left = numeric_f64(&left)
                    .ok_or_else(|| vec![self.error("operação exige números", span)])?;
                let right = numeric_f64(&right)
                    .ok_or_else(|| vec![self.error("operação exige números", span)])?;
                if right == 0.0 {
                    return Err(vec![self.error("divisão por zero", span)]);
                }
                Ok(Value::Real(left / right))
            }
            "div" | "mod" => {
                let left = numericize_character(left);
                let right = numericize_character(right);
                if matches!(left, Value::BigInteger(_)) || matches!(right, Value::BigInteger(_)) {
                    let left = bigint_repr(&left)
                        .ok_or_else(|| vec![self.error("div e mod exigem inteiros", span)])?;
                    let right = bigint_repr(&right)
                        .ok_or_else(|| vec![self.error("div e mod exigem inteiros", span)])?;
                    self.bigint_operation(
                        &left,
                        &right,
                        if operator == "div" { '/' } else { '%' },
                        span,
                    )
                } else if operator == "mod"
                    && (matches!(left, Value::Real(_)) || matches!(right, Value::Real(_)))
                {
                    let left = numeric_f64(&left)
                        .ok_or_else(|| vec![self.error("mod exige números", span)])?;
                    let right = numeric_f64(&right)
                        .ok_or_else(|| vec![self.error("mod exige números", span)])?;
                    if right == 0.0 {
                        return Err(vec![self.error("divisão por zero", span)]);
                    }
                    Ok(Value::Real(left % right))
                } else {
                    let left = self.expect_integer(&left, span)?;
                    let right = self.expect_integer(&right, span)?;
                    if right == 0 {
                        return Err(vec![self.error("divisão por zero", span)]);
                    }
                    let value = if operator == "div" {
                        left.wrapping_div(right)
                    } else {
                        left.wrapping_rem(right)
                    };
                    Ok(Value::Integer(value))
                }
            }
            "^" => self.power_values(left, right, span),
            _ => Err(vec![
                self.error(format!("operador '{operator}' desconhecido"), span),
            ]),
        }
    }

    fn add_values(&mut self, left: Value, right: Value, span: SourceSpan) -> RuntimeResult<Value> {
        if let Value::Text(mut text) = left {
            text.push_str(&right.display());
            self.check_string_size(text.len(), span)?;
            return Ok(Value::Text(text));
        }
        if matches!(&left, Value::Character(_)) && matches!(&right, Value::Text(_)) {
            let Value::Character(character) = left else {
                unreachable!()
            };
            let Value::Text(text) = right else {
                unreachable!()
            };
            let mut result = String::from_utf16_lossy(&[character]);
            result.push_str(&text);
            self.check_string_size(result.len(), span)?;
            return Ok(Value::Text(result));
        }
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Integer(left.wrapping_add(right)))
            }
            (Value::Real(left), Value::Real(right)) => Ok(Value::Real(left + right)),
            (Value::Integer(left), Value::Real(right)) => Ok(Value::Real(left as f64 + right)),
            (Value::Real(left), Value::Integer(right)) => Ok(Value::Real(left + right as f64)),
            (Value::BigInteger(left), Value::Real(right)) => Ok(Value::Real(
                left.parse::<f64>().unwrap_or(f64::INFINITY) + right,
            )),
            (Value::Real(left), Value::BigInteger(right)) => Ok(Value::Real(
                left + right.parse::<f64>().unwrap_or(f64::INFINITY),
            )),
            (Value::BigInteger(left), Value::Integer(right)) => {
                self.bigint_operation(&left, &right.to_string(), '+', span)
            }
            (Value::Integer(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left.to_string(), &right, '+', span)
            }
            (Value::BigInteger(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left, &right, '+', span)
            }
            (Value::List(mut left), Value::List(right)) => {
                self.reserve_elements(right.len(), span)?;
                left.extend(right);
                Ok(Value::List(left))
            }
            (Value::MutableList(left), Value::List(right)) => {
                let left = left.borrow();
                self.reserve_value_vec_copy(&left, span)?;
                self.reserve_elements(right.len(), span)?;
                let mut values = left.clone();
                values.extend(right);
                Ok(Value::List(values))
            }
            (Value::MutableList(left), Value::MutableList(right)) => {
                let left = left.borrow();
                let right = right.borrow();
                self.reserve_value_vec_copy(&left, span)?;
                self.reserve_elements(right.len(), span)?;
                self.reserve_cloned_values_payload(&right, span)?;
                let mut values = left.clone();
                values.extend(right.iter().cloned());
                Ok(Value::List(values))
            }
            (Value::List(mut left), Value::MutableList(right)) => {
                let right = right.borrow();
                self.reserve_elements(right.len(), span)?;
                self.reserve_cloned_values_payload(&right, span)?;
                left.extend(right.iter().cloned());
                Ok(Value::List(left))
            }
            _ => Err(vec![self.error("valores incompatíveis para '+'", span)]),
        }
    }

    fn subtract_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if matches!(&left, Value::List(_) | Value::MutableList(_))
            && matches!(&right, Value::List(_) | Value::MutableList(_))
        {
            let mut values = self.copy_list_values(&left, span)?;
            for removed in self.copy_list_values(&right, span)? {
                if let Some(index) = values.iter().position(|value| value == &removed) {
                    values.remove(index);
                }
            }
            return Ok(Value::List(values));
        }
        if let (Value::Text(left_text), Value::Text(remove)) = (&left, &right) {
            let mut units = utf16_units(left_text);
            for unit in utf16_units(remove) {
                if let Some(index) = units.iter().position(|candidate| *candidate == unit) {
                    units.remove(index);
                }
            }
            let text = text_from_utf16(&units);
            self.check_string_size(text.len(), span)?;
            return Ok(Value::Text(text));
        }
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Integer(left.wrapping_sub(right)))
            }
            (Value::Real(left), Value::Real(right)) => Ok(Value::Real(left - right)),
            (Value::Integer(left), Value::Real(right)) => Ok(Value::Real(left as f64 - right)),
            (Value::Real(left), Value::Integer(right)) => Ok(Value::Real(left - right as f64)),
            (Value::BigInteger(left), Value::Real(right)) => Ok(Value::Real(
                left.parse::<f64>().unwrap_or(f64::INFINITY) - right,
            )),
            (Value::Real(left), Value::BigInteger(right)) => Ok(Value::Real(
                left - right.parse::<f64>().unwrap_or(f64::INFINITY),
            )),
            (Value::BigInteger(left), Value::Integer(right)) => {
                self.bigint_operation(&left, &right.to_string(), '-', span)
            }
            (Value::Integer(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left.to_string(), &right, '-', span)
            }
            (Value::BigInteger(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left, &right, '-', span)
            }
            _ => Err(vec![self.error("valores incompatíveis para '-'", span)]),
        }
    }

    fn multiply_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Integer(left.wrapping_mul(right)))
            }
            (Value::Real(left), Value::Real(right)) => Ok(Value::Real(left * right)),
            (Value::Integer(left), Value::Real(right)) => Ok(Value::Real(left as f64 * right)),
            (Value::Real(left), Value::Integer(right)) => Ok(Value::Real(left * right as f64)),
            (Value::BigInteger(left), Value::Real(right)) => Ok(Value::Real(
                left.parse::<f64>().unwrap_or(f64::INFINITY) * right,
            )),
            (Value::Real(left), Value::BigInteger(right)) => Ok(Value::Real(
                left * right.parse::<f64>().unwrap_or(f64::INFINITY),
            )),
            (Value::BigInteger(left), Value::Integer(right)) => {
                self.bigint_operation(&left, &right.to_string(), '*', span)
            }
            (Value::Integer(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left.to_string(), &right, '*', span)
            }
            (Value::BigInteger(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left, &right, '*', span)
            }
            (Value::Text(text), Value::Integer(count))
            | (Value::Integer(count), Value::Text(text)) => {
                if count < 0 {
                    return Err(vec![self.error("repetição de texto negativa", span)]);
                }
                let count = usize::try_from(count)
                    .map_err(|_| vec![self.error("repetição de texto inválida", span)])?;
                let size = text.len().saturating_mul(count);
                self.check_string_size(size, span)?;
                Ok(Value::Text(text.repeat(count)))
            }
            _ => Err(vec![self.error("valores incompatíveis para '*'", span)]),
        }
    }

    fn power_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Real((left as f64).powf(right as f64)))
            }
            (Value::BigInteger(base), Value::BigInteger(exponent)) => {
                let exponent = exponent.parse::<u64>().map_err(|_| {
                    vec![self.error("expoente de BigInt inválido ou negativo", span)]
                })?;
                self.bigint_power(&base, exponent, span)
            }
            (Value::BigInteger(base), Value::Integer(exponent)) if exponent >= 0 => {
                self.bigint_power(&base, exponent as u64, span)
            }
            (Value::Integer(base), Value::BigInteger(exponent)) => {
                let exponent = exponent.parse::<u64>().map_err(|_| {
                    vec![self.error("expoente de BigInt inválido ou negativo", span)]
                })?;
                self.bigint_power(&base.to_string(), exponent, span)
            }
            (left, right) => {
                let left = numeric_f64(&left)
                    .ok_or_else(|| vec![self.error("base numérica inválida", span)])?;
                let right = numeric_f64(&right)
                    .ok_or_else(|| vec![self.error("expoente numérico inválido", span)])?;
                Ok(Value::Real(left.powf(right)))
            }
        }
    }

    fn member_value(
        &mut self,
        receiver: Value,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if name == "texto" {
            return Ok(Value::Text(receiver.display()));
        }
        if name == "qual_tipo" {
            return Ok(Value::Text(runtime_type_name(&receiver)));
        }
        match receiver {
            Value::TypeName(type_name) if type_name.starts_with("Jerimum") => {
                self.jerimum_member_value(&type_name, name, span)
            }
            value @ Value::TypeName(_) => Ok(Value::Function(Rc::new(Callable::Member {
                receiver: value,
                name: name.to_owned(),
            }))),
            Value::JerimumObject(object) => self.jerimum_object_member_value(object, name, span),
            Value::List(values) => self.list_member_value(Value::List(values), name, span),
            Value::MutableList(values) => {
                self.list_member_value(Value::MutableList(values), name, span)
            }
            Value::Text(text) => self.text_member_value(&text, name, span),
            value @ (Value::Integer(_)
            | Value::Real(_)
            | Value::BigInteger(_)
            | Value::Character(_)) => self.numeric_member_value(value, name, span),
            Value::Tuple(values) => {
                let index = tuple_member_index(name).ok_or_else(|| {
                    vec![self.error(format!("tupla não possui membro '{name}'"), span)]
                })?;
                let value = values.get(index).ok_or_else(|| {
                    vec![self.error(format!("tupla não possui membro '{name}'"), span)]
                })?;
                self.copy_value(value, span)
            }
            Value::Object(object) => {
                let object_fields = object.borrow();
                if let Some(value) = object_fields.fields.get(name) {
                    return self.copy_value(value, span);
                }
                drop(object_fields);
                let class_name = object.borrow().class_name.clone();
                let Some((declaration, method)) = self.method_declaration(&class_name, name) else {
                    return Err(vec![self.error(
                        format!("membro '{name}' não existe em '{class_name}'"),
                        span,
                    )]);
                };
                let callable = Value::Function(Rc::new(Callable::Function {
                    declaration: method.clone(),
                    environment: self
                        .class_environments
                        .get(&declaration.name)
                        .cloned()
                        .unwrap_or_else(|| self.environment.clone()),
                    owner: Some(declaration.name),
                    receiver: Some(Value::Object(object)),
                }));
                if method.parameters.is_empty() {
                    self.apply(callable, Vec::new(), span)
                } else {
                    Ok(callable)
                }
            }
            other => Err(vec![self.error(
                format!("tipo {} não possui membro '{name}'", other.display()),
                span,
            )]),
        }
    }

    fn list_member_value(
        &mut self,
        receiver: Value,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let values = self.copy_list_values(&receiver, span)?;
        match name {
            "tamanho" | "size" => Ok(Value::Integer(values.len() as i32)),
            "cabeça" | "cabeca" | "primeiro" => match values.first() {
                Some(value) => self.copy_value(value, span),
                None => Err(vec![self.error("lista vazia não possui cabeça", span)]),
            },
            "último" | "ultimo" => match values.last() {
                Some(value) => self.copy_value(value, span),
                None => Err(vec![
                    self.error("lista vazia não possui último elemento", span),
                ]),
            },
            "cauda" => {
                self.reserve_elements(values.len().saturating_sub(1), span)?;
                self.collection_value_like(&receiver, values.into_iter().skip(1).collect())
            }
            "vazia" => Ok(Value::Logical(values.is_empty())),
            "inverta" => {
                let mut values = values;
                values.reverse();
                self.collection_value_like(&receiver, values)
            }
            "ordene" => {
                let sorted = self.sort_values(values, None, span)?;
                self.collection_value_like(&receiver, sorted)
            }
            "junte" => {
                let text = values.iter().map(Value::display).collect::<String>();
                self.check_string_size(text.len(), span)?;
                Ok(Value::Text(text))
            }
            "mutável" | "mutavel" => Ok(Value::MutableList(Rc::new(RefCell::new(values)))),
            "imutável" | "imutavel" => Ok(Value::List(values)),
            "lista" | "para_lista" => self.collection_value_like(&receiver, values),
            _ => Ok(Value::Function(Rc::new(Callable::Member {
                receiver,
                name: name.to_owned(),
            }))),
        }
    }

    fn collection_value_like(&self, source: &Value, values: Vec<Value>) -> RuntimeResult<Value> {
        match source {
            Value::MutableList(_) => Ok(Value::MutableList(Rc::new(RefCell::new(values)))),
            _ => Ok(Value::List(values)),
        }
    }

    fn text_member_value(
        &mut self,
        text: &str,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "tamanho" => Ok(Value::Integer(text.encode_utf16().count() as i32)),
            "maiúsculo" | "maiusculo" => {
                let result = text.to_uppercase();
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "minúsculo" | "minusculo" => {
                let result = text.to_lowercase();
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "inverta" => Ok(Value::Text(text.chars().rev().collect())),
            "inteiro" => Ok(Value::Integer(parse_integer_prefix(text))),
            "real" => Ok(Value::Real(parse_real_prefix(text))),
            "lista" => {
                let units = utf16_units(text);
                self.reserve_elements(units.len(), span)?;
                let characters = units.into_iter().map(Value::Character).collect::<Vec<_>>();
                Ok(Value::List(characters))
            }
            "cabeça" | "cabeca" => text
                .encode_utf16()
                .next()
                .map(Value::Character)
                .ok_or_else(|| vec![self.error("Texto vazio não possui cabeça", span)]),
            "primeiro" => text
                .encode_utf16()
                .next()
                .map(Value::Character)
                .ok_or_else(|| vec![self.error("Texto vazio não possui primeiro caractere", span)]),
            "último" | "ultimo" => utf16_units(text)
                .last()
                .copied()
                .map(Value::Character)
                .ok_or_else(|| vec![self.error("Texto vazio não possui último caractere", span)]),
            "cauda" => {
                let units = utf16_units(text);
                let result = text_from_utf16(&units[usize::from(!units.is_empty())..]);
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "ordene" => {
                let mut characters = utf16_units(text);
                self.reserve_elements(characters.len(), span)?;
                let mut failure = None;
                characters.sort_unstable_by(|left, right| {
                    if failure.is_some() {
                        return std::cmp::Ordering::Equal;
                    }
                    if let Err(error) = self.consume_step(span) {
                        failure = Some(error);
                        return std::cmp::Ordering::Equal;
                    }
                    left.cmp(right)
                });
                if let Some(error) = failure {
                    return Err(error);
                }
                let result = text_from_utf16(&characters);
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "divida" => self.call_text_member(text, name, Vec::new(), span),
            "get" | "pegue" | "descarte" | "junte" | "posição" | "posicao" | "contém"
            | "contem" | "selecione" | "ache" | "find" | "injete" | "pegue_enquanto"
            | "descarte_enquanto" | "remova" | "insira" | "mapeie" | "map" | "divida_quando" => {
                Ok(Value::Function(Rc::new(Callable::Member {
                    receiver: Value::Text(text.to_owned()),
                    name: name.to_owned(),
                })))
            }
            _ => Err(vec![
                self.error(format!("Texto não possui membro '{name}'"), span),
            ]),
        }
    }

    fn numeric_member_value(
        &self,
        value: Value,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "inteiro" => match &value {
                Value::BigInteger(value) => {
                    let negative = value.starts_with('-');
                    let digits = value.strip_prefix('-').unwrap_or(value);
                    let integer = digits.bytes().fold(0_i32, |integer, digit| {
                        integer
                            .wrapping_mul(10)
                            .wrapping_add(i32::from(digit - b'0'))
                    });
                    Ok(Value::Integer(if negative {
                        integer.wrapping_neg()
                    } else {
                        integer
                    }))
                }
                _ => numeric_f64(&value)
                    .map(|number| Value::Integer(number as i32))
                    .ok_or_else(|| vec![self.error("conversão para Inteiro inválida", span)]),
            },
            "real" => numeric_f64(&value)
                .map(Value::Real)
                .ok_or_else(|| vec![self.error("conversão para Real inválida", span)]),
            "piso" => numeric_f64(&value)
                .map(|number| Value::Real(number.floor()))
                .ok_or_else(|| vec![self.error("conversão para Real inválida", span)]),
            "teto" => numeric_f64(&value)
                .map(|number| Value::Real(number.ceil()))
                .ok_or_else(|| vec![self.error("conversão para Real inválida", span)]),
            "arredonde" => numeric_f64(&value)
                .map(|number| Value::Integer(jvm_math_round(number) as i32))
                .ok_or_else(|| vec![self.error("conversão para Inteiro inválida", span)]),
            "pow" if matches!(&value, Value::BigInteger(_)) => {
                Ok(Value::Function(Rc::new(Callable::Member {
                    receiver: value,
                    name: name.to_owned(),
                })))
            }
            "caractere" | "caracter" => {
                let Some(number) = numeric_f64(&value) else {
                    return Err(vec![self.error("conversão para Caractere inválida", span)]);
                };
                Ok(Value::Character(number as i32 as u16))
            }
            _ => Err(vec![self.error(
                format!("tipo {} não possui membro '{name}'", value.display()),
                span,
            )]),
        }
    }

    fn call_numeric_member(
        &mut self,
        receiver: Value,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match (receiver, name, arguments.as_slice()) {
            (Value::BigInteger(base), "pow", [Value::Integer(exponent)]) if *exponent >= 0 => {
                self.bigint_power(&base, *exponent as u64, span)
            }
            (Value::Real(value), "arredonde", [Value::Integer(digits)]) => {
                let factor = 10_f64.powi((*digits).clamp(-308, 308) as i32);
                let rounded = if factor.is_finite() && (value * factor).is_finite() {
                    (jvm_math_round(value * factor) as f64) / factor
                } else {
                    value
                };
                Ok(Value::Real(rounded))
            }
            (Value::Real(value), "arredonde", []) => {
                Ok(Value::Integer(jvm_math_round(value) as i32))
            }
            (receiver, _, _) => Err(vec![self.error(
                format!("{} não possui método '{name}'", receiver.display()),
                span,
            )]),
        }
    }

    fn index_value(
        &mut self,
        receiver: Value,
        index: i32,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match receiver {
            Value::List(values) | Value::Tuple(values) => {
                let index = normalize_index(index, values.len())
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                let value = values
                    .get(index)
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                self.copy_value(value, span)
            }
            Value::MutableList(values) => {
                let values = values.borrow();
                let index = normalize_index(index, values.len())
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                let value = values
                    .get(index)
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                self.copy_value(value, span)
            }
            Value::Text(text) => {
                let units = utf16_units(&text);
                let index = normalize_index(index, units.len())
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                Ok(Value::Character(units[index]))
            }
            other => {
                return Err(vec![
                    self.error(format!("{} não aceita índice", other.display()), span),
                ]);
            }
        }
    }

    fn evaluate_match(
        &mut self,
        value: &Expr,
        cases: &[MatchCase],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let value = self.evaluate_expression(value)?;
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        for case in cases {
            let mut bindings = Vec::new();
            if !self.collect_pattern_bindings(&case.pattern, &value, &mut bindings)? {
                continue;
            }
            let matched = self.with_child_environment(|interpreter| {
                for (name, value) in bindings {
                    Environment::define(&interpreter.environment, name, value, false)
                        .map_err(|message| vec![interpreter.error(message, case.pattern.span)])?;
                }
                if let Some(guard) = &case.guard {
                    let guard_value = interpreter.evaluate_expression(guard)?;
                    if interpreter.pending_return.is_some() {
                        return Ok(None);
                    }
                    if !interpreter.expect_logical(guard_value, guard.span)? {
                        return Ok(None);
                    }
                }
                match interpreter.execute_block(&case.value)? {
                    Flow::Next(value) => Ok(Some(value)),
                    Flow::Return(value) => {
                        interpreter.pending_return = Some(value);
                        Ok(Some(Value::Nothing))
                    }
                }
            })?;
            if let Some(value) = matched {
                return Ok(value);
            }
        }
        Err(vec![
            self.error("nenhum caso de escolha corresponde ao valor", span),
        ])
    }

    fn evaluate_comprehension(
        &mut self,
        generators: &[ForGenerator],
        index: usize,
        body: &Block,
        results: &mut Vec<Value>,
    ) -> RuntimeResult<()> {
        if self.pending_return.is_some() {
            return Ok(());
        }
        let Some(generator) = generators.get(index) else {
            let result = match self.execute_block(body)? {
                Flow::Next(value) => value,
                Flow::Return(value) => {
                    self.pending_return = Some(value);
                    return Ok(());
                }
            };
            self.reserve_elements(1, body.span)?;
            self.reserve_value_payload(&result, body.span)?;
            results.push(result);
            return Ok(());
        };
        for item in self.generator_values(generator)? {
            self.consume_step(generator.span)?;
            self.with_child_environment(|interpreter| {
                interpreter.bind_pattern(&generator.pattern, item, false)?;
                if let Some(condition) = &generator.condition {
                    let condition = interpreter.evaluate_expression(condition)?;
                    if interpreter.pending_return.is_some() {
                        return Ok(());
                    }
                    if !interpreter.expect_logical(condition, generator.span)? {
                        return Ok(());
                    }
                }
                interpreter.evaluate_comprehension(generators, index + 1, body, results)
            })?;
            if self.pending_return.is_some() {
                return Ok(());
            }
        }
        Ok(())
    }

    fn call_member(
        &mut self,
        receiver: Value,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match receiver {
            Value::List(values) => {
                self.call_list_member(Value::List(values), name, arguments, span)
            }
            Value::MutableList(values) => {
                self.call_list_member(Value::MutableList(values), name, arguments, span)
            }
            Value::Text(text) => self.call_text_member(&text, name, arguments, span),
            value @ (Value::Integer(_)
            | Value::Real(_)
            | Value::BigInteger(_)
            | Value::Character(_)) => self.call_numeric_member(value, name, arguments, span),
            Value::TypeName(type_name) if type_name.starts_with("Jerimum") => {
                self.call_jerimum_member(&type_name, name, arguments, span)
            }
            Value::TypeName(type_name) => self.call_type_factory(&type_name, name, arguments, span),
            Value::JerimumObject(object) => self.call_jerimum_object(object, name, arguments, span),
            Value::Object(object) => {
                let class_name = object.borrow().class_name.clone();
                let Some((declaration, method)) = self.method_declaration(&class_name, name) else {
                    return Err(vec![self.error(
                        format!("método '{name}' não existe em '{class_name}'"),
                        span,
                    )]);
                };
                let callable = Value::Function(Rc::new(Callable::Function {
                    declaration: method.clone(),
                    environment: self
                        .class_environments
                        .get(&declaration.name)
                        .cloned()
                        .unwrap_or_else(|| self.environment.clone()),
                    owner: Some(declaration.name),
                    receiver: Some(Value::Object(object)),
                }));
                self.apply(callable, arguments, span)
            }
            other => Err(vec![self.error(
                format!("tipo {} não possui método '{name}'", other.display()),
                span,
            )]),
        }
    }

    fn call_type_factory(
        &mut self,
        type_name: &str,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let (dimensions, mutable) = match (type_name, name) {
            ("Lista", "imutável" | "imutavel") => (arguments.len().saturating_sub(1), false),
            ("Lista", "mutável" | "mutavel") => (arguments.len().saturating_sub(1), true),
            ("Matriz", "imutável" | "imutavel") => (2, false),
            ("Matriz", "mutável" | "mutavel") => (2, true),
            ("Cubo", "imutável" | "imutavel") => (3, false),
            ("Cubo", "mutável" | "mutavel") => (3, true),
            _ => {
                return Err(vec![self.error(
                    format!("{type_name} não possui construtor '{name}'"),
                    span,
                )]);
            }
        };
        if dimensions == 0 || arguments.len() != dimensions + 1 {
            return Err(vec![self.error(
                format!("{type_name}.{name} recebeu quantidade incorreta de argumentos"),
                span,
            )]);
        }
        let mut sizes = Vec::with_capacity(dimensions);
        for argument in arguments.iter().take(dimensions) {
            let size = self.expect_integer(argument, span)?;
            sizes.push(size.max(0) as usize);
        }
        let (_, storage_elements) = nested_list_counts(&sizes)
            .ok_or_else(|| vec![self.error("dimensões excedem o limite", span)])?;
        self.reserve_elements(storage_elements, span)?;
        let initial = match arguments.last() {
            Some(value) => self.copy_value(value, span)?,
            None => Value::Nothing,
        };
        let leaf_count = sizes.iter().product();
        self.reserve_cloned_value_payload(&initial, leaf_count, span)?;
        let values = make_nested_list(&sizes, &initial);
        if mutable {
            Ok(Value::MutableList(Rc::new(RefCell::new(values))))
        } else {
            Ok(Value::List(values))
        }
    }

    fn call_type_factory_expressions(
        &mut self,
        type_name: &str,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let mutable = match (type_name, name) {
            ("Lista" | "Matriz", "imutável" | "imutavel") => false,
            ("Lista" | "Matriz", "mutável" | "mutavel") => true,
            ("Cubo", "imutável" | "imutavel") => false,
            ("Cubo", "mutável" | "mutavel") => true,
            _ => {
                return Err(vec![self.error(
                    format!("{type_name} não possui construtor '{name}'"),
                    span,
                )]);
            }
        };
        let dimensions = match type_name {
            "Lista" => arguments.len().saturating_sub(1),
            "Matriz" => 2,
            "Cubo" => 3,
            _ => 0,
        };
        if dimensions == 0 || arguments.len() != dimensions + 1 {
            return Err(vec![self.error(
                format!("{type_name}.{name} recebeu quantidade incorreta de argumentos"),
                span,
            )]);
        }
        let mut sizes = Vec::with_capacity(dimensions);
        for argument in arguments.iter().take(dimensions) {
            let value = self.evaluate_expression(argument)?;
            let size = self.expect_integer(&value, argument.span)?.max(0) as usize;
            sizes.push(size);
        }
        let (_, storage_elements) = nested_list_counts(&sizes)
            .ok_or_else(|| vec![self.error("dimensões excedem o limite", span)])?;
        self.reserve_elements(storage_elements, span)?;
        let values = self.evaluate_nested_list(&sizes, arguments.last().unwrap(), span)?;
        if mutable {
            Ok(Value::MutableList(Rc::new(RefCell::new(values))))
        } else {
            Ok(Value::List(values))
        }
    }

    fn evaluate_nested_list(
        &mut self,
        sizes: &[usize],
        initializer: &Expr,
        span: SourceSpan,
    ) -> RuntimeResult<Vec<Value>> {
        let Some((&size, remainder)) = sizes.split_first() else {
            return Ok(Vec::new());
        };
        let mut values = Vec::with_capacity(size);
        if remainder.is_empty() {
            for _ in 0..size {
                let value = self.evaluate_expression(initializer)?;
                self.reserve_value_payload(&value, span)?;
                values.push(value);
            }
        } else {
            for _ in 0..size {
                values.push(Value::List(self.evaluate_nested_list(
                    remainder,
                    initializer,
                    span,
                )?));
            }
        }
        Ok(values)
    }

    fn call_text_member(
        &mut self,
        text: &str,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "divida" => {
                let separator = match arguments.as_slice() {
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
                let count = pieces.len();
                self.reserve_elements(count, span)?;
                self.reserve_collection_bytes(text.len(), span)?;
                Ok(Value::List(pieces.into_iter().map(Value::Text).collect()))
            }
            "get" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("get recebe um índice", span)]);
                }
                let index = self.expect_integer(&arguments[0], span)?;
                let characters = utf16_units(text);
                let index = normalize_index(index, characters.len())
                    .ok_or_else(|| vec![self.error("índice fora dos limites", span)])?;
                Ok(Value::Character(characters[index]))
            }
            "pegue" | "descarte" => {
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
            "junte" => {
                let (prefix, separator, suffix) = match arguments.as_slice() {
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
            "posição" | "posicao" | "contém" | "contem" => {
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
                if matches!(name, "posição" | "posicao") {
                    let position =
                        unit_subslice_position(&units, &needle).map_or(0, |index| index as i32 + 1);
                    Ok(Value::Integer(position))
                } else {
                    Ok(Value::Logical(
                        unit_subslice_position(&units, &needle).is_some(),
                    ))
                }
            }
            "ache" | "find" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("ache recebe uma função", span)]);
                }
                for character in utf16_units(text) {
                    let function = self.copy_value(&arguments[0], span)?;
                    let selected = self.apply(function, vec![Value::Character(character)], span)?;
                    if self.expect_logical(selected, span)? {
                        self.reserve_collection_bytes(std::mem::size_of::<Value>(), span)?;
                        return Ok(Value::Option(Some(Box::new(Value::Character(character)))));
                    }
                }
                Ok(Value::Option(None))
            }
            "mapeie" | "map" => {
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
            "divida_quando" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("divida_quando recebe uma função", span)]);
                }
                let mut groups = Vec::<Vec<u16>>::new();
                for character in utf16_units(text) {
                    self.consume_step(span)?;
                    let split = if let Some(previous) = groups.last().and_then(|group| group.last())
                    {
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
            "selecione" | "pegue_enquanto" | "descarte_enquanto" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error(format!("{name} recebe uma função"), span)]);
                }
                let characters = utf16_units(text);
                if name == "selecione" {
                    let mut result = Vec::new();
                    for character in characters {
                        self.consume_step(span)?;
                        let function = self.copy_value(&arguments[0], span)?;
                        let selected =
                            self.apply(function, vec![Value::Character(character)], span)?;
                        if self.expect_logical(selected, span)? {
                            result.push(character);
                        }
                    }
                    let result = text_from_utf16(&result);
                    self.check_string_size(result.len(), span)?;
                    Ok(Value::Text(result))
                } else {
                    let mut count = 0;
                    for character in &characters {
                        self.consume_step(span)?;
                        let function = self.copy_value(&arguments[0], span)?;
                        let selected =
                            self.apply(function, vec![Value::Character(*character)], span)?;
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
            }
            "injete" => {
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
            "remova" => {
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
            "insira" => {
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
            _ => Err(vec![
                self.error(format!("Texto não possui método '{name}'"), span),
            ]),
        }
    }

    fn call_list_member(
        &mut self,
        receiver: Value,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let values = self.copy_list_values(&receiver, span)?;
        match name {
            "mapeie" | "map" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("mapeie recebe uma função", span)]);
                }
                self.reserve_elements(values.len(), span)?;
                let mut result = Vec::with_capacity(values.len());
                for value in values {
                    let function = self.copy_value(&arguments[0], span)?;
                    let mapped = self.apply(function, vec![value], span)?;
                    self.reserve_value_payload(&mapped, span)?;
                    result.push(mapped);
                }
                self.collection_value_like(&receiver, result)
            }
            "selecione" | "filtre" | "filter" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("selecione recebe uma função", span)]);
                }
                let mut result = Vec::new();
                for value in values {
                    let value_copy = self.copy_value(&value, span)?;
                    let function = self.copy_value(&arguments[0], span)?;
                    let selected = self.apply(function, vec![value_copy], span)?;
                    if self.expect_logical(selected, span)? {
                        self.reserve_elements(1, span)?;
                        result.push(value);
                    }
                }
                self.collection_value_like(&receiver, result)
            }
            "pegue_enquanto" | "descarte_enquanto" | "takeWhile" | "dropWhile" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error(format!("{name} recebe uma função"), span)]);
                }
                let mut count = 0;
                for value in &values {
                    let value_copy = self.copy_value(value, span)?;
                    let function = self.copy_value(&arguments[0], span)?;
                    let predicate = self.apply(function, vec![value_copy], span)?;
                    let matches = self.expect_logical(predicate, span)?;
                    if !matches {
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
                self.collection_value_like(&receiver, result)
            }
            "ache" | "find" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("ache recebe uma função", span)]);
                }
                for value in values {
                    let predicate = self.copy_value(&arguments[0], span)?;
                    let candidate = self.copy_value(&value, span)?;
                    let selected = self.apply(predicate, vec![candidate], span)?;
                    if self.expect_logical(selected, span)? {
                        return Ok(Value::Option(Some(Box::new(value))));
                    }
                }
                Ok(Value::Option(None))
            }
            "get" => {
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
            "zip" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("zip recebe uma coleção", span)]);
                }
                let right = match &arguments[0] {
                    Value::List(_) | Value::MutableList(_) => {
                        self.copy_list_values(&arguments[0], span)?
                    }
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
                self.collection_value_like(&receiver, zipped)
            }
            "reduza" | "reduce" => {
                if arguments.len() == 1 && !matches!(arguments[0], Value::Function(_)) {
                    return Ok(Value::Function(Rc::new(Callable::Partial {
                        callable: Rc::new(Callable::Member {
                            receiver,
                            name: name.to_owned(),
                        }),
                        arguments,
                    })));
                }
                let (mut accumulator, reducer, remaining) = match arguments.as_slice() {
                    [Value::Function(reducer)] => {
                        let Some(first) = values.first() else {
                            return Err(vec![self.error("reduza não aceita lista vazia", span)]);
                        };
                        (
                            self.copy_value(first, span)?,
                            Value::Function(reducer.clone()),
                            values.into_iter().skip(1).collect::<Vec<_>>(),
                        )
                    }
                    [initial, Value::Function(reducer)] => (
                        self.copy_value(initial, span)?,
                        Value::Function(reducer.clone()),
                        values,
                    ),
                    _ => return Err(vec![self.error("reduza recebe acumulador e função", span)]),
                };
                for value in remaining {
                    self.consume_step(span)?;
                    accumulator = self.apply(reducer.clone(), vec![accumulator, value], span)?;
                }
                Ok(accumulator)
            }
            "injete" => {
                if arguments.len() == 1 && !matches!(arguments[0], Value::Function(_)) {
                    return Ok(Value::Function(Rc::new(Callable::Partial {
                        callable: Rc::new(Callable::Member {
                            receiver,
                            name: name.to_owned(),
                        }),
                        arguments,
                    })));
                }
                let (mut accumulator, reducer, remaining) = match arguments.as_slice() {
                    [Value::Function(_)] => {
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
                    [initial, Value::Function(reducer)] => (
                        self.copy_value(initial, span)?,
                        Value::Function(reducer.clone()),
                        values,
                    ),
                    _ => return Err(vec![self.error("injete recebe acumulador e função", span)]),
                };
                for value in remaining {
                    self.consume_step(span)?;
                    accumulator = self.apply(reducer.clone(), vec![accumulator, value], span)?;
                }
                Ok(accumulator)
            }
            "ordene" => {
                if arguments.len() > 1 {
                    return Err(vec![self.error("ordene aceita no máximo uma função", span)]);
                }
                let sorted = self.sort_values(values, arguments.first(), span)?;
                self.collection_value_like(&receiver, sorted)
            }
            "posição" | "posicao" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("posição recebe um valor", span)]);
                }
                let position = values
                    .iter()
                    .position(|value| value == &arguments[0])
                    .map_or(0, |index| index as i32 + 1);
                Ok(Value::Integer(position))
            }
            "contém" | "contem" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("contém recebe um valor", span)]);
                }
                Ok(Value::Logical(values.contains(&arguments[0])))
            }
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
                let index = usize::try_from(index)
                    .ok()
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
            "junte" => {
                if arguments.len() > 3 || arguments.len() == 2 {
                    return Err(vec![
                        self.error("junte recebe zero, um ou três argumentos", span),
                    ]);
                }
                let (prefix, separator, suffix) = match arguments.as_slice() {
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
            "divida_quando" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("divida_quando recebe uma função", span)]);
                }
                let mut groups = Vec::<Vec<Value>>::new();
                for value in values {
                    let split = if let Some(previous) = groups.last().and_then(|group| group.last())
                    {
                        let previous = self.copy_value(previous, span)?;
                        let value_copy = self.copy_value(&value, span)?;
                        let function = self.copy_value(&arguments[0], span)?;
                        let split_result =
                            self.apply(function, vec![previous, value_copy], span)?;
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
                Ok(Value::List(
                    groups.into_iter().map(Value::List).collect::<Vec<_>>(),
                ))
            }
            "pegue" | "descarte" => {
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
            _ => Err(vec![
                self.error(format!("lista não possui método '{name}'"), span),
            ]),
        }
    }

    fn sort_values(
        &mut self,
        mut values: Vec<Value>,
        key_or_comparator: Option<&Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Vec<Value>> {
        let Some(function) = key_or_comparator else {
            let mut invalid = false;
            let mut failure = None;
            values.sort_by(|left, right| {
                if failure.is_some() {
                    return std::cmp::Ordering::Equal;
                }
                if let Err(error) = self.consume_step(span) {
                    failure = Some(error);
                    return std::cmp::Ordering::Equal;
                }
                compare_values(left, right).unwrap_or_else(|| {
                    invalid = true;
                    std::cmp::Ordering::Equal
                })
            });
            if let Some(error) = failure {
                return Err(error);
            }
            return if invalid {
                Err(vec![
                    self.error("elementos da lista não podem ser ordenados", span),
                ])
            } else {
                Ok(values)
            };
        };
        let Value::Function(callable) = function else {
            return Err(vec![self.error("ordene espera uma função", span)]);
        };
        let arity = self.callable_arity(&callable, &[]).unwrap_or(1);
        if arity >= 2 {
            let mut failure = None;
            values.sort_by(|left, right| {
                if failure.is_some() {
                    return std::cmp::Ordering::Equal;
                }
                if let Err(error) = self.consume_step(span) {
                    failure = Some(error);
                    return std::cmp::Ordering::Equal;
                }
                let left_copy = match self.copy_value(left, span) {
                    Ok(value) => value,
                    Err(error) => {
                        failure = Some(error);
                        return std::cmp::Ordering::Equal;
                    }
                };
                let right_copy = match self.copy_value(right, span) {
                    Ok(value) => value,
                    Err(error) => {
                        failure = Some(error);
                        return std::cmp::Ordering::Equal;
                    }
                };
                match self
                    .apply(
                        Value::Function(callable.clone()),
                        vec![left_copy, right_copy],
                        span,
                    )
                    .and_then(|result| self.expect_logical(result, span))
                {
                    Ok(true) => std::cmp::Ordering::Less,
                    Ok(false) => {
                        let right_copy = match self.copy_value(right, span) {
                            Ok(value) => value,
                            Err(error) => {
                                failure = Some(error);
                                return std::cmp::Ordering::Equal;
                            }
                        };
                        let left_copy = match self.copy_value(left, span) {
                            Ok(value) => value,
                            Err(error) => {
                                failure = Some(error);
                                return std::cmp::Ordering::Equal;
                            }
                        };
                        match self
                            .apply(
                                Value::Function(callable.clone()),
                                vec![right_copy, left_copy],
                                span,
                            )
                            .and_then(|result| self.expect_logical(result, span))
                        {
                            Ok(true) => std::cmp::Ordering::Greater,
                            Ok(false) => std::cmp::Ordering::Equal,
                            Err(error) => {
                                failure = Some(error);
                                std::cmp::Ordering::Equal
                            }
                        }
                    }
                    Err(error) => {
                        failure = Some(error);
                        std::cmp::Ordering::Equal
                    }
                }
            });
            if let Some(error) = failure {
                return Err(error);
            }
            return Ok(values);
        }
        let keyed_bytes = values
            .len()
            .checked_mul(std::mem::size_of::<(Value, Value)>())
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        self.reserve_collection_bytes(keyed_bytes, span)?;
        let mut keyed = Vec::with_capacity(values.len());
        for value in values {
            let value_copy = self.copy_value(&value, span)?;
            let key = self.apply(Value::Function(callable.clone()), vec![value_copy], span)?;
            self.reserve_value_payload(&key, span)?;
            keyed.push((key, value));
        }
        let mut invalid = false;
        let mut failure = None;
        keyed.sort_by(|(left, _), (right, _)| {
            if failure.is_some() {
                return std::cmp::Ordering::Equal;
            }
            if let Err(error) = self.consume_step(span) {
                failure = Some(error);
                return std::cmp::Ordering::Equal;
            }
            compare_values(left, right).unwrap_or_else(|| {
                invalid = true;
                std::cmp::Ordering::Equal
            })
        });
        if let Some(error) = failure {
            return Err(error);
        }
        if invalid {
            return Err(vec![
                self.error("chaves da ordenação não podem ser comparadas", span),
            ]);
        }
        self.reserve_elements(keyed.len(), span)?;
        Ok(keyed.into_iter().map(|(_, value)| value).collect())
    }

    fn apply(
        &mut self,
        function: Value,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let Value::Function(callable) = function else {
            return Err(vec![self.error(
                format!("valor do tipo {} não pode ser chamado", function.display()),
                span,
            )]);
        };
        let (callable, arguments) = match callable.as_ref() {
            Callable::Partial {
                callable,
                arguments: previous,
            } => {
                let mut combined = self.copy_value_vec(previous, span)?;
                combined.extend(arguments);
                (callable.clone(), combined)
            }
            _ => (callable, arguments),
        };
        let arity = self
            .callable_arity(&callable, &arguments)
            .ok_or_else(|| vec![self.error("assinatura de função inválida", span)])?;
        if arguments.len() < arity {
            return Ok(Value::Function(Rc::new(Callable::Partial {
                callable,
                arguments,
            })));
        }
        let mut arguments = arguments;
        let extra = arguments.split_off(arity);
        let result = self.invoke_callable(callable, arguments, span)?;
        if extra.is_empty() {
            Ok(result)
        } else {
            self.apply(result, extra, span)
        }
    }

    fn callable_arity(&self, callable: &Callable, arguments: &[Value]) -> Option<usize> {
        match callable {
            Callable::Function { declaration, .. } => Some(declaration.parameters.len()),
            Callable::Lambda { parameters, .. } => Some(parameters.len()),
            Callable::Placeholder { arity, .. } => Some(*arity),
            Callable::Builtin(_) => Some(1),
            Callable::Constructor { declaration, .. } => Some(
                self.effective_type_fields(&declaration.name)
                    .ok()?
                    .iter()
                    .filter(|field| field.constructor_parameter)
                    .count(),
            ),
            Callable::Partial {
                callable,
                arguments: previous,
            } => self.callable_arity(callable, previous),
            Callable::Member { receiver, name } => match receiver {
                Value::List(_) | Value::MutableList(_) => match name.as_str() {
                    "mapeie" | "selecione" | "pegue_enquanto" | "descarte_enquanto" | "posição"
                    | "posicao" | "contém" | "contem" | "remova" | "divida_quando" => Some(1),
                    "get" | "pegue" | "descarte" => Some(1),
                    "insira" | "atualize" => Some(2),
                    "reduza" | "reduce" => {
                        Some(if matches!(arguments.first(), Some(Value::Function(_))) {
                            1
                        } else {
                            2
                        })
                    }
                    "injete" => Some(if matches!(arguments.first(), Some(Value::Function(_))) {
                        1
                    } else {
                        2
                    }),
                    "ordene" | "junte" => Some(arguments.len()),
                    _ => None,
                },
                Value::Text(_) => match name.as_str() {
                    "divida" => Some(arguments.len().min(1)),
                    "get" | "pegue" | "descarte" | "posição" | "posicao" | "contém" | "contem"
                    | "selecione" | "pegue_enquanto" | "descarte_enquanto" | "remova" => Some(1),
                    "mapeie" | "map" | "divida_quando" => Some(1),
                    "injete" => Some(if matches!(arguments.first(), Some(Value::Function(_))) {
                        1
                    } else {
                        2
                    }),
                    "insira" => Some(2),
                    "junte" => Some(arguments.len()),
                    _ => None,
                },
                Value::BigInteger(_) if name == "pow" => Some(1),
                Value::TypeName(type_name) => {
                    jerimum::max_arity(type_name, name).or_else(|| {
                        match (type_name.as_str(), name.as_str()) {
                            ("Lista", "imutável" | "imutavel" | "mutável" | "mutavel") => Some(2),
                            ("Matriz", "imutável" | "imutavel" | "mutável" | "mutavel") => {
                                Some(3)
                            }
                            ("Cubo", "imutável" | "imutavel" | "mutável" | "mutavel") => Some(4),
                            _ => None,
                        }
                    })
                }
                Value::JerimumObject(object) => {
                    jerimum::max_arity(jerimum_object_owner(&object.borrow()), name)
                }
                Value::Object(object) => self
                    .classes
                    .get(&object.borrow().class_name)
                    .and_then(|class| class.methods.iter().find(|method| method.name == *name))
                    .map(|method| method.parameters.len()),
                _ => None,
            },
        }
    }

    fn invoke_callable(
        &mut self,
        callable: Rc<Callable>,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match callable.as_ref() {
            Callable::Function {
                declaration,
                environment,
                owner,
                receiver,
            } => {
                let receiver = receiver
                    .as_ref()
                    .map(|value| self.copy_value(value, span))
                    .transpose()?;
                self.invoke_function(
                    declaration,
                    environment.clone(),
                    owner.as_deref(),
                    receiver,
                    arguments,
                    span,
                )
            }
            Callable::Lambda {
                id,
                parameters,
                body,
                environment,
            } => self.invoke_lambda(*id, parameters, body, environment.clone(), arguments, span),
            Callable::Builtin(name) => {
                let [value] = arguments.as_slice() else {
                    return Err(vec![
                        self.error(format!("{name} recebe um argumento"), span),
                    ]);
                };
                let value = self.copy_value(value, span)?;
                self.evaluate_math_builtin(name, value, span)
            }
            Callable::Constructor {
                declaration,
                environment,
            } => self.construct(declaration, environment.clone(), arguments, span),
            Callable::Member { receiver, name } => {
                let receiver = self.copy_value(receiver, span)?;
                self.call_member(receiver, name, arguments, span)
            }
            Callable::Placeholder {
                expression,
                environment,
                ..
            } => {
                self.placeholder_values.push(arguments);
                self.placeholder_indexes.push(0);
                let result = self.with_environment(environment.clone(), |interpreter| {
                    interpreter.evaluate_expression(expression)
                });
                self.placeholder_values.pop();
                self.placeholder_indexes.pop();
                result
            }
            Callable::Partial { .. } => Err(vec![self.error("função parcial inválida", span)]),
        }
    }

    fn evaluate_tail_expression(
        &mut self,
        expression: &Expr,
        function_name: &str,
    ) -> RuntimeResult<TailOutcome> {
        match &expression.kind {
            ExprKind::Call { callee, arguments } if matches!(&callee.kind, ExprKind::Identifier(name) if name == function_name) =>
            {
                let arguments = arguments
                    .iter()
                    .map(|argument| self.evaluate_argument(argument))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                if let Some(value) = self.pending_return.take() {
                    return Ok(TailOutcome::Value(value));
                }
                Ok(TailOutcome::Call(arguments, expression.span))
            }
            ExprKind::Conditional {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition = self.evaluate_expression(condition)?;
                if let Some(value) = self.pending_return.take() {
                    return Ok(TailOutcome::Value(value));
                }
                if self.expect_logical(condition, expression.span)? {
                    self.evaluate_tail_block(then_branch, function_name)
                } else if let Some(else_branch) = else_branch {
                    self.evaluate_tail_block(else_branch, function_name)
                } else {
                    Ok(TailOutcome::Value(Value::Nothing))
                }
            }
            ExprKind::Match { value, cases } => {
                let value = self.evaluate_expression(value)?;
                if let Some(value) = self.pending_return.take() {
                    return Ok(TailOutcome::Value(value));
                }
                for case in cases {
                    let mut bindings = Vec::new();
                    if !self.collect_pattern_bindings(&case.pattern, &value, &mut bindings)? {
                        continue;
                    }
                    let outcome = self.with_child_environment(|interpreter| {
                        for (name, value) in bindings {
                            Environment::define(&interpreter.environment, name, value, false)
                                .map_err(|message| {
                                    vec![interpreter.error(message, case.pattern.span)]
                                })?;
                        }
                        if let Some(guard) = &case.guard {
                            let guard = interpreter.evaluate_expression(guard)?;
                            if let Some(value) = interpreter.pending_return.take() {
                                return Ok(Some(TailOutcome::Value(value)));
                            }
                            if !interpreter.expect_logical(guard, case.span)? {
                                return Ok(None);
                            }
                        }
                        interpreter
                            .evaluate_tail_block(&case.value, function_name)
                            .map(Some)
                    })?;
                    if let Some(outcome) = outcome {
                        return Ok(outcome);
                    }
                }
                Err(vec![self.error(
                    "nenhum caso de escolha corresponde ao valor",
                    expression.span,
                )])
            }
            _ => {
                let value = self.evaluate_expression(expression)?;
                Ok(TailOutcome::Value(
                    self.pending_return.take().unwrap_or(value),
                ))
            }
        }
    }

    fn evaluate_tail_block(
        &mut self,
        block: &Block,
        function_name: &str,
    ) -> RuntimeResult<TailOutcome> {
        self.with_child_environment(|interpreter| {
            interpreter.predeclare(&block.statements)?;
            let last_index = block.statements.len().checked_sub(1);
            let mut last = Value::Nothing;
            for (index, statement) in block.statements.iter().enumerate() {
                if Some(index) == last_index {
                    match &statement.kind {
                        StmtKind::Expression(expression) => {
                            interpreter.begin_statement(statement.span)?;
                            return interpreter.evaluate_tail_expression(expression, function_name);
                        }
                        StmtKind::Return(Some(expression)) => {
                            interpreter.begin_statement(statement.span)?;
                            return interpreter.evaluate_tail_expression(expression, function_name);
                        }
                        _ => {}
                    }
                }
                match interpreter.execute_statement(statement)? {
                    Flow::Next(value) => last = value,
                    Flow::Return(value) => return Ok(TailOutcome::Value(value)),
                }
            }
            Ok(TailOutcome::Value(last))
        })
    }

    fn invoke_function(
        &mut self,
        declaration: &FunctionDecl,
        environment: EnvironmentRef,
        owner: Option<&str>,
        receiver: Option<Value>,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if self.call_depth >= self.options.max_call_depth {
            return Err(vec![
                self.error("limite de chamadas recursivas excedido", span),
            ]);
        }
        let outer_return = self.pending_return.take();
        self.call_depth += 1;
        let mut arguments = arguments;
        let result = loop {
            let call_environment = Environment::child(environment.clone());
            let setup = (|| {
                if let (Some(owner), Some(Value::Object(object))) = (owner, receiver.as_ref()) {
                    Environment::define(
                        &call_environment,
                        "\0isto",
                        Value::Object(object.clone()),
                        false,
                    )
                    .map_err(|message| vec![self.error(message, span)])?;
                    let Some(class) = self.type_info.classes.get(owner).cloned() else {
                        return Err(vec![self.error("tipo da função não foi encontrado", span)]);
                    };
                    for field in &class.fields {
                        Environment::define(
                            &call_environment,
                            field.name.clone(),
                            Value::FieldReference(object.clone(), field.name.clone()),
                            field.mutable,
                        )
                        .map_err(|message| vec![self.error(message, span)])?;
                    }
                    let runtime_class = object.borrow().class_name.clone();
                    for method_name in class.methods.keys() {
                        let Some((method_owner, method)) =
                            self.method_declaration(&runtime_class, method_name)
                        else {
                            continue;
                        };
                        Environment::define(
                            &call_environment,
                            method_name.clone(),
                            Value::Function(Rc::new(Callable::Function {
                                declaration: method,
                                environment: self
                                    .class_environments
                                    .get(&method_owner.name)
                                    .cloned()
                                    .unwrap_or_else(|| environment.clone()),
                                owner: Some(method_owner.name),
                                receiver: receiver.clone(),
                            })),
                            false,
                        )
                        .map_err(|message| vec![self.error(message, span)])?;
                    }
                }
                for (parameter, value) in declaration.parameters.iter().zip(arguments.iter()) {
                    let value = self.copy_value(value, parameter.span)?;
                    let value = self.coerce_to_node(value, parameter.id, parameter.span)?;
                    Environment::define(
                        &call_environment,
                        parameter.name.clone(),
                        value,
                        parameter.mutable,
                    )
                    .map_err(|message| vec![self.error(message, parameter.span)])?;
                }
                Ok(())
            })();
            if let Err(error) = setup {
                break Err(error);
            }
            let outcome =
                self.with_environment(call_environment, |interpreter| match &declaration.body {
                    FunctionBody::Expression(expression) => {
                        interpreter.evaluate_tail_expression(expression, &declaration.name)
                    }
                    FunctionBody::Block(block) => {
                        interpreter.evaluate_tail_block(block, &declaration.name)
                    }
                    FunctionBody::Abstract => Err(vec![interpreter.error(
                        format!(
                            "método abstrato '{}' não foi implementado",
                            declaration.name
                        ),
                        declaration.span,
                    )]),
                });
            match outcome {
                Ok(TailOutcome::Value(value)) => break Ok(value),
                Ok(TailOutcome::Call(next_arguments, tail_span)) => {
                    if next_arguments.len() != declaration.parameters.len() {
                        break Err(vec![
                            self.error("chamada recursiva incompatível", tail_span),
                        ]);
                    }
                    if let Err(error) = self.consume_step(tail_span) {
                        break Err(error);
                    }
                    arguments = next_arguments;
                }
                Err(error) => break Err(error),
            }
        };
        let result = self.pending_return.take().map_or(result, |value| Ok(value));
        self.pending_return = outer_return;
        self.call_depth -= 1;
        let return_type =
            self.type_info.node_types.get(&declaration.id).and_then(
                |value_type| match value_type {
                    ValueType::Function(_, result) => Some((**result).clone()),
                    _ => None,
                },
            );
        if let Some(return_type) = return_type {
            result.and_then(|value| self.coerce_value(value, &return_type, span))
        } else {
            result
        }
    }

    fn invoke_lambda(
        &mut self,
        id: NodeId,
        parameters: &[Parameter],
        body: &FunctionBody,
        environment: EnvironmentRef,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if self.call_depth >= self.options.max_call_depth {
            return Err(vec![
                self.error("limite de chamadas recursivas excedido", span),
            ]);
        }
        let outer_return = self.pending_return.take();
        self.call_depth += 1;
        let call_environment = Environment::child(environment);
        let result = (|| {
            for (parameter, value) in parameters.iter().zip(arguments.iter()) {
                let value = self.copy_value(value, parameter.span)?;
                let value = self.coerce_to_node(value, parameter.id, parameter.span)?;
                Environment::define(
                    &call_environment,
                    parameter.name.clone(),
                    value,
                    parameter.mutable,
                )
                .map_err(|message| vec![self.error(message, parameter.span)])?;
            }
            self.with_environment(call_environment, |interpreter| match body {
                FunctionBody::Expression(expression) => interpreter.evaluate_expression(expression),
                FunctionBody::Block(block) => match interpreter.execute_block(block)? {
                    Flow::Next(value) => Ok(value),
                    Flow::Return(value) => {
                        interpreter.pending_return = Some(value);
                        Ok(Value::Nothing)
                    }
                },
                FunctionBody::Abstract => Err(vec![
                    interpreter.error("lambda abstrata não pode ser chamada", span),
                ]),
            })
        })();
        let result = self.pending_return.take().map_or(result, |value| Ok(value));
        self.pending_return = outer_return;
        self.call_depth -= 1;
        let return_type =
            self.type_info
                .node_types
                .get(&id)
                .and_then(|value_type| match value_type {
                    ValueType::Function(_, result) => Some((**result).clone()),
                    _ => None,
                });
        if let Some(return_type) = return_type {
            result.and_then(|value| self.coerce_value(value, &return_type, span))
        } else {
            result
        }
    }

    fn effective_type_fields(&self, type_name: &str) -> RuntimeResult<Vec<crate::ast::TypeField>> {
        let declaration = self.classes.get(type_name).ok_or_else(|| {
            vec![self.error(
                format!("tipo '{type_name}' não foi encontrado"),
                SourceSpan::default(),
            )]
        })?;
        let mut fields = Vec::<crate::ast::TypeField>::new();
        for parent in &declaration.parents {
            for field in self.effective_type_fields(parent)? {
                if let Some(existing) = fields.iter_mut().find(|item| item.name == field.name) {
                    existing.mutable |= field.mutable;
                    existing.constructor_parameter |= field.constructor_parameter;
                } else {
                    fields.push(field);
                }
            }
        }
        for field in &declaration.fields {
            if let Some(inherited) = fields.iter_mut().find(|item| item.name == field.name) {
                let mut field = field.clone();
                field.mutable |= inherited.mutable;
                *inherited = field;
            } else {
                fields.push(field.clone());
            }
        }
        Ok(fields)
    }

    fn method_declaration(
        &self,
        type_name: &str,
        method_name: &str,
    ) -> Option<(TypeDecl, FunctionDecl)> {
        let declaration = self.classes.get(type_name)?.clone();
        if let Some(method) = declaration
            .methods
            .iter()
            .find(|method| method.name == method_name)
            .cloned()
        {
            return Some((declaration, method));
        }
        for parent in &declaration.parents {
            if let Some(method) = self.method_declaration(parent, method_name) {
                return Some(method);
            }
        }
        None
    }

    fn construct(
        &mut self,
        declaration: &TypeDecl,
        environment: EnvironmentRef,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if declaration.abstract_type {
            return Err(vec![self.error(
                format!(
                    "o tipo abstrato '{}' não pode ser instanciado",
                    declaration.name
                ),
                span,
            )]);
        }
        let all_fields = self.effective_type_fields(&declaration.name)?;
        let fields = all_fields
            .iter()
            .filter(|field| field.constructor_parameter)
            .collect::<Vec<_>>();
        if arguments.len() != fields.len() {
            return Err(vec![self.error(
                format!("{} espera {} argumentos", declaration.name, fields.len()),
                span,
            )]);
        }
        let object = Rc::new(RefCell::new(ObjectValue {
            class_name: declaration.name.clone(),
            constructor_fields: fields.iter().map(|field| field.name.clone()).collect(),
            fields: HashMap::new(),
        }));
        let instance_environment = Environment::child(environment);
        for field in &all_fields {
            Environment::define(
                &instance_environment,
                field.name.clone(),
                Value::FieldReference(object.clone(), field.name.clone()),
                field.mutable,
            )
            .map_err(|message| vec![self.error(message, field.span)])?;
        }
        for (field, value) in fields.into_iter().zip(arguments) {
            let value = self.coerce_to_node(value, field.id, field.span)?;
            object.borrow_mut().fields.insert(field.name.clone(), value);
        }
        self.with_environment(instance_environment, |interpreter| {
            for field in &all_fields {
                if let Some(default) = &field.default_value {
                    let value = interpreter.evaluate_expression(default)?;
                    let value = interpreter.coerce_to_node(value, field.id, field.span)?;
                    object.borrow_mut().fields.insert(field.name.clone(), value);
                }
            }
            Ok(Value::Object(object.clone()))
        })
    }
}
