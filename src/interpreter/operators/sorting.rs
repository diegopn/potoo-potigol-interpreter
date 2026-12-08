use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn sort_values(
        &mut self,
        mut values: Vec<Value>,
        key_or_comparator: Option<&Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Vec<Value>> {
        let Some(function) = key_or_comparator else {
            let mut invalid = false;
            let mut failure = None;
            values.sort_by(|left, right| {
                if failure.is_some() {
                    return std::cmp::Ordering::Equal;
                }
                if let Err(error) = self.consume_step(span) {
                    failure = Some(error);
                    return std::cmp::Ordering::Equal;
                }
                compare_values(left, right).unwrap_or_else(|| {
                    invalid = true;
                    std::cmp::Ordering::Equal
                })
            });
            if let Some(error) = failure {
                return Err(error);
            }
            return if invalid {
                Err(vec![
                    self.error("elementos da lista não podem ser ordenados", span),
                ])
            } else {
                Ok(values)
            };
        };
        let Value::Function(callable) = function else {
            return Err(vec![self.error("ordene espera uma função", span)]);
        };
        let arity = self.callable_arity(&callable, &[]).unwrap_or(1);
        if arity >= 2 {
            let mut failure = None;
            values.sort_by(|left, right| {
                if failure.is_some() {
                    return std::cmp::Ordering::Equal;
                }
                if let Err(error) = self.consume_step(span) {
                    failure = Some(error);
                    return std::cmp::Ordering::Equal;
                }
                let left_copy = match self.copy_value(left, span) {
                    Ok(value) => value,
                    Err(error) => {
                        failure = Some(error);
                        return std::cmp::Ordering::Equal;
                    }
                };
                let right_copy = match self.copy_value(right, span) {
                    Ok(value) => value,
                    Err(error) => {
                        failure = Some(error);
                        return std::cmp::Ordering::Equal;
                    }
                };
                match self
                    .apply(
                        Value::Function(callable.clone()),
                        vec![left_copy, right_copy],
                        span,
                    )
                    .and_then(|result| self.expect_logical(result, span))
                {
                    Ok(true) => std::cmp::Ordering::Less,
                    Ok(false) => {
                        let right_copy = match self.copy_value(right, span) {
                            Ok(value) => value,
                            Err(error) => {
                                failure = Some(error);
                                return std::cmp::Ordering::Equal;
                            }
                        };
                        let left_copy = match self.copy_value(left, span) {
                            Ok(value) => value,
                            Err(error) => {
                                failure = Some(error);
                                return std::cmp::Ordering::Equal;
                            }
                        };
                        match self
                            .apply(
                                Value::Function(callable.clone()),
                                vec![right_copy, left_copy],
                                span,
                            )
                            .and_then(|result| self.expect_logical(result, span))
                        {
                            Ok(true) => std::cmp::Ordering::Greater,
                            Ok(false) => std::cmp::Ordering::Equal,
                            Err(error) => {
                                failure = Some(error);
                                std::cmp::Ordering::Equal
                            }
                        }
                    }
                    Err(error) => {
                        failure = Some(error);
                        std::cmp::Ordering::Equal
                    }
                }
            });
            if let Some(error) = failure {
                return Err(error);
            }
            return Ok(values);
        }
        let keyed_bytes = values
            .len()
            .checked_mul(std::mem::size_of::<(Value, Value)>())
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        self.reserve_collection_bytes(keyed_bytes, span)?;
        let mut keyed = Vec::with_capacity(values.len());
        for value in values {
            let value_copy = self.copy_value(&value, span)?;
            let key = self.apply(Value::Function(callable.clone()), vec![value_copy], span)?;
            self.reserve_value_payload(&key, span)?;
            keyed.push((key, value));
        }
        let mut invalid = false;
        let mut failure = None;
        keyed.sort_by(|(left, _), (right, _)| {
            if failure.is_some() {
                return std::cmp::Ordering::Equal;
            }
            if let Err(error) = self.consume_step(span) {
                failure = Some(error);
                return std::cmp::Ordering::Equal;
            }
            compare_values(left, right).unwrap_or_else(|| {
                invalid = true;
                std::cmp::Ordering::Equal
            })
        });
        if let Some(error) = failure {
            return Err(error);
        }
        if invalid {
            return Err(vec![
                self.error("chaves da ordenação não podem ser comparadas", span),
            ]);
        }
        self.reserve_elements(keyed.len(), span)?;
        Ok(keyed.into_iter().map(|(_, value)| value).collect())
    }
}
