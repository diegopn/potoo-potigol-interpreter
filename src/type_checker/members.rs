use super::*;

impl Checker {
    pub(super) fn member_type(
        &mut self,
        receiver_type: &ValueType,
        name: &str,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let receiver_resolved = self.resolve(receiver_type.clone());
        if matches!(name, "qual_tipo" | "texto") {
            return Ok(ValueType::Text);
        }
        match receiver_resolved {
            ValueType::List(element) => self.list_member_type(*element, name, false, span),
            ValueType::MutableList(element) => self.list_member_type(*element, name, true, span),
            ValueType::Text => self.text_member_type(name, span),
            ValueType::Integer => match name {
                "inteiro" => Ok(ValueType::Integer),
                "real" => Ok(ValueType::Real),
                "caractere" | "caracter" => Ok(ValueType::Character),
                _ => Err(vec![self.error(
                    format!("tipo {receiver_type} não possui membro '{name}'"),
                    span,
                )]),
            },
            ValueType::BigInteger => match name {
                "inteiro" => Ok(ValueType::Integer),
                "real" => Ok(ValueType::Real),
                "caractere" | "caracter" => Ok(ValueType::Character),
                "pow" => Ok(ValueType::Function(
                    vec![ValueType::Integer],
                    Box::new(ValueType::BigInteger),
                )),
                _ => {
                    Err(vec![self.error(
                        format!("tipo BigInt não possui membro '{name}'"),
                        span,
                    )])
                }
            },
            ValueType::Real => match name {
                "inteiro" => Ok(ValueType::Integer),
                "real" => Ok(ValueType::Real),
                "caractere" | "caracter" => Ok(ValueType::Character),
                "piso" | "teto" => Ok(ValueType::Real),
                "arredonde" => Ok(ValueType::Integer),
                _ => {
                    Err(vec![self.error(
                        format!("tipo Real não possui membro '{name}'"),
                        span,
                    )])
                }
            },
            ValueType::Character => match name {
                "inteiro" => Ok(ValueType::Integer),
                "caractere" | "caracter" => Ok(ValueType::Character),
                _ => Err(vec![self.error(
                    format!("tipo Caractere não possui membro '{name}'"),
                    span,
                )]),
            },
            ValueType::Tuple(elements) => {
                let index = match name {
                    "primeiro" => Some(0),
                    "segundo" => Some(1),
                    "terceiro" => Some(2),
                    "quarto" => Some(3),
                    "quinto" => Some(4),
                    "sexto" => Some(5),
                    "sétimo" | "setimo" => Some(6),
                    "oitavo" => Some(7),
                    "nono" => Some(8),
                    "décimo" | "decimo" => Some(9),
                    _ => None,
                };
                if let Some(index) = index {
                    elements.get(index).cloned().ok_or_else(|| {
                        vec![self.error(format!("tupla não possui o elemento '{name}'"), span)]
                    })
                } else {
                    Err(vec![self.error(
                        format!("membro '{name}' não existe em tupla"),
                        span,
                    )])
                }
            }
            ValueType::Named(type_name) if type_name == "Lista" => {
                self.list_factory_member(name, span)
            }
            ValueType::Named(type_name) if type_name == "Matriz" => {
                self.matrix_factory_member(name, span)
            }
            ValueType::Named(type_name) if type_name == "Cubo" => {
                self.cube_factory_member(name, span)
            }
            ValueType::Named(type_name) => {
                if type_name.starts_with("Jerimum")
                    && let Some(value_type) = jerimum::member_type(&type_name, name)
                {
                    return Ok(value_type);
                }
                let Some(class) = self.info.classes.get(&type_name) else {
                    return Err(vec![self.error(
                        format!("tipo '{type_name}' não possui membro '{name}'"),
                        span,
                    )]);
                };
                if let Some(field) = class.fields.iter().find(|field| field.name == name) {
                    return Ok(field.value_type.clone());
                }
                if let Some(method) = class.methods.get(name) {
                    if method.parameters.is_empty() {
                        return Ok(method.return_type.clone());
                    }
                    return Ok(ValueType::Function(
                        method.parameters.clone(),
                        Box::new(method.return_type.clone()),
                    ));
                }
                Err(vec![self.error(
                    format!("membro '{name}' não existe em '{type_name}'"),
                    span,
                )])
            }
            ValueType::Variable(_) => {
                let element = self.fresh();
                self.unify(
                    &ValueType::List(Box::new(element.clone())),
                    receiver_type,
                    span,
                )?;
                self.list_member_type(element, name, false, span)
            }
            other => {
                Err(vec![self.error(
                    format!("tipo {other} não possui membro '{name}'"),
                    span,
                )])
            }
        }
    }

