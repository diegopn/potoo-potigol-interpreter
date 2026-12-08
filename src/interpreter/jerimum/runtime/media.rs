use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn call_jerimum_audio_object(
        &mut self,
        handle: i64,
        music: bool,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let host_call = match (music, name, arguments.as_slice()) {
            (false, "toque", []) => (
                "reproduzir_som",
                vec![JerimumValue::Integer(handle), JerimumValue::Logical(false)],
            ),
            (false, "pare", []) => ("pausar_som", vec![JerimumValue::Integer(handle)]),
            (true, "pare", []) => ("interromper_som", vec![JerimumValue::Integer(handle)]),
            (true, "toque", []) => (
                "reproduzir_som",
                vec![JerimumValue::Integer(handle), JerimumValue::Logical(true)],
            ),
            (true, "toque", [Value::Logical(looped)]) => (
                "reproduzir_som",
                vec![
                    JerimumValue::Integer(handle),
                    JerimumValue::Logical(*looped),
                ],
            ),
            (true, "pause", []) => ("pausar_som", vec![JerimumValue::Integer(handle)]),
            (true, "continue", []) => ("continuar_som", vec![JerimumValue::Integer(handle)]),
            (true, "feche", []) => ("liberar_som", vec![JerimumValue::Integer(handle)]),
            (false, "tocando", []) | (true, "tocando", []) => {
                ("som_tocando", vec![JerimumValue::Integer(handle)])
            }
            (true, "pausado", []) => ("musica_pausada", vec![JerimumValue::Integer(handle)]),
            _ => {
                return Err(vec![self.error(
                    format!(
                        "chamada inválida para {}.{name}",
                        if music { "Musica" } else { "Som" }
                    ),
                    span,
                )]);
            }
        };
        let result = self.jerimum_request_value(
            JerimumRequest::Audio {
                function: host_call.0.to_owned(),
                arguments: host_call.1,
            },
            span,
        )?;
        if matches!(host_call.0, "som_tocando" | "musica_pausada") {
            Ok(result)
        } else {
            Ok(Value::Nothing)
        }
    }

    pub(in crate::interpreter) fn call_jerimum_game(
        &mut self,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if arguments.len() > 6 {
            return Err(vec![
                self.error("Jogo.iniciar recebe até seis argumentos", span),
            ]);
        }
        let title = match arguments.first() {
            Some(Value::Text(value)) => value.clone(),
            Some(_) => return Err(vec![self.error("o título do jogo deve ser Texto", span)]),
            None => "Potigol com Jerimum".to_owned(),
        };
        let width = match arguments.get(1) {
            Some(value) => self.expect_integer(value, span)?,
            None => 640,
        };
        let height = match arguments.get(2) {
            Some(value) => self.expect_integer(value, span)?,
            None => 480,
        };
        let fps = match arguments.get(5) {
            Some(value) => self.expect_integer(value, span)?,
            None => 60,
        };
        if fps <= 0 {
            return Err(vec![
                self.error("a taxa de quadros deve ser positiva", span),
            ]);
        }
        let update = arguments.get(3).cloned();
        let draw = arguments.get(4).cloned();
        self.jerimum_game_title = title.clone();
        self.jerimum_game_width = width;
        self.jerimum_game_height = height;
        self.jerimum_game_fps = fps;
        self.jerimum_start_window(&title, width, height, span)?;
        let frame_duration = std::time::Duration::from_secs_f64(1.0 / fps as f64);
        loop {
            if self.io.should_stop() {
                break;
            }
            self.consume_step(span)?;
            if !self.jerimum_request_logical(JerimumRequest::WindowIsOpen, span)? {
                break;
            }
            if let Some(update) = &update {
                self.apply(update.clone(), Vec::new(), span)?;
            }
            let black = i64::from(u32::from_be_bytes([255, 0, 0, 0]) as i32);
            self.jerimum_graphics("definir_cor", vec![JerimumValue::Integer(black)], span)?;
            self.jerimum_graphics("limpar", Vec::new(), span)?;
            self.flush_jerimum_drawings(span)?;
            self.jerimum_graphics("renderizar", Vec::new(), span)?;
            if let Some(draw) = &draw {
                self.apply(draw.clone(), Vec::new(), span)?;
            }
            if self.stepping {
                self.jerimum_graphics("definir_cor", vec![JerimumValue::Integer(black)], span)?;
                self.jerimum_graphics("limpar", Vec::new(), span)?;
                self.flush_jerimum_drawings(span)?;
                self.jerimum_graphics("renderizar", Vec::new(), span)?;
                break;
            }
            self.io
                .wait(frame_duration)
                .map_err(|message| vec![self.error(message, span)])?;
        }
        self.jerimum_drawings.clear();
        Ok(Value::Nothing)
    }
}
