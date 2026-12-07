use super::*;

impl Checker {
    pub(super) fn check_list_method(
        &mut self,
        element: ValueType,
        name: &str,
        arguments: &[Expr],
        mutable: bool,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if matches!(name, "zip") {
            if arguments.len() != 1 {
                return Err(vec![self.error("zip recebe uma coleção", span)]);
            }
            let other_type = self.check_expression(&arguments[0])?;
            let other = match self.resolve(other_type.clone()) {
                ValueType::List(other) | ValueType::MutableList(other) => *other,
                ValueType::Text => ValueType::Character,
                ValueType::Tuple(elements) => ValueType::Tuple(elements),
                ValueType::Variable(_) => {
                    let other = self.fresh();
                    self.unify(&other_type, &ValueType::List(Box::new(other.clone())), span)?;
                    other
                }
                other => {
                    return Err(vec![self.error(format!("zip não aceita {other}"), span)]);
                }
            };
            let result = ValueType::Tuple(vec![element, other]);
            return Ok(if mutable {
                ValueType::MutableList(Box::new(result))
            } else {
                ValueType::List(Box::new(result))
            });
        }
        if name == "atualize" && arguments.len() == 2 {
            let index_type = self.check_expression(&arguments[0])?;
            self.unify(&ValueType::Integer, &index_type, arguments[0].span)?;
            let updated = if let ExprKind::Lambda { .. } = &arguments[1].kind {
                self.check_argument_as(
                    &arguments[1],
                    &ValueType::Function(vec![element.clone()], Box::new(element.clone())),
                )?
            } else {
                self.check_argument(&arguments[1])?
            };
            if matches!(self.resolve(updated.clone()), ValueType::Function(_, _)) {
                let result = self.apply_type(updated, &[element.clone()], span)?;
                self.unify_assignable(&element, &result, span)?;
            } else {
                self.unify_assignable(&element, &updated, span)?;
            }
            return Ok(if mutable {
                ValueType::MutableList(Box::new(element))
            } else {
                ValueType::List(Box::new(element))
            });
        }
        if matches!(name, "ache" | "find") && arguments.len() == 1 {
            self.check_argument_as(
                &arguments[0],
                &ValueType::Function(vec![element.clone()], Box::new(ValueType::Logical)),
            )?;
            return Ok(ValueType::Option(Box::new(element)));
        }
        if matches!(name, "reduza" | "reduce") {
            if arguments.len() != 1 {
                return Err(vec![self.error("reduza recebe uma função", span)]);
            }
            let reducer_type = ValueType::Function(
                vec![element.clone(), element.clone()],
                Box::new(element.clone()),
            );
            if matches!(&arguments[0].kind, ExprKind::Lambda { .. }) {
                self.check_argument_as(&arguments[0], &reducer_type)?;
                return Ok(element);
            }
            let first_type = self.check_argument(&arguments[0])?;
            if matches!(self.resolve(first_type.clone()), ValueType::Function(_, _)) {
                self.unify(&reducer_type, &first_type, arguments[0].span)?;
                return Ok(element);
            }
            return Ok(ValueType::Function(
                vec![ValueType::Function(
                    vec![first_type.clone(), element],
                    Box::new(first_type.clone()),
                )],
                Box::new(first_type),
            ));
        }
        let argument_types = arguments
            .iter()
            .map(|argument| self.check_argument(argument))
            .collect::<Result<Vec<_>, _>>()?;
        if name == "injete" {
            return self.check_inject_types(element, &argument_types, span);
        }
        if name == "junte" {
            if !matches!(arguments.len(), 0 | 1 | 3) {
                return Err(vec![
                    self.error("junte recebe zero, um ou três argumentos", span),
                ]);
            }
            for argument_type in &argument_types {
                self.unify(&ValueType::Text, argument_type, span)?;
            }
            return Ok(ValueType::Text);
        }
        if name == "ordene" {
            if argument_types.len() > 1 {
                return Err(vec![self.error("ordene aceita no máximo uma função", span)]);
            }
            if argument_types.is_empty() && !self.is_orderable(&element) {
                return Err(vec![self.error("valores não podem ser ordenados", span)]);
            }
            if let Some(key_function) = argument_types.first() {
                match self.resolve(key_function.clone()) {
                    ValueType::Function(parameters, _) if parameters.len() == 2 => {
                        let result = self.apply_type(
                            key_function.clone(),
                            &[element.clone(), element.clone()],
                            span,
                        )?;
                        self.unify(&ValueType::Logical, &result, span)?;
                    }
                    ValueType::Function(parameters, _) if parameters.len() == 1 => {
                        let key =
                            self.apply_type(key_function.clone(), &[element.clone()], span)?;
                        if !self.is_orderable(&key) {
                            return Err(vec![
                                self.error("a chave de ordenação deve ser ordenável", span),
                            ]);
                        }
                    }
                    ValueType::Variable(_) => {
                        let key =
                            self.apply_type(key_function.clone(), &[element.clone()], span)?;
                        if !self.is_orderable(&key) {
                            return Err(vec![
                                self.error("a chave de ordenação deve ser ordenável", span),
                            ]);
                        }
                    }
                    _ => {
                        return Err(vec![
                            self.error("ordene espera uma função de chave ou comparadora", span),
                        ]);
                    }
                }
            }
            return Ok(if mutable {
                ValueType::MutableList(Box::new(element))
            } else {
                ValueType::List(Box::new(element))
            });
        }
        if arguments.is_empty() {
            return self.list_member_type(element, name, mutable, span);
        }
        let function = self.list_member_type(element, name, mutable, span)?;
        self.apply_type(function, &argument_types, span)
    }

    pub(super) fn is_orderable(&mut self, value_type: &ValueType) -> bool {
        match self.resolve(value_type.clone()) {
            ValueType::Integer
            | ValueType::Real
            | ValueType::BigInteger
            | ValueType::Text
            | ValueType::Character
            | ValueType::Logical
            | ValueType::Variable(_) => true,
            ValueType::Tuple(elements) => elements.iter().all(|element| self.is_orderable(element)),
            ValueType::List(element) | ValueType::MutableList(element) => {
                self.is_orderable(&element)
            }
            _ => false,
        }
    }

    pub(super) fn check_inject_types(
        &mut self,
        element: ValueType,
        arguments: &[ValueType],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if arguments.len() == 1 {
            let first = self.resolve(arguments[0].clone());
            if matches!(first, ValueType::Function(_, _) | ValueType::Variable(_)) {
                self.unify(
                    &ValueType::Function(
                        vec![element.clone(), element.clone()],
                        Box::new(element.clone()),
                    ),
                    &first,
                    span,
                )?;
                return Ok(element);
            }
            let reducer =
                ValueType::Function(vec![first.clone(), element], Box::new(first.clone()));
            return Ok(ValueType::Function(vec![reducer], Box::new(first)));
        }
        if arguments.len() == 2 {
            let accumulator = arguments[0].clone();
            let result =
                self.apply_type(arguments[1].clone(), &[accumulator.clone(), element], span)?;
            self.unify(&accumulator, &result, span)?;
            return Ok(accumulator);
        }
        Err(vec![
            self.error("injete recebe um acumulador e uma função", span),
        ])
    }
}
