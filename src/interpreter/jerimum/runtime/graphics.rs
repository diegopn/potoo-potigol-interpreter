use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn enqueue_jerimum_drawing(
        &mut self,
        z: i32,
        color: Option<Value>,
        function: &str,
        arguments: Vec<JerimumValue>,
    ) {
        self.jerimum_drawings
            .entry(z)
            .or_default()
            .push(JerimumDrawItem::Command(JerimumDrawCommand {
                color,
                function: function.to_owned(),
                arguments,
            }));
    }

    pub(in crate::interpreter) fn flush_jerimum_drawings(
        &mut self,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        let context = Value::JerimumObject(Rc::new(RefCell::new(JerimumObject::GraphicsContext {
            red: 0,
            green: 0,
            blue: 0,
            active: true,
        })));
        let result = self.flush_jerimum_drawings_with_context(context.clone(), span);
        if let Value::JerimumObject(object) = context
            && let JerimumObject::GraphicsContext { active, .. } = &mut *object.borrow_mut()
        {
            *active = false;
        }
        result
    }

    pub(in crate::interpreter) fn flush_jerimum_drawings_with_context(
        &mut self,
        context: Value,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        let drawings = std::mem::take(&mut self.jerimum_drawings);
        for items in drawings.into_values() {
            for item in items.iter().rev() {
                match item {
                    JerimumDrawItem::Callback(callback) => {
                        let result = self.apply(callback.clone(), vec![context.clone()], span);
                        result?;
                    }
                    JerimumDrawItem::Command(command) => {
                        if let Some(color) = &command.color {
                            let packed = jerimum_color_value(color, span)
                                .ok_or_else(|| vec![self.error("valor Cor inválido", span)])?;
                            self.jerimum_graphics(
                                "definir_cor",
                                vec![JerimumValue::Integer(packed)],
                                span,
                            )?;
                        }
                        self.jerimum_graphics(&command.function, command.arguments.clone(), span)?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(in crate::interpreter) fn jerimum_request_value(
        &mut self,
        request: JerimumRequest,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let value = self
            .io
            .jerimum_request(request)
            .map_err(|message| vec![self.error(message, span)])?;
        self.jerimum_value(value, span)
    }

    pub(in crate::interpreter) fn jerimum_value(
        &mut self,
        value: JerimumValue,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match value {
            JerimumValue::Null => Ok(Value::Nothing),
            JerimumValue::Integer(value) => i32::try_from(value)
                .map(Value::Integer)
                .map_err(|_| vec![self.error("inteiro Jerimum excede 32 bits", span)]),
            JerimumValue::Real(value) => Ok(Value::Real(value)),
            JerimumValue::Logical(value) => Ok(Value::Logical(value)),
            JerimumValue::String(value) => {
                self.check_string_size(value.len(), span)?;
                Ok(Value::Text(value))
            }
            JerimumValue::Array(values) => {
                self.reserve_elements(values.len(), span)?;
                let values = values
                    .into_iter()
                    .map(|value| self.jerimum_value(value, span))
                    .collect::<RuntimeResult<Vec<_>>>()?;
                Ok(Value::List(values))
            }
        }
    }

    pub(in crate::interpreter) fn jerimum_host_integer(
        &mut self,
        request: JerimumRequest,
        span: SourceSpan,
    ) -> RuntimeResult<i64> {
        match self
            .io
            .jerimum_request(request)
            .map_err(|message| vec![self.error(message, span)])?
        {
            JerimumValue::Integer(value) => Ok(value),
            _ => Err(vec![
                self.error("resposta inteira inválida do host Jerimum", span),
            ]),
        }
    }

    pub(in crate::interpreter) fn jerimum_request_logical(
        &mut self,
        request: JerimumRequest,
        span: SourceSpan,
    ) -> RuntimeResult<bool> {
        match self
            .io
            .jerimum_request(request)
            .map_err(|message| vec![self.error(message, span)])?
        {
            JerimumValue::Logical(value) => Ok(value),
            _ => Err(vec![
                self.error("resposta lógica inválida do host Jerimum", span),
            ]),
        }
    }

    pub(in crate::interpreter) fn jerimum_graphics(
        &mut self,
        function: &str,
        arguments: Vec<JerimumValue>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        self.jerimum_request_value(
            JerimumRequest::Graphics {
                function: function.to_owned(),
                arguments,
            },
            span,
        )
    }

    pub(in crate::interpreter) fn jerimum_graphics_integer(
        &mut self,
        function: &str,
        arguments: Vec<JerimumValue>,
        span: SourceSpan,
    ) -> RuntimeResult<i64> {
        self.jerimum_host_integer(
            JerimumRequest::Graphics {
                function: function.to_owned(),
                arguments,
            },
            span,
        )
    }
}
