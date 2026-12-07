use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn call_jerimum_color_member(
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

    pub(in crate::interpreter) fn call_jerimum_frame_member(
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

    pub(in crate::interpreter) fn call_jerimum_canvas_member(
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

    pub(in crate::interpreter) fn call_jerimum_image_buffer_member(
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

    pub(in crate::interpreter) fn call_jerimum_graphics_context_member(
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
}
