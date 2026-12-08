use super::*;

impl Parser {
    pub(super) fn parse_type_expression(&mut self) -> Result<TypeExpr, Vec<Diagnostic>> {
        self.with_parse_depth(|parser| parser.parse_type_expression_inner())
    }

    pub(super) fn parse_type_expression_inner(&mut self) -> Result<TypeExpr, Vec<Diagnostic>> {
        let mut left = self.parse_atomic_type()?;
        if self.consume_operator("=>").is_some() {
            let result = self.parse_type_expression()?;
            let parameters = match left.kind {
                TypeExprKind::Tuple(elements) => elements,
                other => vec![TypeExpr {
                    id: left.id,
                    span: left.span,
                    kind: other,
                }],
            };
            let span = SourceSpan {
                start: left.span.start,
                end: result.span.end,
            };
            left = TypeExpr {
                id: self.id(),
                span,
                kind: TypeExprKind::Function(parameters, Box::new(result)),
            };
        }
        Ok(left)
    }

    pub(super) fn parse_atomic_type(&mut self) -> Result<TypeExpr, Vec<Diagnostic>> {
        if self.consume_symbol('(').is_some() {
            let start = self.previous().span.start;
            let mut elements = vec![self.parse_type_expression()?];
            if self.consume_symbol(',').is_none() {
                return Err(vec![
                    self.error_here("tupla de tipos precisa de ao menos dois elementos"),
                ]);
            }
            loop {
                elements.push(self.parse_type_expression()?);
                if self.consume_symbol(',').is_none() {
                    break;
                }
            }
            let end = self.expect_symbol(')')?.span.end;
            return Ok(TypeExpr {
                id: self.id(),
                span: SourceSpan { start, end },
                kind: TypeExprKind::Tuple(elements),
            });
        }
        let name_token = self.expect_identifier()?;
        let name = self.identifier_value(&name_token)?;
        let mut arguments = Vec::new();
        if self.consume_symbol('[').is_some() {
            arguments.push(self.parse_type_expression()?);
            let end = self.expect_symbol(']')?.span.end;
            return Ok(TypeExpr {
                id: self.id(),
                span: SourceSpan {
                    start: name_token.span.start,
                    end,
                },
                kind: TypeExprKind::Named(name, arguments),
            });
        }
        Ok(TypeExpr {
            id: self.id(),
            span: name_token.span,
            kind: TypeExprKind::Named(name, arguments),
        })
    }
}
