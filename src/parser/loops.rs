use super::*;

impl Parser {
    pub(super) fn parse_while_statement(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let start = self.advance().span.start;
        let expression = self.parse_while_construct(start)?;
        let Expr {
            span: expression_span,
            kind,
            ..
        } = expression;
        let ExprKind::While { condition, body } = kind else {
            unreachable!()
        };
        Ok(self.stmt(
            start,
            expression_span.end,
            StmtKind::While {
                condition: *condition,
                body,
            },
        ))
    }

    pub(super) fn parse_while_construct(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        let condition = self.parse_expression(0)?;
        self.skip_newlines();
        if self.consume_keyword("faça").is_none() && self.consume_keyword("faca").is_none() {
            return Err(vec![self.error_here("esperava 'faça' após a condição")]);
        }
        self.skip_newlines();
        let body_start = self.current().span.start;
        let statements = self.parse_block_until(&["fim"])?;
        let end = self.expect_keyword("fim")?.span.end;
        let body = Block {
            id: self.id(),
            statements,
            span: SourceSpan {
                start: body_start,
                end: self.previous().span.start,
            },
        };
        Ok(self.expr(
            SourceSpan { start, end },
            ExprKind::While {
                condition: Box::new(condition),
                body,
            },
        ))
    }

    pub(super) fn parse_for_statement(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let start = self.advance().span.start;
        let expression = self.parse_for_construct(start)?;
        let Expr { id, span, kind } = expression;
        match kind {
            ExprKind::For { generators, body } => {
                Ok(self.stmt(start, span.end, StmtKind::For { generators, body }))
            }
            kind => Ok(self.stmt(
                span.start,
                span.end,
                StmtKind::Expression(Expr { id, span, kind }),
            )),
        }
    }

    pub(super) fn parse_for_construct(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        let generators = self.parse_generators_until(&["gere", "faça", "faca"])?;
        if self.consume_keyword("gere").is_some() {
            self.skip_newlines();
            let body_start = self.current().span.start;
            let statements = self.parse_block_until(&["fim"])?;
            let body_end = self.current().span.start;
            let end = self.expect_keyword("fim")?.span.end;
            let body = Block {
                id: self.id(),
                statements,
                span: SourceSpan {
                    start: body_start,
                    end: body_end,
                },
            };
            return Ok(self.expr(
                SourceSpan { start, end },
                ExprKind::Comprehension { generators, body },
            ));
        }
        if self.consume_keyword("faça").is_none() && self.consume_keyword("faca").is_none() {
            return Err(vec![
                self.error_here("esperava 'faça' após os limites do laço"),
            ]);
        }
        self.skip_newlines();
        let body_start = self.current().span.start;
        let statements = self.parse_block_until(&["fim"])?;
        let body_end = self.current().span.start;
        let end = self.expect_keyword("fim")?.span.end;
        let body = Block {
            id: self.id(),
            statements,
            span: SourceSpan {
                start: body_start,
                end: body_end,
            },
        };
        Ok(self.expr(
            SourceSpan { start, end },
            ExprKind::For { generators, body },
        ))
    }

    pub(super) fn parse_standalone_block(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let start = self.advance().span.start;
        self.skip_newlines();
        let body_start = self.current().span.start;
        let statements = self.parse_block_until(&["fim"])?;
        let body_end = self.current().span.start;
        let end = self.expect_keyword("fim")?.span.end;
        let block = Block {
            id: self.id(),
            statements,
            span: SourceSpan {
                start: body_start,
                end: body_end,
            },
        };
        Ok(self.stmt(start, end, StmtKind::Block(block)))
    }

    pub(super) fn parse_generators_until(
        &mut self,
        endings: &[&str],
    ) -> Result<Vec<ForGenerator>, Vec<Diagnostic>> {
        let mut generators = Vec::new();
        loop {
            self.skip_newlines();
            let start = self.current().span.start;
            let pattern = self.parse_pattern()?;
            self.skip_newlines();
            let source = if self.consume_keyword("de").is_some() {
                let range_start = self.parse_expression(0)?;
                self.skip_newlines();
                if self.consume_keyword("até").is_none() && self.consume_keyword("ate").is_none() {
                    return Err(vec![self.error_here("esperava 'até' no gerador do laço")]);
                }
                let end = self.parse_expression(0)?;
                self.skip_newlines();
                let step = if self.consume_keyword("passo").is_some() {
                    Some(self.parse_expression(0)?)
                } else {
                    None
                };
                ForSource::Range {
                    start: range_start,
                    end,
                    step,
                }
            } else if self.consume_keyword("em").is_some() {
                ForSource::Iterable(self.parse_expression(0)?)
            } else {
                return Err(vec![
                    self.error_here("esperava 'de' ou 'em' no gerador do laço"),
                ]);
            };
            let end = match &source {
                ForSource::Range { step, end, .. } => {
                    step.as_ref().map_or(end.span.end, |step| step.span.end)
                }
                ForSource::Iterable(iterable) => iterable.span.end,
            };
            generators.push(ForGenerator {
                id: self.id(),
                pattern,
                source,
                condition: None,
                span: SourceSpan { start, end },
            });
            if self.consume_symbol(',').is_none() {
                break;
            }
            self.skip_newlines();
            if endings.iter().any(|word| self.at_keyword(word)) {
                return Err(vec![self.error_here("gerador incompleto após ','")]);
            }
        }
        self.skip_newlines();
        if self.consume_keyword("se").is_some() {
            let condition = self.parse_expression(0)?;
            let Some(generator) = generators.last_mut() else {
                return Err(vec![self.error_here("filtro sem gerador")]);
            };
            generator.span.end = condition.span.end;
            generator.condition = Some(condition);
        }
        Ok(generators)
    }
}
