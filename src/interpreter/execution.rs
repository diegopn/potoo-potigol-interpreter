impl<'a> Interpreter<'a> {
    fn new(
        io: &'a mut dyn RuntimeIo,
        options: ExecutionOptions,
        program: &Program,
        type_info: TypeInfo,
    ) -> Self {
        let classes: HashMap<String, TypeDecl> = program
            .statements
            .iter()
            .filter_map(|statement| match &statement.kind {
                StmtKind::Type(declaration) => {
                    Some((declaration.name.clone(), declaration.clone()))
                }
                _ => None,
            })
            .collect();
        let environment = Environment::root();
        let class_environments = classes
            .keys()
            .map(|name| (name.clone(), environment.clone()))
            .collect();
        let debugging = io.is_debugging();
        let random_state = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u64;
        Self {
            io,
            options,
            environment,
            classes,
            class_environments,
            steps: 0,
            allocated_elements: 0,
            allocated_collection_bytes: 0,
            pending_input_tokens: VecDeque::new(),
            output_bytes: 0,
            waited: Duration::ZERO,
            call_depth: 0,
            eof: false,
            debugging,
            stepping: false,
            pause_reason: PauseReason::Debugger,
            pending_return: None,
            placeholder_values: Vec::new(),
            placeholder_indexes: Vec::new(),
            random_state: random_state.max(1),
            type_info,
            jerimum_enabled: program.statements.iter().any(
                |statement| matches!(&statement.kind, StmtKind::Import(path) if path == "jerimum"),
            ),
            jerimum_started: std::time::Instant::now(),
            jerimum_game_title: "Sem Nome".to_owned(),
            jerimum_game_width: 640,
            jerimum_game_height: 480,
            jerimum_game_fps: 60,
            jerimum_next_screen_id: 1,
            jerimum_drawings: BTreeMap::new(),
            jerimum_image_cache: HashMap::new(),
        }
    }

    fn execute_program(&mut self, program: &Program) -> RuntimeResult<()> {
        self.predeclare(&program.statements)?;
        for statement in &program.statements {
            match self.execute_statement(statement)? {
                Flow::Next(_) => {}
                Flow::Return(_) => {
                    return Err(vec![
                        self.error("retorne não pode encerrar o programa", statement.span),
                    ]);
                }
            }
        }
        Ok(())
    }

    fn predeclare(&mut self, statements: &[Stmt]) -> RuntimeResult<()> {
        for statement in statements {
            let (name, value) = match &statement.kind {
                StmtKind::Function(declaration) => (
                    declaration.name.clone(),
                    Value::Function(Rc::new(Callable::Function {
                        declaration: declaration.clone(),
                        environment: self.environment.clone(),
                        owner: None,
                        receiver: None,
                    })),
                ),
                StmtKind::Type(declaration) => (
                    declaration.name.clone(),
                    Value::Function(Rc::new(Callable::Constructor {
                        declaration: declaration.clone(),
                        environment: self.environment.clone(),
                    })),
                ),
                _ => continue,
            };
            if let StmtKind::Type(declaration) = &statement.kind {
                self.class_environments
                    .insert(declaration.name.clone(), self.environment.clone());
            }
            Environment::define(&self.environment, name, value, false)
                .map_err(|message| vec![self.error(message, statement.span)])?;
        }
        Ok(())
    }

    fn execute_block(&mut self, block: &Block) -> RuntimeResult<Flow> {
        self.with_child_environment(|interpreter| {
            interpreter.predeclare(&block.statements)?;
            let mut last = Value::Nothing;
            for statement in &block.statements {
                match interpreter.execute_statement(statement)? {
                    Flow::Next(value) => last = value,
                    returned @ Flow::Return(_) => return Ok(returned),
                }
            }
            Ok(Flow::Next(last))
        })
    }

    fn with_child_environment<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> RuntimeResult<T>,
    ) -> RuntimeResult<T> {
        let child = Environment::child(self.environment.clone());
        let previous = std::mem::replace(&mut self.environment, child);
        let result = action(self);
        self.environment = previous;
        result
    }

    fn with_environment<T>(
        &mut self,
        environment: EnvironmentRef,
        action: impl FnOnce(&mut Self) -> RuntimeResult<T>,
    ) -> RuntimeResult<T> {
        let previous = std::mem::replace(&mut self.environment, environment);
        let result = action(self);
        self.environment = previous;
        result
    }

    fn execute_statement(&mut self, statement: &Stmt) -> RuntimeResult<Flow> {
        self.begin_statement(statement.span)?;
        let flow = match &statement.kind {
            StmtKind::Binding {
                pattern,
                mutable,
                value,
                ..
            } => {
                let value = self.evaluate_binding_value(pattern, value)?;
                if let Some(value) = self.pending_return.take() {
                    return Ok(Flow::Return(value));
                }
                self.bind_pattern(pattern, value, *mutable)?;
                Flow::Next(Value::Nothing)
            }
            StmtKind::Assignment { target, value } => {
                let value = self.evaluate_expression(value)?;
                if let Some(value) = self.pending_return.take() {
                    return Ok(Flow::Return(value));
                }
                self.assign_target(target, value)?;
                Flow::Next(Value::Nothing)
            }
            StmtKind::Function(_)
            | StmtKind::Type(_)
            | StmtKind::TypeAlias { .. }
            | StmtKind::Import(_) => Flow::Next(Value::Nothing),
            StmtKind::Block(block) => match self.execute_block(block)? {
                Flow::Next(value) => Flow::Next(value),
                returned @ Flow::Return(_) => return Ok(returned),
            },
            StmtKind::Output { newline, value } => {
                let value = self.evaluate_expression(value)?;
                if let Some(value) = self.pending_return.take() {
                    return Ok(Flow::Return(value));
                }
                let mut output = value.display();
                if *newline {
                    output.push('\n');
                }
                self.write_output(&output, statement.span)?;
                Flow::Next(Value::Nothing)
            }
            StmtKind::Return(value) => {
                let value = if let Some(value) = value {
                    self.evaluate_expression(value)?
                } else {
                    Value::Nothing
                };
                if let Some(value) = self.pending_return.take() {
                    return Ok(Flow::Return(value));
                }
                Flow::Return(value)
            }
            StmtKind::While { condition, body } => {
                loop {
                    self.consume_step(statement.span)?;
                    let condition_value = self.evaluate_expression(condition)?;
                    if let Some(value) = self.pending_return.take() {
                        return Ok(Flow::Return(value));
                    }
                    if !self.expect_logical(condition_value, condition.span)? {
                        break;
                    }
                    match self.execute_block(body)? {
                        Flow::Next(_) => {}
                        returned @ Flow::Return(_) => return Ok(returned),
                    }
                }
                Flow::Next(Value::Nothing)
            }
            StmtKind::For { generators, body } => {
                match self.execute_generators(generators, 0, body)? {
                    returned @ Flow::Return(_) => return Ok(returned),
                    Flow::Next(_) => {}
                }
                Flow::Next(Value::Nothing)
            }
            StmtKind::Expression(expression) => Flow::Next(self.evaluate_expression(expression)?),
        };
        if let Some(value) = self.pending_return.take() {
            return Ok(Flow::Return(value));
        }
        Ok(flow)
    }

    fn execute_generators(
        &mut self,
        generators: &[ForGenerator],
        index: usize,
        body: &Block,
    ) -> RuntimeResult<Flow> {
        let Some(generator) = generators.get(index) else {
            return self.execute_block(body);
        };
        let values = self.generator_values(generator)?;
        if let Some(value) = self.pending_return.take() {
            return Ok(Flow::Return(value));
        }
        for value in values {
            self.consume_step(generator.span)?;
            let result = self.with_child_environment(|interpreter| {
                interpreter.bind_pattern(&generator.pattern, value, false)?;
                if let Some(condition) = &generator.condition {
                    let condition_value = interpreter.evaluate_expression(condition)?;
                    if let Some(value) = interpreter.pending_return.take() {
                        return Ok(Flow::Return(value));
                    }
                    if !interpreter.expect_logical(condition_value, condition.span)? {
                        return Ok(Flow::Next(Value::Nothing));
                    }
                }
                interpreter.execute_generators(generators, index + 1, body)
            })?;
            match result {
                returned @ Flow::Return(_) => return Ok(returned),
                Flow::Next(_) => {}
            }
        }
        Ok(Flow::Next(Value::Nothing))
    }

    fn generator_values(&mut self, generator: &ForGenerator) -> RuntimeResult<Vec<Value>> {
        match &generator.source {
            ForSource::Iterable(expression) => {
                let iterable = self.evaluate_expression(expression)?;
                if self.pending_return.is_some() {
                    return Ok(Vec::new());
                }
                match iterable {
                    Value::List(values) => Ok(values),
                    Value::MutableList(values) => {
                        let values = values.borrow();
                        self.copy_value_vec(&values, expression.span)
                    }
                    Value::Tuple(values) => Ok(values),
                    Value::Text(value) => {
                        let units = utf16_units(&value);
                        self.reserve_elements(units.len(), expression.span)?;
                        Ok(units.into_iter().map(Value::Character).collect())
                    }
                    other => Err(vec![self.error(
                        format!("{} não pode ser percorrido", other.display()),
                        expression.span,
                    )]),
                }
            }
            ForSource::Range { start, end, step } => {
                let start_expression = self.evaluate_expression(start)?;
                if self.pending_return.is_some() {
                    return Ok(Vec::new());
                }
                let start_value = self.expect_integer(&start_expression, start.span)?;
                let end_expression = self.evaluate_expression(end)?;
                if self.pending_return.is_some() {
                    return Ok(Vec::new());
                }
                let end_value = self.expect_integer(&end_expression, end.span)?;
                let step_value = if let Some(step) = step {
                    let step_expression = self.evaluate_expression(step)?;
                    if self.pending_return.is_some() {
                        return Ok(Vec::new());
                    }
                    self.expect_integer(&step_expression, step.span)?
                } else {
                    1
                };
                if step_value == 0 {
                    return Err(vec![
                        self.error("o passo do laço não pode ser zero", generator.span),
                    ]);
                }
                let mut values = Vec::new();
                let mut current = start_value;
                while if step_value > 0 {
                    current <= end_value
                } else {
                    current >= end_value
                } {
                    self.reserve_elements(1, generator.span)?;
                    values.push(Value::Integer(current));
                    let Some(next) = current.checked_add(step_value) else {
                        break;
                    };
                    current = next;
                }
                Ok(values)
            }
        }
    }

    fn evaluate_binding_value(
        &mut self,
        pattern: &Pattern,
        expression: &Expr,
    ) -> RuntimeResult<Value> {
        if let (PatternKind::Tuple(patterns), ExprKind::Call { callee, arguments }) =
            (&pattern.kind, &expression.kind)
            && let ExprKind::Identifier(name) = &callee.kind
            && let Some(data_type) = input_list_data_type(name)
        {
            let lists = patterns
                .iter()
                .map(|_| self.read_input_list(arguments, data_type, expression.span))
                .collect::<RuntimeResult<Vec<_>>>()?;
            self.reserve_elements(lists.len(), expression.span)?;
            return Ok(Value::Tuple(lists));
        }
        if let (PatternKind::Tuple(_), ExprKind::Identifier(name)) =
            (&pattern.kind, &expression.kind)
            && let Some(data_type) = input_data_type(name)
        {
            return self.read_pattern_input(pattern, data_type, expression.span);
        }
        self.evaluate_expression(expression)
    }

    fn read_pattern_input(
        &mut self,
        pattern: &Pattern,
        data_type: DataType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if let PatternKind::Tuple(patterns) = &pattern.kind {
            let values = patterns
                .iter()
                .map(|pattern| self.read_pattern_input(pattern, data_type, span))
                .collect::<RuntimeResult<Vec<_>>>()?;
            self.reserve_elements(values.len(), span)?;
            Ok(Value::Tuple(values))
        } else {
            self.read_scalar(data_type, span)
        }
    }

    fn bind_pattern(
        &mut self,
        pattern: &Pattern,
        value: Value,
        mutable: bool,
    ) -> RuntimeResult<()> {
        let value = self.broadcast_pattern_value(pattern, value)?;
        let mut bindings = Vec::new();
        if !self.collect_pattern_bindings(pattern, &value, &mut bindings)? {
            return Err(vec![
                self.error("valor incompatível com o padrão", pattern.span),
            ]);
        }
        let mut binding_types = HashMap::new();
        self.collect_pattern_types(pattern, &mut binding_types);
        for (name, value) in bindings {
            let value = if let Some(value_type) = binding_types.get(&name) {
                self.coerce_value(value, value_type, pattern.span)?
            } else {
                value
            };
            Environment::define(&self.environment, name, value, mutable)
                .map_err(|message| vec![self.error(message, pattern.span)])?;
        }
        Ok(())
    }

    fn broadcast_pattern_value(&mut self, pattern: &Pattern, value: Value) -> RuntimeResult<Value> {
        if let PatternKind::Tuple(patterns) = &pattern.kind
            && !matches!(&value, Value::Tuple(_))
        {
            self.reserve_elements(patterns.len(), pattern.span)?;
            let values = patterns
                .iter()
                .map(|pattern| {
                    let copy = self.copy_value(&value, pattern.span)?;
                    self.broadcast_pattern_value(pattern, copy)
                })
                .collect::<RuntimeResult<Vec<_>>>()?;
            Ok(Value::Tuple(values))
        } else {
            Ok(value)
        }
    }

    fn collect_pattern_types(&self, pattern: &Pattern, types: &mut HashMap<String, ValueType>) {
        match &pattern.kind {
            PatternKind::Binding(name) => {
                if let Some(value_type) = self.type_info.node_types.get(&pattern.id) {
                    types.insert(name.clone(), value_type.clone());
                }
            }
            PatternKind::Tuple(patterns)
            | PatternKind::List(patterns)
            | PatternKind::Constructor {
                fields: patterns, ..
            } => {
                for pattern in patterns {
                    self.collect_pattern_types(pattern, types);
                }
            }
            PatternKind::Cons(head, tail) => {
                self.collect_pattern_types(head, types);
                self.collect_pattern_types(tail, types);
            }
            _ => {}
        }
    }

    fn coerce_value(
        &mut self,
        value: Value,
        expected: &ValueType,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if !runtime_needs_coercion(&value, expected) {
            return Ok(value);
        }
        match (value, expected) {
            (Value::Character(character), ValueType::Integer) => {
                Ok(Value::Integer(i32::from(character)))
            }
            (Value::Character(character), ValueType::Real) => Ok(Value::Real(f64::from(character))),
            (Value::Integer(number), ValueType::Real) => Ok(Value::Real(number as f64)),
            (
                value @ (Value::Character(_)
                | Value::Integer(_)
                | Value::Real(_)
                | Value::BigInteger(_)
                | Value::Logical(_)),
                ValueType::Text,
            ) => Ok(Value::Text(value.display())),
            (Value::Tuple(values), ValueType::Tuple(expected))
                if values.len() == expected.len() =>
            {
                let values = values
                    .into_iter()
                    .zip(expected)
                    .map(|(value, expected)| self.coerce_value(value, expected, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::Tuple(values))
            }
            (Value::List(values), ValueType::List(expected)) => {
                self.reserve_elements(values.len(), span)?;
                let values = values
                    .into_iter()
                    .map(|value| self.coerce_value(value, expected, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::List(values))
            }
            (Value::MutableList(values), ValueType::MutableList(expected)) => {
                let values = values.borrow();
                let values = self.copy_value_vec(&values, span)?;
                let values = values
                    .into_iter()
                    .map(|value| self.coerce_value(value, expected, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::MutableList(Rc::new(RefCell::new(values))))
            }
            (value, _) => Ok(value),
        }
    }

    fn coerce_to_node(
        &mut self,
        value: Value,
        node: NodeId,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let Some(expected) = self.type_info.node_types.get(&node).cloned() else {
            return Ok(value);
        };
        self.coerce_value(value, &expected, span)
    }

    fn collect_pattern_bindings(
        &mut self,
        pattern: &Pattern,
        value: &Value,
        bindings: &mut Vec<(String, Value)>,
    ) -> RuntimeResult<bool> {
        let matches = match (&pattern.kind, value) {
            (PatternKind::Wildcard, _) => true,
            (PatternKind::Binding(name), _) => {
                bindings.push((name.clone(), self.copy_value(value, pattern.span)?));
                true
            }
            (PatternKind::Integer(expected), Value::Integer(actual)) => expected == actual,
            (PatternKind::Real(expected), Value::Real(actual)) => expected == actual,
            (PatternKind::Character(expected), Value::Character(actual)) => {
                u16::try_from(u32::from(*expected)).ok() == Some(*actual)
            }
            (PatternKind::Text(expected), Value::Text(actual)) => expected == actual,
            (PatternKind::Logical(expected), Value::Logical(actual)) => expected == actual,
            (PatternKind::Tuple(patterns), Value::Tuple(values))
                if patterns.len() == values.len() =>
            {
                for (pattern, value) in patterns.iter().zip(values) {
                    if !self.collect_pattern_bindings(pattern, value, bindings)? {
                        return Ok(false);
                    }
                }
                true
            }
            (PatternKind::List(patterns), Value::List(values))
                if patterns.len() == values.len() =>
            {
                for (pattern, value) in patterns.iter().zip(values) {
                    if !self.collect_pattern_bindings(pattern, value, bindings)? {
                        return Ok(false);
                    }
                }
                true
            }
            (PatternKind::List(patterns), Value::MutableList(values)) => {
                let values = values.borrow();
                if patterns.len() != values.len() {
                    false
                } else {
                    for (pattern, value) in patterns.iter().zip(values.iter()) {
                        if !self.collect_pattern_bindings(pattern, value, bindings)? {
                            return Ok(false);
                        }
                    }
                    true
                }
            }
            (PatternKind::Cons(head, tail), Value::List(values)) if !values.is_empty() => {
                if !self.collect_pattern_bindings(head, &values[0], bindings)? {
                    false
                } else {
                    let tail_values = &values[1..];
                    self.reserve_elements(tail_values.len(), pattern.span)?;
                    self.reserve_cloned_values_payload(tail_values, pattern.span)?;
                    let tail_value = Value::List(tail_values.to_vec());
                    self.collect_pattern_bindings(tail, &tail_value, bindings)?
                }
            }
            (PatternKind::Cons(head, tail), Value::MutableList(values)) => {
                let values = values.borrow();
                if values.is_empty() {
                    false
                } else if !self.collect_pattern_bindings(head, &values[0], bindings)? {
                    false
                } else {
                    let tail_values = &values[1..];
                    self.reserve_elements(tail_values.len(), pattern.span)?;
                    self.reserve_cloned_values_payload(tail_values, pattern.span)?;
                    let tail_value = Value::List(tail_values.to_vec());
                    self.collect_pattern_bindings(tail, &tail_value, bindings)?
                }
            }
            (PatternKind::Constructor { name, fields }, Value::Object(object)) => {
                let object = object.borrow();
                if &object.class_name != name {
                    false
                } else if let Some(field_names) = self.classes.get(name).map(|declaration| {
                    declaration
                        .fields
                        .iter()
                        .filter(|field| field.constructor_parameter)
                        .map(|field| field.name.clone())
                        .collect::<Vec<_>>()
                }) {
                    if fields.len() != field_names.len() {
                        false
                    } else {
                        for (pattern, field_name) in fields.iter().zip(field_names) {
                            let Some(value) = object.fields.get(&field_name) else {
                                return Ok(false);
                            };
                            if !self.collect_pattern_bindings(pattern, value, bindings)? {
                                return Ok(false);
                            }
                        }
                        true
                    }
                } else {
                    false
                }
            }
            _ => false,
        };
        Ok(matches)
    }

    fn assign_target(&mut self, target: &Expr, value: Value) -> RuntimeResult<()> {
        let value = self.coerce_to_node(value, target.id, target.span)?;
        match &target.kind {
            ExprKind::Identifier(name) => {
                let Some(binding) = self.lookup_assignment_target(name, target.span)? else {
                    return Err(vec![self.error(
                        format!("identificador '{name}' não foi declarado"),
                        target.span,
                    )]);
                };
                if let Value::FieldReference(object, field) = binding.value {
                    if !binding.mutable {
                        return Err(vec![
                            self.error(format!("atributo '{field}' é imutável"), target.span),
                        ]);
                    }
                    object.borrow_mut().fields.insert(field, value);
                    return Ok(());
                }
                Environment::assign(&self.environment, name, value)
                    .map_err(|message| vec![self.error(message, target.span)])
            }
            ExprKind::Tuple(targets) => {
                let values = match value {
                    Value::Tuple(values) if values.len() == targets.len() => values,
                    Value::Tuple(_) => {
                        return Err(vec![self.error(
                            "quantidades diferentes na atribuição paralela",
                            target.span,
                        )]);
                    }
                    value => vec![value; targets.len()],
                };
                for (target, value) in targets.iter().zip(values) {
                    self.assign_target(target, value)?;
                }
                Ok(())
            }
            ExprKind::Member { receiver, name } => {
                let receiver_value = self.evaluate_expression(receiver)?;
                if let Value::TypeName(owner) = &receiver_value
                    && owner == "JerimumModule:Jogo"
                {
                    match (name.as_str(), value) {
                        ("titulo", Value::Text(title)) => self.jerimum_game_title = title,
                        ("largura", Value::Integer(width)) => self.jerimum_game_width = width,
                        ("altura", Value::Integer(height)) => self.jerimum_game_height = height,
                        ("fps", Value::Integer(fps)) => self.jerimum_game_fps = fps,
                        _ => {
                            return Err(vec![self.error(
                                format!("atributo '{name}' não pode receber esse valor"),
                                target.span,
                            )]);
                        }
                    }
                    return Ok(());
                }
                let Value::Object(object) = receiver_value else {
                    return Err(vec![self.error(
                        "somente atributos de objetos podem receber atribuição",
                        target.span,
                    )]);
                };
                let class_name = object.borrow().class_name.clone();
                let mutable = self
                    .classes
                    .get(&class_name)
                    .and_then(|declaration| {
                        declaration.fields.iter().find(|field| field.name == *name)
                    })
                    .is_some_and(|field| field.mutable);
                if !mutable {
                    return Err(vec![
                        self.error(format!("atributo '{name}' é imutável"), target.span),
                    ]);
                }
                object.borrow_mut().fields.insert(name.clone(), value);
                Ok(())
            }
            ExprKind::Index { receiver, indices } => {
                if indices.len() != 1 {
                    return Err(vec![
                        self.error("um acesso aceita exatamente um índice", target.span),
                    ]);
                }
                let current = self.evaluate_expression(receiver)?;
                let index_value = self.evaluate_expression(&indices[0])?;
                let index = self.expect_integer(&index_value, indices[0].span)?;
                if index <= 0 {
                    return Err(vec![self.error("os índices começam em 1", indices[0].span)]);
                }
                match current {
                    Value::List(mut values) => {
                        let Some(slot) = values.get_mut(index as usize - 1) else {
                            return Err(vec![self.error("índice fora dos limites", target.span)]);
                        };
                        *slot = value;
                        self.assign_target(receiver, Value::List(values))
                    }
                    Value::MutableList(values) => {
                        let mut values = values.borrow_mut();
                        let Some(slot) = values.get_mut(index as usize - 1) else {
                            return Err(vec![self.error("índice fora dos limites", target.span)]);
                        };
                        *slot = value;
                        Ok(())
                    }
                    other => Err(vec![self.error(
                        format!("{} não permite atribuição por índice", other.display()),
                        target.span,
                    )]),
                }
            }
            _ => Err(vec![self.error("alvo de atribuição inválido", target.span)]),
        }
    }

    fn begin_statement(&mut self, span: SourceSpan) -> RuntimeResult<()> {
        self.consume_step(span)?;
        if !self.debugging && !self.stepping {
            return Ok(());
        }
        let environment = self.environment.clone();
        let values =
            Environment::visible_values_with(&environment, |value| self.copy_value(value, span))?;
        let variables = values
            .into_iter()
            .map(|(name, value)| {
                Ok(VariableSnapshot {
                    name,
                    value: self.resolve_field_reference(value, span)?.display(),
                })
            })
            .collect::<RuntimeResult<Vec<_>>>()?;
        let event = ExecutionEvent {
            location: span.start,
            variables,
            pause_reason: Some(self.pause_reason),
        };
        match self
            .io
            .on_execution_event(&event)
            .map_err(|message| vec![self.error(message, span)])?
        {
            ControlAction::Continue => {
                self.debugging = false;
                self.stepping = false;
            }
            ControlAction::Step => {
                self.debugging = false;
                self.stepping = true;
                self.pause_reason = PauseReason::Step;
            }
            ControlAction::Stop => {
                return Err(vec![
                    self.error("execução interrompida pelo depurador", span),
                ]);
            }
        }
        Ok(())
    }

    fn consume_step(&mut self, span: SourceSpan) -> RuntimeResult<()> {
        self.consume_work(1, span)
    }

    fn consume_work(&mut self, steps: u64, span: SourceSpan) -> RuntimeResult<()> {
        if self.io.should_stop() {
            return Err(vec![self.error("execução interrompida", span)]);
        }
        self.steps = self.steps.saturating_add(steps);
        if self.steps > self.options.max_steps {
            return Err(vec![self.error("limite de passos excedido", span)]);
        }
        Ok(())
    }

    fn reserve_elements(&mut self, count: usize, span: SourceSpan) -> RuntimeResult<()> {
        let elements = self
            .allocated_elements
            .checked_add(count)
            .ok_or_else(|| vec![self.error("limite de elementos excedido", span)])?;
        if elements > self.options.max_collection_elements {
            return Err(vec![self.error("limite de elementos excedido", span)]);
        }
        let bytes = count
            .checked_mul(std::mem::size_of::<Value>())
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        self.reserve_collection_bytes(bytes, span)?;
        self.allocated_elements = elements;
        Ok(())
    }

    fn reserve_collection_bytes(&mut self, bytes: usize, span: SourceSpan) -> RuntimeResult<()> {
        let allocated = self
            .allocated_collection_bytes
            .checked_add(bytes)
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        if allocated > self.options.max_collection_bytes {
            return Err(vec![
                self.error("limite de memória de coleções excedido", span),
            ]);
        }
        self.allocated_collection_bytes = allocated;
        Ok(())
    }

    fn reserve_value_payload(&mut self, value: &Value, span: SourceSpan) -> RuntimeResult<()> {
        let bytes = value_direct_payload_bytes(value);
        self.reserve_collection_bytes(bytes, span)
    }

    fn reserve_values_payload(&mut self, values: &[Value], span: SourceSpan) -> RuntimeResult<()> {
        let bytes = values.iter().try_fold(0usize, |total, value| {
            total.checked_add(value_direct_payload_bytes(value))
        });
        let bytes = bytes
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        self.reserve_collection_bytes(bytes, span)
    }

    fn reserve_cloned_value_payload(
        &mut self,
        value: &Value,
        copies: usize,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        let bytes = value_clone_bytes(value)
            .and_then(|bytes| bytes.checked_mul(copies))
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        let elements = value_clone_elements(value)
            .and_then(|elements| elements.checked_mul(copies))
            .ok_or_else(|| vec![self.error("limite de elementos excedido", span)])?;
        self.reserve_elements(elements, span)?;
        self.reserve_collection_bytes(bytes, span)
    }

    fn reserve_cloned_values_payload(
        &mut self,
        values: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        let bytes = values.iter().try_fold(0usize, |total, value| {
            total.checked_add(value_clone_bytes(value)?)
        });
        let bytes = bytes
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        let elements = values.iter().try_fold(0usize, |total, value| {
            total.checked_add(value_clone_elements(value)?)
        });
        let elements =
            elements.ok_or_else(|| vec![self.error("limite de elementos excedido", span)])?;
        self.reserve_elements(elements, span)?;
        self.reserve_collection_bytes(bytes, span)
    }

    fn reserve_value_vec_copy(&mut self, values: &[Value], span: SourceSpan) -> RuntimeResult<()> {
        self.reserve_elements(values.len(), span)?;
        self.reserve_cloned_values_payload(values, span)
    }

    fn copy_value(&mut self, value: &Value, span: SourceSpan) -> RuntimeResult<Value> {
        self.reserve_cloned_value_payload(value, 1, span)?;
        Ok(value.clone())
    }

    fn copy_value_vec(&mut self, values: &[Value], span: SourceSpan) -> RuntimeResult<Vec<Value>> {
        self.reserve_value_vec_copy(values, span)?;
        Ok(values.to_vec())
    }

    fn lookup_binding(&mut self, name: &str, span: SourceSpan) -> RuntimeResult<Option<Binding>> {
        let environment = self.environment.clone();
        Environment::lookup_with(&environment, name, |binding| {
            self.reserve_cloned_value_payload(&binding.value, 1, span)?;
            Ok(binding.clone())
        })
    }

    fn lookup_assignment_target(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Option<Binding>> {
        let environment = self.environment.clone();
        Environment::lookup_with(&environment, name, |binding| {
            let value = if matches!(binding.value, Value::FieldReference(_, _)) {
                self.reserve_cloned_value_payload(&binding.value, 1, span)?;
                binding.value.clone()
            } else {
                Value::Nothing
            };
            Ok(Binding {
                value,
                mutable: binding.mutable,
            })
        })
    }

    fn copy_list_values(&mut self, value: &Value, span: SourceSpan) -> RuntimeResult<Vec<Value>> {
        match value {
            Value::List(values) => self.copy_value_vec(values, span),
            Value::MutableList(values) => {
                let values = values.borrow();
                self.copy_value_vec(&values, span)
            }
            _ => Ok(Vec::new()),
        }
    }

    fn write_output(&mut self, text: &str, span: SourceSpan) -> RuntimeResult<()> {
        self.output_bytes = self.output_bytes.saturating_add(text.len());
        if self.output_bytes > self.options.max_output_bytes {
            return Err(vec![self.error("limite de saída excedido", span)]);
        }
        self.io.write(text);
        Ok(())
    }

    fn read_scalar(&mut self, data_type: DataType, span: SourceSpan) -> RuntimeResult<Value> {
        if matches!(data_type, DataType::Integer | DataType::Real) {
            let token = self.read_input_token(data_type, span)?;
            return self.parse_input_value(data_type, &token, span);
        }
        let line = self.read_line(data_type, span)?;
        self.parse_input_value(data_type, &line, span)
    }

    fn read_input_token(&mut self, data_type: DataType, span: SourceSpan) -> RuntimeResult<String> {
        while self.pending_input_tokens.is_empty() {
            let line = self.read_line(data_type, span)?;
            self.pending_input_tokens
                .extend(line.split_whitespace().map(str::to_owned));
        }
        Ok(self.pending_input_tokens.pop_front().unwrap())
    }

    fn read_line(&mut self, data_type: DataType, span: SourceSpan) -> RuntimeResult<String> {
        if self.io.should_stop() {
            return Err(vec![self.error("execução interrompida", span)]);
        }
        let prompt = InputPrompt {
            data_type,
            source: span.start,
        };
        let line = match self.io.read_line(&prompt) {
            Ok(line) => line,
            Err(message) => {
                self.eof = true;
                return Err(vec![self.error(message, span)]);
            }
        };
        let line = line.trim_end_matches(['\r', '\n']).to_owned();
        self.check_string_size(line.len(), span)?;
        Ok(line)
    }

    fn expect_integer(&self, value: &Value, span: SourceSpan) -> RuntimeResult<i32> {
        if let Value::Integer(value) = value {
            Ok(*value)
        } else {
            Err(vec![self.error("esperava um Inteiro", span)])
        }
    }

    fn expect_logical(&self, value: Value, span: SourceSpan) -> RuntimeResult<bool> {
        if let Value::Logical(value) = value {
            Ok(value)
        } else {
            Err(vec![self.error("esperava um Lógico", span)])
        }
    }

    fn resolve_field_reference(&mut self, value: Value, span: SourceSpan) -> RuntimeResult<Value> {
        if let Value::FieldReference(object, field) = value {
            let object = object.borrow();
            if let Some(value) = object.fields.get(&field) {
                self.copy_value(value, span)
            } else {
                Ok(Value::Nothing)
            }
        } else {
            Ok(value)
        }
    }

    fn error(&self, message: impl Into<String>, span: SourceSpan) -> Diagnostic {
        Diagnostic::new(DiagnosticKind::Runtime, message, span)
    }
}
