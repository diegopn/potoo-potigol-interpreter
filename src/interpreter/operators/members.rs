use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn member_value(
        &mut self,
        receiver: Value,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if name == "texto" {
            return Ok(Value::Text(receiver.display()));
        }
        if name == "qual_tipo" {
            return Ok(Value::Text(runtime_type_name(&receiver)));
        }
        match receiver {
            Value::TypeName(type_name) if type_name.starts_with("Jerimum") => {
                self.jerimum_member_value(&type_name, name, span)
            }
            value @ Value::TypeName(_) => Ok(Value::Function(Rc::new(Callable::Member {
                receiver: value,
                name: name.to_owned(),
            }))),
            Value::JerimumObject(object) => self.jerimum_object_member_value(object, name, span),
            Value::List(values) => self.list_member_value(Value::List(values), name, span),
            Value::MutableList(values) => {
                self.list_member_value(Value::MutableList(values), name, span)
            }
            Value::Text(text) => self.text_member_value(&text, name, span),
            value @ (Value::Integer(_)
            | Value::Real(_)
            | Value::BigInteger(_)
            | Value::Character(_)) => self.numeric_member_value(value, name, span),
            Value::Tuple(values) => {
                let index = tuple_member_index(name).ok_or_else(|| {
                    vec![self.error(format!("tupla não possui membro '{name}'"), span)]
                })?;
                let value = values.get(index).ok_or_else(|| {
                    vec![self.error(format!("tupla não possui membro '{name}'"), span)]
                })?;
                self.copy_value(value, span)
            }
            Value::Object(object) => {
                let object_fields = object.borrow();
                if let Some(value) = object_fields.fields.get(name) {
                    return self.copy_value(value, span);
                }
                drop(object_fields);
                let class_name = object.borrow().class_name.clone();
                let Some((declaration, method)) = self.method_declaration(&class_name, name) else {
                    return Err(vec![self.error(
                        format!("membro '{name}' não existe em '{class_name}'"),
                        span,
                    )]);
                };
                let callable = Value::Function(Rc::new(Callable::Function {
                    declaration: method.clone(),
                    environment: self
                        .class_environments
                        .get(&declaration.name)
                        .cloned()
                        .unwrap_or_else(|| self.environment.clone()),
                    owner: Some(declaration.name),
                    receiver: Some(Value::Object(object)),
                }));
                if method.parameters.is_empty() {
                    self.apply(callable, Vec::new(), span)
                } else {
                    Ok(callable)
                }
            }
            other => Err(vec![self.error(
                format!("tipo {} não possui membro '{name}'", other.display()),
                span,
            )]),
        }
    }

    pub(in crate::interpreter) fn list_member_value(
        &mut self,
        receiver: Value,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let values = self.copy_list_values(&receiver, span)?;
        match name {
            "tamanho" | "size" => Ok(Value::Integer(values.len() as i32)),
            "cabeça" | "cabeca" | "primeiro" => match values.first() {
                Some(value) => self.copy_value(value, span),
                None => Err(vec![self.error("lista vazia não possui cabeça", span)]),
            },
            "último" | "ultimo" => match values.last() {
                Some(value) => self.copy_value(value, span),
                None => Err(vec![
                    self.error("lista vazia não possui último elemento", span),
                ]),
            },
            "cauda" => {
                self.reserve_elements(values.len().saturating_sub(1), span)?;
                self.collection_value_like(&receiver, values.into_iter().skip(1).collect())
            }
            "vazia" => Ok(Value::Logical(values.is_empty())),
            "inverta" => {
                let mut values = values;
                values.reverse();
                self.collection_value_like(&receiver, values)
            }
            "ordene" => {
                let sorted = self.sort_values(values, None, span)?;
                self.collection_value_like(&receiver, sorted)
            }
            "junte" => {
                let text = values.iter().map(Value::display).collect::<String>();
                self.check_string_size(text.len(), span)?;
                Ok(Value::Text(text))
            }
            "mutável" | "mutavel" => Ok(Value::MutableList(Rc::new(RefCell::new(values)))),
            "imutável" | "imutavel" => Ok(Value::List(values)),
            "lista" | "para_lista" => self.collection_value_like(&receiver, values),
            _ => Ok(Value::Function(Rc::new(Callable::Member {
                receiver,
                name: name.to_owned(),
            }))),
        }
    }

    pub(in crate::interpreter) fn collection_value_like(
        &self,
        source: &Value,
        values: Vec<Value>,
    ) -> RuntimeResult<Value> {
        match source {
            Value::MutableList(_) => Ok(Value::MutableList(Rc::new(RefCell::new(values)))),
            _ => Ok(Value::List(values)),
        }
    }

    pub(in crate::interpreter) fn text_member_value(
        &mut self,
        text: &str,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "tamanho" => Ok(Value::Integer(text.encode_utf16().count() as i32)),
            "maiúsculo" | "maiusculo" => {
                let result = text.to_uppercase();
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "minúsculo" | "minusculo" => {
                let result = text.to_lowercase();
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "inverta" => Ok(Value::Text(text.chars().rev().collect())),
            "inteiro" => Ok(Value::Integer(parse_integer_prefix(text))),
            "real" => Ok(Value::Real(parse_real_prefix(text))),
            "lista" => {
                let units = utf16_units(text);
                self.reserve_elements(units.len(), span)?;
                let characters = units.into_iter().map(Value::Character).collect::<Vec<_>>();
                Ok(Value::List(characters))
            }
            "cabeça" | "cabeca" => text
                .encode_utf16()
                .next()
                .map(Value::Character)
                .ok_or_else(|| vec![self.error("Texto vazio não possui cabeça", span)]),
            "primeiro" => text
                .encode_utf16()
                .next()
                .map(Value::Character)
                .ok_or_else(|| vec![self.error("Texto vazio não possui primeiro caractere", span)]),
            "último" | "ultimo" => utf16_units(text)
                .last()
                .copied()
                .map(Value::Character)
                .ok_or_else(|| vec![self.error("Texto vazio não possui último caractere", span)]),
            "cauda" => {
                let units = utf16_units(text);
                let result = text_from_utf16(&units[usize::from(!units.is_empty())..]);
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "ordene" => {
                let mut characters = utf16_units(text);
                self.reserve_elements(characters.len(), span)?;
                let mut failure = None;
                characters.sort_unstable_by(|left, right| {
                    if failure.is_some() {
                        return std::cmp::Ordering::Equal;
                    }
                    if let Err(error) = self.consume_step(span) {
                        failure = Some(error);
                        return std::cmp::Ordering::Equal;
                    }
                    left.cmp(right)
                });
                if let Some(error) = failure {
                    return Err(error);
                }
                let result = text_from_utf16(&characters);
                self.check_string_size(result.len(), span)?;
                Ok(Value::Text(result))
            }
            "divida" => self.call_text_member(text, name, Vec::new(), span),
            "get" | "pegue" | "descarte" | "junte" | "posição" | "posicao" | "contém"
            | "contem" | "selecione" | "ache" | "find" | "injete" | "pegue_enquanto"
            | "descarte_enquanto" | "remova" | "insira" | "mapeie" | "map" | "divida_quando" => {
                Ok(Value::Function(Rc::new(Callable::Member {
                    receiver: Value::Text(text.to_owned()),
                    name: name.to_owned(),
                })))
            }
            _ => Err(vec![
                self.error(format!("Texto não possui membro '{name}'"), span),
            ]),
        }
    }

    pub(in crate::interpreter) fn numeric_member_value(
        &self,
        value: Value,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match name {
            "inteiro" => match &value {
                Value::BigInteger(value) => {
                    let negative = value.starts_with('-');
                    let digits = value.strip_prefix('-').unwrap_or(value);
                    let integer = digits.bytes().fold(0_i32, |integer, digit| {
                        integer
                            .wrapping_mul(10)
                            .wrapping_add(i32::from(digit - b'0'))
                    });
                    Ok(Value::Integer(if negative {
                        integer.wrapping_neg()
                    } else {
                        integer
                    }))
                }
                _ => numeric_f64(&value)
                    .map(|number| Value::Integer(number as i32))
                    .ok_or_else(|| vec![self.error("conversão para Inteiro inválida", span)]),
            },
            "real" => numeric_f64(&value)
                .map(Value::Real)
                .ok_or_else(|| vec![self.error("conversão para Real inválida", span)]),
            "piso" => numeric_f64(&value)
                .map(|number| Value::Real(number.floor()))
                .ok_or_else(|| vec![self.error("conversão para Real inválida", span)]),
            "teto" => numeric_f64(&value)
                .map(|number| Value::Real(number.ceil()))
                .ok_or_else(|| vec![self.error("conversão para Real inválida", span)]),
            "arredonde" => numeric_f64(&value)
                .map(|number| Value::Integer(jvm_math_round(number) as i32))
                .ok_or_else(|| vec![self.error("conversão para Inteiro inválida", span)]),
            "pow" if matches!(&value, Value::BigInteger(_)) => {
                Ok(Value::Function(Rc::new(Callable::Member {
                    receiver: value,
                    name: name.to_owned(),
                })))
            }
            "caractere" | "caracter" => {
                let Some(number) = numeric_f64(&value) else {
                    return Err(vec![self.error("conversão para Caractere inválida", span)]);
                };
                Ok(Value::Character(number as i32 as u16))
            }
            _ => Err(vec![self.error(
                format!("tipo {} não possui membro '{name}'", value.display()),
                span,
            )]),
        }
    }

    pub(in crate::interpreter) fn call_numeric_member(
        &mut self,
        receiver: Value,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match (receiver, name, arguments.as_slice()) {
            (Value::BigInteger(base), "pow", [Value::Integer(exponent)]) if *exponent >= 0 => {
                self.bigint_power(&base, *exponent as u64, span)
            }
            (Value::Real(value), "arredonde", [Value::Integer(digits)]) => {
                let factor = 10_f64.powi((*digits).clamp(-308, 308) as i32);
                let rounded = if factor.is_finite() && (value * factor).is_finite() {
                    (jvm_math_round(value * factor) as f64) / factor
                } else {
                    value
                };
                Ok(Value::Real(rounded))
            }
            (Value::Real(value), "arredonde", []) => {
                Ok(Value::Integer(jvm_math_round(value) as i32))
            }
            (receiver, _, _) => Err(vec![self.error(
                format!("{} não possui método '{name}'", receiver.display()),
                span,
            )]),
        }
    }
}
