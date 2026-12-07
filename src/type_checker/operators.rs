use super::*;

impl Checker {
    pub(super) fn identifier_type(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if let Some(binding) = self.lookup(name) {
            return Ok(self.instantiate(&binding.scheme));
        }
        if self.jerimum_enabled
            && let Some(imported) = jerimum::imported_name(name)
        {
            return Ok(ValueType::Named(imported));
        }
        let lower = name.to_lowercase();
        let builtin = match lower.as_str() {
            "leia_inteiro" => Some(ValueType::Integer),
            "leia_real" | "leia_numero" | "leia_número" => Some(ValueType::Real),
            "leia_texto" => Some(ValueType::Text),
            "leia_caractere" => Some(ValueType::Character),
            "leia_logico" => Some(ValueType::Logical),
            "eof" => Some(ValueType::Logical),
            "pi" => Some(ValueType::Real),
            "abs" | "sqrt" | "sen" | "cos" | "tan" | "tg" | "arcsen" | "arccos" | "arctg"
            | "log" | "log10" => Some(ValueType::Function(
                vec![ValueType::Real],
                Box::new(ValueType::Real),
            )),
            "lista" => Some(ValueType::Named("Lista".to_owned())),
            "matriz" => Some(ValueType::Named("Matriz".to_owned())),
            "cubo" => Some(ValueType::Named("Cubo".to_owned())),
            _ => None,
        };
        if let Some(value_type) = builtin {
            return Ok(value_type);
        }
        Err(vec![self.error(
            format!("identificador '{name}' não foi declarado"),
            span,
        )])
    }

    pub(super) fn check_binary(
        &mut self,
        operator: &str,
        left: &ValueType,
        right: &ValueType,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let left_resolved = self.resolve(left.clone());
        let right_resolved = self.resolve(right.clone());
        let result = match operator {
            "e" | "ou" => {
                self.unify(&ValueType::Logical, &left_resolved, span)?;
                self.unify(&ValueType::Logical, &right_resolved, span)?;
                ValueType::Logical
            }
            "==" | "<>" => {
                if matches!(left_resolved, ValueType::Variable(_))
                    || matches!(right_resolved, ValueType::Variable(_))
                {
                    self.unify(&left_resolved, &right_resolved, span)?;
                }
                ValueType::Logical
            }
            "<" | "<=" | ">" | ">=" => {
                if matches!(left_resolved, ValueType::Variable(_))
                    || matches!(right_resolved, ValueType::Variable(_))
                {
                    self.unify(&left_resolved, &right_resolved, span)?;
                } else if !compatible_comparison_types(&left_resolved, &right_resolved) {
                    return Err(vec![
                        self.error("tipos incompatíveis para comparação", span),
                    ]);
                }
                if !self.is_orderable(&left_resolved) {
                    return Err(vec![self.error("valores não podem ser ordenados", span)]);
                }
                ValueType::Logical
            }
            "::" => match &right_resolved {
                ValueType::List(value) | ValueType::MutableList(value) => {
                    let element = self.merge_types(&left_resolved, value, span)?;
                    ValueType::List(Box::new(element))
                }
                _ => {
                    let element = self.fresh();
                    self.unify(
                        &ValueType::List(Box::new(element.clone())),
                        &right_resolved,
                        span,
                    )?;
                    self.unify_assignable(&element, &left_resolved, span)?;
                    ValueType::List(Box::new(self.resolve(element)))
                }
            },
            "formato" => {
                self.unify(&ValueType::Text, &right_resolved, span)?;
                ValueType::Text
            }
            "+" => {
                if matches!(left_resolved, ValueType::Text) {
                    self.ensure_displayable(&right_resolved, span)?;
                    ValueType::Text
                } else if matches!(left_resolved, ValueType::Character)
                    && matches!(right_resolved, ValueType::Text)
                {
                    ValueType::Text
                } else {
                    match (&left_resolved, &right_resolved) {
                        (
                            ValueType::List(left) | ValueType::MutableList(left),
                            ValueType::List(right) | ValueType::MutableList(right),
                        ) => ValueType::List(Box::new(self.merge_types(left, right, span)?)),
                        _ => self.numeric_result(&left_resolved, &right_resolved, span)?,
                    }
                }
            }
            "-" | "*" => {
                if operator == "-"
                    && let (
                        ValueType::List(left) | ValueType::MutableList(left),
                        ValueType::List(right) | ValueType::MutableList(right),
                    ) = (&left_resolved, &right_resolved)
                {
                    ValueType::List(Box::new(self.merge_types(left, right, span)?))
                } else if operator == "-"
                    && matches!(left_resolved, ValueType::Text)
                    && matches!(right_resolved, ValueType::Text)
                {
                    ValueType::Text
                } else if operator == "-"
                    && matches!(left_resolved, ValueType::Character)
                    && matches!(right_resolved, ValueType::Integer)
                {
                    ValueType::Integer
                } else if operator == "*" && matches!(left_resolved, ValueType::Text) {
                    self.unify(&ValueType::Integer, &right_resolved, span)?;
                    ValueType::Text
                } else {
                    self.numeric_result(&left_resolved, &right_resolved, span)?
                }
            }
            "^" => {
                if matches!(left_resolved, ValueType::BigInteger)
                    || matches!(right_resolved, ValueType::BigInteger)
                {
                    if !matches!(
                        left_resolved,
                        ValueType::Integer | ValueType::Character | ValueType::BigInteger
                    ) || !matches!(
                        right_resolved,
                        ValueType::Integer | ValueType::Character | ValueType::BigInteger
                    ) {
                        return Err(vec![self.error("potência de BigInt exige inteiros", span)]);
                    }
                    ValueType::BigInteger
                } else {
                    self.require_numeric(&left_resolved, span)?;
                    self.require_numeric(&right_resolved, span)?;
                    ValueType::Real
                }
            }
            "/" => {
                self.require_numeric(&left_resolved, span)?;
                self.require_numeric(&right_resolved, span)?;
                ValueType::Real
            }
            "div" => {
                let left = self.resolve(left_resolved);
                let right = self.resolve(right_resolved);
                if matches!(left, ValueType::BigInteger) || matches!(right, ValueType::BigInteger) {
                    if !matches!(
                        left,
                        ValueType::Integer | ValueType::Character | ValueType::BigInteger
                    ) || !matches!(
                        right,
                        ValueType::Integer | ValueType::Character | ValueType::BigInteger
                    ) {
                        return Err(vec![self.error("div exige inteiros", span)]);
                    }
                    ValueType::BigInteger
                } else {
                    self.require_integer_like(&left, span)?;
                    self.require_integer_like(&right, span)?;
                    ValueType::Integer
                }
            }
            "mod" => self.numeric_result(&left_resolved, &right_resolved, span)?,
            _ => {
                return Err(vec![
                    self.error(format!("operador '{operator}' desconhecido"), span),
                ]);
            }
        };
        Ok(result)
    }

