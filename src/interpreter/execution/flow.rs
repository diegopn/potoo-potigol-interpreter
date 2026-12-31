use super::*;

pub(in crate::interpreter) enum GeneratorValues {
    Values(std::vec::IntoIter<Value>),
    Range {
        next: Option<i32>,
        end: i32,
        step: i32,
    },
}

impl From<Vec<Value>> for GeneratorValues {
    fn from(values: Vec<Value>) -> Self {
        Self::Values(values.into_iter())
    }
}

impl Iterator for GeneratorValues {
    type Item = Value;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Values(values) => values.next(),
            Self::Range { next, end, step } => {
                let current = (*next)?;
                if (*step > 0 && current > *end) || (*step < 0 && current < *end) {
                    *next = None;
                    return None;
                }
                *next = current.checked_add(*step);
                Some(Value::Integer(current))
            }
        }
    }
}

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn new(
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

    pub(in crate::interpreter) fn execute_program(
        &mut self,
        program: &Program,
    ) -> RuntimeResult<()> {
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

    pub(in crate::interpreter) fn predeclare(&mut self, statements: &[Stmt]) -> RuntimeResult<()> {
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

    pub(in crate::interpreter) fn execute_block(&mut self, block: &Block) -> RuntimeResult<Flow> {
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

    pub(in crate::interpreter) fn with_child_environment<T>(
        &mut self,
        action: impl FnOnce(&mut Self) -> RuntimeResult<T>,
    ) -> RuntimeResult<T> {
        let child = Environment::child(self.environment.clone());
        let previous = std::mem::replace(&mut self.environment, child);
        let result = action(self);
        self.environment = previous;
        result
    }

    pub(in crate::interpreter) fn with_environment<T>(
        &mut self,
        environment: EnvironmentRef,
        action: impl FnOnce(&mut Self) -> RuntimeResult<T>,
    ) -> RuntimeResult<T> {
        let previous = std::mem::replace(&mut self.environment, environment);
        let result = action(self);
        self.environment = previous;
        result
    }

    pub(in crate::interpreter) fn execute_statement(
        &mut self,
        statement: &Stmt,
    ) -> RuntimeResult<Flow> {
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

    pub(in crate::interpreter) fn execute_generators(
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

    pub(in crate::interpreter) fn generator_values(
        &mut self,
        generator: &ForGenerator,
    ) -> RuntimeResult<GeneratorValues> {
        match &generator.source {
            ForSource::Iterable(expression) => {
                let iterable = self.evaluate_expression(expression)?;
                if self.pending_return.is_some() {
                    return Ok(Vec::new().into());
                }
                match iterable {
                    Value::List(values) => Ok(values.into()),
                    Value::MutableList(values) => {
                        let values = values.borrow();
                        self.copy_value_vec(&values, expression.span)
                            .map(Into::into)
                    }
                    Value::Tuple(values) => Ok(values.into()),
                    Value::Text(value) => {
                        let units = utf16_units(&value);
                        self.reserve_elements(units.len(), expression.span)?;
                        Ok(units
                            .into_iter()
                            .map(Value::Character)
                            .collect::<Vec<_>>()
                            .into())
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
                    return Ok(Vec::new().into());
                }
                let start_value = self.expect_integer(&start_expression, start.span)?;
                let end_expression = self.evaluate_expression(end)?;
                if self.pending_return.is_some() {
                    return Ok(Vec::new().into());
                }
                let end_value = self.expect_integer(&end_expression, end.span)?;
                let step_value = if let Some(step) = step {
                    let step_expression = self.evaluate_expression(step)?;
                    if self.pending_return.is_some() {
                        return Ok(Vec::new().into());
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
                let count = if (step_value > 0 && start_value <= end_value)
                    || (step_value < 0 && start_value >= end_value)
                {
                    (i64::from(end_value) - i64::from(start_value)).unsigned_abs()
                        / i64::from(step_value).unsigned_abs()
                        + 1
                } else {
                    0
                };
                // Check both limits before the body, retaining the first limit's diagnostic.
                let count = usize::try_from(count).unwrap_or(usize::MAX);
                let available = self
                    .options
                    .max_collection_elements
                    .saturating_sub(self.allocated_elements)
                    .min(
                        self.options
                            .max_collection_bytes
                            .saturating_sub(self.allocated_collection_bytes)
                            / std::mem::size_of::<Value>(),
                    );
                self.reserve_elements(count.min(available), generator.span)?;
                if count > available {
                    self.reserve_elements(1, generator.span)?;
                }
                Ok(GeneratorValues::Range {
                    next: Some(start_value),
                    end: end_value,
                    step: step_value,
                })
            }
        }
    }
}
