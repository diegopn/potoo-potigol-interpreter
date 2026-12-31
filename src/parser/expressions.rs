use super::*;

impl Parser {
    pub(super) fn parse_expression(
        &mut self,
        minimum_precedence: u8,
    ) -> Result<Expr, Vec<Diagnostic>> {
        self.with_parse_depth(|parser| parser.parse_expression_inner(minimum_precedence))
    }

    pub(super) fn parse_expression_sequence(&mut self) -> Result<(Expr, usize), Vec<Diagnostic>> {
        let first = self.parse_expression(0)?;
        let start = first.span.start;
        let mut elements = vec![first];
        loop {
            self.skip_newlines();
            if self.consume_symbol(',').is_none() {
                break;
            }
            self.skip_newlines();
            elements.push(self.parse_expression(0)?);
        }
        let count = elements.len();
        let end = elements.last().map_or(start, |element| element.span.end);
        let expression = if count == 1 {
            elements.remove(0)
        } else {
            self.expr(SourceSpan { start, end }, ExprKind::Tuple(elements))
        };
        Ok((expression, count))
    }

    pub(super) fn parse_expression_inner(
        &mut self,
        minimum_precedence: u8,
    ) -> Result<Expr, Vec<Diagnostic>> {
        let mut left = self.parse_prefix_expression()?;
        let mut operator_depth = 0usize;
        loop {
            self.skip_newlines_before_continuation();
            self.skip_newlines();
            if self.at_symbol('(') || self.at_symbol('[') || self.at_symbol('.') {
                left = self.parse_postfix(left)?;
                continue;
            }
            let Some((operator, precedence, right_associative)) = self.current_binary_operator()
            else {
                break;
            };
            if precedence < minimum_precedence {
                break;
            }
            operator_depth += 1;
            if self.depth.saturating_add(operator_depth) > self.max_depth {
                return Err(vec![
                    self.error_here("aninhamento excedeu o limite do analisador"),
                ]);
            }
            self.advance();
            if matches!(&self.current().kind, TokenKind::Operator(op) if op == "+" || op == "-") {
                return Err(vec![self.error_here("use parênteses ao aplicar sinal após um operador binário, por exemplo 3 + (-2)")]);
            }
            let next_minimum = if right_associative {
                precedence
            } else {
                precedence + 1
            };
            let right = self.parse_expression(next_minimum)?;
            let span = SourceSpan {
                start: left.span.start,
                end: right.span.end,
            };
            left = self.expr(
                span,
                ExprKind::Binary {
                    left: Box::new(left),
                    operator,
                    right: Box::new(right),
                },
            );
        }
        if minimum_precedence == 0 && self.consume_operator("=>").is_some() {
            let span_start = left.span.start;
            let parameters = match left.kind {
                ExprKind::Identifier(name) => vec![Parameter {
                    id: self.id(),
                    name,
                    annotation: None,
                    mutable: false,
                    span: left.span,
                }],
                ExprKind::Tuple(elements) => elements
                    .into_iter()
                    .map(|element| match element.kind {
                        ExprKind::Identifier(name) => Ok(Parameter {
                            id: self.id(),
                            name,
                            annotation: None,
                            mutable: false,
                            span: element.span,
                        }),
                        _ => Err(vec![self.error_at(
                            "parâmetros de lambda devem ser identificadores",
                            element.span,
                        )]),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                _ => {
                    return Err(vec![
                        self.error_at("parâmetros inválidos para lambda", left.span),
                    ]);
                }
            };
            let body = self.parse_lambda_body(span_start)?;
            let span = SourceSpan {
                start: span_start,
                end: match &body {
                    FunctionBody::Expression(expression) => expression.span.end,
                    FunctionBody::Block(block) => block.span.end,
                    FunctionBody::Abstract => span_start,
                },
            };
            left = self.expr(span, ExprKind::Lambda { parameters, body });
        }
        Ok(left)
    }

    pub(super) fn parse_prefix_expression(&mut self) -> Result<Expr, Vec<Diagnostic>> {
        self.skip_newlines();
        let token = self.advance().clone();
        match token.kind {
            TokenKind::Integer(value) => i32::try_from(value)
                .map(|value| self.expr(token.span, ExprKind::Integer(value)))
                .map_err(|_| vec![self.error_at("inteiro fora do limite", token.span)]),
            TokenKind::Real(value) => Ok(self.expr(token.span, ExprKind::Real(value))),
            TokenKind::Character(value) => Ok(self.expr(token.span, ExprKind::Character(value))),
            TokenKind::String(value) => {
                let parts = self.parse_string_parts(&value, token.span)?;
                Ok(self.expr(token.span, ExprKind::Text(parts)))
            }
            TokenKind::Identifier(word) if word == "verdadeiro" => {
                Ok(self.expr(token.span, ExprKind::Logical(true)))
            }
            TokenKind::Identifier(word) if word == "falso" => {
                Ok(self.expr(token.span, ExprKind::Logical(false)))
            }
            TokenKind::Identifier(word) if word == "isto" => {
                Ok(self.expr(token.span, ExprKind::This))
            }
            TokenKind::Identifier(word) if word == "_" => {
                Ok(self.expr(token.span, ExprKind::Placeholder))
            }
            TokenKind::Identifier(word) if word == "se" => {
                self.parse_conditional_expression(token.span.start)
            }
            TokenKind::Identifier(word) if word == "escolha" => {
                self.parse_match_expression(token.span.start)
            }
            TokenKind::Identifier(word) if word == "para" => {
                self.parse_comprehension(token.span.start)
            }
            TokenKind::Identifier(word) if word == "enquanto" => {
                self.parse_while_construct(token.span.start)
            }
            TokenKind::Identifier(word) if matches!(word.as_str(), "faça" | "faca") => {
                self.parse_block_expression(token.span.start)
            }
            TokenKind::Identifier(word) if matches!(word.as_str(), "não" | "nao") => {
                let operand = self.parse_expression(3)?;
                let span = SourceSpan {
                    start: token.span.start,
                    end: operand.span.end,
                };
                Ok(self.expr(
                    span,
                    ExprKind::Unary {
                        operator: word,
                        operand: Box::new(operand),
                    },
                ))
            }
            TokenKind::Identifier(word) if is_reserved_keyword(&word) => {
                Err(vec![self.error_at("esperava uma expressão", token.span)])
            }
            TokenKind::Operator(operator) if operator == "-" => {
                if matches!(
                    self.current().kind,
                    TokenKind::Integer(value) if value == i64::from(i32::MAX) + 1
                ) {
                    let literal = self.advance().clone();
                    return Ok(self.expr(
                        SourceSpan {
                            start: token.span.start,
                            end: literal.span.end,
                        },
                        ExprKind::Integer(i32::MIN),
                    ));
                }
                let operand = self.parse_expression(7)?;
                let span = SourceSpan {
                    start: token.span.start,
                    end: operand.span.end,
                };
                Ok(self.expr(
                    span,
                    ExprKind::Unary {
                        operator,
                        operand: Box::new(operand),
                    },
                ))
            }
            TokenKind::Operator(operator) if operator == "+" => {
                let operand = self.parse_expression(7)?;
                let span = SourceSpan {
                    start: token.span.start,
                    end: operand.span.end,
                };
                Ok(self.expr(
                    span,
                    ExprKind::Unary {
                        operator,
                        operand: Box::new(operand),
                    },
                ))
            }
            TokenKind::Identifier(name) => Ok(self.expr(token.span, ExprKind::Identifier(name))),
            TokenKind::Symbol('(') => self.parse_parenthesized(token.span.start),
            TokenKind::Symbol('[') => self.parse_list(token.span.start),
            _ => Err(vec![self.error_at("esperava uma expressão", token.span)]),
        }
    }

    pub(super) fn parse_parenthesized(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        if self.at_symbol(')') {
            return Err(vec![
                self.error_here("tupla precisa de ao menos dois elementos"),
            ]);
        }
        if self.looks_like_lambda_parameters() {
            let parameters = self.parse_parameters(')', false)?;
            self.expect_symbol(')')?;
            self.skip_newlines();
            self.expect_operator("=>")?;
            let body = self.parse_lambda_body(start)?;
            let end = match &body {
                FunctionBody::Expression(expression) => expression.span.end,
                FunctionBody::Block(block) => block.span.end,
                FunctionBody::Abstract => start,
            };
            let span = SourceSpan { start, end };
            return Ok(self.expr(span, ExprKind::Lambda { parameters, body }));
        }
        let mut first = self.parse_expression(0)?;
        if self.consume_symbol(',').is_none() {
            self.skip_newlines();
            let end = self.expect_symbol(')')?.span.end;
            first.span = SourceSpan { start, end };
            return Ok(first);
        }
        let mut elements = vec![first];
        loop {
            self.skip_newlines();
            if self.at_symbol(')') {
                break;
            }
            elements.push(self.parse_expression(0)?);
            if self.consume_symbol(',').is_none() {
                break;
            }
        }
        if elements.len() < 2 {
            return Err(vec![
                self.error_here("tupla precisa de ao menos dois elementos"),
            ]);
        }
        let end = self.expect_symbol(')')?.span.end;
        Ok(self.expr(SourceSpan { start, end }, ExprKind::Tuple(elements)))
    }

    pub(super) fn parse_list(&mut self, start: SourceLocation) -> Result<Expr, Vec<Diagnostic>> {
        let mut elements = Vec::new();
        self.skip_newlines();
        if !self.at_symbol(']') {
            loop {
                elements.push(self.parse_expression(0)?);
                self.skip_newlines();
                if self.consume_symbol(',').is_none() {
                    break;
                }
                self.skip_newlines();
            }
        }
        let end = self.expect_symbol(']')?.span.end;
        Ok(self.expr(SourceSpan { start, end }, ExprKind::List(elements)))
    }

    pub(super) fn parse_postfix(&mut self, expression: Expr) -> Result<Expr, Vec<Diagnostic>> {
        if self.consume_symbol('(').is_some() {
            let mut arguments = Vec::new();
            self.skip_newlines();
            if !self.at_symbol(')') {
                loop {
                    arguments.push(self.parse_expression(0)?);
                    self.skip_newlines();
                    if self.consume_symbol(',').is_none() {
                        break;
                    }
                    self.skip_newlines();
                }
            }
            let end = self.expect_symbol(')')?.span.end;
            return Ok(self.expr(
                SourceSpan {
                    start: expression.span.start,
                    end,
                },
                ExprKind::Call {
                    callee: Box::new(expression),
                    arguments,
                },
            ));
        }
        if self.consume_symbol('[').is_some() {
            let index = self.parse_expression(0)?;
            let end = self.expect_symbol(']')?.span.end;
            return Ok(self.expr(
                SourceSpan {
                    start: expression.span.start,
                    end,
                },
                ExprKind::Index {
                    receiver: Box::new(expression),
                    indices: vec![index],
                },
            ));
        }
        if self.consume_symbol('.').is_some() {
            let member = self.expect_identifier()?;
            let name = self.identifier_value(&member)?;
            return Ok(self.expr(
                SourceSpan {
                    start: expression.span.start,
                    end: member.span.end,
                },
                ExprKind::Member {
                    receiver: Box::new(expression),
                    name,
                },
            ));
        }
        unreachable!("postfix must begin with a symbol")
    }

    pub(super) fn parse_conditional_expression(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        let condition = self.parse_expression(0)?;
        self.parse_conditional_branch(start, condition)
    }

    pub(super) fn parse_conditional_branch(
        &mut self,
        start: SourceLocation,
        condition: Expr,
    ) -> Result<Expr, Vec<Diagnostic>> {
        self.with_parse_depth(|parser| parser.parse_conditional_branch_inner(start, condition))
    }

    pub(super) fn parse_conditional_branch_inner(
        &mut self,
        start: SourceLocation,
        condition: Expr,
    ) -> Result<Expr, Vec<Diagnostic>> {
        self.consume_keyword("então")
            .or_else(|| self.consume_keyword("entao"));
        self.skip_newlines();
        let then_start = self.current().span.start;
        let then_statements =
            self.parse_block_until_mode(&["senãose", "senaose", "senão", "senao", "fim"], true)?;
        let then_end = self.current().span.start;
        let (else_branch, end) = if self.consume_keyword("senãose").is_some()
            || self.consume_keyword("senaose").is_some()
        {
            let nested_start = self.previous().span.start;
            let nested_condition = self.parse_expression(0)?;
            let nested = self.parse_conditional_branch(nested_start, nested_condition)?;
            let end = nested.span.end;
            let statement = self.stmt(
                nested.span.start,
                nested.span.end,
                StmtKind::Expression(nested),
            );
            (
                Some(Block {
                    id: self.id(),
                    statements: vec![statement],
                    span: SourceSpan {
                        start: nested_start,
                        end,
                    },
                }),
                end,
            )
        } else if self.consume_keyword("senão").is_some() || self.consume_keyword("senao").is_some()
        {
            self.skip_newlines();
            let else_start = self.current().span.start;
            let statements = self.parse_block_until_mode(&["fim"], true)?;
            let end = self.expect_conditional_end()?.span.end;
            (
                Some(Block {
                    id: self.id(),
                    statements,
                    span: SourceSpan {
                        start: else_start,
                        end: self.previous().span.start,
                    },
                }),
                end,
            )
        } else {
            let end = self.expect_conditional_end()?.span.end;
            (None, end)
        };
        let then_branch = Block {
            id: self.id(),
            statements: then_statements,
            span: SourceSpan {
                start: then_start,
                end: then_end,
            },
        };
        Ok(self.expr(
            SourceSpan { start, end },
            ExprKind::Conditional {
                condition: Box::new(condition),
                then_branch,
                else_branch,
            },
        ))
    }

    pub(super) fn parse_match_expression(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        let value = self.parse_expression(0)?;
        self.skip_newlines();
        let mut cases = Vec::new();
        while self.consume_keyword("caso").is_some() {
            let case_start = self.previous().span.start;
            let pattern = self.parse_pattern()?;
            self.skip_newlines();
            let guard = if self.consume_keyword("se").is_some() {
                Some(self.parse_expression(1)?)
            } else {
                None
            };
            self.expect_operator("=>")?;
            self.skip_newlines();
            let body_start = self.current().span.start;
            let statements = self.parse_block_until(&["caso", "fim"])?;
            let body_end = self.current().span.start;
            cases.push(MatchCase {
                id: self.id(),
                pattern,
                guard,
                value: Block {
                    id: self.id(),
                    statements,
                    span: SourceSpan {
                        start: body_start,
                        end: body_end,
                    },
                },
                span: SourceSpan {
                    start: case_start,
                    end: body_end,
                },
            });
            self.skip_newlines();
        }
        let end = self.expect_keyword("fim")?.span.end;
        if cases.is_empty() {
            return Err(vec![self.error_at(
                "'escolha' precisa de ao menos um caso",
                SourceSpan { start, end },
            )]);
        }
        Ok(self.expr(
            SourceSpan { start, end },
            ExprKind::Match {
                value: Box::new(value),
                cases,
            },
        ))
    }

    pub(super) fn parse_comprehension(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
        self.parse_for_construct(start)
    }

    pub(super) fn parse_block_expression(
        &mut self,
        start: SourceLocation,
    ) -> Result<Expr, Vec<Diagnostic>> {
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
        Ok(self.expr(SourceSpan { start, end }, ExprKind::Block(block)))
    }

    pub(super) fn parse_lambda_body(
        &mut self,
        start: SourceLocation,
    ) -> Result<FunctionBody, Vec<Diagnostic>> {
        let mut body_index = self.index;
        while matches!(
            self.tokens.get(body_index).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            body_index += 1;
        }
        let line_column = if self
            .tokens
            .get(body_index)
            .is_some_and(|body| body.span.start.line > start.line)
        {
            self.tokens[..self.index]
                .iter()
                .rev()
                .take_while(|token| token.span.start.line == start.line)
                .last()
                .map_or(start.column, |token| token.span.start.column)
        } else {
            start.column
        };
        if let Some(body) = self.tokens.get(body_index)
            && body.span.start.line > start.line
            && body.span.start.column > line_column
        {
            self.skip_newlines();
            let body_start = self.current().span.start;
            let mut statements = Vec::new();
            loop {
                self.skip_newlines();
                if self.is_eof() || self.current().span.start.column <= line_column {
                    break;
                }
                let before = self.index;
                statements.push(self.parse_statement()?);
                if self.index == before {
                    return Err(vec![self.error_here("corpo de lambda sem progresso")]);
                }
            }
            let end = statements.last().map_or(body_start, |stmt| stmt.span.end);
            return Ok(FunctionBody::Block(Block {
                id: self.id(),
                statements,
                span: SourceSpan {
                    start: body_start,
                    end,
                },
            }));
        }
        self.skip_newlines();
        Ok(FunctionBody::Expression(Box::new(
            self.parse_expression(0)?,
        )))
    }
}