    pub(super) fn check_member_call(
        &mut self,
        receiver: &Expr,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let receiver_type = self.check_expression(receiver)?;
        match self.resolve(receiver_type.clone()) {
            ValueType::List(element) => {
                self.check_list_method(*element, name, arguments, false, span)
            }
            ValueType::MutableList(element) => {
                self.check_list_method(*element, name, arguments, true, span)
            }
            ValueType::Text => self.check_text_method(name, arguments, span),
            ValueType::Integer | ValueType::Real | ValueType::BigInteger | ValueType::Character => {
                self.check_numeric_method(&receiver_type, name, arguments, span)
            }
            ValueType::Named(type_name)
                if matches!(type_name.as_str(), "Lista" | "Matriz" | "Cubo") =>
            {
                self.check_type_factory_call(&type_name, name, arguments, span)
            }
            ValueType::Named(type_name) => {
                let jerimum_companion = matches!(&receiver.kind, ExprKind::Identifier(identifier)
                    if self.lookup(identifier).is_none()
                        && type_name.starts_with("JerimumType:")
                        && jerimum::imported_name(identifier).as_deref() == Some(type_name.as_str()));
                let jerimum_signature = if jerimum_companion {
                    jerimum::companion_method_signature(&type_name, name, arguments.len())
                } else {
                    jerimum::method_signature(&type_name, name, arguments.len())
                };
                if type_name.starts_with("Jerimum")
                    && let Some(signature) = jerimum_signature
                {
                    let function =
                        ValueType::Function(signature.parameters, Box::new(signature.return_type));
                    let argument_types = arguments
                        .iter()
                        .map(|argument| self.check_argument(argument))
                        .collect::<Result<Vec<_>, _>>()?;
                    return self.apply_type(function, &argument_types, span);
                }
                let Some(class) = self.info.classes.get(&type_name) else {
                    return Err(vec![self.error(
                        format!("tipo '{type_name}' não possui método '{name}'"),
                        span,
                    )]);
                };
                let Some(method) = class.methods.get(name) else {
                    return Err(vec![self.error(
                        format!("método '{name}' não existe em '{type_name}'"),
                        span,
                    )]);
                };
                let function = ValueType::Function(
                    method.parameters.clone(),
                    Box::new(method.return_type.clone()),
                );
                let argument_types = arguments
                    .iter()
                    .map(|argument| self.check_argument(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                self.apply_type(function, &argument_types, span)
            }
            ValueType::Variable(_) => {
                let element = self.fresh();
                self.unify(
                    &ValueType::List(Box::new(element.clone())),
                    &receiver_type,
                    receiver.span,
                )?;
                self.check_list_method(element, name, arguments, false, span)
            }
            other => {
                Err(vec![self.error(
                    format!("tipo {other} não possui método '{name}'"),
                    span,
                )])
            }
        }
    }

    pub(super) fn check_type_factory_call(
        &mut self,
        type_name: &str,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let (dimensions, mutable) = match (type_name, name) {
            ("Lista", "imutável" | "imutavel") => (arguments.len().saturating_sub(1), false),
            ("Lista", "mutável" | "mutavel") => (arguments.len().saturating_sub(1), true),
            ("Matriz", "imutável" | "imutavel") => (2, false),
            ("Matriz", "mutável" | "mutavel") => (2, true),
            ("Cubo", "imutável" | "imutavel") => (3, false),
            ("Cubo", "mutável" | "mutavel") => (3, true),
            _ => {
                return Err(vec![
                    self.error(format!("{type_name} não possui membro '{name}'"), span),
                ]);
            }
        };
        if dimensions == 0 || arguments.len() != dimensions + 1 {
            return Err(vec![self.error(
                format!("{type_name}.{name} recebeu quantidade incorreta de argumentos"),
                span,
            )]);
        }
        for argument in arguments.iter().take(dimensions) {
            let size = self.check_expression(argument)?;
            self.unify(&ValueType::Integer, &size, argument.span)?;
        }
        let mut result = self.check_expression(arguments.last().unwrap())?;
        for depth in 0..dimensions {
            result = if mutable && depth + 1 == dimensions {
                ValueType::MutableList(Box::new(result))
            } else {
                ValueType::List(Box::new(result))
            };
        }
        Ok(result)
    }

    pub(super) fn list_member_type(
        &mut self,
        element: ValueType,
        name: &str,
        mutable: bool,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if name == "ordene" && !self.is_orderable(&element) {
            return Err(vec![self.error("valores não podem ser ordenados", span)]);
        }
        let collection_type = |element| {
            if mutable {
                ValueType::MutableList(Box::new(element))
            } else {
                ValueType::List(Box::new(element))
            }
        };
        let list_type = collection_type(element.clone());
        let result = match name {
            "tamanho" | "size" => ValueType::Integer,
            "cabeça" | "cabeca" | "primeiro" | "último" | "ultimo" => element,
            "cauda" | "lista" | "para_lista" => list_type,
            "vazia" => ValueType::Logical,
            "inverta" | "ordene" => list_type,
            "mutável" | "mutavel" => ValueType::MutableList(Box::new(element)),
            "imutável" | "imutavel" => ValueType::List(Box::new(element)),
            "mapeie" | "map" => {
                let mapped = self.fresh();
                ValueType::Function(
                    vec![ValueType::Function(vec![element], Box::new(mapped.clone()))],
                    Box::new(collection_type(mapped)),
                )
            }
            "selecione" | "filtre" | "filter" | "pegue_enquanto" | "descarte_enquanto"
            | "takeWhile" | "dropWhile" => ValueType::Function(
                vec![ValueType::Function(
                    vec![element.clone()],
                    Box::new(ValueType::Logical),
                )],
                Box::new(collection_type(element)),
            ),
            "pegue" | "descarte" => {
                ValueType::Function(vec![ValueType::Integer], Box::new(collection_type(element)))
            }
            "injete" => {
                let accumulator = self.fresh();
                ValueType::Function(
                    vec![
                        accumulator.clone(),
                        ValueType::Function(
                            vec![accumulator.clone(), element],
                            Box::new(accumulator.clone()),
                        ),
                    ],
                    Box::new(accumulator),
                )
            }
            "posição" | "posicao" => {
                ValueType::Function(vec![element], Box::new(ValueType::Integer))
            }
            "get" => ValueType::Function(vec![ValueType::Integer], Box::new(element)),
            "ache" | "find" => ValueType::Function(
                vec![ValueType::Function(
                    vec![element.clone()],
                    Box::new(ValueType::Logical),
                )],
                Box::new(ValueType::Option(Box::new(element))),
            ),
            "reduza" | "reduce" => ValueType::Function(
                vec![ValueType::Function(
                    vec![element.clone(), element.clone()],
                    Box::new(element.clone()),
                )],
                Box::new(element),
            ),
            "zip" => {
                let other = self.fresh();
                ValueType::Function(
                    vec![ValueType::List(Box::new(other.clone()))],
                    Box::new(collection_type(ValueType::Tuple(vec![element, other]))),
                )
            }
            "contém" | "contem" => {
                ValueType::Function(vec![element], Box::new(ValueType::Logical))
            }
            "remova" => ValueType::Function(vec![ValueType::Integer], Box::new(list_type.clone())),
            "insira" | "atualize" => ValueType::Function(
                vec![ValueType::Integer, element.clone()],
                Box::new(list_type.clone()),
            ),
            "divida_quando" => ValueType::Function(
                vec![ValueType::Function(
                    vec![element.clone(), element.clone()],
                    Box::new(ValueType::Logical),
                )],
                Box::new(ValueType::List(Box::new(ValueType::List(Box::new(
                    element,
                ))))),
            ),
            "junte" => ValueType::Text,
            _ => {
                return Err(vec![
                    self.error(format!("lista não possui membro '{name}'"), span),
                ]);
            }
        };
        Ok(result)
    }
}
