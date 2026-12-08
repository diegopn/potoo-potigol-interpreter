use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn jerimum_start_window(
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

    pub(in crate::interpreter) fn load_jerimum_image(
        &mut self,
        path: &str,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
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

    pub(in crate::interpreter) fn slice_jerimum_image(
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
}