    pub(super) fn check_assignment_target(
        &mut self,
        target: &Expr,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let value_type = match &target.kind {
            ExprKind::Identifier(name) => {
                let Some(binding) = self.lookup(name) else {
                    return Err(vec![self.error(
                        format!("identificador '{name}' não foi declarado"),
                        target.span,
                    )]);
                };
                if !binding.mutable {
                    return Err(vec![self.error(
                        format!("'{name}' não foi declarado como mutável"),
                        target.span,
                    )]);
                }
                Ok(self.instantiate(&binding.scheme))
            }
            ExprKind::Tuple(elements) => Ok(ValueType::Tuple(
                elements
                    .iter()
                    .map(|element| self.check_assignment_target(element))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            ExprKind::Index { receiver, indices } => {
                if indices.len() != 1 {
                    return Err(vec![
                        self.error("um acesso aceita exatamente um índice", target.span),
                    ]);
                }
                let receiver_type = self.check_expression(receiver)?;
                for index in indices {
                    let index_type = self.check_expression(index)?;
                    self.unify(&ValueType::Integer, &index_type, index.span)?;
                }
                match self.resolve(receiver_type.clone()) {
                    ValueType::List(element) => {
                        self.check_assignment_target(receiver)?;
                        Ok(*element)
                    }
                    ValueType::MutableList(element) => Ok(*element),
                    ValueType::Variable(_) => {
                        let element = self.fresh();
                        self.unify(
                            &ValueType::List(Box::new(element.clone())),
                            &receiver_type,
                            receiver.span,
                        )?;
                        Ok(element)
                    }
                    other => Err(vec![self.error(
                        format!("{other} não permite atribuição por índice"),
                        target.span,
                    )]),
                }
            }
            ExprKind::Member { receiver, name } => {
                let receiver_type = self.check_expression(receiver)?;
                let ValueType::Named(type_name) = self.resolve(receiver_type) else {
                    return Err(vec![
                        self.error("o valor não possui atributos mutáveis", target.span),
                    ]);
                };
                if let Some(value_type) = jerimum::mutable_module_property(&type_name, name) {
                    return Ok(value_type);
                }
                let Some(class) = self.info.classes.get(&type_name) else {
                    return Err(vec![
                        self.error("o valor não possui atributos mutáveis", target.span),
                    ]);
                };
                let Some(field) = class.fields.iter().find(|field| field.name == *name) else {
                    return Err(vec![self.error(
                        format!("atributo '{name}' não existe em '{type_name}'"),
                        target.span,
                    )]);
                };
                if !field.mutable {
                    return Err(vec![
                        self.error(format!("atributo '{name}' é imutável"), target.span),
                    ]);
                }
                Ok(field.value_type.clone())
            }
            _ => Err(vec![self.error("alvo de atribuição inválido", target.span)]),
        }?;
        self.info.node_types.insert(target.id, value_type.clone());
        Ok(value_type)
    }

    pub(super) fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        expected: ValueType,
        mutable: bool,
    ) -> Result<(), Vec<Diagnostic>> {
        let mut value_type = self.resolve(expected);
        if let Some(annotation) = &pattern.annotation {
            let annotated = self.type_from_annotation(annotation)?;
            self.unify_assignable(&annotated, &value_type, pattern.span)?;
            value_type = self.resolve(annotated);
        }
        match &pattern.kind {
            PatternKind::Wildcard => {}
            PatternKind::Binding(name) => {
                let variables = if mutable {
                    Vec::new()
                } else {
                    self.generalized_variables(&value_type)
                };
                self.define(
                    name.clone(),
                    value_type.clone(),
                    mutable,
                    variables,
                    pattern.span,
                )?;
            }
            PatternKind::Integer(_) => {
                self.unify(&ValueType::Integer, &value_type, pattern.span)?
            }
            PatternKind::Real(_) => self.unify(&ValueType::Real, &value_type, pattern.span)?,
            PatternKind::Character(_) => {
                self.unify(&ValueType::Character, &value_type, pattern.span)?
            }
            PatternKind::Text(_) => self.unify(&ValueType::Text, &value_type, pattern.span)?,
            PatternKind::Logical(_) => {
                self.unify(&ValueType::Logical, &value_type, pattern.span)?
            }
            PatternKind::Tuple(patterns) => match &value_type {
                ValueType::Tuple(elements) if elements.len() == patterns.len() => {
                    for (pattern, element_type) in patterns.iter().zip(elements) {
                        self.bind_pattern(pattern, element_type.clone(), mutable)?;
                    }
                }
                ValueType::Tuple(_) => {
                    return Err(vec![self.error(
                        "quantidades diferentes na atribuição paralela",
                        pattern.span,
                    )]);
                }
                ValueType::Variable(_) => {
                    let elements = patterns.iter().map(|_| self.fresh()).collect::<Vec<_>>();
                    self.unify(
                        &ValueType::Tuple(elements.clone()),
                        &value_type,
                        pattern.span,
                    )?;
                    for (pattern, element_type) in patterns.iter().zip(elements) {
                        self.bind_pattern(pattern, element_type, mutable)?;
                    }
                }
                _ => {
                    return Err(vec![self.error(
                        format!("padrão de tupla incompatível com {value_type}"),
                        pattern.span,
                    )]);
                }
            },
            PatternKind::List(patterns) => {
                let element_type = match &value_type {
                    ValueType::List(element) | ValueType::MutableList(element) => {
                        (**element).clone()
                    }
                    _ => {
                        let element_type = self.fresh();
                        self.unify(
                            &ValueType::List(Box::new(element_type.clone())),
                            &value_type,
                            pattern.span,
                        )?;
                        element_type
                    }
                };
                for pattern in patterns {
                    self.bind_pattern(pattern, element_type.clone(), mutable)?;
                }
            }
            PatternKind::Cons(head, tail) => {
                let element_type = match &value_type {
                    ValueType::List(element) | ValueType::MutableList(element) => {
                        (**element).clone()
                    }
                    _ => {
                        let element_type = self.fresh();
                        self.unify(
                            &ValueType::List(Box::new(element_type.clone())),
                            &value_type,
                            pattern.span,
                        )?;
                        element_type
                    }
                };
                self.bind_pattern(head, element_type.clone(), mutable)?;
                self.bind_pattern(tail, ValueType::List(Box::new(element_type)), mutable)?;
            }
            PatternKind::Constructor { name, fields } => {
                let Some(class) = self.info.classes.get(name).cloned() else {
                    return Err(vec![self.error(
                        format!("construtor '{name}' não foi declarado"),
                        pattern.span,
                    )]);
                };
                self.unify_assignable(&value_type, &ValueType::Named(name.clone()), pattern.span)?;
                let constructor_fields = class
                    .fields
                    .iter()
                    .filter(|field| field.constructor_parameter)
                    .collect::<Vec<_>>();
                if fields.len() != constructor_fields.len() {
                    return Err(vec![self.error(
                        format!(
                            "'{name}' espera {} campos neste padrão",
                            constructor_fields.len()
                        ),
                        pattern.span,
                    )]);
                }
                for (field_pattern, field) in fields.iter().zip(constructor_fields) {
                    self.bind_pattern(field_pattern, field.value_type.clone(), mutable)?;
                }
            }
        }
        self.info.node_types.insert(pattern.id, value_type);
        Ok(())
    }

    pub(super) fn check_generators(
        &mut self,
        generators: &[ForGenerator],
    ) -> Result<(), Vec<Diagnostic>> {
        self.push_scope();
        for generator in generators {
            let element_type = match &generator.source {
                ForSource::Range { start, end, step } => {
                    let start_type = self.check_expression(start)?;
                    let end_type = self.check_expression(end)?;
                    self.unify(&ValueType::Integer, &start_type, start.span)?;
                    self.unify(&ValueType::Integer, &end_type, end.span)?;
                    if let Some(step) = step {
                        let step_type = self.check_expression(step)?;
                        self.unify(&ValueType::Integer, &step_type, step.span)?;
                    }
                    ValueType::Integer
                }
                ForSource::Iterable(iterable) => {
                    let iterable_type = self.check_expression(iterable)?;
                    match self.resolve(iterable_type.clone()) {
                        ValueType::List(element) | ValueType::MutableList(element) => *element,
                        ValueType::Text => ValueType::Character,
                        ValueType::Tuple(elements) => {
                            let element = self.fresh();
                            for item in elements {
                                self.unify(&element, &item, iterable.span)?;
                            }
                            element
                        }
                        ValueType::Variable(_) => {
                            let element = self.fresh();
                            self.unify(
                                &ValueType::List(Box::new(element.clone())),
                                &iterable_type,
                                iterable.span,
                            )?;
                            element
                        }
                        other => {
                            return Err(vec![self.error(
                                format!("{other} não pode ser percorrido"),
                                iterable.span,
                            )]);
                        }
                    }
                }
            };
            self.bind_pattern(&generator.pattern, element_type, false)?;
            if let Some(condition) = &generator.condition {
                let condition_type = self.check_expression(condition)?;
                self.unify(&ValueType::Logical, &condition_type, condition.span)?;
            }
            self.info
                .node_types
                .insert(generator.id, ValueType::Nothing);
        }
        Ok(())
    }

    pub(super) fn index_type(
        &mut self,
        receiver_type: &ValueType,
        indices: &[Expr],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if indices.len() != 1 {
            return Err(vec![
                self.error("um acesso aceita exatamente um índice", span),
            ]);
        }
        match self.resolve(receiver_type.clone()) {
            ValueType::List(element) | ValueType::MutableList(element) => Ok(*element),
            ValueType::Text => Ok(ValueType::Character),
            ValueType::Tuple(elements) => {
                if let ExprKind::Integer(index) = indices[0].kind {
                    if index <= 0 || index as usize > elements.len() {
                        return Err(vec![
                            self.error("índice da tupla fora dos limites", indices[0].span),
                        ]);
                    }
                    Ok(elements[index as usize - 1].clone())
                } else {
                    let element = self.fresh();
                    for item in elements {
                        self.unify(&element, &item, span)?;
                    }
                    Ok(element)
                }
            }
            ValueType::Variable(_) => {
                let element = self.fresh();
                self.unify(
                    &ValueType::List(Box::new(element.clone())),
                    receiver_type,
                    span,
                )?;
                Ok(element)
            }
            other => Err(vec![self.error(format!("{other} não aceita índice"), span)]),
        }
    }
}
