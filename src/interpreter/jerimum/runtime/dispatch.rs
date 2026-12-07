use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn call_jerimum_member(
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

    pub(in crate::interpreter) fn call_jerimum_object(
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

    pub(in crate::interpreter) fn jerimum_member_value(
        &mut self,
        owner: &str,
        name: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if owner == "JerimumType:Cor"
            && let Some((red, green, blue)) = crate::jerimum::color_constant(name)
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
        if crate::jerimum::property_type(owner, name).is_some() {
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
        if let Some(value_type) = crate::jerimum::object_property_type(owner, name) {
            if value_type == ValueType::Nothing {
                return self.call_jerimum_member_no_receiver(owner, name, span);
            }
        }
        if crate::jerimum::member_type(owner, name).is_some() {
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

    pub(in crate::interpreter) fn call_jerimum_member_no_receiver(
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

    pub(in crate::interpreter) fn jerimum_object_member_value(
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
                if crate::jerimum::object_property_type(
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
                if crate::jerimum::member_type(owner, name).is_some() {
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
}
