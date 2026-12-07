use super::*;

impl Checker {
    pub(super) fn check_expression(
        &mut self,
        expression: &Expr,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let value_type = match &expression.kind {
            ExprKind::Integer(_) => ValueType::Integer,
            ExprKind::Real(_) => ValueType::Real,
            ExprKind::Character(_) => ValueType::Character,
            ExprKind::Logical(_) => ValueType::Logical,
            ExprKind::Text(parts) => {
                for part in parts {
                    if let StringPart::Expression(interpolation) = part {
                        let interpolation_type = self.check_expression(interpolation)?;
                        self.ensure_displayable(&interpolation_type, interpolation.span)?;
                    }
                }
                ValueType::Text
            }
            ExprKind::Identifier(name) => self.identifier_type(name, expression.span)?,
            ExprKind::This => {
                let Some(type_name) = self.current_classes.last() else {
                    return Err(vec![self.error(
                        "'isto' só pode ser usado dentro de um tipo",
                        expression.span,
                    )]);
                };
                ValueType::Named(type_name.clone())
            }
            ExprKind::Placeholder => {
                if self.placeholder_parameters.is_empty() {
                    return Err(vec![self.error(
                        "'_' só pode aparecer como parâmetro de uma função de ordem superior",
                        expression.span,
                    )]);
                }
                let value_type = self.fresh();
                if let Some(parameters) = self.placeholder_parameters.last_mut() {
                    parameters.push(value_type.clone());
                }
                value_type
            }
            ExprKind::Tuple(elements) => ValueType::Tuple(
                elements
                    .iter()
                    .map(|element| self.check_expression(element))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            ExprKind::List(elements) => {
                let mut element_type = None;
                for element in elements {
                    let actual = self.check_expression(element)?;
                    element_type = Some(if let Some(current) = element_type {
                        self.merge_types(&current, &actual, element.span)?
                    } else {
                        actual
                    });
                }
                ValueType::List(Box::new(element_type.unwrap_or_else(|| self.fresh())))
            }
            ExprKind::Unary { operator, operand } => {
                let operand_type = self.check_expression(operand)?;
                match operator.as_str() {
                    "não" | "nao" => {
                        self.unify(&ValueType::Logical, &operand_type, operand.span)?;
                        ValueType::Logical
                    }
                    "+" | "-" => {
                        self.require_numeric(&operand_type, operand.span)?;
                        if matches!(self.resolve(operand_type.clone()), ValueType::Character) {
                            ValueType::Integer
                        } else {
                            operand_type
                        }
                    }
                    _ => {
                        return Err(vec![self.error(
                            format!("operador '{operator}' desconhecido"),
                            expression.span,
                        )]);
                    }
                }
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } => {
                let left_type = self.check_expression(left)?;
                let right_type = self.check_expression(right)?;
                self.check_binary(operator, &left_type, &right_type, expression.span)?
            }
            ExprKind::Call { callee, arguments } => {
                self.check_call(callee, arguments, expression.span)?
            }
            ExprKind::Member { receiver, name } => {
                let receiver_type = self.check_expression(receiver)?;
                if let ExprKind::Identifier(identifier) = &receiver.kind
                    && self.lookup(identifier).is_none()
                    && self.jerimum_enabled
                    && let Some(owner) = jerimum::imported_name(identifier)
                    && owner.starts_with("JerimumType:")
                {
                    jerimum::companion_member_type(&owner, name).ok_or_else(|| {
                        vec![self.error(
                            format!("tipo '{identifier}' não possui membro estático '{name}'"),
                            expression.span,
                        )]
                    })?
                } else {
                    self.member_type(&receiver_type, name, expression.span)?
                }
            }
            ExprKind::Index { receiver, indices } => {
                if let Some(value_type) =
                    self.check_typed_empty_list(receiver, indices, expression.span)?
                {
                    value_type
                } else {
                    let receiver_type = self.check_expression(receiver)?;
                    let index_types = indices
                        .iter()
                        .map(|index| self.check_expression(index))
                        .collect::<Result<Vec<_>, _>>()?;
                    for (index, index_type) in indices.iter().zip(index_types.iter()) {
                        self.unify(&ValueType::Integer, index_type, index.span)?;
                    }
                    self.index_type(&receiver_type, indices, expression.span)?
                }
            }
            ExprKind::Lambda { parameters, body } => {
                self.push_scope();
                let mut parameter_types = Vec::with_capacity(parameters.len());
                for parameter in parameters {
                    let parameter_type = self.parameter_type(parameter)?;
                    self.define(
                        parameter.name.clone(),
                        parameter_type.clone(),
                        parameter.mutable,
                        Vec::new(),
                        parameter.span,
                    )?;
                    self.info
                        .node_types
                        .insert(parameter.id, parameter_type.clone());
                    parameter_types.push(parameter_type);
                }
                let body_type = match body {
                    FunctionBody::Expression(expression) => self.check_expression(expression)?,
                    FunctionBody::Block(block) => self.check_block(block)?,
                    FunctionBody::Abstract => ValueType::Nothing,
                };
                self.pop_scope();
                ValueType::Function(parameter_types, Box::new(body_type))
            }
            ExprKind::Conditional {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition_type = self.check_expression(condition)?;
                self.unify(&ValueType::Logical, &condition_type, condition.span)?;
                let then_type = self.check_block(then_branch)?;
                if let Some(else_branch) = else_branch {
                    let else_type = self.check_block(else_branch)?;
                    self.merge_types(&then_type, &else_type, expression.span)?
                } else {
                    ValueType::Nothing
                }
            }
            ExprKind::Match { value, cases } => {
                let value_type = self.check_expression(value)?;
                let mut result_type = None;
                for case in cases {
                    self.push_scope();
                    self.bind_pattern(&case.pattern, value_type.clone(), false)?;
                    if let Some(guard) = &case.guard {
                        let guard_type = self.check_expression(guard)?;
                        self.unify(&ValueType::Logical, &guard_type, guard.span)?;
                    }
                    let branch_type = self.check_block(&case.value)?;
                    result_type = Some(if let Some(current) = result_type {
                        self.merge_types(&current, &branch_type, case.span)?
                    } else {
                        branch_type.clone()
                    });
                    self.pop_scope();
                    self.info.node_types.insert(case.id, branch_type);
                }
                result_type.unwrap_or(ValueType::Nothing)
            }
            ExprKind::Comprehension { generators, body } => {
                self.check_generators(generators)?;
                let element_type = self.check_block(body)?;
                self.pop_scope();
                ValueType::List(Box::new(element_type))
            }
            ExprKind::Block(block) => self.check_block(block)?,
            ExprKind::While { condition, body } => {
                let condition_type = self.check_expression(condition)?;
                self.unify(&ValueType::Logical, &condition_type, condition.span)?;
                self.check_block(body)?;
                ValueType::Nothing
            }
            ExprKind::For { generators, body } => {
                self.check_generators(generators)?;
                self.check_block(body)?;
                self.pop_scope();
                ValueType::Nothing
            }
        };
        self.info
            .node_types
            .insert(expression.id, value_type.clone());
        Ok(value_type)
    }

    pub(super) fn check_call(
        &mut self,
        callee: &Expr,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if let ExprKind::Identifier(name) = &callee.kind {
            if self
                .info
                .classes
                .get(name)
                .is_some_and(|class| class.abstract_type)
            {
                return Err(vec![self.error(
                    format!("o tipo abstrato '{name}' não pode ser instanciado"),
                    span,
                )]);
            }
            if self.lookup(name).is_none()
                && let Some(value_type) = self.check_builtin_call(name, arguments, span)?
            {
                return Ok(value_type);
            }
        }
        if let ExprKind::Member { receiver, name } = &callee.kind {
            return self.check_member_call(receiver, name, arguments, span);
        }
        let callee_type = self.check_expression(callee)?;
        let argument_types = arguments
            .iter()
            .enumerate()
            .map(|(index, argument)| {
                let expected = match self.resolve(callee_type.clone()) {
                    ValueType::Function(parameters, _) => parameters.get(index).cloned(),
                    _ => None,
                };
                if let Some(expected) = expected {
                    self.check_argument_as(argument, &expected)
                } else {
                    self.check_argument(argument)
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.apply_type(callee_type, &argument_types, span)
    }

    pub(super) fn check_expression_as(
        &mut self,
        expression: &Expr,
        expected: &ValueType,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let expected = self.resolve(expected.clone());
        match (&expression.kind, &expected) {
            (ExprKind::List(elements), ValueType::List(element)) => {
                for item in elements {
                    self.check_expression_as(item, element)?;
                }
                self.info.node_types.insert(expression.id, expected.clone());
                return Ok(expected);
            }
            (ExprKind::Tuple(elements), ValueType::Tuple(element_types))
                if elements.len() == element_types.len() =>
            {
                for (item, element_type) in elements.iter().zip(element_types) {
                    self.check_expression_as(item, element_type)?;
                }
                self.info.node_types.insert(expression.id, expected.clone());
                return Ok(expected);
            }
            _ => {}
        }
        let actual = self.check_expression(expression)?;
        self.unify_assignable(&expected, &actual, expression.span)?;
        if expected == ValueType::Any
            || expected == actual
            || can_implicitly_convert(&actual, &expected)
        {
            self.info.node_types.insert(expression.id, expected.clone());
            Ok(expected)
        } else {
            Ok(actual)
        }
    }

    pub(super) fn check_argument_as(
        &mut self,
        argument: &Expr,
        expected: &ValueType,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let expected = self.resolve(expected.clone());
        if let (
            ExprKind::Lambda { parameters, body },
            ValueType::Function(expected_parameters, expected_result),
        ) = (&argument.kind, &expected)
            && parameters.len() == expected_parameters.len()
        {
            self.push_scope();
            for (parameter, expected) in parameters.iter().zip(expected_parameters) {
                let parameter_type = if let Some(annotation) = &parameter.annotation {
                    self.type_from_annotation(annotation)?
                } else {
                    expected.clone()
                };
                self.unify_assignable(expected, &parameter_type, parameter.span)?;
                self.define(
                    parameter.name.clone(),
                    parameter_type.clone(),
                    parameter.mutable,
                    Vec::new(),
                    parameter.span,
                )?;
                self.info.node_types.insert(parameter.id, parameter_type);
            }
            let (result, body_span) = match body {
                FunctionBody::Expression(expression) => {
                    (self.check_expression(expression)?, expression.span)
                }
                FunctionBody::Block(block) => (self.check_block(block)?, block.span),
                FunctionBody::Abstract => (ValueType::Nothing, argument.span),
            };
            self.unify_assignable(expected_result, &result, body_span)?;
            self.pop_scope();
            Ok(ValueType::Function(
                expected_parameters.clone(),
                Box::new(result),
            ))
        } else {
            self.check_expression_as(argument, &expected)
        }
    }

    pub(super) fn check_argument(&mut self, argument: &Expr) -> Result<ValueType, Vec<Diagnostic>> {
        self.placeholder_parameters.push(Vec::new());
        let result = self.check_expression(argument);
        let parameters = self.placeholder_parameters.pop().unwrap_or_default();
        let result = result?;
        if parameters.is_empty() {
            Ok(result)
        } else {
            Ok(ValueType::Function(parameters, Box::new(result)))
        }
    }

    pub(super) fn check_typed_empty_list(
        &mut self,
        receiver: &Expr,
        indices: &[Expr],
        span: SourceSpan,
    ) -> Result<Option<ValueType>, Vec<Diagnostic>> {
        let ExprKind::Member {
            receiver: factory,
            name,
        } = &receiver.kind
        else {
            return Ok(None);
        };
        if name != "vazia"
            || !matches!(&factory.kind, ExprKind::Identifier(factory_name) if factory_name == "Lista")
        {
            return Ok(None);
        }
        if indices.len() != 1 {
            return Err(vec![
                self.error("Lista.vazia precisa de exatamente um tipo", span),
            ]);
        }
        let element_type = self.type_argument(&indices[0])?;
        let list_type = ValueType::List(Box::new(element_type));
        self.info
            .node_types
            .insert(factory.id, ValueType::Named("Lista".to_owned()));
        self.info.node_types.insert(receiver.id, list_type.clone());
        Ok(Some(list_type))
    }

    pub(super) fn type_argument(
        &mut self,
        expression: &Expr,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let value_type = match &expression.kind {
            ExprKind::Identifier(name) => self.type_name(name).ok_or_else(|| {
                vec![self.error(format!("tipo '{name}' não foi declarado"), expression.span)]
            })?,
            ExprKind::Tuple(elements) => ValueType::Tuple(
                elements
                    .iter()
                    .map(|element| self.type_argument(element))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            ExprKind::Index { receiver, indices } if matches!(&receiver.kind, ExprKind::Identifier(name) if matches!(name.to_lowercase().as_str(), "lista" | "list" | "matriz" | "cubo" | "vetor")) =>
            {
                if indices.len() != 1 {
                    return Err(vec![
                        self.error("o tipo precisa de um argumento", expression.span),
                    ]);
                }
                let ExprKind::Identifier(name) = &receiver.kind else {
                    unreachable!()
                };
                let mut element = self.type_argument(&indices[0])?;
                match name.to_lowercase().as_str() {
                    "lista" | "list" => {
                        self.info
                            .node_types
                            .insert(receiver.id, ValueType::Named("Lista".to_owned()));
                        ValueType::List(Box::new(element))
                    }
                    "matriz" | "cubo" => {
                        let depth = if name.eq_ignore_ascii_case("matriz") {
                            2
                        } else {
                            3
                        };
                        self.info
                            .node_types
                            .insert(receiver.id, ValueType::Named(name.clone()));
                        for _ in 0..depth {
                            element = ValueType::List(Box::new(element));
                        }
                        element
                    }
                    "vetor" => {
                        self.info
                            .node_types
                            .insert(receiver.id, ValueType::Named("Vetor".to_owned()));
                        ValueType::MutableList(Box::new(element))
                    }
                    _ => unreachable!(),
                }
            }
            _ => {
                return Err(vec![
                    self.error("esperava um tipo para Lista.vazia", expression.span),
                ]);
            }
        };
        self.info
            .node_types
            .insert(expression.id, value_type.clone());
        Ok(value_type)
    }

    pub(super) fn type_name(&self, name: &str) -> Option<ValueType> {
        match name.to_lowercase().as_str() {
            "inteiro" => Some(ValueType::Integer),
            "real" | "número" | "numero" => Some(ValueType::Real),
            "bigint" | "inteirogrande" => Some(ValueType::BigInteger),
            "texto" => Some(ValueType::Text),
            "caractere" | "caracter" => Some(ValueType::Character),
            "lógico" | "logico" => Some(ValueType::Logical),
            "nada" => Some(ValueType::Nothing),
            _ if self.known_types.contains(name) => Some(ValueType::Named(name.to_owned())),
            _ => None,
        }
    }

    pub(super) fn check_builtin_call(
        &mut self,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> Result<Option<ValueType>, Vec<Diagnostic>> {
        if self.jerimum_enabled
            && let Some(signature) = jerimum::constructor_signature(name, arguments.len())
        {
            let function =
                ValueType::Function(signature.parameters, Box::new(signature.return_type));
            let argument_types = arguments
                .iter()
                .map(|argument| self.check_argument(argument))
                .collect::<Result<Vec<_>, _>>()?;
            return self.apply_type(function, &argument_types, span).map(Some);
        }
        let result = match name {
            "Lista" | "lista" => {
                let dimensions = arguments.len().saturating_sub(1);
                if dimensions == 0 {
                    return Err(vec![
                        self.error("Lista recebe dimensões e valor inicial", span),
                    ]);
                }
                for argument in arguments.iter().take(dimensions) {
                    let length_type = self.check_expression(argument)?;
                    self.unify(&ValueType::Integer, &length_type, argument.span)?;
                }
                let mut result = self.check_expression(arguments.last().unwrap())?;
                for _ in 0..dimensions {
                    result = ValueType::List(Box::new(result));
                }
                result
            }
            "BigInt" | "bigint" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("BigInt recebe um valor", span)]);
                }
                let source_type = self.check_expression(&arguments[0])?;
                if !matches!(
                    self.resolve(source_type),
                    ValueType::Integer | ValueType::Text | ValueType::BigInteger
                ) {
                    return Err(vec![
                        self.error("BigInt recebe Inteiro ou Texto", arguments[0].span),
                    ]);
                }
                ValueType::BigInteger
            }
            "leia_inteiros" => self.check_input_list(arguments, ValueType::Integer, span)?,
            "leia_reais" | "leia_numeros" | "leia_números" => {
                self.check_input_list(arguments, ValueType::Real, span)?
            }
            "leia_textos" => self.check_input_list(arguments, ValueType::Text, span)?,
            "min" | "menor" | "max" | "maior" => {
                if arguments.len() != 2 {
                    return Err(vec![
                        self.error(format!("{name} recebe dois argumentos"), span),
                    ]);
                }
                let first = self.check_expression(&arguments[0])?;
                let second = self.check_expression(&arguments[1])?;
                self.merge_types(&first, &second, span)?
            }
            "abs" | "sqrt" | "sen" | "cos" | "tan" | "tg" | "arcsen" | "arccos" | "arctg"
            | "log" | "log10" => {
                if arguments.len() != 1 {
                    return Err(vec![
                        self.error(format!("{name} recebe um argumento"), span),
                    ]);
                }
                let argument_type = self.check_expression(&arguments[0])?;
                self.require_numeric(&argument_type, arguments[0].span)?;
                if matches!(
                    name,
                    "sqrt"
                        | "sen"
                        | "cos"
                        | "tan"
                        | "tg"
                        | "arcsen"
                        | "arccos"
                        | "arctg"
                        | "log"
                        | "log10"
                ) {
                    ValueType::Real
                } else {
                    argument_type
                }
            }
            "raiz" => {
                if !matches!(arguments.len(), 1 | 2) {
                    return Err(vec![self.error("raiz recebe um ou dois argumentos", span)]);
                }
                for argument in arguments {
                    let argument_type = self.check_expression(argument)?;
                    self.require_numeric(&argument_type, argument.span)?;
                }
                ValueType::Real
            }
            "aleatório" | "aleatorio" => match arguments {
                [] => ValueType::Real,
                [argument] => {
                    let argument_type = self.check_expression(argument)?;
                    match self.resolve(argument_type.clone()) {
                        ValueType::List(element) | ValueType::MutableList(element) => *element,
                        ValueType::Integer => ValueType::Integer,
                        other => {
                            return Err(vec![
                                self.error(format!("aleatório não aceita {other}"), argument.span),
                            ]);
                        }
                    }
                }
                [minimum, maximum] => {
                    for argument in [minimum, maximum] {
                        let argument_type = self.check_expression(argument)?;
                        self.unify(&ValueType::Integer, &argument_type, argument.span)?;
                    }
                    ValueType::Integer
                }
                _ => {
                    return Err(vec![
                        self.error("aleatório aceita zero, um ou dois argumentos", span),
                    ]);
                }
            },
            "espera" => {
                if arguments.len() != 1 {
                    return Err(vec![
                        self.error("espera recebe um número de segundos", span),
                    ]);
                }
                let argument_type = self.check_expression(&arguments[0])?;
                self.require_numeric(&argument_type, arguments[0].span)?;
                ValueType::Nothing
            }
            _ => return Ok(None),
        };
        Ok(Some(result))
    }

    pub(super) fn check_input_list(
        &mut self,
        arguments: &[Expr],
        element_type: ValueType,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if arguments.len() > 1 {
            return Err(vec![
                self.error("leitura de lista aceita no máximo um argumento", span),
            ]);
        }
        if let Some(argument) = arguments.first() {
            let argument_type = self.check_expression(argument)?;
            if !matches!(
                self.resolve(argument_type),
                ValueType::Text | ValueType::Integer
            ) {
                return Err(vec![self.error(
                    "argumento de leitura deve ser Texto ou Inteiro",
                    argument.span,
                )]);
            }
        }
        Ok(ValueType::List(Box::new(element_type)))
    }
}
