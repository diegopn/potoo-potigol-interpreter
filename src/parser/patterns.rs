use super::*;

impl Parser {
    pub(super) fn parse_pattern(&mut self) -> Result<Pattern, Vec<Diagnostic>> {
        self.with_parse_depth(|parser| parser.parse_pattern_inner())
    }

    pub(super) fn parse_pattern_inner(&mut self) -> Result<Pattern, Vec<Diagnostic>> {
        self.skip_newlines();
        let mut pattern = self.parse_cons_pattern()?;
        if self.consume_symbol(',').is_some() {
            let mut elements = vec![pattern];
            loop {
                elements.push(self.parse_cons_pattern()?);
                if self.consume_symbol(',').is_none() {
                    break;
                }
            }
            let span = SourceSpan {
                start: elements
                    .first()
                    .map_or(self.current().span.start, |item| item.span.start),
                end: elements
                    .last()
                    .map_or(self.current().span.end, |item| item.span.end),
            };
            pattern = Pattern {
                id: self.id(),
                span,
                annotation: None,
                kind: PatternKind::Tuple(elements),
            };
        }
        Ok(pattern)
    }

    pub(super) fn parse_cons_pattern(&mut self) -> Result<Pattern, Vec<Diagnostic>> {
        self.with_parse_depth(|parser| parser.parse_cons_pattern_inner())
    }

    pub(super) fn parse_cons_pattern_inner(&mut self) -> Result<Pattern, Vec<Diagnostic>> {
        self.skip_newlines();
        let mut pattern = self.parse_atomic_pattern()?;
        if self.consume_operator("::").is_some() {
            let tail = self.parse_cons_pattern()?;
            let span = SourceSpan {
                start: pattern.span.start,
                end: tail.span.end,
            };
            pattern = Pattern {
                id: self.id(),
                span,
                annotation: None,
                kind: PatternKind::Cons(Box::new(pattern), Box::new(tail)),
            };
        }
        if self.consume_symbol(':').is_some() {
            let annotation = self.parse_atomic_type()?;
            pattern.span.end = annotation.span.end;
            pattern.annotation = Some(annotation);
        }
        Ok(pattern)
    }

    pub(super) fn parse_atomic_pattern(&mut self) -> Result<Pattern, Vec<Diagnostic>> {
        let token = self.advance().clone();
        let kind = match token.kind {
            TokenKind::Integer(value) => match i32::try_from(value) {
                Ok(value) => PatternKind::Integer(value),
                Err(_) => return Err(vec![self.error_at("inteiro fora do limite", token.span)]),
            },
            TokenKind::Real(value) => PatternKind::Real(value),
            TokenKind::Character(value) => PatternKind::Character(value),
            TokenKind::String(value) => PatternKind::Text(decode_string_escapes(&value)),
            TokenKind::Identifier(name) if name == "_" => PatternKind::Wildcard,
            TokenKind::Identifier(name) if name == "verdadeiro" => PatternKind::Logical(true),
            TokenKind::Identifier(name) if name == "falso" => PatternKind::Logical(false),
            TokenKind::Identifier(name) if is_reserved_keyword(&name) => {
                return Err(vec![self.error_at("esperava um padrão", token.span)]);
            }
            TokenKind::Identifier(name) => {
                if self.consume_symbol('(').is_some() {
                    let mut fields = Vec::new();
                    if !self.at_symbol(')') {
                        loop {
                            fields.push(self.parse_cons_pattern()?);
                            if self.consume_symbol(',').is_none() {
                                break;
                            }
                        }
                    }
                    let end = self.expect_symbol(')')?.span.end;
                    return Ok(Pattern {
                        id: self.id(),
                        span: SourceSpan {
                            start: token.span.start,
                            end,
                        },
                        annotation: None,
                        kind: PatternKind::Constructor { name, fields },
                    });
                }
                PatternKind::Binding(name)
            }
            TokenKind::Symbol('[') => {
                let mut elements = Vec::new();
                if !self.at_symbol(']') {
                    loop {
                        elements.push(self.parse_cons_pattern()?);
                        if self.consume_symbol(',').is_none() {
                            break;
                        }
                    }
                }
                let end = self.expect_symbol(']')?.span.end;
                return Ok(Pattern {
                    id: self.id(),
                    span: SourceSpan {
                        start: token.span.start,
                        end,
                    },
                    annotation: None,
                    kind: PatternKind::List(elements),
                });
            }
            TokenKind::Symbol('(') => {
                let mut elements = vec![self.parse_cons_pattern()?];
                if self.consume_symbol(',').is_some() {
                    loop {
                        elements.push(self.parse_cons_pattern()?);
                        if self.consume_symbol(',').is_none() {
                            break;
                        }
                    }
                    let end = self.expect_symbol(')')?.span.end;
                    return Ok(Pattern {
                        id: self.id(),
                        span: SourceSpan {
                            start: token.span.start,
                            end,
                        },
                        annotation: None,
                        kind: PatternKind::Tuple(elements),
                    });
                }
                self.expect_symbol(')')?;
                return Ok(elements.remove(0));
            }
            _ => return Err(vec![self.error_at("esperava um padrão", token.span)]),
        };
        Ok(Pattern {
            id: self.id(),
            span: token.span,
            annotation: None,
            kind,
        })
    }
}
