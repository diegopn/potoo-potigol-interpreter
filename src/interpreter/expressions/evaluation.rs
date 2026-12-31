use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn evaluate_expression(
        &mut self,
        expression: &Expr,
    ) -> RuntimeResult<Value> {
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        let result = self.evaluate_expression_inner(expression);
        if self.pending_return.is_some() {
            Ok(Value::Nothing)
        } else {
            result.and_then(|value| self.coerce_to_node(value, expression.id, expression.span))
        }
    }

    pub(in crate::interpreter) fn evaluate_expression_inner(
        &mut self,
        expression: &Expr,
    ) -> RuntimeResult<Value> {
        self.consume_step(expression.span)?;
        match &expression.kind {
            ExprKind::Integer(value) => Ok(Value::Integer(*value)),
            ExprKind::Real(value) => Ok(Value::Real(*value)),
            ExprKind::Character(value) => u16::try_from(u32::from(*value))
                .map(Value::Character)
                .map_err(|_| {
                    vec![self.error("Caractere fora do intervalo UTF-16", expression.span)]
                }),
            ExprKind::Logical(value) => Ok(Value::Logical(*value)),
            ExprKind::Text(parts) => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        StringPart::Text(part) => text.push_str(part),
                        StringPart::Expression(expression) => {
                            text.push_str(&self.evaluate_expression(expression)?.display());
                        }
                    }
                    self.check_string_size(text.len(), expression.span)?;
                }
                Ok(Value::Text(text))
            }
            ExprKind::Identifier(name) => self.identifier_value(name, expression.span),
            ExprKind::This => self.identifier_value("\0isto", expression.span),
            ExprKind::Placeholder => {
                let Some(values) = self.placeholder_values.last() else {
                    return Err(vec![self.error(
                        "'_' só pode aparecer como parâmetro de uma função de ordem superior",
                        expression.span,
                    )]);
                };
                let index = *self.placeholder_indexes.last().unwrap();
                if values.get(index).is_none() {
                    return Err(vec![
                        self.error("faltou um argumento para '_'", expression.span),
                    ]);
                }
                let value = std::mem::replace(
                    &mut self.placeholder_values.last_mut().unwrap()[index],
                    Value::Nothing,
                );
                *self.placeholder_indexes.last_mut().unwrap() += 1;
                Ok(value)
            }
            ExprKind::Tuple(elements) => {
                self.reserve_elements(elements.len(), expression.span)?;
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    let value = self.evaluate_expression(element)?;
                    self.reserve_value_payload(&value, expression.span)?;
                    values.push(value);
                }
                Ok(Value::Tuple(values))
            }
            ExprKind::List(elements) => {
                self.reserve_elements(elements.len(), expression.span)?;
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    let value = self.evaluate_expression(element)?;
                    self.reserve_value_payload(&value, expression.span)?;
                    values.push(value);
                }
                Ok(Value::List(values))
            }
            ExprKind::Unary { operator, operand } => {
                let value = self.evaluate_expression(operand)?;
                self.evaluate_unary(operator, value, expression.span)
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } => self.evaluate_binary(left, operator, right, expression.span),
            ExprKind::Call { callee, arguments } => {
                self.evaluate_call(callee, arguments, expression.span)
            }
            ExprKind::Member { receiver, name } => {
                if matches!(name.as_str(), "tamanho" | "size" | "vazia")
                    && let ExprKind::Identifier(identifier) = &receiver.kind
                {
                    let environment = self.environment.clone();
                    let expected_type = self.type_info.node_types.get(&receiver.id);
                    let length =
                        Environment::inspect_binding(&environment, identifier, |binding| {
                            if expected_type.is_some_and(|expected| {
                                runtime_needs_coercion(&binding.value, expected)
                            }) {
                                return None;
                            }
                            match &binding.value {
                                Value::List(values) => Some(values.len()),
                                Value::MutableList(values) => Some(values.borrow().len()),
                                _ => None,
                            }
                        });
                    if let Some(Some(length)) = length {
                        self.consume_step(receiver.span)?;
                        return Ok(match name.as_str() {
                            "vazia" => Value::Logical(length == 0),
                            _ => Value::Integer(length as i32),
                        });
                    }
                }
                let receiver = self.evaluate_expression(receiver)?;
                self.member_value(receiver, name, expression.span)
            }
            ExprKind::Index { receiver, indices } => {
                if let ExprKind::Member {
                    receiver: factory,
                    name,
                } = &receiver.kind
                    && name == "vazia"
                    && matches!(&factory.kind, ExprKind::Identifier(name) if name == "Lista")
                {
                    if indices.len() != 1 {
                        return Err(vec![self.error(
                            "Lista.vazia precisa de exatamente um tipo",
                            expression.span,
                        )]);
                    }
                    return Ok(Value::List(Vec::new()));
                }
                if indices.len() == 1
                    && let ExprKind::Identifier(name) = &receiver.kind
                    && let Some(ValueType::List(element)) =
                        self.type_info.node_types.get(&receiver.id)
                    && matches!(**element, ValueType::Integer | ValueType::Real)
                {
                    let element = (**element).clone();
                    let environment = self.environment.clone();
                    let immutable = Environment::inspect_binding(&environment, name, |binding| {
                        !binding.mutable && matches!(binding.value, Value::List(_))
                    })
                    .unwrap_or(false);
                    if immutable {
                        // An immutable numeric list need not be copied to read one item.
                        self.consume_step(receiver.span)?;
                        let index_value = self.evaluate_expression(&indices[0])?;
                        let index = self.expect_integer(&index_value, indices[0].span)?;
                        let value = Environment::inspect_binding(&environment, name, |binding| {
                            let Value::List(values) = &binding.value else {
                                unreachable!("immutable list binding changed");
                            };
                            let index = normalize_index(index, values.len()).ok_or_else(|| {
                                vec![self.error("índice fora dos limites", expression.span)]
                            })?;
                            self.copy_value(&values[index], expression.span)
                        })
                        .expect("immutable binding remains visible")?;
                        return self.coerce_value(value, &element, receiver.span);
                    }
                }
                let receiver = self.evaluate_expression(receiver)?;
                if indices.len() != 1 {
                    return Err(vec![
                        self.error("um acesso aceita exatamente um índice", expression.span),
                    ]);
                }
                let index_value = self.evaluate_expression(&indices[0])?;
                let index = self.expect_integer(&index_value, indices[0].span)?;
                self.index_value(receiver, index, expression.span)
            }
            ExprKind::Lambda { parameters, body } => {
                Ok(Value::Function(Rc::new(Callable::Lambda {
                    id: expression.id,
                    parameters: parameters.clone(),
                    body: body.clone(),
                    environment: self.environment.clone(),
                })))
            }
            ExprKind::Conditional {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition_value = self.evaluate_expression(condition)?;
                if self.expect_logical(condition_value, condition.span)? {
                    match self.execute_block(then_branch)? {
                        Flow::Next(value) => Ok(value),
                        Flow::Return(value) => {
                            self.pending_return = Some(value);
                            Ok(Value::Nothing)
                        }
                    }
                } else if let Some(else_branch) = else_branch {
                    match self.execute_block(else_branch)? {
                        Flow::Next(value) => Ok(value),
                        Flow::Return(value) => {
                            self.pending_return = Some(value);
                            Ok(Value::Nothing)
                        }
                    }
                } else {
                    Ok(Value::Nothing)
                }
            }
            ExprKind::Match { value, cases } => self.evaluate_match(value, cases, expression.span),
            ExprKind::Comprehension { generators, body } => {
                let mut values = Vec::new();
                self.evaluate_comprehension(generators, 0, body, &mut values)?;
                Ok(Value::List(values))
            }
            ExprKind::Block(block) => match self.execute_block(block)? {
                Flow::Next(value) => Ok(value),
                Flow::Return(value) => {
                    self.pending_return = Some(value);
                    Ok(Value::Nothing)
                }
            },
            ExprKind::While { condition, body } => {
                loop {
                    self.consume_step(expression.span)?;
                    let condition = self.evaluate_expression(condition)?;
                    if self.pending_return.is_some() {
                        return Ok(Value::Nothing);
                    }
                    if !self.expect_logical(condition, expression.span)? {
                        break;
                    }
                    if let Flow::Return(value) = self.execute_block(body)? {
                        self.pending_return = Some(value);
                        return Ok(Value::Nothing);
                    }
                }
                Ok(Value::Nothing)
            }
            ExprKind::For { generators, body } => {
                if let Flow::Return(value) = self.execute_generators(generators, 0, body)? {
                    self.pending_return = Some(value);
                }
                Ok(Value::Nothing)
            }
        }
    }

    pub(in crate::interpreter) fn identifier_value(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let Some(binding) = self.lookup_binding(name, span)? {
            return self.resolve_field_reference(binding.value, span);
        }
        if self.jerimum_enabled
            && let Some(imported) = crate::jerimum::imported_name(name)
        {
            return Ok(Value::TypeName(imported));
        }
        if let Some(data_type) = input_data_type(name) {
            return self.read_scalar(data_type, span);
        }
        if name.eq_ignore_ascii_case("pi") {
            return Ok(Value::Real(std::f64::consts::PI));
        }
        if name.eq_ignore_ascii_case("eof") {
            return Ok(Value::Logical(self.eof || self.io.is_eof()));
        }
        let lower = name.to_lowercase();
        match lower.as_str() {
            "eof" => return Ok(Value::Logical(self.eof || self.io.is_eof())),
            "pi" => return Ok(Value::Real(std::f64::consts::PI)),
            "abs" | "sqrt" | "sen" | "cos" | "tan" | "tg" | "arcsen" | "arccos" | "arctg"
            | "log" | "log10" => {
                return Ok(Value::Function(Rc::new(Callable::Builtin(lower))));
            }
            _ => {}
        }
        match name {
            "Lista" | "Matriz" | "Cubo" => return Ok(Value::TypeName(name.to_owned())),
            _ => {}
        }
        Err(vec![self.error(
            format!("identificador '{name}' não foi declarado"),
            span,
        )])
    }
}
