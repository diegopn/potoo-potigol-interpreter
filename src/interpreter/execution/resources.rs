use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn begin_statement(
        &mut self,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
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

    pub(in crate::interpreter) fn consume_step(&mut self, span: SourceSpan) -> RuntimeResult<()> {
        self.consume_work(1, span)
    }

    pub(in crate::interpreter) fn consume_work(
        &mut self,
        steps: u64,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        if self.io.should_stop() {
            return Err(vec![self.error("execução interrompida", span)]);
        }
        self.steps = self.steps.saturating_add(steps);
        if self.steps > self.options.max_steps {
            return Err(vec![self.error("limite de passos excedido", span)]);
        }
        Ok(())
    }

    pub(in crate::interpreter) fn reserve_elements(
        &mut self,
        count: usize,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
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

    pub(in crate::interpreter) fn reserve_collection_bytes(
        &mut self,
        bytes: usize,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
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

    pub(in crate::interpreter) fn reserve_value_payload(
        &mut self,
        value: &Value,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        let bytes = value_direct_payload_bytes(value);
        self.reserve_collection_bytes(bytes, span)
    }

    pub(in crate::interpreter) fn reserve_values_payload(
        &mut self,
        values: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        let bytes = values.iter().try_fold(0usize, |total, value| {
            total.checked_add(value_direct_payload_bytes(value))
        });
        let bytes = bytes
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        self.reserve_collection_bytes(bytes, span)
    }

    pub(in crate::interpreter) fn reserve_cloned_value_payload(
        &mut self,
        value: &Value,
        copies: usize,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        // These values have no cloned collection payload or elements.
        if matches!(
            value,
            Value::Integer(_)
                | Value::Real(_)
                | Value::Character(_)
                | Value::Logical(_)
                | Value::Nothing
                | Value::Option(None)
                | Value::MutableList(_)
                | Value::Function(_)
                | Value::Object(_)
                | Value::JerimumObject(_)
        ) {
            return Ok(());
        }
        let bytes = value_clone_bytes(value)
            .and_then(|bytes| bytes.checked_mul(copies))
            .ok_or_else(|| vec![self.error("limite de memória de coleções excedido", span)])?;
        let elements = value_clone_elements(value)
            .and_then(|elements| elements.checked_mul(copies))
            .ok_or_else(|| vec![self.error("limite de elementos excedido", span)])?;
        self.reserve_elements(elements, span)?;
        self.reserve_collection_bytes(bytes, span)
    }

    pub(in crate::interpreter) fn reserve_cloned_values_payload(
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

    pub(in crate::interpreter) fn reserve_value_vec_copy(
        &mut self,
        values: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        self.reserve_elements(values.len(), span)?;
        self.reserve_cloned_values_payload(values, span)
    }

    pub(in crate::interpreter) fn copy_value(
        &mut self,
        value: &Value,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        self.reserve_cloned_value_payload(value, 1, span)?;
        Ok(value.clone())
    }

    pub(in crate::interpreter) fn copy_value_vec(
        &mut self,
        values: &[Value],
        span: SourceSpan,
    ) -> RuntimeResult<Vec<Value>> {
        self.reserve_value_vec_copy(values, span)?;
        Ok(values.to_vec())
    }

    pub(in crate::interpreter) fn lookup_binding(
        &mut self,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Option<Binding>> {
        let environment = self.environment.clone();
        Environment::lookup_with(&environment, name, |binding| {
            self.reserve_cloned_value_payload(&binding.value, 1, span)?;
            Ok(binding.clone())
        })
    }

    pub(in crate::interpreter) fn lookup_assignment_target(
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

    pub(in crate::interpreter) fn copy_list_values(
        &mut self,
        value: &Value,
        span: SourceSpan,
    ) -> RuntimeResult<Vec<Value>> {
        match value {
            Value::List(values) => self.copy_value_vec(values, span),
            Value::MutableList(values) => {
                let values = values.borrow();
                self.copy_value_vec(&values, span)
            }
            _ => Ok(Vec::new()),
        }
    }
}
