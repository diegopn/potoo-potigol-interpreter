use super::*;

pub(in crate::interpreter) fn count_placeholders(expression: &Expr) -> usize {
    match &expression.kind {
        ExprKind::Placeholder => 1,
        ExprKind::Text(parts) => parts
            .iter()
            .map(|part| match part {
                StringPart::Text(_) => 0,
                StringPart::Expression(expression) => count_placeholders(expression),
            })
            .sum(),
        ExprKind::Tuple(elements) | ExprKind::List(elements) => {
            elements.iter().map(count_placeholders).sum()
        }
        ExprKind::Unary { operand, .. } => count_placeholders(operand),
        ExprKind::Binary { left, right, .. } => {
            count_placeholders(left) + count_placeholders(right)
        }
        ExprKind::Call { callee, arguments } => {
            count_placeholders(callee) + arguments.iter().map(count_placeholders).sum::<usize>()
        }
        ExprKind::Member { receiver, .. } => count_placeholders(receiver),
        ExprKind::Index { receiver, indices } => {
            count_placeholders(receiver) + indices.iter().map(count_placeholders).sum::<usize>()
        }
        ExprKind::Lambda { body, .. } => match body {
            FunctionBody::Expression(expression) => count_placeholders(expression),
            FunctionBody::Block(block) => count_block_placeholders(block),
            FunctionBody::Abstract => 0,
        },
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => {
            count_placeholders(condition)
                + count_block_placeholders(then_branch)
                + else_branch.as_ref().map_or(0, count_block_placeholders)
        }
        ExprKind::Match { value, cases } => {
            count_placeholders(value)
                + cases
                    .iter()
                    .map(|case| {
                        case.guard.as_ref().map_or(0, count_placeholders)
                            + count_block_placeholders(&case.value)
                    })
                    .sum::<usize>()
        }
        ExprKind::Comprehension { generators, body } => {
            generators
                .iter()
                .map(count_generator_placeholders)
                .sum::<usize>()
                + count_block_placeholders(body)
        }
        ExprKind::Block(block) => count_block_placeholders(block),
        ExprKind::While { condition, body } => {
            count_placeholders(condition) + count_block_placeholders(body)
        }
        ExprKind::For { generators, body } => {
            generators
                .iter()
                .map(count_generator_placeholders)
                .sum::<usize>()
                + count_block_placeholders(body)
        }
        _ => 0,
    }
}

pub(in crate::interpreter) fn count_block_placeholders(block: &Block) -> usize {
    block
        .statements
        .iter()
        .map(|statement| match &statement.kind {
            StmtKind::Binding { value, .. }
            | StmtKind::Output { value, .. }
            | StmtKind::Expression(value) => count_placeholders(value),
            StmtKind::Assignment { target, value } => {
                count_placeholders(target) + count_placeholders(value)
            }
            StmtKind::Return(value) => value.as_ref().map_or(0, count_placeholders),
            StmtKind::While { condition, body } => {
                count_placeholders(condition) + count_block_placeholders(body)
            }
            StmtKind::For { generators, body } => {
                generators
                    .iter()
                    .map(count_generator_placeholders)
                    .sum::<usize>()
                    + count_block_placeholders(body)
            }
            StmtKind::Block(block) => count_block_placeholders(block),
            StmtKind::Function(function) => match &function.body {
                FunctionBody::Expression(expression) => count_placeholders(expression),
                FunctionBody::Block(block) => count_block_placeholders(block),
                FunctionBody::Abstract => 0,
            },
            StmtKind::Type(declaration) => declaration
                .fields
                .iter()
                .filter_map(|field| field.default_value.as_ref())
                .map(count_placeholders)
                .sum(),
            StmtKind::TypeAlias { .. } | StmtKind::Import(_) => 0,
        })
        .sum()
}

pub(in crate::interpreter) fn count_generator_placeholders(generator: &ForGenerator) -> usize {
    match &generator.source {
        ForSource::Range { start, end, step } => {
            count_placeholders(start)
                + count_placeholders(end)
                + step.as_ref().map_or(0, count_placeholders)
        }
        ForSource::Iterable(expression) => count_placeholders(expression),
    }
}

pub(in crate::interpreter) fn input_data_type(name: &str) -> Option<DataType> {
    match name {
        "leia_inteiro" => Some(DataType::Integer),
        "leia_real" | "leia_numero" | "leia_número" => Some(DataType::Real),
        "leia_texto" => Some(DataType::Text),
        "leia_caractere" => Some(DataType::Character),
        "leia_logico" => Some(DataType::Logical),
        _ => None,
    }
}

pub(in crate::interpreter) fn input_list_data_type(name: &str) -> Option<DataType> {
    match name {
        "leia_inteiros" => Some(DataType::Integer),
        "leia_reais" | "leia_numeros" | "leia_números" => Some(DataType::Real),
        "leia_textos" => Some(DataType::Text),
        _ => None,
    }
}
