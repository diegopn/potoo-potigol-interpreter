use super::*;

impl Parser {
    pub(super) fn parse_parameters(
        &mut self,
        closing: char,
        require_annotations: bool,
    ) -> Result<Vec<Parameter>, Vec<Diagnostic>> {
        let mut parameters = Vec::new();
        let mut pending = Vec::<(String, SourceSpan, bool)>::new();
        self.skip_newlines();
        if self.at_symbol(closing) {
            return Ok(parameters);
        }
        loop {
            self.skip_newlines();
            let mutable = self.consume_keyword("var").is_some();
            if !mutable {
                self.consume_keyword("val");
            }
            let token = self.expect_identifier()?;
            let name = self.identifier_value(&token)?;
            pending.push((name, token.span, mutable));
            self.skip_newlines();
            if self.consume_symbol(':').is_some() {
                let annotation = self.parse_type_expression()?;
                for (name, span, mutable) in pending.drain(..) {
                    let annotation = self.type_expr_with_fresh_ids(&annotation);
                    parameters.push(Parameter {
                        id: self.id(),
                        name,
                        annotation: Some(annotation.clone()),
                        mutable,
                        span: SourceSpan {
                            start: span.start,
                            end: annotation.span.end,
                        },
                    });
                }
            }
            if self.consume_symbol(',').is_none() {
                break;
            }
            self.skip_newlines();
        }
        if require_annotations && !pending.is_empty() {
            return Err(vec![self.error_here("parâmetro de função precisa de tipo")]);
        }
        parameters.extend(pending.into_iter().map(|(name, span, mutable)| Parameter {
            id: self.id(),
            name,
            annotation: None,
            mutable,
            span,
        }));
        Ok(parameters)
    }

    pub(super) fn parse_string_parts(
        &mut self,
        raw: &str,
        token_span: SourceSpan,
    ) -> Result<Vec<StringPart>, Vec<Diagnostic>> {
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut byte = 0usize;
        let mut location_byte = 0usize;
        let mut location = string_content_location(token_span.start, 1, "");
        while byte < raw.len() {
            let character = raw[byte..]
                .chars()
                .next()
                .expect("byte offset must point to a character boundary");
            if character == '\\' {
                let escaped_at = byte + character.len_utf8();
                let escaped = raw[escaped_at..]
                    .chars()
                    .next()
                    .expect("validated string escape has a following character");
                text.push(escaped);
                byte = escaped_at + escaped.len_utf8();
                continue;
            }
            if character != '{' {
                text.push(character);
                byte += character.len_utf8();
                continue;
            }
            if !text.is_empty() {
                parts.push(StringPart::Text(std::mem::take(&mut text)));
            }
            let expression_start = byte + character.len_utf8();
            byte = expression_start;
            let mut depth = 1usize;
            let mut quote = None;
            while byte < raw.len() && depth > 0 {
                let character = raw[byte..]
                    .chars()
                    .next()
                    .expect("byte offset must point to a character boundary");
                if let Some(delimiter) = quote {
                    if character == '\\' {
                        byte += character.len_utf8();
                        if let Some(escaped) = raw[byte..].chars().next() {
                            byte += escaped.len_utf8();
                        }
                        continue;
                    } else if character == delimiter {
                        quote = None;
                    }
                } else {
                    match character {
                        '"' | '\'' => quote = Some(character),
                        '#' => {
                            while byte < raw.len() && raw[byte..].chars().next() != Some('\n') {
                                let comment_character = raw[byte..]
                                    .chars()
                                    .next()
                                    .expect("comment offset must point to a character");
                                byte += comment_character.len_utf8();
                            }
                            continue;
                        }
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
                byte += character.len_utf8();
            }
            if depth != 0 {
                return Err(vec![
                    self.error_at("interpolação não terminada", token_span),
                ]);
            }
            let expression_end = byte - 1;
            let embedded = &raw[expression_start..expression_end];
            location = string_content_location(location, 0, &raw[location_byte..expression_start]);
            location_byte = expression_start;
            let expression = self.parse_embedded_expression(embedded, location)?;
            parts.push(StringPart::Expression(expression));
        }
        if !text.is_empty() || parts.is_empty() {
            parts.push(StringPart::Text(text));
        }
        Ok(parts)
    }

    pub(super) fn parse_embedded_expression(
        &mut self,
        source: &str,
        base: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        let mut tokens = lex(source).map_err(|mut errors| {
            for error in &mut errors {
                error.span = shift_span(error.span, base);
            }
            errors
        })?;
        for token in &mut tokens {
            token.span = shift_span(token.span, base);
        }
        let mut parser = Parser::with_next_id(tokens, self.max_depth, self.next_id);
        parser.depth = self.depth;
        let result = (|| {
            let expression = parser.parse_expression(0)?;
            parser.skip_newlines();
            if !parser.is_eof() {
                return Err(vec![
                    parser.error_here("conteúdo extra após expressão interpolada"),
                ]);
            }
            Ok(expression)
        })();
        self.next_id = parser.next_id;
        result
    }
}
