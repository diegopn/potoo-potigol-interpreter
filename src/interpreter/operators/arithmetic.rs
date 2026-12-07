use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn evaluate_unary(
        &self,
        operator: &str,
        value: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match (operator, value) {
            ("+", Value::Character(value)) => Ok(Value::Integer(i32::from(value))),
            ("+", value @ (Value::Integer(_) | Value::Real(_) | Value::BigInteger(_))) => Ok(value),
            ("-", Value::Character(value)) => Ok(Value::Integer(-i32::from(value))),
            ("-", Value::Integer(value)) => Ok(Value::Integer(value.wrapping_neg())),
            ("-", Value::Real(value)) => Ok(Value::Real(-value)),
            ("-", Value::BigInteger(value)) => Ok(Value::BigInteger(crate::bigint::negate(&value))),
            ("não" | "nao", Value::Logical(value)) => Ok(Value::Logical(!value)),
            _ => Err(vec![
                self.error("operando inválido para operador unário", span),
            ]),
        }
    }

    pub(in crate::interpreter) fn evaluate_binary(
        &mut self,
        left: &Expr,
        operator: &str,
        right: &Expr,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left = self.evaluate_expression(left)?;
        if operator == "e" {
            let left = self.expect_logical(left, span)?;
            return if left {
                self.evaluate_expression(right)
            } else {
                Ok(Value::Logical(false))
            };
        }
        if operator == "ou" {
            let left = self.expect_logical(left, span)?;
            return if left {
                Ok(Value::Logical(true))
            } else {
                self.evaluate_expression(right)
            };
        }
        let right = self.evaluate_expression(right)?;
        match operator {
            "==" => Ok(Value::Logical(left == right)),
            "<>" => Ok(Value::Logical(left != right)),
            "<" | "<=" | ">" | ">=" => {
                let order = compare_values(&left, &right)
                    .ok_or_else(|| vec![self.error("valores não podem ser ordenados", span)])?;
                Ok(Value::Logical(match operator {
                    "<" => order.is_lt(),
                    "<=" => order.is_le(),
                    ">" => order.is_gt(),
                    _ => order.is_ge(),
                }))
            }
            "::" => {
                let values = match right {
                    Value::List(mut values) => {
                        self.reserve_elements(1, span)?;
                        self.reserve_value_payload(&left, span)?;
                        values.insert(0, left);
                        values
                    }
                    Value::MutableList(values) => {
                        let values = values.borrow();
                        self.reserve_value_vec_copy(&values, span)?;
                        self.reserve_elements(1, span)?;
                        self.reserve_value_payload(&left, span)?;
                        let mut copy = values.clone();
                        copy.insert(0, left);
                        copy
                    }
                    _ => {
                        return Err(vec![
                            self.error("o lado direito de '::' deve ser lista", span),
                        ]);
                    }
                };
                Ok(Value::List(values))
            }
            "formato" => {
                let Value::Text(format) = right else {
                    return Err(vec![self.error("formato espera um Texto", span)]);
                };
                let result = format_value(&left, &format, self.options.max_string_bytes)
                    .map_err(|()| vec![self.error("limite de tamanho de texto excedido", span)])?
                    .ok_or_else(|| vec![self.error("formato inválido para este valor", span)])?;
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "+" => self.add_values(left, right, span),
            "-" => self.subtract_values(left, right, span),
            "*" => self.multiply_values(left, right, span),
            "/" => {
                let left = numeric_f64(&left)
                    .ok_or_else(|| vec![self.error("operação exige números", span)])?;
                let right = numeric_f64(&right)
                    .ok_or_else(|| vec![self.error("operação exige números", span)])?;
                if right == 0.0 {
                    return Err(vec![self.error("divisão por zero", span)]);
                }
                Ok(Value::Real(left / right))
            }
            "div" | "mod" => {
                let left = numericize_character(left);
                let right = numericize_character(right);
                if matches!(left, Value::BigInteger(_)) || matches!(right, Value::BigInteger(_)) {
                    let left = bigint_repr(&left)
                        .ok_or_else(|| vec![self.error("div e mod exigem inteiros", span)])?;
                    let right = bigint_repr(&right)
                        .ok_or_else(|| vec![self.error("div e mod exigem inteiros", span)])?;
                    self.bigint_operation(
                        &left,
                        &right,
                        if operator == "div" { '/' } else { '%' },
                        span,
                    )
                } else if operator == "mod"
                    && (matches!(left, Value::Real(_)) || matches!(right, Value::Real(_)))
                {
                    let left = numeric_f64(&left)
                        .ok_or_else(|| vec![self.error("mod exige números", span)])?;
                    let right = numeric_f64(&right)
                        .ok_or_else(|| vec![self.error("mod exige números", span)])?;
                    if right == 0.0 {
                        return Err(vec![self.error("divisão por zero", span)]);
                    }
                    Ok(Value::Real(left % right))
                } else {
                    let left = self.expect_integer(&left, span)?;
                    let right = self.expect_integer(&right, span)?;
                    if right == 0 {
                        return Err(vec![self.error("divisão por zero", span)]);
                    }
                    let value = if operator == "div" {
                        left.wrapping_div(right)
                    } else {
                        left.wrapping_rem(right)
                    };
                    Ok(Value::Integer(value))
                }
            }
            "^" => self.power_values(left, right, span),
            _ => Err(vec![
                self.error(format!("operador '{operator}' desconhecido"), span),
            ]),
        }
    }

    pub(in crate::interpreter) fn add_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let Value::Text(mut text) = left {
            text.push_str(&right.display());
            self.check_string_size(text.len(), span)?;
            return Ok(Value::Text(text));
        }
        if matches!(&left, Value::Character(_)) && matches!(&right, Value::Text(_)) {
            let Value::Character(character) = left else {
                unreachable!()
            };
            let Value::Text(text) = right else {
                unreachable!()
            };
            let mut result = String::from_utf16_lossy(&[character]);
            result.push_str(&text);
            self.check_string_size(result.len(), span)?;
            return Ok(Value::Text(result));
        }
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Integer(left.wrapping_add(right)))
            }
            (Value::Real(left), Value::Real(right)) => Ok(Value::Real(left + right)),
            (Value::Integer(left), Value::Real(right)) => Ok(Value::Real(left as f64 + right)),
            (Value::Real(left), Value::Integer(right)) => Ok(Value::Real(left + right as f64)),
            (Value::BigInteger(left), Value::Real(right)) => Ok(Value::Real(
                left.parse::<f64>().unwrap_or(f64::INFINITY) + right,
            )),
            (Value::Real(left), Value::BigInteger(right)) => Ok(Value::Real(
                left + right.parse::<f64>().unwrap_or(f64::INFINITY),
            )),
            (Value::BigInteger(left), Value::Integer(right)) => {
                self.bigint_operation(&left, &right.to_string(), '+', span)
            }
            (Value::Integer(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left.to_string(), &right, '+', span)
            }
            (Value::BigInteger(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left, &right, '+', span)
            }
            (Value::List(mut left), Value::List(right)) => {
                self.reserve_elements(right.len(), span)?;
                left.extend(right);
                Ok(Value::List(left))
            }
            (Value::MutableList(left), Value::List(right)) => {
                let left = left.borrow();
                self.reserve_value_vec_copy(&left, span)?;
                self.reserve_elements(right.len(), span)?;
                let mut values = left.clone();
                values.extend(right);
                Ok(Value::List(values))
            }
            (Value::MutableList(left), Value::MutableList(right)) => {
                let left = left.borrow();
                let right = right.borrow();
                self.reserve_value_vec_copy(&left, span)?;
                self.reserve_elements(right.len(), span)?;
                self.reserve_cloned_values_payload(&right, span)?;
                let mut values = left.clone();
                values.extend(right.iter().cloned());
                Ok(Value::List(values))
            }
            (Value::List(mut left), Value::MutableList(right)) => {
                let right = right.borrow();
                self.reserve_elements(right.len(), span)?;
                self.reserve_cloned_values_payload(&right, span)?;
                left.extend(right.iter().cloned());
                Ok(Value::List(left))
            }
            _ => Err(vec![self.error("valores incompatíveis para '+'", span)]),
        }
    }

    pub(in crate::interpreter) fn subtract_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if matches!(&left, Value::List(_) | Value::MutableList(_))
            && matches!(&right, Value::List(_) | Value::MutableList(_))
        {
            let mut values = self.copy_list_values(&left, span)?;
            for removed in self.copy_list_values(&right, span)? {
                if let Some(index) = values.iter().position(|value| value == &removed) {
                    values.remove(index);
                }
            }
            return Ok(Value::List(values));
        }
        if let (Value::Text(left_text), Value::Text(remove)) = (&left, &right) {
            let mut units = utf16_units(left_text);
            for unit in utf16_units(remove) {
                if let Some(index) = units.iter().position(|candidate| *candidate == unit) {
                    units.remove(index);
                }
            }
            let text = text_from_utf16(&units);
            self.check_string_size(text.len(), span)?;
            return Ok(Value::Text(text));
        }
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Integer(left.wrapping_sub(right)))
            }
            (Value::Real(left), Value::Real(right)) => Ok(Value::Real(left - right)),
            (Value::Integer(left), Value::Real(right)) => Ok(Value::Real(left as f64 - right)),
            (Value::Real(left), Value::Integer(right)) => Ok(Value::Real(left - right as f64)),
            (Value::BigInteger(left), Value::Real(right)) => Ok(Value::Real(
                left.parse::<f64>().unwrap_or(f64::INFINITY) - right,
            )),
            (Value::Real(left), Value::BigInteger(right)) => Ok(Value::Real(
                left - right.parse::<f64>().unwrap_or(f64::INFINITY),
            )),
            (Value::BigInteger(left), Value::Integer(right)) => {
                self.bigint_operation(&left, &right.to_string(), '-', span)
            }
            (Value::Integer(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left.to_string(), &right, '-', span)
            }
            (Value::BigInteger(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left, &right, '-', span)
            }
            _ => Err(vec![self.error("valores incompatíveis para '-'", span)]),
        }
    }

    pub(in crate::interpreter) fn multiply_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Integer(left.wrapping_mul(right)))
            }
            (Value::Real(left), Value::Real(right)) => Ok(Value::Real(left * right)),
            (Value::Integer(left), Value::Real(right)) => Ok(Value::Real(left as f64 * right)),
            (Value::Real(left), Value::Integer(right)) => Ok(Value::Real(left * right as f64)),
            (Value::BigInteger(left), Value::Real(right)) => Ok(Value::Real(
                left.parse::<f64>().unwrap_or(f64::INFINITY) * right,
            )),
            (Value::Real(left), Value::BigInteger(right)) => Ok(Value::Real(
                left * right.parse::<f64>().unwrap_or(f64::INFINITY),
            )),
            (Value::BigInteger(left), Value::Integer(right)) => {
                self.bigint_operation(&left, &right.to_string(), '*', span)
            }
            (Value::Integer(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left.to_string(), &right, '*', span)
            }
            (Value::BigInteger(left), Value::BigInteger(right)) => {
                self.bigint_operation(&left, &right, '*', span)
            }
            (Value::Text(text), Value::Integer(count))
            | (Value::Integer(count), Value::Text(text)) => {
                if count < 0 {
                    return Err(vec![self.error("repetição de texto negativa", span)]);
                }
                let count = usize::try_from(count)
                    .map_err(|_| vec![self.error("repetição de texto inválida", span)])?;
                let size = text.len().saturating_mul(count);
                self.check_string_size(size, span)?;
                Ok(Value::Text(text.repeat(count)))
            }
            _ => Err(vec![self.error("valores incompatíveis para '*'", span)]),
        }
    }

    pub(in crate::interpreter) fn power_values(
        &mut self,
        left: Value,
        right: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left = numericize_character(left);
        let right = numericize_character(right);
        match (left, right) {
            (Value::Integer(left), Value::Integer(right)) => {
                Ok(Value::Real((left as f64).powf(right as f64)))
            }
            (Value::BigInteger(base), Value::BigInteger(exponent)) => {
                let exponent = exponent.parse::<u64>().map_err(|_| {
                    vec![self.error("expoente de BigInt inválido ou negativo", span)]
                })?;
                self.bigint_power(&base, exponent, span)
            }
            (Value::BigInteger(base), Value::Integer(exponent)) if exponent >= 0 => {
                self.bigint_power(&base, exponent as u64, span)
            }
            (Value::Integer(base), Value::BigInteger(exponent)) => {
                let exponent = exponent.parse::<u64>().map_err(|_| {
                    vec![self.error("expoente de BigInt inválido ou negativo", span)]
                })?;
                self.bigint_power(&base.to_string(), exponent, span)
            }
            (left, right) => {
                let left = numeric_f64(&left)
                    .ok_or_else(|| vec![self.error("base numérica inválida", span)])?;
                let right = numeric_f64(&right)
                    .ok_or_else(|| vec![self.error("expoente numérico inválido", span)])?;
                Ok(Value::Real(left.powf(right)))
            }
        }
    }
}
