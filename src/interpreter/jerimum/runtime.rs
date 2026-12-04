impl<'a> Interpreter<'a> {
    fn call_jerimum_constructor(
        &mut self,
        name: &str,
        expressions: &[Expr],
        span: SourceSpan,
    ) -> RuntimeResult<Option<Value>> {
        let Some(kind) = jerimum::constructor_name(name) else {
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

    fn call_jerimum_member(
        &mut self,
        owner: &str,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if owner == "JerimumModule:Jogo" {
            return match name {
                "distância" | "distancia" => {
                    let [x1, y1, x2, y2] = arguments.as_slice() else {
                        return Err(vec![
                            self.error("distância recebe quatro coordenadas", span),
                        ]);
                    };
                    let number = |value| {
                        numeric_f64(value)
                            .ok_or_else(|| vec![self.error("esperava um número", span)])
                    };
                    let x1 = number(x1)?;
                    let y1 = number(y1)?;
                    let x2 = number(x2)?;
                    let y2 = number(y2)?;
                    Ok(Value::Real(((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt()))
                }
                "projeção_X" | "projecao_X" | "projeçao_X" | "projecão_X" | "projeção_Y"
                | "projecao_Y" | "projeçao_Y" | "projecão_Y" => {
                    let [angle, magnitude] = arguments.as_slice() else {
                        return Err(vec![self.error("projeção recebe ângulo e valor", span)]);
                    };
                    let angle = numeric_f64(angle)
                        .ok_or_else(|| vec![self.error("esperava um ângulo numérico", span)])?;
                    let magnitude = numeric_f64(magnitude)
                        .ok_or_else(|| vec![self.error("esperava um valor numérico", span)])?;
                    let radians = angle.to_radians();
                    if name.ends_with('X') {
                        Ok(Value::Real(radians.sin() * magnitude))
                    } else {
                        Ok(Value::Real(-radians.cos() * magnitude))
                    }
                }
                "iniciar" => self.call_jerimum_game(arguments, span),
                _ => {
                    Err(vec![self.error(
                        format!("membro Jerimum desconhecido: '{name}'"),
                        span,
                    )])
                }
            };
        }
        if owner == "JerimumModule:Arquivo" && name == "leia" {
            let [Value::Text(path)] = arguments.as_slice() else {
                return Err(vec![self.error("Arquivo.leia recebe um caminho", span)]);
            };
            return self
                .jerimum_request_value(JerimumRequest::ReadFileLines { path: path.clone() }, span);
        }
        if matches!(owner, "JerimumModule:Imagem" | "JerimumType:Imagem") && name == "fatie" {
            let [
                Value::Text(path),
                Value::Integer(width),
                Value::Integer(height),
            ] = arguments.as_slice()
            else {
                return Err(vec![
                    self.error("Imagem.fatie recebe caminho, largura e altura", span),
                ]);
            };
            let image = self.load_jerimum_image(path, span)?;
            return self.slice_jerimum_image(&image, *width, *height, span);
        }
        if owner == "JerimumModule:Desenho" && name == "incluir" {
            let [Value::Integer(z), callback] = arguments.as_slice() else {
                return Err(vec![
                    self.error("Desenho.incluir recebe camada e função", span),
                ]);
            };
            self.jerimum_drawings
                .entry(*z)
                .or_default()
                .push(JerimumDrawItem::Callback(callback.clone()));
            return Ok(Value::Nothing);
        }
        if owner == "JerimumModule:Desenho" && name == "desenhe" {
            let [context] = arguments.as_slice() else {
                return Err(vec![
                    self.error("Desenho.desenhe recebe um contexto gráfico", span),
                ]);
            };
            return self
                .flush_jerimum_drawings_with_context(context.clone(), span)
                .map(|()| Value::Nothing);
        }
        Err(vec![self.error(
            format!("método Jerimum desconhecido: '{name}'"),
            span,
        )])
    }

    fn call_jerimum_object(
        &mut self,
        object: Rc<RefCell<JerimumObject>>,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let kind = object.borrow().clone();
        match kind {
            JerimumObject::Image {
                handle,
                width,
                height,
                ..
            } => match name {
                "fatie" => {
                    let [Value::Integer(frame_width), Value::Integer(frame_height)] =
                        arguments.as_slice()
                    else {
                        return Err(vec![
                            self.error("Imagem.fatie recebe largura e altura", span),
                        ]);
                    };
                    self.slice_jerimum_image(
                        &Value::JerimumObject(object),
                        *frame_width,
                        *frame_height,
                        span,
                    )
                }
                "desenhe" | "desenhe_centralizado" => {
                    if !(3..=6).contains(&arguments.len()) {
                        return Err(vec![
                            self.error("Imagem.desenhe recebe de três a seis argumentos", span),
                        ]);
                    }
                    let mut x = numeric_f64(&arguments[0])
                        .ok_or_else(|| vec![self.error("esperava uma coordenada X", span)])?;
                    let mut y = numeric_f64(&arguments[1])
                        .ok_or_else(|| vec![self.error("esperava uma coordenada Y", span)])?;
                    let z = self.expect_integer(&arguments[2], span)?;
                    let angle = arguments.get(3).and_then(numeric_f64).unwrap_or(0.0);
                    let scale_x = arguments.get(4).and_then(numeric_f64).unwrap_or(1.0);
                    let scale_y = arguments.get(5).and_then(numeric_f64).unwrap_or(1.0);
                    if name == "desenhe_centralizado" {
                        x -= width as f64 / 2.0;
                        y -= height as f64 / 2.0;
                    }
                    self.enqueue_jerimum_drawing(
                        z,
                        None,
                        "jerimum_desenhar_imagem",
                        vec![
                            JerimumValue::Real(x),
                            JerimumValue::Real(y),
                            JerimumValue::Integer(handle),
                            JerimumValue::Real(angle),
                            JerimumValue::Real(scale_x),
                            JerimumValue::Real(scale_y),
                        ],
                    );
                    Ok(Value::Nothing)
                }
                _ => Err(vec![
                    self.error(format!("Imagem não possui método '{name}'"), span),
                ]),
            },
            JerimumObject::Animation {
                speed,
                images,
                started,
            } if name == "imagem" => {
                if !arguments.is_empty() || images.is_empty() {
                    return Err(vec![
                        self.error("Animacao.imagem não recebe argumentos", span),
                    ]);
                }
                let frame = (started.elapsed().as_millis() / speed as u128) % images.len() as u128;
                self.copy_value(&images[frame as usize], span)
            }
            JerimumObject::Font { size } if matches!(name, "desenhe" | "desenhe_centralizado") => {
                if !(4..=5).contains(&arguments.len()) {
                    return Err(vec![self.error(
                        "Fonte.desenhe recebe texto, posição, camada e cor opcional",
                        span,
                    )]);
                }
                let [Value::Text(text), x, y, z] = &arguments[..4] else {
                    return Err(vec![
                        self.error("argumentos inválidos para Fonte.desenhe", span),
                    ]);
                };
                let x = numeric_f64(x)
                    .ok_or_else(|| vec![self.error("esperava uma coordenada X", span)])?;
                let y = numeric_f64(y)
                    .ok_or_else(|| vec![self.error("esperava uma coordenada Y", span)])?;
                let z = self.expect_integer(z, span)?;
                let color = arguments
                    .get(4)
                    .cloned()
                    .unwrap_or_else(white_jerimum_color);
                if !matches!(&color, Value::JerimumObject(value) if matches!(&*value.borrow(), JerimumObject::Color { .. }))
                {
                    return Err(vec![self.error("a cor precisa ser um valor Cor", span)]);
                }
                self.enqueue_jerimum_drawing(
                    z,
                    Some(color),
                    "jerimum_desenhar_texto",
                    vec![
                        JerimumValue::String(text.clone()),
                        JerimumValue::Real(x),
                        JerimumValue::Real(y),
                        JerimumValue::Integer(size as i64),
                        JerimumValue::Logical(name == "desenhe_centralizado"),
                    ],
                );
                Ok(Value::Nothing)
            }
            JerimumObject::Sound { handle, music, .. } => {
                self.call_jerimum_audio_object(handle, music, name, arguments, span)
            }
            JerimumObject::AwtColor {
                red,
                green,
                blue,
                alpha,
            } => self.call_jerimum_color_member(red, green, blue, alpha, name, arguments, span),
            JerimumObject::ImageBuffer {
                handle,
                width,
                height,
            } => {
                self.call_jerimum_image_buffer_member(handle, width, height, name, arguments, span)
            }
            JerimumObject::Frame {
                title,
                width,
                height,
                ..
            } => self.call_jerimum_frame_member(&title, width, height, name, arguments, span),
            JerimumObject::Canvas { width, height, .. } => {
                self.call_jerimum_canvas_member(width, height, name, arguments, span)
            }
            JerimumObject::GraphicsContext { .. } => {
                self.call_jerimum_graphics_context_member(object, name, arguments, span)
            }
            JerimumObject::Color { .. } | JerimumObject::Screen { .. } => {
                Err(vec![self.error(
                    format!("objeto Jerimum não possui método '{name}'"),
                    span,
                )])
            }
            JerimumObject::Font { .. } => Err(vec![
                self.error(format!("Fonte não possui método '{name}'"), span),
            ]),
            JerimumObject::Animation { .. } => {
                Err(vec![self.error(
                    format!("Animacao não possui método '{name}'"),
                    span,
                )])
            }
        }
    }

    fn jerimum_member_value(
        &mut self,
        owner: &str,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if owner == "JerimumType:Cor"
            && let Some((red, green, blue)) = jerimum::color_constant(name)
        {
            return Ok(Value::JerimumObject(Rc::new(RefCell::new(
                JerimumObject::Color { red, green, blue },
            ))));
        }
        if owner == "JerimumType:Imagem" && name == "fatie" {
            return Ok(Value::Function(Rc::new(Callable::Member {
                receiver: Value::TypeName("JerimumModule:Imagem".to_owned()),
                name: name.to_owned(),
            })));
        }
        if owner.starts_with("JerimumType:") {
            return Err(vec![self.error(
                format!("tipo Jerimum não possui membro estático '{name}'"),
                span,
            )]);
        }
        if jerimum::property_type(owner, name).is_some() {
            return match owner {
                "JerimumModule:Jogo" => Ok(match name {
                    "titulo" => Value::Text(self.jerimum_game_title.clone()),
                    "largura" => Value::Integer(self.jerimum_game_width),
                    "altura" => Value::Integer(self.jerimum_game_height),
                    "fps" => Value::Integer(self.jerimum_game_fps),
                    _ => Value::Nothing,
                }),
                "JerimumModule:Relogio" => Ok(match name {
                    "agora" => Value::Real(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as f64,
                    ),
                    "milisegundos" => {
                        Value::Integer(self.jerimum_started.elapsed().as_millis() as i32)
                    }
                    _ => Value::Nothing,
                }),
                "JerimumModule:Teclado" => {
                    let key = jerimum_key_code(name)
                        .ok_or_else(|| vec![self.error("tecla Jerimum desconhecida", span)])?;
                    self.jerimum_request_value(JerimumRequest::KeyPressed { key }, span)
                }
                "JerimumModule:Mouse" if matches!(name, "BOTAO_ESQUERDO" | "BOTAO_DIREITO") => self
                    .jerimum_request_value(
                        JerimumRequest::MouseButtonPressed {
                            button: if name == "BOTAO_ESQUERDO" { 1 } else { 3 },
                        },
                        span,
                    ),
                "JerimumModule:Mouse" if matches!(name, "x" | "y") => {
                    let Value::List(position) =
                        self.jerimum_request_value(JerimumRequest::MousePosition, span)?
                    else {
                        return Err(vec![self.error("posição do mouse inválida", span)]);
                    };
                    let index = usize::from(name == "y");
                    position
                        .get(index)
                        .cloned()
                        .ok_or_else(|| vec![self.error("posição do mouse inválida", span)])
                }
                _ => Err(vec![self.error(
                    format!("membro Jerimum '{name}' não está disponível"),
                    span,
                )]),
            };
        }
        if let Some(value_type) = jerimum::object_property_type(owner, name) {
            if value_type == ValueType::Nothing {
                return self.call_jerimum_member_no_receiver(owner, name, span);
            }
        }
        if jerimum::member_type(owner, name).is_some() {
            return Ok(Value::Function(Rc::new(Callable::Member {
                receiver: Value::TypeName(owner.to_owned()),
                name: name.to_owned(),
            })));
        }
        Err(vec![self.error(
            format!("membro Jerimum desconhecido: '{name}'"),
            span,
        )])
    }

    fn call_jerimum_member_no_receiver(
        &mut self,
        owner: &str,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        Err(vec![self.error(
            format!("membro Jerimum '{owner}.{name}' requer um objeto"),
            span,
        )])
    }

    fn jerimum_object_member_value(
        &mut self,
        object: Rc<RefCell<JerimumObject>>,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let kind = object.borrow().clone();
        match kind {
            JerimumObject::Color { red, green, blue } => match name {
                "vermelho" => Ok(Value::Integer(red)),
                "verde" => Ok(Value::Integer(green)),
                "azul" => Ok(Value::Integer(blue)),
                "color" => Ok(Value::JerimumObject(Rc::new(RefCell::new(
                    JerimumObject::AwtColor {
                        red,
                        green,
                        blue,
                        alpha: 255,
                    },
                )))),
                _ => Err(vec![
                    self.error(format!("Cor não possui membro '{name}'"), span),
                ]),
            },
            JerimumObject::Image {
                handle,
                path,
                width,
                height,
            } => match name {
                "largura" => Ok(Value::Integer(width as i32)),
                "altura" => Ok(Value::Integer(height as i32)),
                "caminho" => Ok(Value::Text(path)),
                "buffer" => Ok(Value::JerimumObject(Rc::new(RefCell::new(
                    JerimumObject::ImageBuffer {
                        handle,
                        width,
                        height,
                    },
                )))),
                _ => Ok(Value::Function(Rc::new(Callable::Member {
                    receiver: Value::JerimumObject(object),
                    name: name.to_owned(),
                }))),
            },
            JerimumObject::Animation { speed, images, .. } => match name {
                "velocidade" => Ok(Value::Integer(speed)),
                "imagens" => self.copy_value(&Value::List(images), span),
                "imagem" => self.call_jerimum_object(object, name, Vec::new(), span),
                _ => {
                    Err(vec![self.error(
                        format!("Animacao não possui membro '{name}'"),
                        span,
                    )])
                }
            },
            JerimumObject::Font { size } if name == "tamanho" => Ok(Value::Integer(size)),
            JerimumObject::Sound { path, .. } if name == "arquivo" => Ok(Value::Text(path)),
            JerimumObject::Screen {
                id,
                title,
                width,
                height,
            } => match name {
                "frame" => Ok(Value::JerimumObject(Rc::new(RefCell::new(
                    JerimumObject::Frame {
                        screen_id: id,
                        title,
                        width,
                        height,
                    },
                )))),
                "canvas" => Ok(Value::JerimumObject(Rc::new(RefCell::new(
                    JerimumObject::Canvas {
                        screen_id: id,
                        width,
                        height,
                    },
                )))),
                _ => Err(vec![
                    self.error(format!("Tela não possui membro '{name}'"), span),
                ]),
            },
            JerimumObject::Sound { music, .. }
                if jerimum::object_property_type(
                    if music {
                        "JerimumType:Musica"
                    } else {
                        "JerimumType:Som"
                    },
                    name,
                )
                .is_some() =>
            {
                self.call_jerimum_object(object, name, Vec::new(), span)
            }
            _ => {
                let owner = jerimum_object_owner(&object.borrow());
                if jerimum::member_type(owner, name).is_some() {
                    Ok(Value::Function(Rc::new(Callable::Member {
                        receiver: Value::JerimumObject(object),
                        name: name.to_owned(),
                    })))
                } else {
                    Err(vec![self.error(
                        format!("membro Jerimum desconhecido: '{name}'"),
                        span,
                    )])
                }
            }
        }
    }

    fn call_jerimum_color_member(
        &self,
        red: i32,
        green: i32,
        blue: i32,
        alpha: i32,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if !arguments.is_empty() {
            return Err(vec![
                self.error("Color não recebe argumentos neste método", span),
            ]);
        }
        match name {
            "getRed" => Ok(Value::Integer(red)),
            "getGreen" => Ok(Value::Integer(green)),
            "getBlue" => Ok(Value::Integer(blue)),
            "getAlpha" => Ok(Value::Integer(alpha)),
            "getRGB" => Ok(Value::Integer(i32::from_be_bytes([
                alpha as u8,
                red as u8,
                green as u8,
                blue as u8,
            ]))),
            _ => Err(vec![
                self.error(format!("Color não possui método '{name}'"), span),
            ]),
        }
    }

    fn call_jerimum_frame_member(
        &self,
        title: &str,
        width: i32,
        height: i32,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if !arguments.is_empty() {
            return Err(vec![
                self.error("JFrame não recebe argumentos neste método", span),
            ]);
        }
        match name {
            "getTitle" => Ok(Value::Text(title.to_owned())),
            "getWidth" => Ok(Value::Integer(width)),
            "getHeight" => Ok(Value::Integer(height)),
            _ => Err(vec![
                self.error(format!("JFrame não possui método '{name}'"), span),
            ]),
        }
    }

    fn call_jerimum_canvas_member(
        &self,
        width: i32,
        height: i32,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if !arguments.is_empty() {
            return Err(vec![
                self.error("Canvas não recebe argumentos neste método", span),
            ]);
        }
        match name {
            "getWidth" => Ok(Value::Integer(width)),
            "getHeight" => Ok(Value::Integer(height)),
            _ => Err(vec![
                self.error(format!("Canvas não possui método '{name}'"), span),
            ]),
        }
    }

    fn call_jerimum_image_buffer_member(
        &mut self,
        handle: i64,
        width: i64,
        height: i64,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        match (name, arguments.as_slice()) {
            ("getWidth", []) => i32::try_from(width)
                .map(Value::Integer)
                .map_err(|_| vec![self.error("largura da imagem excede 32 bits", span)]),
            ("getHeight", []) => i32::try_from(height)
                .map(Value::Integer)
                .map_err(|_| vec![self.error("altura da imagem excede 32 bits", span)]),
            ("getRGB", [x, y]) => {
                let x = self.expect_integer(x, span)?;
                let y = self.expect_integer(y, span)?;
                let color = self.jerimum_graphics_integer(
                    "obter_cor_pixel",
                    vec![
                        JerimumValue::Integer(handle),
                        JerimumValue::Integer(i64::from(x)),
                        JerimumValue::Integer(i64::from(y)),
                    ],
                    span,
                )?;
                i32::try_from(color)
                    .map(Value::Integer)
                    .map_err(|_| vec![self.error("cor do pixel excede 32 bits", span)])
            }
            ("getSubimage", [x, y, frame_width, frame_height]) => {
                let x = self.expect_integer(x, span)?;
                let y = self.expect_integer(y, span)?;
                let frame_width = self.expect_integer(frame_width, span)?;
                let frame_height = self.expect_integer(frame_height, span)?;
                let x2 = i64::from(x) + i64::from(frame_width);
                let y2 = i64::from(y) + i64::from(frame_height);
                if x < 0
                    || y < 0
                    || frame_width <= 0
                    || frame_height <= 0
                    || x2 > width
                    || y2 > height
                {
                    return Err(vec![self.error("recorte fora dos limites da imagem", span)]);
                }
                let subimage = self.jerimum_graphics_integer(
                    "transformar_porcao_imagem",
                    vec![
                        JerimumValue::Integer(handle),
                        JerimumValue::Integer(i64::from(x)),
                        JerimumValue::Integer(i64::from(y)),
                        JerimumValue::Integer(i64::from(frame_width)),
                        JerimumValue::Integer(i64::from(frame_height)),
                        JerimumValue::Logical(false),
                        JerimumValue::Logical(false),
                        JerimumValue::Integer(0),
                        JerimumValue::Integer(0),
                    ],
                    span,
                )?;
                Ok(Value::JerimumObject(Rc::new(RefCell::new(
                    JerimumObject::ImageBuffer {
                        handle: subimage,
                        width: i64::from(frame_width),
                        height: i64::from(frame_height),
                    },
                ))))
            }
            _ => Err(vec![self.error(
                format!("BufferedImage não possui método '{name}' com esses argumentos"),
                span,
            )]),
        }
    }

    fn call_jerimum_graphics_context_member(
        &mut self,
        context: Rc<RefCell<JerimumObject>>,
        name: &str,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let (red, green, blue, active) = match &*context.borrow() {
            JerimumObject::GraphicsContext {
                red,
                green,
                blue,
                active,
            } => (*red, *green, *blue, *active),
            _ => return Err(vec![self.error("contexto gráfico inválido", span)]),
        };
        if !active {
            return Err(vec![
                self.error("o contexto gráfico já foi encerrado", span),
            ]);
        }
        if name == "setColor" {
            let [Value::JerimumObject(color)] = arguments.as_slice() else {
                return Err(vec![self.error("setColor recebe uma cor", span)]);
            };
            let (red, green, blue) = match &*color.borrow() {
                JerimumObject::AwtColor {
                    red, green, blue, ..
                }
                | JerimumObject::Color { red, green, blue } => (*red, *green, *blue),
                _ => return Err(vec![self.error("setColor recebe uma cor", span)]),
            };
            let mut context = context.borrow_mut();
            let JerimumObject::GraphicsContext {
                red: context_red,
                green: context_green,
                blue: context_blue,
                ..
            } = &mut *context
            else {
                return Err(vec![self.error("contexto gráfico inválido", span)]);
            };
            *context_red = red;
            *context_green = green;
            *context_blue = blue;
            return Ok(Value::Nothing);
        }
        if name == "getColor" {
            if !arguments.is_empty() {
                return Err(vec![self.error("getColor não recebe argumentos", span)]);
            }
            return Ok(Value::JerimumObject(Rc::new(RefCell::new(
                JerimumObject::AwtColor {
                    red,
                    green,
                    blue,
                    alpha: 255,
                },
            ))));
        }

        let color = i64::from(u32::from_be_bytes([255, red as u8, green as u8, blue as u8]) as i32);
        self.jerimum_graphics("definir_cor", vec![JerimumValue::Integer(color)], span)?;
        match name {
            "drawLine" => {
                let [x1, y1, x2, y2] = arguments.as_slice() else {
                    return Err(vec![self.error("drawLine recebe quatro coordenadas", span)]);
                };
                self.jerimum_graphics(
                    "desenhar_linha",
                    vec![x1, y1, x2, y2]
                        .into_iter()
                        .map(|value| {
                            numeric_f64(value)
                                .map(JerimumValue::Real)
                                .ok_or_else(|| vec![self.error("coordenada inválida", span)])
                        })
                        .collect::<RuntimeResult<Vec<_>>>()?,
                    span,
                )?;
                Ok(Value::Nothing)
            }
            "drawRect" | "fillRect" => {
                let [x, y, width, height] = arguments.as_slice() else {
                    return Err(vec![self.error("retângulo recebe quatro medidas", span)]);
                };
                let coordinates = [x, y, width, height]
                    .into_iter()
                    .map(|value| {
                        numeric_f64(value)
                            .map(JerimumValue::Real)
                            .ok_or_else(|| vec![self.error("medida inválida", span)])
                    })
                    .collect::<RuntimeResult<Vec<_>>>()?;
                self.jerimum_graphics(
                    "desenhar_retangulo",
                    [
                        coordinates,
                        vec![
                            JerimumValue::Logical(false),
                            JerimumValue::Logical(name == "fillRect"),
                        ],
                    ]
                    .concat(),
                    span,
                )?;
                Ok(Value::Nothing)
            }
            "drawOval" | "fillOval" => {
                let [x, y, width, height] = arguments.as_slice() else {
                    return Err(vec![self.error("elipse recebe quatro medidas", span)]);
                };
                let coordinates = [x, y, width, height]
                    .into_iter()
                    .map(|value| {
                        numeric_f64(value)
                            .map(JerimumValue::Real)
                            .ok_or_else(|| vec![self.error("medida inválida", span)])
                    })
                    .collect::<RuntimeResult<Vec<_>>>()?;
                self.jerimum_graphics(
                    "desenhar_elipse",
                    [coordinates, vec![JerimumValue::Logical(name == "fillOval")]].concat(),
                    span,
                )?;
                Ok(Value::Nothing)
            }
            "drawString" => {
                let [Value::Text(text), x, y] = arguments.as_slice() else {
                    return Err(vec![self.error("drawString recebe texto e posição", span)]);
                };
                let x = numeric_f64(x)
                    .ok_or_else(|| vec![self.error("coordenada X inválida", span)])?;
                let y = numeric_f64(y)
                    .ok_or_else(|| vec![self.error("coordenada Y inválida", span)])?;
                self.jerimum_graphics(
                    "desenhar_texto",
                    vec![
                        JerimumValue::Real(x),
                        JerimumValue::Real(y),
                        JerimumValue::String(text.clone()),
                    ],
                    span,
                )?;
                Ok(Value::Nothing)
            }
            "drawImage" => {
                if !(3..=6).contains(&arguments.len()) {
                    return Err(vec![self.error("drawImage recebeu aridade inválida", span)]);
                }
                let Value::JerimumObject(image) = &arguments[0] else {
                    return Err(vec![self.error("drawImage recebe BufferedImage", span)]);
                };
                let (handle, image_width, image_height) = match &*image.borrow() {
                    JerimumObject::ImageBuffer {
                        handle,
                        width,
                        height,
                    }
                    | JerimumObject::Image {
                        handle,
                        width,
                        height,
                        ..
                    } => (*handle, *width, *height),
                    _ => return Err(vec![self.error("drawImage recebe BufferedImage", span)]),
                };
                let x = self.expect_integer(&arguments[1], span)?;
                let y = self.expect_integer(&arguments[2], span)?;
                if arguments.len() == 3 || arguments.len() == 4 {
                    self.jerimum_graphics(
                        "desenhar_imagem",
                        vec![
                            JerimumValue::Real(f64::from(x)),
                            JerimumValue::Real(f64::from(y)),
                            JerimumValue::Integer(handle),
                        ],
                        span,
                    )?;
                } else {
                    let width = self.expect_integer(&arguments[3], span)?;
                    let height = self.expect_integer(&arguments[4], span)?;
                    let scale_x = f64::from(width) / image_width as f64;
                    let scale_y = f64::from(height) / image_height as f64;
                    self.jerimum_graphics(
                        "jerimum_desenhar_imagem",
                        vec![
                            JerimumValue::Real(f64::from(x)),
                            JerimumValue::Real(f64::from(y)),
                            JerimumValue::Integer(handle),
                            JerimumValue::Real(0.0),
                            JerimumValue::Real(scale_x),
                            JerimumValue::Real(scale_y),
                        ],
                        span,
                    )?;
                }
                Ok(Value::Logical(true))
            }
            _ => {
                Err(vec![self.error(
                    format!("Graphics2D não possui método '{name}'"),
                    span,
                )])
            }
        }
    }

    fn call_jerimum_audio_object(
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

    fn call_jerimum_game(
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

    fn jerimum_start_window(
        &mut self,
        title: &str,
        width: i32,
        height: i32,
        span: SourceSpan,
    ) -> RuntimeResult<()> {
        self.jerimum_graphics(
            "iniciar_modo_grafico",
            vec![JerimumValue::Logical(true)],
            span,
        )?;
        self.jerimum_graphics(
            "definir_dimensoes_janela",
            vec![
                JerimumValue::Integer(width as i64),
                JerimumValue::Integer(height as i64),
            ],
            span,
        )?;
        self.jerimum_graphics(
            "definir_titulo_janela",
            vec![JerimumValue::String(title.to_owned())],
            span,
        )?;
        Ok(())
    }

    fn load_jerimum_image(&mut self, path: &str, span: SourceSpan) -> RuntimeResult<Value> {
        self.check_string_size(path.len(), span)?;
        if let Some(image) = self.jerimum_image_cache.get(path).cloned() {
            return self.copy_value(&image, span);
        }
        let handle = self.jerimum_host_integer(
            JerimumRequest::Graphics {
                function: "carregar_imagem".to_owned(),
                arguments: vec![JerimumValue::String(path.to_owned())],
            },
            span,
        )?;
        let width = self.jerimum_graphics_integer(
            "largura_imagem",
            vec![JerimumValue::Integer(handle)],
            span,
        )?;
        let height = self.jerimum_graphics_integer(
            "altura_imagem",
            vec![JerimumValue::Integer(handle)],
            span,
        )?;
        let image = Value::JerimumObject(Rc::new(RefCell::new(JerimumObject::Image {
            path: path.to_owned(),
            handle,
            width,
            height,
        })));
        self.jerimum_image_cache
            .insert(path.to_owned(), image.clone());
        Ok(image)
    }

    fn slice_jerimum_image(
        &mut self,
        image: &Value,
        frame_width: i32,
        frame_height: i32,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        let Value::JerimumObject(object) = image else {
            return Err(vec![self.error("fatie precisa de uma imagem", span)]);
        };
        let JerimumObject::Image {
            handle,
            width,
            height,
            ..
        } = &*object.borrow()
        else {
            return Err(vec![self.error("fatie precisa de uma imagem", span)]);
        };
        if frame_width <= 0 || frame_height <= 0 {
            return Err(vec![
                self.error("as dimensões dos quadros devem ser positivas", span),
            ]);
        }
        let columns = (*width / i64::from(frame_width)) as usize;
        let rows = (*height / i64::from(frame_height)) as usize;
        let count = rows
            .checked_mul(columns)
            .ok_or_else(|| vec![self.error("quantidade de quadros excede o limite", span)])?;
        self.reserve_elements(count, span)?;
        let (handle, width, height) = (*handle, *width, *height);
        let mut images = Vec::with_capacity(count);
        for y in (0..height).step_by(frame_height as usize) {
            if y + i64::from(frame_height) > height {
                break;
            }
            for x in (0..width).step_by(frame_width as usize) {
                if x + i64::from(frame_width) > width {
                    break;
                }
                let frame_handle = self.jerimum_graphics_integer(
                    "transformar_porcao_imagem",
                    vec![
                        JerimumValue::Integer(handle),
                        JerimumValue::Integer(x),
                        JerimumValue::Integer(y),
                        JerimumValue::Integer(i64::from(frame_width)),
                        JerimumValue::Integer(i64::from(frame_height)),
                        JerimumValue::Logical(false),
                        JerimumValue::Logical(false),
                        JerimumValue::Integer(0),
                        JerimumValue::Integer(0),
                    ],
                    span,
                )?;
                images.push(Value::JerimumObject(Rc::new(RefCell::new(
                    JerimumObject::Image {
                        path: String::new(),
                        handle: frame_handle,
                        width: i64::from(frame_width),
                        height: i64::from(frame_height),
                    },
                ))));
            }
        }
        Ok(Value::List(images))
    }

    fn enqueue_jerimum_drawing(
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

    fn flush_jerimum_drawings(&mut self, span: SourceSpan) -> RuntimeResult<()> {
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

    fn flush_jerimum_drawings_with_context(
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

    fn jerimum_request_value(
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

    fn jerimum_value(&mut self, value: JerimumValue, span: SourceSpan) -> RuntimeResult<Value> {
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

    fn jerimum_host_integer(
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

    fn jerimum_request_logical(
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

    fn jerimum_graphics(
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

    fn jerimum_graphics_integer(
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
