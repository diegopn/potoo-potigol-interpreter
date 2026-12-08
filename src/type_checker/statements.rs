use super::*;

impl Checker {
    pub(super) fn check_statement(
        &mut self,
        statement: &Stmt,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let value_type = match &statement.kind {
            StmtKind::Binding {
                pattern,
                annotation,
                mutable,
                value,
            } => {
                let annotation_type = annotation
                    .as_ref()
                    .map(|annotation| self.type_from_annotation(annotation))
                    .transpose()?;
                let value_type =
                    if let (PatternKind::Tuple(_), ExprKind::Call { callee, arguments }) =
                        (&pattern.kind, &value.kind)
                        && let ExprKind::Identifier(name) = &callee.kind
                        && let Some(element_type) = input_list_element_type(name)
                    {
                        let list_type =
                            self.check_input_list(arguments, element_type, value.span)?;
                        self.input_pattern_type(pattern, list_type)
                    } else if let (PatternKind::Tuple(_), ExprKind::Identifier(name)) =
                        (&pattern.kind, &value.kind)
                        && let Some(input_type) = input_type(name)
                    {
                        self.input_pattern_type(pattern, input_type)
                    } else if let Some(annotation_type) = &annotation_type {
                        self.check_expression_as(value, annotation_type)?
                    } else {
                        self.check_expression(value)?
                    };
                let binding_type = if let Some(annotation_type) = annotation_type {
                    self.annotated_pattern_type(pattern, &annotation_type, &value_type, value.span)?
                } else {
                    value_type
                };
                self.bind_pattern(pattern, binding_type, *mutable)?;
                ValueType::Nothing
            }
            StmtKind::Assignment { target, value } => {
                let target_type = self.check_assignment_target(target)?;
                let value_type = self.check_expression_as(value, &target_type)?;
                self.check_assignment_types(&target_type, &value_type, value.span)?;
                ValueType::Nothing
            }
            StmtKind::Function(function) => {
                self.check_function(function, None)?;
                ValueType::Nothing
            }
            StmtKind::Type(declaration) => {
                self.check_type_declaration(declaration)?;
                ValueType::Nothing
            }
            StmtKind::TypeAlias { target, .. } => {
                self.type_from_annotation(target)?;
                ValueType::Nothing
            }
            StmtKind::Import(_) => ValueType::Nothing,
            StmtKind::Block(block) => self.check_block(block)?,
            StmtKind::Output { value, .. } => {
                let value_type = self.check_expression(value)?;
                self.ensure_displayable(&value_type, value.span)?;
                ValueType::Nothing
            }
            StmtKind::Return(value) => {
                let Some(expected) = self.return_types.last().cloned() else {
                    return Err(vec![
                        self.error("'retorne' fora de uma função", statement.span),
                    ]);
                };
                let actual = if let Some(value) = value {
                    self.check_expression_as(value, &expected)?
                } else {
                    ValueType::Nothing
                };
                self.unify_assignable(&expected, &actual, statement.span)?;
                actual
            }
            StmtKind::While { condition, body } => {
                let condition_type = self.check_expression(condition)?;
                self.unify(&ValueType::Logical, &condition_type, condition.span)?;
                self.check_block(body)?;
                ValueType::Nothing
            }
            StmtKind::For { generators, body } => {
                self.check_generators(generators)?;
                self.check_block(body)?;
                self.pop_scope();
                ValueType::Nothing
            }
            StmtKind::Expression(expression) => self.check_expression(expression)?,
        };
        self.info
            .node_types
            .insert(statement.id, value_type.clone());
        Ok(value_type)
    }

    pub(super) fn input_pattern_type(&self, pattern: &Pattern, input: ValueType) -> ValueType {
        match &pattern.kind {
            PatternKind::Tuple(patterns) => ValueType::Tuple(
                patterns
                    .iter()
                    .map(|pattern| self.input_pattern_type(pattern, input.clone()))
                    .collect(),
            ),
            _ => input,
        }
    }

    pub(super) fn annotated_pattern_type(
        &mut self,
        pattern: &Pattern,
        annotation: &ValueType,
        actual: &ValueType,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        if let PatternKind::Tuple(patterns) = &pattern.kind {
            let annotations = match self.resolve(annotation.clone()) {
                ValueType::Tuple(types) if types.len() == patterns.len() => Some(types),
                _ => None,
            };
            let actuals = match self.resolve(actual.clone()) {
                ValueType::Tuple(types) if types.len() == patterns.len() => Some(types),
                ValueType::Variable(_) => {
                    let types = patterns.iter().map(|_| self.fresh()).collect::<Vec<_>>();
                    self.unify(actual, &ValueType::Tuple(types.clone()), pattern.span)?;
                    Some(types)
                }
                _ => None,
            };
            if matches!(self.resolve(annotation.clone()), ValueType::Tuple(_))
                && annotations.is_none()
            {
                return Err(vec![self.error(
                    "a quantidade de tipos da tupla não corresponde ao padrão",
                    pattern.span,
                )]);
            }
            let mut types = Vec::with_capacity(patterns.len());
            for index in 0..patterns.len() {
                let expected = annotations
                    .as_ref()
                    .map_or(annotation, |annotations| &annotations[index]);
                let value = actuals.as_ref().map_or(actual, |actuals| &actuals[index]);
                types.push(self.annotated_pattern_type(&patterns[index], expected, value, span)?);
            }
            return Ok(ValueType::Tuple(types));
        }
        self.unify_assignable(annotation, actual, span)?;
        Ok(annotation.clone())
    }

