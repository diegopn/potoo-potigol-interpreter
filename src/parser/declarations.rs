use super::*;

impl Parser {
    pub(super) fn parse_mutable_binding(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let start = self.advance().span.start;
        let (mut pattern, names) = self.parse_binding_names()?;
        let annotation = self.parse_binding_annotation(&mut pattern)?;
        if self.consume_operator(":=").is_none() && self.consume_operator("=").is_none() {
            return Err(vec![
                self.error_here("esperava ':=' ou '=' após a variável"),
            ]);
        }
        let value = if names > 1 {
            self.parse_expression_sequence()?.0
        } else {
            self.parse_expression(0)?
        };
        let end = value.span.end;
        Ok(self.stmt(
            start,
            end,
            StmtKind::Binding {
                pattern,
                annotation,
                mutable: true,
                value,
            },
        ))
    }

    pub(super) fn parse_immutable_binding(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let start = self
            .consume_keyword("val")
            .map_or(self.current().span.start, |token| token.span.start);
        let (mut pattern, names) = self.parse_binding_names()?;
        let annotation = self.parse_binding_annotation(&mut pattern)?;
        if self.consume_operator("=").is_none() {
            return Err(vec![self.error_here("esperava '=' na declaração de valor")]);
        }
        let value = if names > 1 {
            self.parse_expression_sequence()?.0
        } else {
            self.parse_expression(0)?
        };
        let end = value.span.end;
        Ok(self.stmt(
            start,
            end,
            StmtKind::Binding {
                pattern,
                annotation,
                mutable: false,
                value,
            },
        ))
    }

    pub(super) fn parse_binding_names(&mut self) -> Result<(Pattern, usize), Vec<Diagnostic>> {
        let mut patterns = Vec::new();
        loop {
            let token = self.expect_identifier()?;
            let name = self.identifier_value(&token)?;
            if name == "_" {
                return Err(vec![
                    self.error_at("esperava um nome para a declaração", token.span),
                ]);
            }
            patterns.push(Pattern {
                id: self.id(),
                span: token.span,
                annotation: None,
                kind: PatternKind::Binding(name),
            });
            if self.consume_symbol(',').is_none() {
                break;
            }
        }
        let count = patterns.len();
        if count == 1 {
            return Ok((patterns.remove(0), count));
        }
        let span = SourceSpan {
            start: patterns[0].span.start,
            end: patterns[count - 1].span.end,
        };
        Ok((
            Pattern {
                id: self.id(),
                span,
                annotation: None,
                kind: PatternKind::Tuple(patterns),
            },
            count,
        ))
    }

    pub(super) fn parse_binding_annotation(
        &mut self,
        pattern: &mut Pattern,
    ) -> Result<Option<TypeExpr>, Vec<Diagnostic>> {
        self.skip_newlines();
        let Some(annotation) = pattern.annotation.take() else {
            return if self.consume_symbol(':').is_some() {
                Ok(Some(self.parse_type_expression()?))
            } else {
                Ok(None)
            };
        };
        if self.consume_operator("=>").is_none() {
            return Ok(Some(annotation));
        }
        let result = self.parse_type_expression()?;
        let parameters = match annotation.kind {
            TypeExprKind::Tuple(parameters) => parameters,
            kind => vec![TypeExpr {
                id: annotation.id,
                span: annotation.span,
                kind,
            }],
        };
        Ok(Some(TypeExpr {
            id: self.id(),
            span: SourceSpan {
                start: annotation.span.start,
                end: result.span.end,
            },
            kind: TypeExprKind::Function(parameters, Box::new(result)),
        }))
    }

    pub(super) fn parse_function_declaration(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let declaration = self.parse_function_signature()?;
        let start = declaration.span.start;
        let body = if self.consume_operator("=").is_some() {
            FunctionBody::Expression(Box::new(self.parse_expression(0)?))
        } else {
            let block = self.parse_function_body_block()?;
            self.expect_keyword("fim")?;
            FunctionBody::Block(block)
        };
        let end = match &body {
            FunctionBody::Expression(expression) => expression.span.end,
            FunctionBody::Block(block) => block.span.end,
            FunctionBody::Abstract => declaration.span.end,
        };
        let function = FunctionDecl {
            body,
            span: SourceSpan { start, end },
            ..declaration
        };
        Ok(self.stmt(start, end, StmtKind::Function(function)))
    }

    pub(super) fn parse_function_body_block(&mut self) -> Result<Block, Vec<Diagnostic>> {
        self.skip_newlines();
        let start = self.current().span.start;
        let mut statements = Vec::new();
        loop {
            self.skip_separators();
            if self.is_eof() || self.at_keyword("fim") {
                break;
            }
            if self.at_keyword("retorne") {
                let return_start = self.advance().span.start;
                self.skip_newlines();
                if self.is_eof() || self.at_keyword("fim") || self.at_symbol(';') {
                    return Err(vec![self.error_here("'retorne' exige uma expressão")]);
                }
                let value = self.parse_expression(0)?;
                let end = value.span.end;
                statements.push(self.stmt(return_start, end, StmtKind::Return(Some(value))));
                self.skip_separators();
                if !self.at_keyword("fim") {
                    return Err(vec![
                        self.error_here("'retorne' deve ser a última expressão da função"),
                    ]);
                }
                break;
            }
            statements.push(self.parse_statement()?);
        }
        let end = self.current().span.start;
        Ok(Block {
            id: self.id(),
            statements,
            span: SourceSpan { start, end },
        })
    }

