use super::*;

impl Checker {
    pub(super) fn check_numeric_method(
        &mut self,
        receiver_type: &ValueType,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if name == "arredonde" && matches!(self.resolve(receiver_type.clone()), ValueType::Real) {
            return match arguments {
                [] => Ok(ValueType::Integer),
                [digits] => {
                    let digits_type = self.check_expression(digits)?;
                    self.unify(&ValueType::Integer, &digits_type, digits.span)?;
                    Ok(ValueType::Real)
                }
                _ => Err(vec![
                    self.error("arredonde recebe no máximo uma precisão", span),
                ]),
            };
        }
        let member = self.member_type(receiver_type, name, span)?;
        if arguments.is_empty() {
            return Err(vec![
                self.error(format!("'{name}' é uma propriedade"), span),
            ]);
        }
        let argument_types = arguments
            .iter()
            .map(|argument| self.check_argument(argument))
            .collect::<Result<Vec<_>, _>>()?;
        self.apply_type(member, &argument_types, span)
    }

    pub(super) fn list_factory_member(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let element = self.fresh();
        match name {
            "imutável" | "imutavel" => Ok(ValueType::Function(
                vec![ValueType::Integer, element.clone()],
                Box::new(ValueType::List(Box::new(element))),
            )),
            "mutável" | "mutavel" => Ok(ValueType::Function(
                vec![ValueType::Integer, element.clone()],
                Box::new(ValueType::MutableList(Box::new(element))),
            )),
            "vazia" => Ok(ValueType::List(Box::new(element))),
            _ => Err(vec![
                self.error(format!("Lista não possui membro '{name}'"), span),
            ]),
        }
    }

    pub(super) fn matrix_factory_member(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if !matches!(name, "imutável" | "imutavel") {
            return Err(vec![
                self.error(format!("Matriz não possui membro '{name}'"), span),
            ]);
        }
        let element = self.fresh();
        Ok(ValueType::Function(
            vec![ValueType::Integer, ValueType::Integer, element.clone()],
            Box::new(ValueType::List(Box::new(ValueType::List(Box::new(
                element,
            ))))),
        ))
    }

    pub(super) fn cube_factory_member(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if !matches!(name, "imutável" | "imutavel") {
            return Err(vec![
                self.error(format!("Cubo não possui membro '{name}'"), span),
            ]);
        }
        let element = self.fresh();
        Ok(ValueType::Function(
            vec![
                ValueType::Integer,
                ValueType::Integer,
                ValueType::Integer,
                element.clone(),
            ],
            Box::new(ValueType::List(Box::new(ValueType::List(Box::new(
                ValueType::List(Box::new(element)),
            ))))),
        ))
    }
}
