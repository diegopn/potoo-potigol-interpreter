use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn evaluate_binding_value(
        &mut self,
        pattern: &Pattern,
        expression: &Expr,
    ) -> RuntimeResult<Value> {
        if let (PatternKind::Tuple(patterns), ExprKind::Call { callee, arguments }) =
            (&pattern.kind, &expression.kind)
            && let ExprKind::Identifier(name) = &callee.kind
            && let Some(data_type) = input_list_data_type(name)
        {
            let lists = patterns
                .iter()
                .map(|_| self.read_input_list(arguments, data_type, expression.span))
                .collect::<RuntimeResult<Vec<_>>>()?;
            self.reserve_elements(lists.len(), expression.span)?;
            return Ok(Value::Tuple(lists));
        }
        if let (PatternKind::Tuple(_), ExprKind::Identifier(name)) =
            (&pattern.kind, &expression.kind)
            && let Some(data_type) = input_data_type(name)
        {
            return self.read_pattern_input(pattern, data_type, expression.span);
        }
        self.evaluate_expression(expression)
    }

    pub(in crate::interpreter) fn read_pattern_input(
        &mut self,
        pattern: &Pattern,
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let PatternKind::Tuple(patterns) = &pattern.kind {
            let values = patterns
                .iter()
                .map(|pattern| self.read_pattern_input(pattern, data_type, span))
                .collect::<RuntimeResult<Vec<_>>>()?;
            self.reserve_elements(values.len(), span)?;
            Ok(Value::Tuple(values))
        } else {
            self.read_scalar(data_type, span)
        }
    }

    pub(in crate::interpreter) fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        value: Value,
        mutable: bool,
    ) -> RuntimeResult<()> {
        if let PatternKind::Binding(name) = &pattern.kind {
            let value = self.copy_value(&value, pattern.span)?;
            let value = if let Some(expected) = self.type_info.node_types.get(&pattern.id) {
                let expected = expected.clone();
                self.coerce_value(value, &expected, pattern.span)?
            } else {
                value
            };
            return Environment::define(&self.environment, name.clone(), value, mutable)
                .map_err(|message| vec![self.error(message, pattern.span)]);
        }
        let value = self.broadcast_pattern_value(pattern, value)?;
        let mut bindings = Vec::new();
        if !self.collect_pattern_bindings(pattern, &value, &mut bindings)? {
            return Err(vec![
                self.error("valor incompatível com o padrão", pattern.span),
            ]);
        }
        let mut binding_types = HashMap::new();
        self.collect_pattern_types(pattern, &mut binding_types);
        for (name, value) in bindings {
            let value = if let Some(value_type) = binding_types.get(&name) {
                self.coerce_value(value, value_type, pattern.span)?
            } else {
                value
            };
            Environment::define(&self.environment, name, value, mutable)
                .map_err(|message| vec![self.error(message, pattern.span)])?;
        }
        Ok(())
    }

    pub(in crate::interpreter) fn broadcast_pattern_value(
        &mut self,
        pattern: &Pattern,
        value: Value,
    ) -> RuntimeResult<Value> {
        if let PatternKind::Tuple(patterns) = &pattern.kind
            && !matches!(&value, Value::Tuple(_))
        {
            self.reserve_elements(patterns.len(), pattern.span)?;
            let values = patterns
                .iter()
                .map(|pattern| {
                    let copy = self.copy_value(&value, pattern.span)?;
                    self.broadcast_pattern_value(pattern, copy)
                })
                .collect::<RuntimeResult<Vec<_>>>()?;
            Ok(Value::Tuple(values))
        } else {
            Ok(value)
        }
    }

    pub(in crate::interpreter) fn collect_pattern_types(
        &self,
        pattern: &Pattern,
        types: &mut HashMap<String, ValueType>,
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(value_type) = self.type_info.node_types.get(&pattern.id) {
                    types.insert(name.clone(), value_type.clone());
                }
            }
            PatternKind::Tuple(patterns)
            | PatternKind::List(patterns)
            | PatternKind::Constructor {
                fields: patterns, ..
            } => {
                for pattern in patterns {
                    self.collect_pattern_types(pattern, types);
                }
            }
            PatternKind::Cons(head, tail) => {
                self.collect_pattern_types(head, types);
                self.collect_pattern_types(tail, types);
            }
            _ => {}
        }
    }

    pub(in crate::interpreter) fn coerce_value(
        &mut self,
        value: Value,
        expected: &ValueType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if !runtime_needs_coercion(&value, expected) {
            return Ok(value);
        }
        match (value, expected) {
            (Value::Character(character), ValueType::Integer) => {
                Ok(Value::Integer(i32::from(character)))
            }
            (Value::Character(character), ValueType::Real) => Ok(Value::Real(f64::from(character))),
            (Value::Integer(number), ValueType::Real) => Ok(Value::Real(number as f64)),
            (
                value @ (Value::Character(_)
                | Value::Integer(_)
                | Value::Real(_)
                | Value::BigInteger(_)
                | Value::Logical(_)),
                ValueType::Text,
            ) => Ok(Value::Text(value.display())),
            (Value::Tuple(values), ValueType::Tuple(expected))
                if values.len() == expected.len() =>
            {
                let values = values
                    .into_iter()
                    .zip(expected)
                    .map(|(value, expected)| self.coerce_value(value, expected, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::Tuple(values))
            }
            (Value::List(values), ValueType::List(expected)) => {
                self.reserve_elements(values.len(), span)?;
                let values = values
                    .into_iter()
                    .map(|value| self.coerce_value(value, expected, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::List(values))
            }
            (Value::MutableList(values), ValueType::MutableList(expected)) => {
                let values = values.borrow();
                let values = self.copy_value_vec(&values, span)?;
                let values = values
                    .into_iter()
                    .map(|value| self.coerce_value(value, expected, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::MutableList(Rc::new(RefCell::new(values))))
            }
            (value, _) => Ok(value),
        }
    }

    pub(in crate::interpreter) fn coerce_to_node(
        &mut self,
        value: Value,
        node: NodeId,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let Some(expected) = self.type_info.node_types.get(&node) else {
            return Ok(value);
        };
        if !runtime_needs_coercion(&value, expected) {
            return Ok(value);
        }
        let expected = expected.clone();
        self.coerce_value(value, &expected, span)
    }

    pub(in crate::interpreter) fn collect_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        value: &Value,
        bindings: &mut Vec<(String, Value)>,
    ) -> RuntimeResult<bool> {
        let matches = match (&pattern.kind, value) {
            (PatternKind::Wildcard, _) => true,
            (PatternKind::Binding(name), _) => {
                bindings.push((name.clone(), self.copy_value(value, pattern.span)?));
                true
            }
            (PatternKind::Integer(expected), Value::Integer(actual)) => expected == actual,
            (PatternKind::Real(expected), Value::Real(actual)) => expected == actual,
            (PatternKind::Character(expected), Value::Character(actual)) => {
                u16::try_from(u32::from(*expected)).ok() == Some(*actual)
            }
            (PatternKind::Text(expected), Value::Text(actual)) => expected == actual,
            (PatternKind::Logical(expected), Value::Logical(actual)) => expected == actual,
            (PatternKind::Tuple(patterns), Value::Tuple(values))
                if patterns.len() == values.len() =>
            {
                for (pattern, value) in patterns.iter().zip(values) {
                    if !self.collect_pattern_bindings(pattern, value, bindings)? {
                        return Ok(false);
                    }
                }
                true
            }
            (PatternKind::List(patterns), Value::List(values))
                if patterns.len() == values.len() =>
            {
                for (pattern, value) in patterns.iter().zip(values) {
                    if !self.collect_pattern_bindings(pattern, value, bindings)? {
                        return Ok(false);
                    }
                }
                true
            }
            (PatternKind::List(patterns), Value::MutableList(values)) => {
                let values = values.borrow();
                if patterns.len() != values.len() {
                    false
                } else {
                    for (pattern, value) in patterns.iter().zip(values.iter()) {
                        if !self.collect_pattern_bindings(pattern, value, bindings)? {
                            return Ok(false);
                        }
                    }
                    true
                }
            }
            (PatternKind::Cons(head, tail), Value::List(values)) if !values.is_empty() => {
                if !self.collect_pattern_bindings(head, &values[0], bindings)? {
                    false
                } else {
                    let tail_values = &values[1..];
                    self.reserve_elements(tail_values.len(), pattern.span)?;
                    self.reserve_cloned_values_payload(tail_values, pattern.span)?;
                    let tail_value = Value::List(tail_values.to_vec());
                    self.collect_pattern_bindings(tail, &tail_value, bindings)?
                }
            }
            (PatternKind::Cons(head, tail), Value::MutableList(values)) => {
                let values = values.borrow();
                if values.is_empty() {
                    false
                } else if !self.collect_pattern_bindings(head, &values[0], bindings)? {
                    false
                } else {
                    let tail_values = &values[1..];
                    self.reserve_elements(tail_values.len(), pattern.span)?;
                    self.reserve_cloned_values_payload(tail_values, pattern.span)?;
                    let tail_value = Value::List(tail_values.to_vec());
                    self.collect_pattern_bindings(tail, &tail_value, bindings)?
                }
            }
            (PatternKind::Constructor { name, fields }, Value::Object(object)) => {
                let object = object.borrow();
                if &object.class_name != name {
                    false
                } else if let Some(field_names) = self.classes.get(name).map(|declaration| {
                    declaration
                        .fields
                        .iter()
                        .filter(|field| field.constructor_parameter)
                        .map(|field| field.name.clone())
                        .collect::<Vec<_>>()
                }) {
                    if fields.len() != field_names.len() {
                        false
                    } else {
                        for (pattern, field_name) in fields.iter().zip(field_names) {
                            let Some(value) = object.fields.get(&field_name) else {
                                return Ok(false);
                            };
                            if !self.collect_pattern_bindings(pattern, value, bindings)? {
                                return Ok(false);
                            }
                        }
                        true
                    }
                } else {
                    false
                }
            }
            _ => false,
        };
        Ok(matches)
    }

    pub(in crate::interpreter) fn assign_target(
        &mut self,
        target: &Expr,
        value: Value,
    ) -> RuntimeResult<()> {
        let value = self.coerce_to_node(value, target.id, target.span)?;
        match &target.kind {
            ExprKind::Identifier(name) => {
                let Some(binding) = self.lookup_assignment_target(name, target.span)? else {
                    return Err(vec![self.error(
                        format!("identificador '{name}' não foi declarado"),
                        target.span,
                    )]);
                };
                if let Value::FieldReference(object, field) = binding.value {
                    if !binding.mutable {
                        return Err(vec![
                            self.error(format!("atributo '{field}' é imutável"), target.span),
                        ]);
                    }
                    object.borrow_mut().fields.insert(field, value);
                    return Ok(());
                }
                Environment::assign(&self.environment, name, value)
                    .map_err(|message| vec![self.error(message, target.span)])
            }
            ExprKind::Tuple(targets) => {
                let values = match value {
                    Value::Tuple(values) if values.len() == targets.len() => values,
                    Value::Tuple(_) => {
                        return Err(vec![self.error(
                            "quantidades diferentes na atribuição paralela",
                            target.span,
                        )]);
                    }
                    value => vec![value; targets.len()],
                };
                for (target, value) in targets.iter().zip(values) {
                    self.assign_target(target, value)?;
                }
                Ok(())
            }
            ExprKind::Member { receiver, name } => {
                let receiver_value = self.evaluate_expression(receiver)?;
                if let Value::TypeName(owner) = &receiver_value
                    && owner == "JerimumModule:Jogo"
                {
                    match (name.as_str(), value) {
                        ("titulo", Value::Text(title)) => self.jerimum_game_title = title,
                        ("largura", Value::Integer(width)) => self.jerimum_game_width = width,
                        ("altura", Value::Integer(height)) => self.jerimum_game_height = height,
                        ("fps", Value::Integer(fps)) => self.jerimum_game_fps = fps,
                        _ => {
                            return Err(vec![self.error(
                                format!("atributo '{name}' não pode receber esse valor"),
                                target.span,
                            )]);
                        }
                    }
                    return Ok(());
                }
                let Value::Object(object) = receiver_value else {
                    return Err(vec![self.error(
                        "somente atributos de objetos podem receber atribuição",
                        target.span,
                    )]);
                };
                let class_name = object.borrow().class_name.clone();
                let mutable = self
                    .effective_type_fields(&class_name)?
                    .iter()
                    .any(|field| field.name == *name && field.mutable);
                if !mutable {
                    return Err(vec![
                        self.error(format!("atributo '{name}' é imutável"), target.span),
                    ]);
                }
                object.borrow_mut().fields.insert(name.clone(), value);
                Ok(())
            }
            ExprKind::Index { receiver, indices } => {
                if indices.len() != 1 {
                    return Err(vec![
                        self.error("um acesso aceita exatamente um índice", target.span),
                    ]);
                }
                let current = self.evaluate_expression(receiver)?;
                let index_value = self.evaluate_expression(&indices[0])?;
                let index = self.expect_integer(&index_value, indices[0].span)?;
                if index <= 0 {
                    return Err(vec![self.error("os índices começam em 1", indices[0].span)]);
                }
                match current {
                    Value::List(mut values) => {
                        let Some(slot) = values.get_mut(index as usize - 1) else {
                            return Err(vec![self.error("índice fora dos limites", target.span)]);
                        };
                        *slot = value;
                        self.assign_target(receiver, Value::List(values))
                    }
                    Value::MutableList(values) => {
                        let mut values = values.borrow_mut();
                        let Some(slot) = values.get_mut(index as usize - 1) else {
                            return Err(vec![self.error("índice fora dos limites", target.span)]);
                        };
                        *slot = value;
                        Ok(())
                    }
                    other => Err(vec![self.error(
                        format!("{} não permite atribuição por índice", other.display()),
                        target.span,
                    )]),
                }
            }
            _ => Err(vec![self.error("alvo de atribuição inválido", target.span)]),
        }
    }
}
