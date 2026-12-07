use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn index_value(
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

    pub(in crate::interpreter) fn evaluate_match(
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

    pub(in crate::interpreter) fn evaluate_comprehension(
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

    pub(in crate::interpreter) fn call_member(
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

    pub(in crate::interpreter) fn call_type_factory(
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

    pub(in crate::interpreter) fn call_type_factory_expressions(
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

    pub(in crate::interpreter) fn evaluate_nested_list(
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
}
