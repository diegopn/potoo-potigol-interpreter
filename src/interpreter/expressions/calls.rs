use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn evaluate_call(
        &mut self,
        callee: &Expr,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let ExprKind::Identifier(name) = &callee.kind {
            if self.lookup_binding(name, span)?.is_none()
                && let Some(value) = self.call_builtin(name, arguments, span)?
            {
                return Ok(value);
            }
        }
        if let ExprKind::Member { receiver, name } = &callee.kind {
            let receiver = self.evaluate_expression(receiver)?;
            if self.pending_return.is_some() {
                return Ok(Value::Nothing);
            }
            if let Value::TypeName(type_name) = &receiver {
                if type_name.starts_with("Jerimum") {
                    let values = arguments
                        .iter()
                        .map(|argument| self.evaluate_argument(argument))
                        .collect::<RuntimeResult<Vec<_>>>()?;
                    if self.pending_return.is_some() {
                        return Ok(Value::Nothing);
                    }
                    return self.call_member(receiver, name, values, span);
                }
                return self.call_type_factory_expressions(type_name, name, arguments, span);
            }
            let values = arguments
                .iter()
                .map(|argument| self.evaluate_argument(argument))
                .collect::<RuntimeResult<Vec<_>>>()?;
            if self.pending_return.is_some() {
                return Ok(Value::Nothing);
            }
            return self.call_member(receiver, name, values, span);
        }
        let callee = self.evaluate_expression(callee)?;
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        let values = arguments
            .iter()
            .map(|argument| self.evaluate_argument(argument))
            .collect::<RuntimeResult<Vec<_>>>()?;
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        self.apply(callee, values, span)
    }

    pub(in crate::interpreter) fn evaluate_argument(
        &mut self,
        expression: &Expr,
    ) -> RuntimeResult<Value> {
        let arity = count_placeholders(expression);
        if arity > 0 {
            Ok(Value::Function(Rc::new(Callable::Placeholder {
                expression: expression.clone(),
                environment: self.environment.clone(),
                arity,
            })))
        } else {
            self.evaluate_expression(expression)
        }
    }

    pub(in crate::interpreter) fn call_builtin(
        &mut self,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Option<Value>> {
        if self.jerimum_enabled
            && let Some(value) = self.call_jerimum_constructor(name, arguments, span)?
        {
            return Ok(Some(value));
        }
        let value = match name {
            "Lista" | "lista" => {
                let dimensions = arguments.len().saturating_sub(1);
                if dimensions == 0 {
                    return Err(vec![
                        self.error("Lista recebe dimensões e valor inicial", span),
                    ]);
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
                Value::List(self.evaluate_nested_list(&sizes, arguments.last().unwrap(), span)?)
            }
            "BigInt" | "bigint" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("BigInt recebe um valor", span)]);
                }
                let source = self.evaluate_expression(&arguments[0])?;
                let value = match source {
                    Value::Integer(value) => value.to_string(),
                    Value::BigInteger(value) => value,
                    Value::Text(value) => {
                        let normalized = normalize_big_integer(&value).ok_or_else(|| {
                            vec![self.error("Texto inválido para BigInt", arguments[0].span)]
                        })?;
                        normalized
                    }
                    _ => {
                        return Err(vec![
                            self.error("BigInt recebe Inteiro ou Texto", arguments[0].span),
                        ]);
                    }
                };
                self.check_string_size(value.len(), span)?;
                Value::BigInteger(value)
            }
            "leia_inteiros" => {
                return self
                    .read_input_list(arguments, DataType::Integer, span)
                    .map(Some);
            }
            "leia_reais" | "leia_numeros" | "leia_números" => {
                return self
                    .read_input_list(arguments, DataType::Real, span)
                    .map(Some);
            }
            "leia_textos" => {
                return self
                    .read_input_list(arguments, DataType::Text, span)
                    .map(Some);
            }
            "espera" => {
                if arguments.len() != 1 {
                    return Err(vec![
                        self.error("espera recebe um número de segundos", span),
                    ]);
                }
                let value = self.evaluate_expression(&arguments[0])?;
                let seconds = numeric_f64(&value)
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                    .ok_or_else(|| {
                        vec![self.error(
                            "espera exige um número finito e não negativo",
                            arguments[0].span,
                        )]
                    })?;
                let duration = Duration::try_from_secs_f64(seconds).map_err(|_| {
                    vec![self.error("duração de espera inválida", arguments[0].span)]
                })?;
                let total = self
                    .waited
                    .checked_add(duration)
                    .ok_or_else(|| vec![self.error("limite total de espera excedido", span)])?;
                if total > Duration::from_millis(self.options.max_wait_millis) {
                    return Err(vec![self.error("limite total de espera excedido", span)]);
                }
                if self.io.should_stop() {
                    return Err(vec![self.error("execução interrompida", span)]);
                }
                self.io
                    .wait(duration)
                    .map_err(|message| vec![self.error(message, span)])?;
                self.waited = total;
                Value::Nothing
            }
            "min" | "menor" | "max" | "maior" => {
                if arguments.len() != 2 {
                    return Err(vec![
                        self.error(format!("{name} recebe dois argumentos"), span),
                    ]);
                }
                let left = self.evaluate_expression(&arguments[0])?;
                let right = self.evaluate_expression(&arguments[1])?;
                let order = compare_values(&left, &right)
                    .ok_or_else(|| vec![self.error("valores não podem ser comparados", span)])?;
                if matches!(name, "min" | "menor") {
                    if order.is_le() { left } else { right }
                } else if order.is_ge() {
                    left
                } else {
                    right
                }
            }
            "aleatório" | "aleatorio" => {
                let args = arguments
                    .iter()
                    .map(|argument| self.evaluate_expression(argument))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                match args.as_slice() {
                    [] => Value::Real(self.random_unit()),
                    [Value::Integer(maximum)] => {
                        if *maximum < 1 {
                            return Err(vec![self.error("aleatório(n) exige n >= 1", span)]);
                        }
                        Value::Integer(self.random_integer(1, *maximum, span)?)
                    }
                    [Value::List(values)] => {
                        let Some(index) = self.random_index(values.len()) else {
                            return Err(vec![self.error("aleatório não aceita lista vazia", span)]);
                        };
                        self.copy_value(&values[index], span)?
                    }
                    [Value::MutableList(values)] => {
                        let values = values.borrow();
                        let Some(index) = self.random_index(values.len()) else {
                            return Err(vec![self.error("aleatório não aceita lista vazia", span)]);
                        };
                        self.copy_value(&values[index], span)?
                    }
                    [other] => {
                        return Err(vec![
                            self.error(format!("aleatório não aceita {}", other.display()), span),
                        ]);
                    }
                    [Value::Integer(minimum), Value::Integer(maximum)] => {
                        Value::Integer(self.random_integer(*minimum, *maximum, span)?)
                    }
                    _ => {
                        return Err(vec![
                            self.error("argumentos inválidos para aleatório", span),
                        ]);
                    }
                }
            }
            "abs" | "sqrt" | "sen" | "cos" | "tan" | "tg" | "arcsen" | "arccos" | "arctg"
            | "log" | "log10" => {
                if arguments.len() != 1 {
                    return Err(vec![
                        self.error(format!("{name} recebe um argumento"), span),
                    ]);
                }
                let value = self.evaluate_expression(&arguments[0])?;
                self.evaluate_math_builtin(name, value, arguments[0].span)?
            }
            "raiz" => {
                if !matches!(arguments.len(), 1 | 2) {
                    return Err(vec![self.error("raiz recebe um ou dois argumentos", span)]);
                }
                let value = self.evaluate_expression(&arguments[0])?;
                let number = numeric_f64(&value)
                    .ok_or_else(|| vec![self.error("esperava um número", arguments[0].span)])?;
                let degree = if let Some(argument) = arguments.get(1) {
                    let degree = self.evaluate_expression(argument)?;
                    numeric_f64(&degree)
                        .ok_or_else(|| vec![self.error("esperava um número", argument.span)])?
                } else {
                    2.0
                };
                Value::Real(number.powf(1.0 / degree))
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    pub(in crate::interpreter) fn evaluate_math_builtin(
        &self,
        name: &str,
        value: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if name == "abs" {
            return match value {
                Value::Integer(value) => value
                    .checked_abs()
                    .map(Value::Integer)
                    .ok_or_else(|| vec![self.error("estouro aritmético", span)]),
                Value::Real(value) => Ok(Value::Real(value.abs())),
                Value::BigInteger(value) => Ok(Value::BigInteger(
                    value.strip_prefix('-').unwrap_or(&value).to_owned(),
                )),
                value => numeric_f64(&value)
                    .map(|value| Value::Real(value.abs()))
                    .ok_or_else(|| vec![self.error("esperava um número", span)]),
            };
        }
        let number =
            numeric_f64(&value).ok_or_else(|| vec![self.error("esperava um número", span)])?;
        let result = match name {
            "sqrt" => number.sqrt(),
            "sen" => number.sin(),
            "cos" => number.cos(),
            "tan" | "tg" => number.tan(),
            "arcsen" => number.asin(),
            "arccos" => number.acos(),
            "arctg" => number.atan(),
            "log" => number.ln(),
            "log10" => number.log10(),
            _ => return Err(vec![self.error("função matemática desconhecida", span)]),
        };
        Ok(Value::Real(result))
    }
}
