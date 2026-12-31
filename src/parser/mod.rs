use crate::ast::{
    Block, Expr, ExprKind, ForGenerator, ForSource, FunctionBody, FunctionDecl, MatchCase, NodeId,
    Parameter, Pattern, PatternKind, Program, Stmt, StmtKind, StringPart, TypeDecl, TypeExpr,
    TypeExprKind, TypeField,
};
use crate::{
    Diagnostic, DiagnosticKind, ExecutionOptions, SourceLocation, SourceSpan, Token, TokenKind, lex,
};

/// Parses a complete Potigol source file using the default nesting limit.
pub fn parse(source: &str) -> Result<Program, Vec<Diagnostic>> {
    parse_with_options(source, ExecutionOptions::default())
}

/// Parses a Potigol source file using host-provided resource limits.
pub fn parse_with_options(
    source: &str,
    options: ExecutionOptions,
) -> Result<Program, Vec<Diagnostic>> {
    let tokens = lex(source)?;
    Parser::new(tokens, options.max_parse_depth).parse_program()
}

/// Completes open conditionals in a debug prefix without executing the source.
/// Open loops, functions, types and incomplete expressions remain errors.
pub fn complete_debug_prefix(prefix: &str) -> Option<String> {
    if prefix.trim().is_empty() {
        return Some(String::new());
    }
    let tokens = lex(prefix).ok()?;
    let mut parser = Parser::new(tokens, ExecutionOptions::default().max_parse_depth);
    parser.debug_prefix = true;
    parser.parse_program().ok()?;
    let mut completed = prefix.to_owned();
    for _ in 0..parser.closed_conditionals {
        if !completed.ends_with(['\n', '\r']) {
            completed.push('\n');
        }
        completed.push_str("fim\n");
    }
    parse(&completed).ok()?;
    Some(completed)
}

pub(crate) fn begins_expression_continuation(kind: &TokenKind) -> bool {
    matches!(kind, TokenKind::Operator(operator) if matches!(operator.as_str(), "+" | "-" | "*" | "/" | "^" | "==" | "<>" | "<" | "<=" | ">" | ">=" | "::"))
        || matches!(kind, TokenKind::Symbol('.' | '(' | '['))
        || matches!(kind, TokenKind::Identifier(word) if matches!(word.as_str(), "e" | "ou" | "div" | "mod" | "formato"))
}

struct Parser {
    tokens: Vec<Token>,
    last_fim_index: Option<usize>,
    last_equals_index: Option<usize>,
    index: usize,
    next_id: u32,
    depth: usize,
    max_depth: usize,
    debug_prefix: bool,
    closed_conditionals: usize,
}

mod declarations;
mod expressions;
mod helpers;
mod literals;
mod lookahead;
mod loops;
mod patterns;
mod statements;
mod types;

use helpers::*;

impl Parser {
    fn new(tokens: Vec<Token>, max_depth: usize) -> Self {
        Self::with_next_id(tokens, max_depth, 0)
    }

    fn with_next_id(tokens: Vec<Token>, max_depth: usize, next_id: u32) -> Self {
        let last_fim_index = tokens
            .iter()
            .rposition(|token| matches!(&token.kind, TokenKind::Identifier(word) if word == "fim"));
        let last_equals_index = tokens.iter().rposition(
            |token| matches!(&token.kind, TokenKind::Operator(operator) if operator == "="),
        );
        Self {
            tokens,
            last_fim_index,
            last_equals_index,
            index: 0,
            next_id,
            depth: 0,
            max_depth: max_depth.max(1),
            debug_prefix: false,
            closed_conditionals: 0,
        }
    }

    fn parse_program(&mut self) -> Result<Program, Vec<Diagnostic>> {
        let start = self.current().span.start;
        let statements = self.parse_block_until(&[])?;
        let end = self.current().span.end;
        Ok(Program {
            id: self.id(),
            statements,
            span: SourceSpan { start, end },
        })
    }

    fn parse_block_until(&mut self, endings: &[&str]) -> Result<Vec<Stmt>, Vec<Diagnostic>> {
        self.parse_block_until_mode(endings, false)
    }

    fn parse_block_until_mode(
        &mut self,
        endings: &[&str],
        allow_inline_statements: bool,
    ) -> Result<Vec<Stmt>, Vec<Diagnostic>> {
        self.with_parse_depth(|parser| {
            parser.parse_block_until_inner(endings, allow_inline_statements)
        })
    }

    fn parse_block_until_inner(
        &mut self,
        endings: &[&str],
        _allow_inline_statements: bool,
    ) -> Result<Vec<Stmt>, Vec<Diagnostic>> {
        let mut statements = Vec::new();
        loop {
            self.skip_separators();
            if self.is_eof() || endings.iter().any(|word| self.at_keyword(word)) {
                return Ok(statements);
            }
            let before = self.index;
            let statement = self.parse_statement()?;
            if self.index == before {
                return Err(vec![
                    self.error_here("não foi possível avançar ao analisar o bloco"),
                ]);
            }
            statements.push(statement);
        }
    }
    fn skip_newlines_before_continuation(&mut self) {
        let mut next = self.index;
        while matches!(
            self.tokens.get(next).map(|token| &token.kind),
            Some(TokenKind::Newline)
        ) {
            next += 1;
        }
        if self.token_at(next, begins_expression_continuation) {
            self.skip_newlines();
        }
    }

