use crate::SourceSpan;
use crate::ast::{
    Block, Expr, ExprKind, ForGenerator, ForSource, FunctionBody, Stmt, StmtKind, StringPart,
};
use std::ops::Range;

/// Original source text used to explain a statement in an editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorExpression {
    pub text: Option<String>,
    pub target: Option<String>,
    /// UTF-8 byte range of the first integer literal in `text`, excluding its sign.
    pub integer_range: Option<Range<usize>>,
}

/// Returns expression and target text for a statement at a one-based position.
/// An invalid program or an unrecognized position produces no result.
pub fn editor_expression(source: &str, line: usize, column: usize) -> Option<EditorExpression> {
    let program = crate::parse(source).ok()?;
    let position = (line, column);
    if line == 0 || column == 0 {
        return None;
    }
    let mut parts = find_statements(source, &program.statements, position)?;
    parts.integer_range = parts.text.as_deref().and_then(|text| {
        use crate::lexer::{TokenKind, lex_for_editor};
        lex_for_editor(text)
            .into_iter()
            .find(|token| matches!(token.kind, TokenKind::Integer(_)))
            .map(|token| token.span.start.byte_offset..token.span.end.byte_offset)
    });
    Some(parts)
}

fn original(source: &str, span: SourceSpan) -> Option<String> {
    source
        .get(span.start.byte_offset..span.end.byte_offset)
        .map(str::to_owned)
}

fn starts_at(span: SourceSpan, position: (usize, usize)) -> bool {
    (span.start.line, span.start.column) == position
}

fn parts(source: &str, expression: &Expr) -> Option<EditorExpression> {
    let value = match &expression.kind {
        ExprKind::Conditional { condition, .. } | ExprKind::While { condition, .. } => condition,
        ExprKind::Match { value, .. } => value,
        _ => return None,
    };
    Some(EditorExpression {
        text: original(source, value.span),
        target: None,
        integer_range: None,
    })
}

fn find_statements(
    source: &str,
    statements: &[Stmt],
    position: (usize, usize),
) -> Option<EditorExpression> {
    for statement in statements {
        if starts_at(statement.span, position) {
            let (text, target) = match &statement.kind {
                StmtKind::Binding { pattern, value, .. } => (
                    parts(source, value).and_then(|parts| parts.text),
                    original(source, pattern.span),
                ),
                StmtKind::Assignment { target, value } => {
                    (original(source, value.span), original(source, target.span))
                }
                StmtKind::Output { value, .. } => (original(source, value.span), None),
                StmtKind::Return(Some(value)) => (original(source, value.span), None),
                StmtKind::Expression(value) => return parts(source, value),
                StmtKind::While { condition, .. } => (original(source, condition.span), None),
                _ => return None,
            };
            return Some(EditorExpression {
                text,
                target,
                integer_range: None,
            });
        }
        let found = match &statement.kind {
            StmtKind::Binding { value, .. }
            | StmtKind::Output { value, .. }
            | StmtKind::Expression(value)
            | StmtKind::Return(Some(value)) => find_expression(source, value, position),
            StmtKind::Assignment { target, value } => find_expression(source, target, position)
                .or_else(|| find_expression(source, value, position)),
            StmtKind::Function(function) => find_body(source, &function.body, position),
            StmtKind::Type(declaration) => declaration
                .methods
                .iter()
                .find_map(|method| find_body(source, &method.body, position)),
            StmtKind::Block(block) => find_block(source, block, position),
            StmtKind::While { condition, body } => find_expression(source, condition, position)
                .or_else(|| find_block(source, body, position)),
            StmtKind::For { generators, body } => find_generators(source, generators, position)
                .or_else(|| find_block(source, body, position)),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn find_block(source: &str, block: &Block, position: (usize, usize)) -> Option<EditorExpression> {
    find_statements(source, &block.statements, position)
}

fn find_body(
    source: &str,
    body: &FunctionBody,
    position: (usize, usize),
) -> Option<EditorExpression> {
    match body {
        FunctionBody::Expression(value) => find_expression(source, value, position),
        FunctionBody::Block(block) => find_block(source, block, position),
        FunctionBody::Abstract => None,
    }
}

fn find_generators(
    source: &str,
    generators: &[ForGenerator],
    position: (usize, usize),
) -> Option<EditorExpression> {
    for generator in generators {
        if let Some(condition) = &generator.condition {
            if starts_at(condition.span, position) {
                return Some(EditorExpression {
                    text: original(source, condition.span),
                    target: None,
                    integer_range: None,
                });
            }
            if let Some(found) = find_expression(source, condition, position) {
                return Some(found);
            }
        }
        let found = match &generator.source {
            ForSource::Range { start, end, step } => find_expression(source, start, position)
                .or_else(|| find_expression(source, end, position))
                .or_else(|| {
                    step.as_ref()
                        .and_then(|step| find_expression(source, step, position))
                }),
            ForSource::Iterable(value) => find_expression(source, value, position),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

fn find_expression(
    source: &str,
    expression: &Expr,
    position: (usize, usize),
) -> Option<EditorExpression> {
    if starts_at(expression.span, position) {
        if let Some(parts) = parts(source, expression) {
            return Some(parts);
        }
    }
    match &expression.kind {
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => find_expression(source, condition, position)
            .or_else(|| find_block(source, then_branch, position))
            .or_else(|| {
                else_branch
                    .as_ref()
                    .and_then(|block| find_block(source, block, position))
            }),
        ExprKind::Tuple(values) | ExprKind::List(values) => values
            .iter()
            .find_map(|value| find_expression(source, value, position)),
        ExprKind::Text(parts) => parts.iter().find_map(|part| match part {
            StringPart::Expression(value) => find_expression(source, value, position),
            _ => None,
        }),
        ExprKind::Unary { operand, .. } => find_expression(source, operand, position),
        ExprKind::Binary { left, right, .. } => find_expression(source, left, position)
            .or_else(|| find_expression(source, right, position)),
        ExprKind::Call { callee, arguments } => {
            find_expression(source, callee, position).or_else(|| {
                arguments
                    .iter()
                    .find_map(|value| find_expression(source, value, position))
            })
        }
        ExprKind::Member { receiver, .. } => find_expression(source, receiver, position),
        ExprKind::Index { receiver, indices } => find_expression(source, receiver, position)
            .or_else(|| {
                indices
                    .iter()
                    .find_map(|value| find_expression(source, value, position))
            }),
        ExprKind::Lambda { body, .. } => find_body(source, body, position),
        ExprKind::Match { value, cases } => {
            find_expression(source, value, position).or_else(|| {
                cases.iter().find_map(|case| {
                    case.guard
                        .as_ref()
                        .and_then(|guard| find_expression(source, guard, position))
                        .or_else(|| find_block(source, &case.value, position))
                })
            })
        }
        ExprKind::Comprehension { generators, body } | ExprKind::For { generators, body } => {
            find_generators(source, generators, position)
                .or_else(|| find_block(source, body, position))
        }
        ExprKind::Block(block) => find_block(source, block, position),
        ExprKind::While { condition, body } => find_expression(source, condition, position)
            .or_else(|| find_block(source, body, position)),
        _ => None,
    }
}