    pub(super) fn parse_function_signature(&mut self) -> Result<FunctionDecl, Vec<Diagnostic>> {
        let name_token = self.expect_identifier()?;
        let name = self.identifier_value(&name_token)?;
        self.expect_symbol('(')?;
        let parameters = self.parse_parameters(')', true)?;
        self.skip_newlines();
        self.expect_symbol(')')?;
        self.skip_newlines();
        let return_type = if self.consume_symbol(':').is_some() {
            Some(self.parse_type_expression()?)
        } else {
            None
        };
        let end = return_type
            .as_ref()
            .map_or(self.previous().span.end, |ty| ty.span.end);
        Ok(FunctionDecl {
            name,
            parameters,
            return_type,
            body: FunctionBody::Expression(Box::new(Expr {
                id: self.id(),
                span: SourceSpan { start: end, end },
                kind: ExprKind::Tuple(Vec::new()),
            })),
            id: self.id(),
            span: SourceSpan {
                start: name_token.span.start,
                end,
            },
        })
    }

    pub(super) fn parse_type_declaration(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        let start = self.advance().span.start;
        self.skip_newlines();
        let abstract_type = self.consume_keyword("abstrato").is_some();
        let name_token = self.expect_identifier()?;
        let name = self.identifier_value(&name_token)?;
        if self.consume_operator("=").is_some() {
            if abstract_type {
                return Err(vec![self.error_here("alias de tipo não pode ser abstrato")]);
            }
            let target = self.parse_type_expression()?;
            let end = target.span.end;
            return Ok(self.stmt(start, end, StmtKind::TypeAlias { name, target }));
        }
        let mut parents = Vec::new();
        if self.consume_symbol(':').is_some() {
            loop {
                let parent = self.expect_identifier()?;
                parents.push(self.identifier_value(&parent)?);
                if self.consume_symbol(',').is_none() {
                    break;
                }
                self.skip_newlines();
            }
        }
        self.skip_separators();
        let mut fields = Vec::new();
        let mut methods = Vec::new();
        while !self.is_eof() && !self.at_keyword("fim") {
            self.skip_separators();
            if self.at_keyword("fim") || self.is_eof() {
                break;
            }
            let before = self.index;
            if self.consume_keyword("def").is_some()
                || self.looks_like_function_declaration()
                || (abstract_type && self.looks_like_empty_function_body_declaration())
            {
                let mut method = self.parse_function_signature()?;
                self.skip_newlines();
                // RC2's bodyless `dcl_fun` production requires an explicit result type.
                let body = if self.consume_operator("=").is_some() {
                    FunctionBody::Expression(Box::new(self.parse_expression(0)?))
                } else if abstract_type && method.return_type.is_some() && self.starts_type_member()
                {
                    FunctionBody::Abstract
                } else {
                    let block = self.parse_function_body_block()?;
                    self.expect_keyword("fim")?;
                    FunctionBody::Block(block)
                };
                method.span.end = match &body {
                    FunctionBody::Expression(expression) => expression.span.end,
                    FunctionBody::Block(block) => block.span.end,
                    FunctionBody::Abstract => method.span.end,
                };
                method.body = body;
                methods.push(method);
            } else {
                fields.extend(self.parse_type_field()?);
            }
            if self.index == before {
                return Err(vec![self.error_here("declaração de tipo sem progresso")]);
            }
            self.skip_separators();
        }
        let end = self.current().span.start;
        self.expect_keyword("fim")?;
        let declaration = TypeDecl {
            id: self.id(),
            name,
            parents,
            abstract_type,
            fields,
            methods,
            span: SourceSpan { start, end },
        };
        Ok(self.stmt(start, self.previous().span.end, StmtKind::Type(declaration)))
    }

    pub(super) fn parse_type_field(&mut self) -> Result<Vec<TypeField>, Vec<Diagnostic>> {
        let mutable = self.consume_keyword("var").is_some();
        if !mutable {
            self.consume_keyword("val");
        }
        let mut names = vec![self.expect_identifier()?];
        while self.consume_symbol(',').is_some() {
            names.push(self.expect_identifier()?);
        }
        let annotation = if self.consume_symbol(':').is_some() {
            Some(self.parse_type_expression()?)
        } else {
            None
        };
        let default_value =
            if self.consume_operator("=").is_some() || self.consume_operator(":=").is_some() {
                Some(self.parse_expression_sequence()?.0)
            } else {
                None
            };
        if annotation.is_none() && default_value.is_none() {
            return Err(vec![
                self.error_here("atributo precisa de um tipo ou valor inicial"),
            ]);
        }
        let values = match default_value {
            Some(Expr {
                kind: ExprKind::Tuple(values),
                ..
            }) if names.len() == values.len() => values.into_iter().map(Some).collect(),
            value if names.len() == 1 => vec![value],
            Some(value) => {
                return Err(vec![self.error_at(
                    "quantidade de valores iniciais diferente da quantidade de atributos",
                    value.span,
                )]);
            }
            None => vec![None; names.len()],
        };
        let end = values.iter().flatten().last().map_or_else(
            || {
                annotation
                    .as_ref()
                    .map_or(names[0].span.end, |ty| ty.span.end)
            },
            |value| value.span.end,
        );
        let mut fields = Vec::with_capacity(names.len());
        for (name_token, default_value) in names.into_iter().zip(values) {
            fields.push(TypeField {
                id: self.id(),
                name: self.identifier_value(&name_token)?,
                annotation: annotation
                    .as_ref()
                    .map(|annotation| self.type_expr_with_fresh_ids(annotation)),
                mutable,
                constructor_parameter: default_value.is_none(),
                default_value,
                span: SourceSpan {
                    start: name_token.span.start,
                    end,
                },
            });
        }
        Ok(fields)
    }
}
