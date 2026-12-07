use super::*;

impl Checker {
    pub(super) fn ensure_no_type_arguments(
        &self,
        name: &str,
        arguments: &[TypeExpr],
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        if arguments.is_empty() {
            Ok(())
        } else {
            Err(vec![self.error(
                format!("tipo '{name}' não recebe parâmetros"),
                span,
            )])
        }
    }

    pub(super) fn numeric_result(
        &mut self,
        left: &ValueType,
        right: &ValueType,
        span: SourceSpan,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let left = match self.resolve(left.clone()) {
            ValueType::Character => ValueType::Integer,
            value_type => value_type,
        };
        let right = match self.resolve(right.clone()) {
            ValueType::Character => ValueType::Integer,
            value_type => value_type,
        };
        if let ValueType::Variable(_) = left {
            if right.is_numeric() {
                self.unify(&left, &right, span)?;
                return Ok(right);
            }
        }
        if let ValueType::Variable(_) = right {
            if left.is_numeric() {
                self.unify(&right, &left, span)?;
                return Ok(left);
            }
        }
        if !left.is_numeric() || !right.is_numeric() {
            return Err(vec![self.error(
                format!("operação numérica exige números, recebeu {left} e {right}"),
                span,
            )]);
        }
        if matches!(left, ValueType::Real) || matches!(right, ValueType::Real) {
            Ok(ValueType::Real)
        } else if matches!(left, ValueType::BigInteger) || matches!(right, ValueType::BigInteger) {
            Ok(ValueType::BigInteger)
        } else {
            Ok(ValueType::Integer)
        }
    }

    pub(super) fn require_numeric(
        &mut self,
        value_type: &ValueType,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        let value_type = self.resolve(value_type.clone());
        if value_type.is_numeric() || matches!(value_type, ValueType::Character) {
            Ok(())
        } else if matches!(value_type, ValueType::Variable(_)) {
            self.unify(&value_type, &ValueType::Integer, span)
        } else {
            Err(vec![self.error(
                format!("esperava um número, recebeu {value_type}"),
                span,
            )])
        }
    }

    pub(super) fn require_integer_like(
        &mut self,
        value_type: &ValueType,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        let value_type = self.resolve(value_type.clone());
        if matches!(
            value_type,
            ValueType::Integer | ValueType::Character | ValueType::BigInteger
        ) {
            Ok(())
        } else if matches!(value_type, ValueType::Variable(_)) {
            self.unify(&value_type, &ValueType::Integer, span)
        } else {
            Err(vec![self.error(
                format!("esperava um inteiro, recebeu {value_type}"),
                span,
            )])
        }
    }

    pub(super) fn ensure_displayable(
        &self,
        _value_type: &ValueType,
        _span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        Ok(())
    }
}
