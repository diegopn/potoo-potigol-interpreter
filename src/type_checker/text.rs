use super::*;

impl Checker {
    pub(super) fn text_member_type(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let result = match name {
            "tamanho" => ValueType::Integer,
            "maiúsculo" | "maiusculo" | "minúsculo" | "minusculo" | "inverta" => ValueType::Text,
            "inteiro" => ValueType::Integer,
            "real" => ValueType::Real,
            "lista" => ValueType::List(Box::new(ValueType::Character)),
            "cabeça" | "cabeca" | "primeiro" | "último" | "ultimo" => ValueType::Character,
            "cauda" | "ordene" | "qual_tipo" => ValueType::Text,
            "get" => ValueType::Function(vec![ValueType::Integer], Box::new(ValueType::Character)),
            "divida" => ValueType::List(Box::new(ValueType::Text)),
            "ache" | "find" => ValueType::Function(
                vec![ValueType::Function(
                    vec![ValueType::Character],
                    Box::new(ValueType::Logical),
                )],
                Box::new(ValueType::Option(Box::new(ValueType::Character))),
            ),
            "mapeie" | "map" => ValueType::Function(
                vec![ValueType::Function(
                    vec![ValueType::Character],
                    Box::new(ValueType::Character),
                )],
                Box::new(ValueType::Text),
            ),
            "divida_quando" => ValueType::Function(
                vec![ValueType::Function(
                    vec![ValueType::Character, ValueType::Character],
                    Box::new(ValueType::Logical),
                )],
                Box::new(ValueType::List(Box::new(ValueType::Text))),
            ),
            _ => {
                return Err(vec![
                    self.error(format!("Texto não possui membro '{name}'"), span),
                ]);
            }
        };
        Ok(result)
    }

    pub(super) fn check_text_method(
        &mut self,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if matches!(name, "ache" | "find") {
            if arguments.len() != 1 {
                return Err(vec![self.error("ache recebe uma função", span)]);
            }
            self.check_argument_as(
                &arguments[0],
                &ValueType::Function(vec![ValueType::Character], Box::new(ValueType::Logical)),
            )?;
            return Ok(ValueType::Option(Box::new(ValueType::Character)));
        }
        if matches!(name, "mapeie" | "map") {
            if arguments.len() != 1 {
                return Err(vec![self.error("mapeie recebe uma função", span)]);
            }
            self.check_argument_as(
                &arguments[0],
                &ValueType::Function(vec![ValueType::Character], Box::new(ValueType::Character)),
            )?;
            return Ok(ValueType::Text);
        }
        if name == "divida_quando" {
            if arguments.len() != 1 {
                return Err(vec![self.error("divida_quando recebe uma função", span)]);
            }
            self.check_argument_as(
                &arguments[0],
                &ValueType::Function(
                    vec![ValueType::Character, ValueType::Character],
                    Box::new(ValueType::Logical),
                ),
            )?;
            return Ok(ValueType::List(Box::new(ValueType::Text)));
        }
        if name == "injete"
            && arguments.len() == 1
            && matches!(&arguments[0].kind, ExprKind::Lambda { parameters, .. }
                if parameters.iter().all(|parameter| parameter.annotation.is_none()))
        {
            self.check_argument_as(
                &arguments[0],
                &ValueType::Function(
                    vec![ValueType::Text, ValueType::Character],
                    Box::new(ValueType::Text),
                ),
            )?;
            return Ok(ValueType::Text);
        }
        let argument_types = arguments
            .iter()
            .map(|argument| self.check_argument(argument))
            .collect::<Result<Vec<_>, _>>()?;
        match name {
            "divida" => {
                if arguments.len() > 1 {
                    return Err(vec![
                        self.error("divida recebe no máximo um separador", span),
                    ]);
                }
                if let Some(argument_type) = argument_types.first() {
                    self.unify(&ValueType::Text, argument_type, span)?;
                }
                Ok(ValueType::List(Box::new(ValueType::Text)))
            }
            "get" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("get recebe um índice", span)]);
                }
                self.unify(&ValueType::Integer, &argument_types[0], arguments[0].span)?;
                Ok(ValueType::Character)
            }
            "pegue" | "descarte" => {
                if argument_types.len() != 1 {
                    return Err(vec![self.error(format!("{name} recebe um número"), span)]);
                }
                self.unify(&ValueType::Integer, &argument_types[0], span)?;
                Ok(ValueType::Text)
            }
            "posição" | "posicao" | "contém" | "contem" => {
                if argument_types.len() != 1
                    || !matches!(
                        self.resolve(argument_types[0].clone()),
                        ValueType::Character | ValueType::Text | ValueType::Variable(_)
                    )
                {
                    return Err(vec![
                        self.error(format!("{name} recebe um caractere ou texto"), span),
                    ]);
                }
                Ok(if matches!(name, "posição" | "posicao") {
                    ValueType::Integer
                } else {
                    ValueType::Logical
                })
            }
            "selecione" | "pegue_enquanto" | "descarte_enquanto" => {
                if argument_types.len() != 1 {
                    return Err(vec![self.error(format!("{name} recebe uma função"), span)]);
                }
                let result =
                    self.apply_type(argument_types[0].clone(), &[ValueType::Character], span)?;
                self.unify(&ValueType::Logical, &result, span)?;
                Ok(ValueType::Text)
            }
            "injete" => {
                if argument_types.len() != 1 {
                    return Err(vec![
                        self.error("injete recebe uma função ou um acumulador inicial", span),
                    ]);
                }
                let accumulator = argument_types[0].clone();
                if let ValueType::Function(parameters, result) = self.resolve(accumulator.clone()) {
                    if parameters.len() == 2
                        && matches!(self.resolve(parameters[1].clone()), ValueType::Character)
                    {
                        self.unify(&parameters[0], &result, span)?;
                        return Ok(*result);
                    }
                }
                Ok(ValueType::Function(
                    vec![ValueType::Function(
                        vec![accumulator.clone(), ValueType::Character],
                        Box::new(accumulator.clone()),
                    )],
                    Box::new(accumulator),
                ))
            }
            "remova" => {
                if argument_types.len() != 1 {
                    return Err(vec![self.error("remova recebe uma posição", span)]);
                }
                self.unify(&ValueType::Integer, &argument_types[0], span)?;
                Ok(ValueType::Text)
            }
            "insira" => {
                if argument_types.len() != 2 {
                    return Err(vec![self.error("insira recebe posição e valor", span)]);
                }
                self.unify(&ValueType::Integer, &argument_types[0], span)?;
                if !matches!(
                    self.resolve(argument_types[1].clone()),
                    ValueType::Character | ValueType::Text | ValueType::Variable(_)
                ) {
                    return Err(vec![self.error("insira espera Caractere ou Texto", span)]);
                }
                Ok(ValueType::Text)
            }
            "junte" => {
                if !matches!(argument_types.len(), 0 | 1 | 3) {
                    return Err(vec![
                        self.error("junte recebe zero, um ou três argumentos", span),
                    ]);
                }
                for argument in &argument_types {
                    self.unify(&ValueType::Text, argument, span)?;
                }
                Ok(ValueType::Text)
            }
            _ => {
                if !argument_types.is_empty() {
                    return Err(vec![
                        self.error(format!("'{name}' não recebe argumentos"), span),
                    ]);
                }
                self.text_member_type(name, span)
            }
        }
    }
}
