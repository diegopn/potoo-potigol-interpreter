use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn call_jerimum_constructor(
        &mut self,
        name: &str,
        expressions: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Option<Value>> {
        let Some(kind) = crate::jerimum::constructor_name(name) else {
            return Ok(None);
        };
        let arguments = expressions
            .iter()
            .map(|expression| self.evaluate_argument(expression))
            .collect::<RuntimeResult<Vec<_>>>()?;
        let object = match kind {
            "Cor" => {
                let [red, green, blue] = arguments.as_slice() else {
                    return Err(vec![self.error("Cor recebe vermelho, verde e azul", span)]);
                };
                let red = self.expect_integer(red, span)?;
                let green = self.expect_integer(green, span)?;
                let blue = self.expect_integer(blue, span)?;
                if [red, green, blue]
                    .iter()
                    .any(|channel| !(0..=255).contains(channel))
                {
                    return Err(vec![
                        self.error("cada canal de cor deve estar entre 0 e 255", span),
                    ]);
                }
                JerimumObject::Color { red, green, blue }
            }
            "Imagem" => {
                let [Value::Text(path)] = arguments.as_slice() else {
                    return Err(vec![
                        self.error("Imagem recebe um caminho de arquivo", span),
                    ]);
                };
                return self.load_jerimum_image(path, span).map(Some);
            }
            "Animacao" => {
                let [Value::Integer(speed), images] = arguments.as_slice() else {
                    return Err(vec![
                        self.error("Animacao recebe velocidade e lista de imagens", span),
                    ]);
                };
                if *speed <= 0 {
                    return Err(vec![
                        self.error("a velocidade da animação deve ser positiva", span),
                    ]);
                }
                let images = self.copy_list_values(images, span)?;
                if images.is_empty()
                    || images.iter().any(|image| {
                        !matches!(image, Value::JerimumObject(object) if matches!(&*object.borrow(), JerimumObject::Image { .. }))
                    })
                {
                    return Err(vec![self.error("Animacao precisa de uma lista não vazia de imagens", span)]);
                }
                JerimumObject::Animation {
                    speed: *speed,
                    images,
                    started: std::time::Instant::now(),
                }
            }
            "Fonte" => {
                let [Value::Integer(size)] = arguments.as_slice() else {
                    return Err(vec![self.error("Fonte recebe um tamanho inteiro", span)]);
                };
                if !(1..=512).contains(size) {
                    return Err(vec![
                        self.error("o tamanho da fonte deve estar entre 1 e 512", span),
                    ]);
                }
                JerimumObject::Font { size: *size }
            }
            "Som" | "Musica" => {
                let [Value::Text(path)] = arguments.as_slice() else {
                    return Err(vec![
                        self.error("o áudio recebe um caminho de arquivo", span),
                    ]);
                };
                let handle = self.jerimum_host_integer(
                    JerimumRequest::Audio {
                        function: if kind == "Musica" {
                            "carregar_musica".to_owned()
                        } else {
                            "carregar_som".to_owned()
                        },
                        arguments: vec![JerimumValue::String(path.clone())],
                    },
                    span,
                )?;
                JerimumObject::Sound {
                    path: path.clone(),
                    handle,
                    music: kind == "Musica",
                }
            }
            "Tela" => {
                let [
                    Value::Text(title),
                    Value::Integer(width),
                    Value::Integer(height),
                ] = arguments.as_slice()
                else {
                    return Err(vec![
                        self.error("Tela recebe título, largura e altura", span),
                    ]);
                };
                self.jerimum_start_window(title, *width, *height, span)?;
                let id = self.jerimum_next_screen_id;
                self.jerimum_next_screen_id = id
                    .checked_add(1)
                    .ok_or_else(|| vec![self.error("limite de telas Jerimum excedido", span)])?;
                JerimumObject::Screen {
                    id,
                    title: title.clone(),
                    width: *width,
                    height: *height,
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(Value::JerimumObject(Rc::new(RefCell::new(object)))))
    }
}
