use super::*;

impl Checker {
    pub(super) fn apply_type(
        &mut self,
        callee: ValueType,
        arguments: &[ValueType],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        match self.resolve(callee.clone()) {
            ValueType::Function(parameters, result) => {
                let applied = arguments.len().min(parameters.len());
                for (parameter, argument) in parameters.iter().zip(arguments.iter()).take(applied) {
                    self.unify_assignable(parameter, argument, span)?;
                }
                if arguments.len() < parameters.len() {
                    return Ok(ValueType::Function(
                        parameters[arguments.len()..].to_vec(),
                        result,
                    ));
                }
                let value_type = *result;
                if arguments.len() == parameters.len() {
                    Ok(value_type)
                } else {
                    self.apply_type(value_type, &arguments[parameters.len()..], span)
                }
            }
            ValueType::Variable(_) => {
                let result = self.fresh();
                let inferred = ValueType::Function(arguments.to_vec(), Box::new(result.clone()));
                self.unify(&callee, &inferred, span)?;
                Ok(result)
            }
            other => {
                Err(vec![self.error(
                    format!("valor do tipo {other} não pode ser chamado"),
                    span,
                )])
            }
        }
    }

    pub(super) fn type_from_annotation(
        &mut self,
        annotation: &TypeExpr,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let value_type = match &annotation.kind {
            TypeExprKind::Tuple(elements) => ValueType::Tuple(
                elements
                    .iter()
                    .map(|element| self.type_from_annotation(element))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            TypeExprKind::Function(parameters, result) => ValueType::Function(
                parameters
                    .iter()
                    .map(|parameter| self.type_from_annotation(parameter))
                    .collect::<Result<Vec<_>, _>>()?,
                Box::new(self.type_from_annotation(result)?),
            ),
            TypeExprKind::Named(name, arguments) => {
                if let Some(target) = self.type_aliases.get(name).cloned() {
                    self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                    if !self.resolving_aliases.insert(name.clone()) {
                        return Err(vec![self.error(
                            format!("alias circular de tipos em '{name}'"),
                            annotation.span,
                        )]);
                    }
                    let resolved = self.type_from_annotation(&target);
                    self.resolving_aliases.remove(name);
                    resolved?
                } else {
                    let normalized = name.to_lowercase();
                    match normalized.as_str() {
                        "inteiro" | "integer" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Integer
                        }
                        "real" | "número" | "numero" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Real
                        }
                        "bigint" | "inteirogrande" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::BigInteger
                        }
                        "texto" | "text" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Text
                        }
                        "caractere" | "caracter" | "character" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Character
                        }
                        "lógico" | "logico" | "logical" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Logical
                        }
                        "nada" | "nothing" => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Nothing
                        }
                        "option" => {
                            if arguments.len() != 1 {
                                return Err(vec![self.error(
                                    "Option precisa de um tipo de elemento",
                                    annotation.span,
                                )]);
                            }
                            ValueType::Option(Box::new(self.type_from_annotation(&arguments[0])?))
                        }
                        "lista" | "list" => {
                            if arguments.len() != 1 {
                                return Err(vec![self.error(
                                    "Lista precisa de um tipo de elemento",
                                    annotation.span,
                                )]);
                            }
                            ValueType::List(Box::new(self.type_from_annotation(&arguments[0])?))
                        }
                        "matriz" | "cubo" | "vetor" => {
                            if arguments.len() != 1 {
                                return Err(vec![self.error(
                                    format!("{name} precisa de um tipo de elemento"),
                                    annotation.span,
                                )]);
                            }
                            let mut element = self.type_from_annotation(&arguments[0])?;
                            match normalized.as_str() {
                                "matriz" => {
                                    element = ValueType::List(Box::new(ValueType::List(Box::new(
                                        element,
                                    ))));
                                }
                                "cubo" => {
                                    element = ValueType::List(Box::new(ValueType::List(Box::new(
                                        ValueType::List(Box::new(element)),
                                    ))));
                                }
                                "vetor" => element = ValueType::MutableList(Box::new(element)),
                                _ => unreachable!(),
                            }
                            element
                        }
                        _ if self.jerimum_enabled
                            && jerimum::imported_name(name)
                                .is_some_and(|imported| imported.starts_with("JerimumType:")) =>
                        {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Named(jerimum::imported_name(name).unwrap())
                        }
                        _ if self.known_types.contains(name) => {
                            self.ensure_no_type_arguments(name, arguments, annotation.span)?;
                            ValueType::Named(name.clone())
                        }
                        _ => {
                            return Err(vec![self.error(
                                format!("tipo '{name}' não foi declarado"),
                                annotation.span,
                            )]);
                        }
                    }
                }
            }
        };
        self.info
            .node_types
            .insert(annotation.id, value_type.clone());
        Ok(value_type)
    }
}
