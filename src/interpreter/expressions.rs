impl<'a> Interpreter<'a> {
    fn evaluate_expression(&mut self, expression: &Expr) -> RuntimeResult<Value> {
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        let result = self.evaluate_expression_inner(expression);
        if self.pending_return.is_some() {
            Ok(Value::Nothing)
        } else {
            result.and_then(|value| self.coerce_to_node(value, expression.id, expression.span))
        }
    }

    fn evaluate_expression_inner(&mut self, expression: &Expr) -> RuntimeResult<Value> {
        self.consume_step(expression.span)?;
        match &expression.kind {
            ExprKind::Integer(value) => Ok(Value::Integer(*value)),
            ExprKind::Real(value) => Ok(Value::Real(*value)),
            ExprKind::Character(value) => u16::try_from(u32::from(*value))
                .map(Value::Character)
                .map_err(|_| {
                    vec![self.error("Caractere fora do intervalo UTF-16", expression.span)]
                }),
            ExprKind::Logical(value) => Ok(Value::Logical(*value)),
            ExprKind::Text(parts) => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        StringPart::Text(part) => text.push_str(part),
                        StringPart::Expression(expression) => {
                            text.push_str(&self.evaluate_expression(expression)?.display());
                        }
                    }
                    self.check_string_size(text.len(), expression.span)?;
                }
                Ok(Value::Text(text))
            }
            ExprKind::Identifier(name) => self.identifier_value(name, expression.span),
            ExprKind::This => self.identifier_value("\0isto", expression.span),
            ExprKind::Placeholder => {
                let Some(values) = self.placeholder_values.last() else {
                    return Err(vec![self.error(
                        "'_' só pode aparecer como parâmetro de uma função de ordem superior",
                        expression.span,
                    )]);
                };
                let index = *self.placeholder_indexes.last().unwrap();
                if values.get(index).is_none() {
                    return Err(vec![
                        self.error("faltou um argumento para '_'", expression.span),
                    ]);
                }
                let value = std::mem::replace(
                    &mut self.placeholder_values.last_mut().unwrap()[index],
                    Value::Nothing,
                );
                *self.placeholder_indexes.last_mut().unwrap() += 1;
                Ok(value)
            }
            ExprKind::Tuple(elements) => {
                self.reserve_elements(elements.len(), expression.span)?;
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    let value = self.evaluate_expression(element)?;
                    self.reserve_value_payload(&value, expression.span)?;
                    values.push(value);
                }
                Ok(Value::Tuple(values))
            }
            ExprKind::List(elements) => {
                self.reserve_elements(elements.len(), expression.span)?;
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    let value = self.evaluate_expression(element)?;
                    self.reserve_value_payload(&value, expression.span)?;
                    values.push(value);
                }
                Ok(Value::List(values))
            }
            ExprKind::Unary { operator, operand } => {
                let value = self.evaluate_expression(operand)?;
                self.evaluate_unary(operator, value, expression.span)
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } => self.evaluate_binary(left, operator, right, expression.span),
            ExprKind::Call { callee, arguments } => {
                self.evaluate_call(callee, arguments, expression.span)
            }
            ExprKind::Member { receiver, name } => {
                let receiver = self.evaluate_expression(receiver)?;
                self.member_value(receiver, name, expression.span)
            }
            ExprKind::Index { receiver, indices } => {
                if let ExprKind::Member {
                    receiver: factory,
                    name,
                } = &receiver.kind
                    && name == "vazia"
                    && matches!(&factory.kind, ExprKind::Identifier(name) if name == "Lista")
                {
                    if indices.len() != 1 {
                        return Err(vec![self.error(
                            "Lista.vazia precisa de exatamente um tipo",
                            expression.span,
                        )]);
                    }
                    return Ok(Value::List(Vec::new()));
                }
                let receiver = self.evaluate_expression(receiver)?;
                if indices.len() != 1 {
                    return Err(vec![
                        self.error("um acesso aceita exatamente um índice", expression.span),
                    ]);
                }
                let index_value = self.evaluate_expression(&indices[0])?;
                let index = self.expect_integer(&index_value, indices[0].span)?;
                self.index_value(receiver, index, expression.span)
            }
            ExprKind::Lambda { parameters, body } => {
                Ok(Value::Function(Rc::new(Callable::Lambda {
                    id: expression.id,
                    parameters: parameters.clone(),
                    body: body.clone(),
                    environment: self.environment.clone(),
                })))
            }
            ExprKind::Conditional {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition_value = self.evaluate_expression(condition)?;
                if self.expect_logical(condition_value, condition.span)? {
                    match self.execute_block(then_branch)? {
                        Flow::Next(value) => Ok(value),
                        Flow::Return(value) => {
                            self.pending_return = Some(value);
                            Ok(Value::Nothing)
                        }
                    }
                } else if let Some(else_branch) = else_branch {
                    match self.execute_block(else_branch)? {
                        Flow::Next(value) => Ok(value),
                        Flow::Return(value) => {
                            self.pending_return = Some(value);
                            Ok(Value::Nothing)
                        }
                    }
                } else {
                    Ok(Value::Nothing)
                }
            }
            ExprKind::Match { value, cases } => self.evaluate_match(value, cases, expression.span),
            ExprKind::Comprehension { generators, body } => {
                let mut values = Vec::new();
                self.evaluate_comprehension(generators, 0, body, &mut values)?;
                Ok(Value::List(values))
            }
            ExprKind::Block(block) => match self.execute_block(block)? {
                Flow::Next(value) => Ok(value),
                Flow::Return(value) => {
                    self.pending_return = Some(value);
                    Ok(Value::Nothing)
                }
            },
            ExprKind::While { condition, body } => {
                loop {
                    self.consume_step(expression.span)?;
                    let condition = self.evaluate_expression(condition)?;
                    if self.pending_return.is_some() {
                        return Ok(Value::Nothing);
                    }
                    if !self.expect_logical(condition, expression.span)? {
                        break;
                    }
                    if let Flow::Return(value) = self.execute_block(body)? {
                        self.pending_return = Some(value);
                        return Ok(Value::Nothing);
                    }
                }
                Ok(Value::Nothing)
            }
            ExprKind::For { generators, body } => {
                if let Flow::Return(value) = self.execute_generators(generators, 0, body)? {
                    self.pending_return = Some(value);
                }
                Ok(Value::Nothing)
            }
        }
    }

    fn identifier_value(&mut self, name: &str, span: SourceSpan) -> RuntimeResult<Value> {
        if let Some(binding) = self.lookup_binding(name, span)? {
            return self.resolve_field_reference(binding.value, span);
        }
        if self.jerimum_enabled
            && let Some(imported) = jerimum::imported_name(name)
        {
            return Ok(Value::TypeName(imported));
        }
        if let Some(data_type) = input_data_type(name) {
            return self.read_scalar(data_type, span);
        }
        let lower = name.to_lowercase();
        match lower.as_str() {
            "eof" => return Ok(Value::Logical(self.eof || self.io.is_eof())),
            "pi" => return Ok(Value::Real(std::f64::consts::PI)),
            "abs" | "sqrt" | "sen" | "cos" | "tan" | "tg" | "arcsen" | "arccos" | "arctg"
            | "log" | "log10" => {
                return Ok(Value::Function(Rc::new(Callable::Builtin(lower))));
            }
            _ => {}
        }
        match name {
            "Lista" | "Matriz" | "Cubo" => return Ok(Value::TypeName(name.to_owned())),
            _ => {}
        }
        Err(vec![self.error(
            format!("identificador '{name}' não foi declarado"),
            span,
        )])
    }

    fn evaluate_call(
        &mut self,
        callee: &Expr,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let ExprKind::Identifier(name) = &callee.kind {
            if self.lookup_binding(name, span)?.is_none()
                && let Some(value) = self.call_builtin(name, arguments, span)?
            {
                return Ok(value);
            }
        }
        if let ExprKind::Member { receiver, name } = &callee.kind {
            let receiver = self.evaluate_expression(receiver)?;
            if self.pending_return.is_some() {
                return Ok(Value::Nothing);
            }
            if let Value::TypeName(type_name) = &receiver {
                if type_name.starts_with("Jerimum") {
                    let values = arguments
                        .iter()
                        .map(|argument| self.evaluate_argument(argument))
                        .collect::<RuntimeResult<Vec<_>>>()?;
                    if self.pending_return.is_some() {
                        return Ok(Value::Nothing);
                    }
                    return self.call_member(receiver, name, values, span);
                }
                return self.call_type_factory_expressions(type_name, name, arguments, span);
            }
            let values = arguments
                .iter()
                .map(|argument| self.evaluate_argument(argument))
                .collect::<RuntimeResult<Vec<_>>>()?;
            if self.pending_return.is_some() {
                return Ok(Value::Nothing);
            }
            return self.call_member(receiver, name, values, span);
        }
        let callee = self.evaluate_expression(callee)?;
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        let values = arguments
            .iter()
            .map(|argument| self.evaluate_argument(argument))
            .collect::<RuntimeResult<Vec<_>>>()?;
        if self.pending_return.is_some() {
            return Ok(Value::Nothing);
        }
        self.apply(callee, values, span)
    }

    fn evaluate_argument(&mut self, expression: &Expr) -> RuntimeResult<Value> {
        let arity = count_placeholders(expression);
        if arity > 0 {
            Ok(Value::Function(Rc::new(Callable::Placeholder {
                expression: expression.clone(),
                environment: self.environment.clone(),
                arity,
            })))
        } else {
            self.evaluate_expression(expression)
        }
    }

    fn call_builtin(
        &mut self,
        name: &str,
        arguments: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Option<Value>> {
        if self.jerimum_enabled
            && let Some(value) = self.call_jerimum_constructor(name, arguments, span)?
        {
            return Ok(Some(value));
        }
        let value = match name {
            "Lista" | "lista" => {
                let dimensions = arguments.len().saturating_sub(1);
                if dimensions == 0 {
                    return Err(vec![
                        self.error("Lista recebe dimensões e valor inicial", span),
                    ]);
                }
                let mut sizes = Vec::with_capacity(dimensions);
                for argument in arguments.iter().take(dimensions) {
                    let value = self.evaluate_expression(argument)?;
                    let size = self.expect_integer(&value, argument.span)?.max(0) as usize;
                    sizes.push(size);
                }
                let (_, storage_elements) = nested_list_counts(&sizes)
                    .ok_or_else(|| vec![self.error("dimensões excedem o limite", span)])?;
                self.reserve_elements(storage_elements, span)?;
                Value::List(self.evaluate_nested_list(&sizes, arguments.last().unwrap(), span)?)
            }
            "BigInt" | "bigint" => {
                if arguments.len() != 1 {
                    return Err(vec![self.error("BigInt recebe um valor", span)]);
                }
                let source = self.evaluate_expression(&arguments[0])?;
                let value = match source {
                    Value::Integer(value) => value.to_string(),
                    Value::BigInteger(value) => value,
                    Value::Text(value) => {
                        let normalized = normalize_big_integer(&value).ok_or_else(|| {
                            vec![self.error("Texto inválido para BigInt", arguments[0].span)]
                        })?;
                        normalized
                    }
                    _ => {
                        return Err(vec![
                            self.error("BigInt recebe Inteiro ou Texto", arguments[0].span),
                        ]);
                    }
                };
                self.check_string_size(value.len(), span)?;
                Value::BigInteger(value)
            }
            "leia_inteiros" => {
                return self
                    .read_input_list(arguments, DataType::Integer, span)
                    .map(Some);
            }
            "leia_reais" | "leia_numeros" | "leia_números" => {
                return self
                    .read_input_list(arguments, DataType::Real, span)
                    .map(Some);
            }
            "leia_textos" => {
                return self
                    .read_input_list(arguments, DataType::Text, span)
                    .map(Some);
            }
            "espera" => {
                if arguments.len() != 1 {
                    return Err(vec![
                        self.error("espera recebe um número de segundos", span),
                    ]);
                }
                let value = self.evaluate_expression(&arguments[0])?;
                let seconds = numeric_f64(&value)
                    .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
                    .ok_or_else(|| {
                        vec![self.error(
                            "espera exige um número finito e não negativo",
                            arguments[0].span,
                        )]
                    })?;
                let duration = Duration::try_from_secs_f64(seconds).map_err(|_| {
                    vec![self.error("duração de espera inválida", arguments[0].span)]
                })?;
                let total = self
                    .waited
                    .checked_add(duration)
                    .ok_or_else(|| vec![self.error("limite total de espera excedido", span)])?;
                if total > Duration::from_millis(self.options.max_wait_millis) {
                    return Err(vec![self.error("limite total de espera excedido", span)]);
                }
                if self.io.should_stop() {
                    return Err(vec![self.error("execução interrompida", span)]);
                }
                self.io
                    .wait(duration)
                    .map_err(|message| vec![self.error(message, span)])?;
                self.waited = total;
                Value::Nothing
            }
            "min" | "menor" | "max" | "maior" => {
                if arguments.len() != 2 {
                    return Err(vec![
                        self.error(format!("{name} recebe dois argumentos"), span),
                    ]);
                }
                let left = self.evaluate_expression(&arguments[0])?;
                let right = self.evaluate_expression(&arguments[1])?;
                let order = compare_values(&left, &right)
                    .ok_or_else(|| vec![self.error("valores não podem ser comparados", span)])?;
                if matches!(name, "min" | "menor") {
                    if order.is_le() { left } else { right }
                } else if order.is_ge() {
                    left
                } else {
                    right
                }
            }
            "aleatório" | "aleatorio" => {
                let args = arguments
                    .iter()
                    .map(|argument| self.evaluate_expression(argument))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                match args.as_slice() {
                    [] => Value::Real(self.random_unit()),
                    [Value::Integer(maximum)] => {
                        if *maximum < 1 {
                            return Err(vec![self.error("aleatório(n) exige n >= 1", span)]);
                        }
                        Value::Integer(self.random_integer(1, *maximum, span)?)
                    }
                    [Value::List(values)] => {
                        let Some(index) = self.random_index(values.len()) else {
                            return Err(vec![self.error("aleatório não aceita lista vazia", span)]);
                        };
                        self.copy_value(&values[index], span)?
                    }
                    [Value::MutableList(values)] => {
                        let values = values.borrow();
                        let Some(index) = self.random_index(values.len()) else {
                            return Err(vec![self.error("aleatório não aceita lista vazia", span)]);
                        };
                        self.copy_value(&values[index], span)?
                    }
                    [other] => {
                        return Err(vec![
                            self.error(format!("aleatório não aceita {}", other.display()), span),
                        ]);
                    }
                    [Value::Integer(minimum), Value::Integer(maximum)] => {
                        Value::Integer(self.random_integer(*minimum, *maximum, span)?)
                    }
                    _ => {
                        return Err(vec![
                            self.error("argumentos inválidos para aleatório", span),
                        ]);
                    }
                }
            }
            "abs" | "sqrt" | "sen" | "cos" | "tan" | "tg" | "arcsen" | "arccos" | "arctg"
            | "log" | "log10" => {
                if arguments.len() != 1 {
                    return Err(vec![
                        self.error(format!("{name} recebe um argumento"), span),
                    ]);
                }
                let value = self.evaluate_expression(&arguments[0])?;
                self.evaluate_math_builtin(name, value, arguments[0].span)?
            }
            "raiz" => {
                if !matches!(arguments.len(), 1 | 2) {
                    return Err(vec![self.error("raiz recebe um ou dois argumentos", span)]);
                }
                let value = self.evaluate_expression(&arguments[0])?;
                let number = numeric_f64(&value)
                    .ok_or_else(|| vec![self.error("esperava um número", arguments[0].span)])?;
                let degree = if let Some(argument) = arguments.get(1) {
                    let degree = self.evaluate_expression(argument)?;
                    numeric_f64(&degree)
                        .ok_or_else(|| vec![self.error("esperava um número", argument.span)])?
                } else {
                    2.0
                };
                Value::Real(number.powf(1.0 / degree))
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    fn evaluate_math_builtin(
        &self,
        name: &str,
        value: Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if name == "abs" {
            return match value {
                Value::Integer(value) => value
                    .checked_abs()
                    .map(Value::Integer)
                    .ok_or_else(|| vec![self.error("estouro aritmético", span)]),
                Value::Real(value) => Ok(Value::Real(value.abs())),
                Value::BigInteger(value) => Ok(Value::BigInteger(
                    value.strip_prefix('-').unwrap_or(&value).to_owned(),
                )),
                value => numeric_f64(&value)
                    .map(|value| Value::Real(value.abs()))
                    .ok_or_else(|| vec![self.error("esperava um número", span)]),
            };
        }
        let number =
            numeric_f64(&value).ok_or_else(|| vec![self.error("esperava um número", span)])?;
        let result = match name {
            "sqrt" => number.sqrt(),
            "sen" => number.sin(),
            "cos" => number.cos(),
            "tan" | "tg" => number.tan(),
            "arcsen" => number.asin(),
            "arccos" => number.acos(),
            "arctg" => number.atan(),
            "log" => number.ln(),
            "log10" => number.log10(),
            _ => return Err(vec![self.error("função matemática desconhecida", span)]),
        };
        Ok(Value::Real(result))
    }

    fn read_input_list(
        &mut self,
        arguments: &[Expr],
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() > 1 {
            return Err(vec![
                self.error("leitura de lista aceita no máximo um argumento", span),
            ]);
        }
        let argument = if let Some(argument) = arguments.first() {
            Some(self.evaluate_expression(argument)?)
        } else {
            None
        };
        let values = match argument {
            Some(Value::Integer(count)) => {
                if count < 0 {
                    return Err(vec![self.error("a quantidade não pode ser negativa", span)]);
                }
                let count = usize::try_from(count)
                    .map_err(|_| vec![self.error("quantidade inválida", span)])?;
                self.reserve_elements(count, span)?;
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    let value = self.read_scalar(data_type, span)?;
                    self.reserve_value_payload(&value, span)?;
                    values.push(value);
                }
                if count > 0 {
                    self.pending_input_tokens.clear();
                }
                values
            }
            Some(Value::Text(separator)) => {
                let line = self.read_line(DataType::Text, span)?;
                let fields = if separator.is_empty() {
                    utf16_units(&line)
                        .into_iter()
                        .map(|unit| text_from_utf16(&[unit]))
                        .collect::<Vec<_>>()
                } else {
                    line.split(|character| separator.contains(character))
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                };
                let count = fields.len();
                self.reserve_elements(count, span)?;
                let values = fields
                    .into_iter()
                    .map(|field| self.parse_input_value(data_type, &field, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                self.reserve_values_payload(&values, span)?;
                values
            }
            None => {
                let line = self.read_line(DataType::Text, span)?;
                self.reserve_elements(line.split_whitespace().count(), span)?;
                let fields = line
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let values = fields
                    .into_iter()
                    .map(|field| self.parse_input_value(data_type, &field, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                self.reserve_values_payload(&values, span)?;
                values
            }
            Some(other) => {
                return Err(vec![self.error(
                    format!("argumento de leitura incompatível: {}", other.display()),
                    span,
                )]);
            }
        };
        Ok(Value::List(values))
    }

    fn parse_input_value(
        &self,
        data_type: DataType,
        value: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let parsed = match data_type {
            DataType::Integer => parse_integer_input(value.trim())
                .map(Value::Integer)
                .map_err(|_| "entrada contém um valor que não é Inteiro".to_owned()),
            DataType::Real => parse_real_input(value.trim())
                .map(Value::Real)
                .map_err(|_| "entrada contém um valor que não é Real".to_owned()),
            DataType::Text => Ok(Value::Text(value.to_owned())),
            DataType::Character => {
                let mut characters = value.encode_utf16();
                match (characters.next(), characters.next()) {
                    (Some(character), None) => Ok(Value::Character(character)),
                    _ => Err("entrada contém texto onde se esperava Caractere".to_owned()),
                }
            }
            DataType::Logical => match value.trim().to_lowercase().as_str() {
                "verdadeiro" | "true" => Ok(Value::Logical(true)),
                "falso" | "false" => Ok(Value::Logical(false)),
                _ => Err("entrada contém um valor que não é Lógico".to_owned()),
            },
        };
        parsed.map_err(|message| vec![self.error(message, span)])
    }

    fn check_string_size(&self, size: usize, span: SourceSpan) -> RuntimeResult<()> {
        if size > self.options.max_string_bytes {
            Err(vec![
                self.error("limite de tamanho de texto excedido", span),
            ])
        } else {
            Ok(())
        }
    }

    fn random_next(&mut self) -> u64 {
        let mut state = self.random_state;
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        self.random_state = state.max(1);
        state
    }

    fn random_unit(&mut self) -> f64 {
        (self.random_next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn random_index(&mut self, length: usize) -> Option<usize> {
        if length == 0 {
            None
        } else {
            Some((self.random_next() as u128 % length as u128) as usize)
        }
    }

    fn random_integer(
        &mut self,
        minimum: i32,
        maximum: i32,
        span: SourceSpan,
    ) -> RuntimeResult<i32> {
        if minimum > maximum {
            return Err(vec![self.error("limite inferior excede a superior", span)]);
        }
        let width = (i64::from(maximum) - i64::from(minimum) + 1) as u128;
        let offset = (self.random_next() as u128 % width) as i128;
        Ok((i128::from(minimum) + offset) as i32)
    }

    fn bigint_operation(
        &mut self,
        left: &str,
        right: &str,
        operation: char,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let left_digits = left.len() as u64;
        let right_digits = right.len() as u64;
        let work = if matches!(operation, '*' | '/' | '%') {
            left_digits.saturating_mul(right_digits)
        } else {
            left_digits.saturating_add(right_digits)
        };
        self.consume_work(work.max(1), span)?;
        let result = match operation {
            '+' => bigint::add(left, right),
            '-' => bigint::subtract(left, right),
            '*' => bigint::multiply(left, right),
            '/' | '%' => {
                let (quotient, remainder) = bigint::div_rem(left, right)
                    .ok_or_else(|| vec![self.error("divisão por zero", span)])?;
                if operation == '/' {
                    quotient
                } else {
                    remainder
                }
            }
            _ => return Err(vec![self.error("operação BigInt desconhecida", span)]),
        };
        self.check_string_size(result.len(), span)?;
        Ok(Value::BigInteger(result))
    }

    fn bigint_power(
        &mut self,
        base: &str,
        exponent: u64,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let mut result = String::from("1");
        let mut base = base.to_owned();
        let mut exponent = exponent;
        while exponent > 0 {
            if exponent & 1 == 1 {
                result = match self.bigint_operation(&result, &base, '*', span)? {
                    Value::BigInteger(result) => result,
                    _ => unreachable!(),
                };
            }
            exponent >>= 1;
            if exponent > 0 {
                base = match self.bigint_operation(&base, &base, '*', span)? {
                    Value::BigInteger(base) => base,
                    _ => unreachable!(),
                };
            }
        }
        Ok(Value::BigInteger(result))
    }
}