    pub(super) fn check_assignment_types(
        &mut self,
        target: &ValueType,
        value: &ValueType,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        if let ValueType::Tuple(targets) = self.resolve(target.clone()) {
            if let ValueType::Tuple(values) = self.resolve(value.clone()) {
                if targets.len() != values.len() {
                    return self.unify(&ValueType::Tuple(targets), &ValueType::Tuple(values), span);
                }
                for (target, value) in targets.iter().zip(&values) {
                    self.unify_assignable(target, value, span)?;
                }
            } else {
                for target in &targets {
                    self.unify_assignable(target, value, span)?;
                }
            }
            Ok(())
        } else {
            self.unify_assignable(target, value, span)
        }
    }

    pub(super) fn check_function(
        &mut self,
        function: &FunctionDecl,
        owner: Option<&str>,
    ) -> Result<(), Vec<Diagnostic>> {
        let function_type = self
            .function_types
            .get(&function.id)
            .cloned()
            .map(Ok)
            .unwrap_or_else(|| self.function_type_for_declaration(function))?;
        if owner.is_none() && !self.is_defined_here(&function.name) {
            self.define(
                function.name.clone(),
                function_type.clone(),
                false,
                Vec::new(),
                function.span,
            )?;
        }
        let ValueType::Function(parameter_types, return_type) = self.resolve(function_type.clone())
        else {
            return Err(vec![
                self.error("assinatura de função inválida", function.span),
            ]);
        };

        self.push_scope();
        if let Some(owner) = owner {
            self.current_classes.push(owner.to_owned());
            if let Some(class) = self.info.classes.get(owner).cloned() {
                for field in class.fields {
                    self.define(
                        field.name,
                        field.value_type,
                        field.mutable,
                        Vec::new(),
                        function.span,
                    )?;
                }
                for (name, method) in class.methods {
                    self.define(
                        name,
                        ValueType::Function(method.parameters, Box::new(method.return_type)),
                        false,
                        Vec::new(),
                        function.span,
                    )?;
                }
            }
        }
        for (parameter, parameter_type) in function.parameters.iter().zip(parameter_types.iter()) {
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
        }
        self.return_types.push(*return_type.clone());
        if !matches!(&function.body, FunctionBody::Abstract) {
            let body_type = match &function.body {
                FunctionBody::Expression(expression) => {
                    self.check_expression_as(expression, &return_type)?
                }
                FunctionBody::Block(block) => self.check_block(block)?,
                FunctionBody::Abstract => unreachable!(),
            };
            self.unify_assignable(&return_type, &body_type, function.span)?;
        }
        self.return_types.pop();
        self.pop_scope();
        if owner.is_some() {
            self.current_classes.pop();
        }
        let resolved = self.resolve(function_type);
        self.function_types.insert(function.id, resolved.clone());
        self.info.node_types.insert(function.id, resolved.clone());
        let signature = self.signature_from_function_type(resolved);
        if let Some(owner) = owner {
            if let Some(class) = self.info.classes.get_mut(owner) {
                class.methods.insert(function.name.clone(), signature);
            }
        } else {
            self.info.functions.insert(function.name.clone(), signature);
        }
        Ok(())
    }

    pub(super) fn check_type_declaration(
        &mut self,
        declaration: &TypeDecl,
    ) -> Result<(), Vec<Diagnostic>> {
        self.push_scope();
        if let Some(class) = self.info.classes.get(&declaration.name).cloned() {
            for field in class.fields {
                self.define(
                    field.name,
                    field.value_type,
                    field.mutable,
                    Vec::new(),
                    declaration.span,
                )?;
            }
        }
        for field in &declaration.fields {
            if let Some(default_value) = &field.default_value {
                let value_type = self.check_expression(default_value)?;
                if let Some(class) = self.info.classes.get(&declaration.name) {
                    if let Some(field_type) = class
                        .fields
                        .iter()
                        .find(|item| item.name == field.name)
                        .map(|field| field.value_type.clone())
                    {
                        self.unify_assignable(&field_type, &value_type, default_value.span)?;
                    }
                }
            }
        }
        self.pop_scope();
        for method in &declaration.methods {
            self.check_function(method, Some(&declaration.name))?;
        }
        self.info
            .node_types
            .insert(declaration.id, ValueType::Named(declaration.name.clone()));
        Ok(())
    }

    pub(super) fn check_block(&mut self, block: &Block) -> Result<ValueType, Vec<Diagnostic>> {
        self.push_scope();
        let mut result = ValueType::Nothing;
        for statement in &block.statements {
            result = self.check_statement(statement)?;
        }
        self.pop_scope();
        self.info.node_types.insert(block.id, result.clone());
        Ok(result)
    }
}
