use crate::ast::{
    Block, Expr, ExprKind, ForGenerator, ForSource, FunctionBody, Stmt, StmtKind, StringPart,
};

/// A direct boolean literal used as a decision condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstantCondition {
    pub value: bool,
    pub line: usize,
    pub column: usize,
}

/// Returns direct boolean conditions in a valid source file.
pub fn constant_conditions(source: &str) -> Vec<ConstantCondition> {
    let Ok(program) = crate::parse(source) else {
        return Vec::new();
    };
    let mut conditions = Vec::new();
    statements(&program.statements, &mut conditions);
    conditions.sort_by_key(|condition| (condition.line, condition.column));
    conditions
}

fn statements(statements: &[Stmt], conditions: &mut Vec<ConstantCondition>) {
    for statement in statements {
        match &statement.kind {
            StmtKind::Binding { value, .. }
            | StmtKind::Output { value, .. }
            | StmtKind::Expression(value) => expression(value, conditions),
            StmtKind::Assignment { target, value } => {
                expression(target, conditions);
                expression(value, conditions);
            }
            StmtKind::Function(function) => function_body(&function.body, conditions),
            StmtKind::Type(declaration) => {
                for field in &declaration.fields {
                    if let Some(value) = &field.default_value {
                        expression(value, conditions);
                    }
                }
                for method in &declaration.methods {
                    function_body(&method.body, conditions);
                }
            }
            StmtKind::Block(body) => block(body, conditions),
            StmtKind::Return(Some(value)) => expression(value, conditions),
            StmtKind::While { condition, body } => {
                expression(condition, conditions);
                block(body, conditions);
            }
            StmtKind::For { generators, body } => {
                for_generator_list(generators, conditions);
                block(body, conditions);
            }
            StmtKind::TypeAlias { .. } | StmtKind::Import(_) | StmtKind::Return(None) => {}
        }
    }
}

fn block(body: &Block, conditions: &mut Vec<ConstantCondition>) {
    statements(&body.statements, conditions);
}

fn function_body(body: &FunctionBody, conditions: &mut Vec<ConstantCondition>) {
    match body {
        FunctionBody::Expression(value) => expression(value, conditions),
        FunctionBody::Block(body) => block(body, conditions),
        FunctionBody::Abstract => {}
    }
}

fn for_generator_list(generators: &[ForGenerator], conditions: &mut Vec<ConstantCondition>) {
    for generator in generators {
        match &generator.source {
            ForSource::Range { start, end, step } => {
                expression(start, conditions);
                expression(end, conditions);
                if let Some(step) = step {
                    expression(step, conditions);
                }
            }
            ForSource::Iterable(value) => expression(value, conditions),
        }
        if let Some(condition) = &generator.condition {
            expression(condition, conditions);
        }
    }
}

fn expression(value: &Expr, conditions: &mut Vec<ConstantCondition>) {
    match &value.kind {
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => {
            if let ExprKind::Logical(value) = condition.kind {
                conditions.push(ConstantCondition {
                    value,
                    line: condition.span.start.line,
                    column: condition.span.start.column,
                });
            }
            expression(condition, conditions);
            block(then_branch, conditions);
            if let Some(body) = else_branch {
                block(body, conditions);
            }
        }
        ExprKind::Tuple(values) | ExprKind::List(values) => {
            for value in values {
                expression(value, conditions);
            }
        }
        ExprKind::Text(parts) => {
            for part in parts {
                if let StringPart::Expression(value) = part {
                    expression(value, conditions);
                }
            }
        }
        ExprKind::Unary { operand, .. } => expression(operand, conditions),
        ExprKind::Binary { left, right, .. } => {
            expression(left, conditions);
            expression(right, conditions);
        }
        ExprKind::Call { callee, arguments } => {
            expression(callee, conditions);
            for argument in arguments {
                expression(argument, conditions);
            }
        }
        ExprKind::Member { receiver, .. } => expression(receiver, conditions),
        ExprKind::Index { receiver, indices } => {
            expression(receiver, conditions);
            for index in indices {
                expression(index, conditions);
            }
        }
        ExprKind::Lambda { body, .. } => function_body(body, conditions),
        ExprKind::Match { value, cases } => {
            expression(value, conditions);
            for case in cases {
                if let Some(guard) = &case.guard {
                    expression(guard, conditions);
                }
                block(&case.value, conditions);
            }
        }
        ExprKind::Comprehension { generators, body } | ExprKind::For { generators, body } => {
            for_generator_list(generators, conditions);
            block(body, conditions);
        }
        ExprKind::Block(body) => block(body, conditions),
        ExprKind::While { condition, body } => {
            expression(condition, conditions);
            block(body, conditions);
        }
        _ => {}
    }
}
