use super::*;

impl Checker {
    pub(super) fn fresh(&mut self) -> ValueType {
        let variable = self.next_variable;
        self.next_variable = self.next_variable.wrapping_add(1);
        ValueType::Variable(variable)
    }

    pub(super) fn resolve(&mut self, value_type: ValueType) -> ValueType {
        match value_type {
            ValueType::Variable(id) => {
                let Some(replacement) = self.substitutions.get(&id).cloned() else {
                    return ValueType::Variable(id);
                };
                let resolved = self.resolve(replacement);
                self.substitutions.insert(id, resolved.clone());
                resolved
            }
            ValueType::List(element) => ValueType::List(Box::new(self.resolve(*element))),
            ValueType::MutableList(element) => {
                ValueType::MutableList(Box::new(self.resolve(*element)))
            }
            ValueType::Option(element) => ValueType::Option(Box::new(self.resolve(*element))),
            ValueType::Tuple(elements) => ValueType::Tuple(
                elements
                    .into_iter()
                    .map(|element| self.resolve(element))
                    .collect(),
            ),
            ValueType::Function(parameters, result) => ValueType::Function(
                parameters
                    .into_iter()
                    .map(|parameter| self.resolve(parameter))
                    .collect(),
                Box::new(self.resolve(*result)),
            ),
            other => other,
        }
    }

    pub(super) fn unify(
        &mut self,
        left: &ValueType,
        right: &ValueType,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        let left = self.resolve(left.clone());
        let right = self.resolve(right.clone());
        if left == right {
            return Ok(());
        }
        match (left.clone(), right.clone()) {
            (ValueType::Variable(id), value_type) | (value_type, ValueType::Variable(id)) => {
                if self.occurs(id, &value_type) {
                    return Err(vec![self.error("tipo recursivo não é permitido", span)]);
                }
                self.substitutions.insert(id, value_type);
                Ok(())
            }
            (ValueType::List(left), ValueType::List(right))
            | (ValueType::MutableList(left), ValueType::MutableList(right)) => {
                self.unify(&left, &right, span)
            }
            (ValueType::Option(left), ValueType::Option(right)) => self.unify(&left, &right, span),
            (ValueType::Tuple(left), ValueType::Tuple(right)) if left.len() == right.len() => {
                for (left, right) in left.iter().zip(right.iter()) {
                    self.unify(left, right, span)?;
                }
                Ok(())
            }
            (
                ValueType::Function(left_parameters, left_result),
                ValueType::Function(right_parameters, right_result),
            ) if left_parameters.len() == right_parameters.len() => {
                for (left, right) in left_parameters.iter().zip(right_parameters.iter()) {
                    self.unify(left, right, span)?;
                }
                self.unify(&left_result, &right_result, span)
            }
            _ => Err(vec![self.error(
                format!("tipos incompatíveis: esperava {left}, recebeu {right}"),
                span,
            )]),
        }
    }

    pub(super) fn unify_assignable(
        &mut self,
        expected: &ValueType,
        actual: &ValueType,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        let expected = self.resolve(expected.clone());
        let actual = self.resolve(actual.clone());
        if matches!(expected, ValueType::Any) {
            Ok(())
        } else if matches!(expected, ValueType::Variable(_))
            || matches!(actual, ValueType::Variable(_))
        {
            self.unify(&expected, &actual, span)
        } else if expected == actual || can_implicitly_convert(&actual, &expected) {
            Ok(())
        } else if let (ValueType::List(expected), ValueType::List(actual)) = (&expected, &actual) {
            self.unify(expected, actual, span)
        } else if let (ValueType::MutableList(expected), ValueType::MutableList(actual)) =
            (&expected, &actual)
        {
            self.unify(expected, actual, span)
        } else if let (ValueType::Option(expected), ValueType::Option(actual)) =
            (&expected, &actual)
        {
            self.unify(expected, actual, span)
        } else if let (ValueType::Tuple(expected), ValueType::Tuple(actual)) = (&expected, &actual)
            && expected.len() == actual.len()
        {
            for (expected, actual) in expected.iter().zip(actual) {
                self.unify(expected, actual, span)?;
            }
            Ok(())
        } else if let (
            ValueType::Function(expected_parameters, expected_result),
            ValueType::Function(actual_parameters, actual_result),
        ) = (&expected, &actual)
            && expected_parameters.len() == actual_parameters.len()
        {
            for (expected, actual) in expected_parameters.iter().zip(actual_parameters) {
                self.unify_assignable(actual, expected, span)?;
            }
            self.unify_assignable(expected_result, actual_result, span)
        } else if let (ValueType::Named(expected), ValueType::Named(actual)) = (&expected, &actual)
            && self.is_subtype(actual, expected)
        {
            Ok(())
        } else {
            Err(vec![self.error(
                format!("tipos incompatíveis: esperava {expected}, recebeu {actual}"),
                span,
            )])
        }
    }

    pub(super) fn is_subtype(&self, actual: &str, expected: &str) -> bool {
        let mut pending = vec![actual];
        let mut visited = HashSet::new();
        while let Some(name) = pending.pop() {
            if name == expected {
                return true;
            }
            if !visited.insert(name) {
                continue;
            }
            pending.extend(
                self.info
                    .classes
                    .get(name)
                    .into_iter()
                    .flat_map(|class| class.parents.iter().map(String::as_str)),
            );
        }
        false
    }

    pub(super) fn merge_types(
        &mut self,
        left: &ValueType,
        right: &ValueType,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let left = self.resolve(left.clone());
        let right = self.resolve(right.clone());
        if let Some(common) = common_value_type(&left, &right) {
            Ok(common)
        } else {
            self.unify(&left, &right, span)?;
            Ok(self.resolve(left))
        }
    }

    pub(super) fn occurs(&mut self, variable: u32, value_type: &ValueType) -> bool {
        match self.resolve(value_type.clone()) {
            ValueType::Variable(id) => id == variable,
            ValueType::List(element) | ValueType::MutableList(element) => {
                self.occurs(variable, &element)
            }
            ValueType::Option(element) => self.occurs(variable, &element),
            ValueType::Tuple(elements) => elements
                .iter()
                .any(|element| self.occurs(variable, element)),
            ValueType::Function(parameters, result) => {
                parameters
                    .iter()
                    .any(|parameter| self.occurs(variable, parameter))
                    || self.occurs(variable, &result)
            }
            _ => false,
        }
    }
}
