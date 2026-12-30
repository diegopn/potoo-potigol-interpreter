use super::*;

impl Parser {
    pub(super) fn parse_statement(&mut self) -> Result<Stmt, Vec<Diagnostic>> {
        if self.at_keyword("retorne") {
            let start = self.advance().span.start;
            if self.is_eof()
                || self.at_symbol(';')
                || self.at_keyword("fim")
                || self.at_keyword("senão")
                || self.at_keyword("senao")
            {
                return Err(vec![self.error_here("'retorne' exige uma expressão")]);
            }
            let value = self.parse_expression(0)?;
            let end = value.span.end;
            return Ok(self.stmt(start, end, StmtKind::Return(Some(value))));
        }
        if self.at_keyword("var") {
            return self.parse_mutable_binding();
        }
        if self.at_keyword("tipo") {
            return self.parse_type_declaration();
        }
        if self.at_keyword("val") {
            return self.parse_immutable_binding();
        }
        if self.at_keyword("use") {
            let start = self.advance().span.start;
            self.skip_newlines();
            let token = self.advance().clone();
            let TokenKind::String(path) = token.kind else {
                return Err(vec![
                    self.error_at("esperava o caminho entre aspas", token.span),
                ]);
            };
            return Ok(self.stmt(
                start,
                token.span.end,
                StmtKind::Import(decode_string_escapes(&path)),
            ));
        }
        if self.at_keyword("faça") || self.at_keyword("faca") {
            return self.parse_standalone_block();
        }
        if self.consume_keyword("def").is_some() {
            return self.parse_function_declaration();
        }
        if let TokenKind::Identifier(word) = &self.current().kind
            && let Some(newline) = crate::editor_output_line_break(word)
        {
            let token = self.advance().clone();
            // A following output command cannot be the argument of this one.
            // Report the missing argument here so editor recovery preserves
            // the following statement instead of masking it.
            let missing_argument = self.tokens[self.index..]
                .iter()
                .find(|next| !matches!(next.kind, TokenKind::Newline))
                .is_none_or(|next| match &next.kind {
                    TokenKind::Eof => true,
                    TokenKind::Identifier(word) => matches!(word.as_str(), "escreva" | "imprima"),
                    _ => false,
                });
            if missing_argument {
                let end = token.span.end;
                return Err(vec![self.error_at(
                    "esperava uma expressão",
                    SourceSpan { start: end, end },
                )]);
            }
            let value = self.parse_expression(0)?;
            return Ok(self.stmt(
                token.span.start,
                value.span.end,
                StmtKind::Output { newline, value },
            ));
        }
        if self.at_keyword("enquanto") {
            return self.parse_while_statement();
        }
        if self.at_keyword("para") {
            return self.parse_for_statement();
        }
        if self.looks_like_function_declaration()
            || (self.depth == 1 && self.looks_like_empty_function_body_declaration())
        {
            return self.parse_function_declaration();
        }
        if self.looks_like_immutable_binding() {
            return self.parse_immutable_binding();
        }

        let (expression, target_count) = self.parse_expression_sequence()?;
        if self.consume_operator(":=").is_some() {
            let targets = match (&expression.kind, target_count) {
                (ExprKind::Tuple(targets), count) if count > 1 => targets.as_slice(),
                (_, 1) => std::slice::from_ref(&expression),
                _ => &[],
            };
            if targets.is_empty()
                || !targets
                    .iter()
                    .all(|target| is_assignment_target(&target.kind))
            {
                return Err(vec![
                    self.error_at("alvo de atribuição inválido", expression.span),
                ]);
            }
            let value = if target_count > 1 {
                self.parse_expression_sequence()?.0
            } else {
                self.parse_expression(0)?
            };
            let span_start = expression.span.start;
            let span_end = value.span.end;
            return Ok(self.stmt(
                span_start,
                span_end,
                StmtKind::Assignment {
                    target: expression,
                    value,
                },
            ));
        }
        if target_count > 1 {
            return Err(vec![self.error_at(
                "expressão não pode conter uma lista de valores sem parênteses",
                expression.span,
            )]);
        }
        let span = expression.span;
        Ok(self.stmt(span.start, span.end, StmtKind::Expression(expression)))
    }
}
