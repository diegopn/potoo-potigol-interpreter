use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn apply(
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

    pub(in crate::interpreter) fn callable_arity(
        &self,
        callable: &Callable,
        arguments: &[Value],
    ) -> Option<usize> {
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
                    crate::jerimum::max_arity(type_name, name).or_else(|| {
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
                    crate::jerimum::max_arity(jerimum_object_owner(&object.borrow()), name)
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

    pub(in crate::interpreter) fn invoke_callable(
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

    pub(in crate::interpreter) fn evaluate_tail_expression(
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

    pub(in crate::interpreter) fn evaluate_tail_block(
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

    pub(in crate::interpreter) fn invoke_function(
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

    pub(in crate::interpreter) fn invoke_lambda(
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
}