    fn skip_separators(&mut self) {
        while self.at_newline() || self.at_symbol(';') {
            self.advance();
        }
    }

    fn skip_newlines(&mut self) {
        while self.at_newline() {
            self.advance();
        }
    }

    fn at_newline(&self) -> bool {
        matches!(self.current().kind, TokenKind::Newline)
    }

    fn at_keyword(&self, keyword: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(word) if word == keyword)
    }

    fn consume_keyword(&mut self, keyword: &str) -> Option<Token> {
        if self.at_keyword(keyword) {
            Some(self.advance().clone())
        } else {
            None
        }
    }

    fn expect_conditional_end(&mut self) -> Result<Token, Vec<Diagnostic>> {
        if self.debug_prefix && self.is_eof() {
            self.closed_conditionals += 1;
            Ok(self.current().clone())
        } else {
            self.expect_keyword("fim")
        }
    }

    fn expect_keyword(&mut self, keyword: &str) -> Result<Token, Vec<Diagnostic>> {
        self.consume_keyword(keyword)
            .ok_or_else(|| vec![self.error_here(format!("esperava '{keyword}'"))])
    }

    fn at_symbol(&self, symbol: char) -> bool {
        matches!(self.current().kind, TokenKind::Symbol(found) if found == symbol)
    }

    fn consume_symbol(&mut self, symbol: char) -> Option<Token> {
        self.skip_newlines();
        if self.at_symbol(symbol) {
            Some(self.advance().clone())
        } else {
            None
        }
    }

    fn expect_symbol(&mut self, symbol: char) -> Result<Token, Vec<Diagnostic>> {
        self.consume_symbol(symbol)
            .ok_or_else(|| vec![self.error_here(format!("esperava '{symbol}'"))])
    }

    fn consume_operator(&mut self, operator: &str) -> Option<Token> {
        self.skip_newlines();
        if matches!(&self.current().kind, TokenKind::Operator(found) if found == operator) {
            Some(self.advance().clone())
        } else {
            None
        }
    }

    fn expect_operator(&mut self, operator: &str) -> Result<Token, Vec<Diagnostic>> {
        self.consume_operator(operator)
            .ok_or_else(|| vec![self.error_here(format!("esperava '{operator}'"))])
    }

    fn expect_identifier(&mut self) -> Result<Token, Vec<Diagnostic>> {
        self.skip_newlines();
        if let TokenKind::Identifier(word) = &self.current().kind
            && !is_reserved_keyword(word)
        {
            return Ok(self.advance().clone());
        }
        Err(vec![self.error_here("esperava um identificador")])
    }

    fn identifier_value(&self, token: &Token) -> Result<String, Vec<Diagnostic>> {
        match &token.kind {
            TokenKind::Identifier(value) => Ok(value.clone()),
            _ => Err(vec![self.error_at("esperava um identificador", token.span)]),
        }
    }

    fn current(&self) -> &Token {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.index.saturating_sub(1).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> &Token {
        if self.is_eof() {
            return self.current();
        }
        self.index += 1;
        self.previous()
    }

    fn is_eof(&self) -> bool {
        matches!(self.current().kind, TokenKind::Eof)
    }

    fn token_at(&self, index: usize, predicate: impl FnOnce(&TokenKind) -> bool) -> bool {
        self.tokens
            .get(index)
            .is_some_and(|token| predicate(&token.kind))
    }

    fn id(&mut self) -> NodeId {
        let id = NodeId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    fn type_expr_with_fresh_ids(&mut self, expression: &TypeExpr) -> TypeExpr {
        let kind = match &expression.kind {
            TypeExprKind::Named(name, arguments) => TypeExprKind::Named(
                name.clone(),
                arguments
                    .iter()
                    .map(|argument| self.type_expr_with_fresh_ids(argument))
                    .collect(),
            ),
            TypeExprKind::Tuple(elements) => TypeExprKind::Tuple(
                elements
                    .iter()
                    .map(|element| self.type_expr_with_fresh_ids(element))
                    .collect(),
            ),
            TypeExprKind::Function(parameters, result) => TypeExprKind::Function(
                parameters
                    .iter()
                    .map(|parameter| self.type_expr_with_fresh_ids(parameter))
                    .collect(),
                Box::new(self.type_expr_with_fresh_ids(result)),
            ),
        };
        TypeExpr {
            id: self.id(),
            span: expression.span,
            kind,
        }
    }

    fn expr(&mut self, span: SourceSpan, kind: ExprKind) -> Expr {
        Expr {
            id: self.id(),
            span,
            kind,
        }
    }

    fn stmt(&mut self, start: SourceLocation, end: SourceLocation, kind: StmtKind) -> Stmt {
        Stmt {
            id: self.id(),
            span: SourceSpan { start, end },
            kind,
        }
    }

    fn error_here(&self, message: impl Into<String>) -> Diagnostic {
        self.error_at(message, self.current().span)
    }

    fn error_at(&self, message: impl Into<String>, span: SourceSpan) -> Diagnostic {
        Diagnostic::new(DiagnosticKind::Syntax, message, span)
    }

    fn with_parse_depth<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, Vec<Diagnostic>>,
    ) -> Result<T, Vec<Diagnostic>> {
        self.depth += 1;
        if self.depth > self.max_depth {
            self.depth -= 1;
            return Err(vec![
                self.error_here("aninhamento excedeu o limite do analisador"),
            ]);
        }
        let result = parse(self);
        self.depth -= 1;
        result
    }
}
