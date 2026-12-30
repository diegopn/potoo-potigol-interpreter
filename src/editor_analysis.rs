use crate::ast::*;
use crate::{TypeInfo, ValueType};

/// Structural information about a source line for editors and learning tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorConstruct {
    Program,
    Function,
    Procedure,
    VariableDeclaration,
    Assignment,
    Call,
    MethodCall,
    Import,
    Input,
    Output,
    Decision,
    Loop,
    Return,
    Unrecognized,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorCall {
    pub receiver: Option<String>,
    pub member: String,
    pub arguments: Vec<String>,
    pub library: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorDimension {
    pub lower_bound: Option<i64>,
    pub upper_bound: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorSymbol {
    pub name: String,
    pub type_name: String,
    pub is_constant: bool,
    pub by_reference: bool,
    pub dimensions: Vec<EditorDimension>,
    pub initializer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditorLineAnalysis {
    pub line: usize,
    pub column: usize,
    pub construct: EditorConstruct,
    pub name: Option<String>,
    pub return_type: Option<String>,
    pub parameters: Vec<EditorSymbol>,
    pub variables: Vec<EditorSymbol>,
    pub call: Option<EditorCall>,
}

/// Inspects one source line using the parsed program and the native type checker.
pub fn editor_line(program: &Program, source: &str, line: usize) -> Option<EditorLineAnalysis> {
    let analysis = analyze_program_line(source, program, line, None)?;
    if analysis
        .variables
        .iter()
        .any(|variable| variable.type_name == "?")
        && let Ok(type_info) = crate::check(program)
    {
        return analyze_program_line(source, program, line, Some(&type_info));
    }
    Some(analysis)
}

fn analyze_program_line(
    source: &str,
    program: &Program,
    line: usize,
    type_info: Option<&TypeInfo>,
) -> Option<EditorLineAnalysis> {
    let jerimum_imported = editor_jerimum_imported(program);
    let mut analysis = analyze_statements(
        source,
        &program.statements,
        line,
        jerimum_imported,
        type_info,
    );
    if jerimum_imported
        && let Some(call) = analysis
            .as_mut()
            .and_then(|analysis| analysis.call.as_mut())
        && crate::GRAPHICS_METHODS.contains(&call.member.as_str())
        && editor_graphics_receiver_at_line(program, line, call.receiver.as_deref())
    {
        call.library = Some("jerimum".to_owned());
    }
    analysis
}

pub fn editor_jerimum_imported(program: &Program) -> bool {
    program
        .statements
        .iter()
        .any(|statement| matches!(&statement.kind, StmtKind::Import(name) if name == "jerimum"))
}

/// Whether the selected call requires the absent Jerimum import.
pub fn editor_missing_jerimum_import(program: &Program, analysis: &EditorLineAnalysis) -> bool {
    if editor_jerimum_imported(program) {
        return false;
    }
    let Some(call) = analysis.call.as_ref() else {
        return false;
    };
    match (call.receiver.as_deref(), call.member.as_str()) {
        (Some(owner), member)
            if crate::jerimum::imported_name(owner).is_some_and(|owner| {
                crate::jerimum::method_signature(&owner, member, call.arguments.len()).is_some()
            }) =>
        {
            true
        }
        (Some(receiver), member) if crate::GRAPHICS_METHODS.contains(&member) => {
            editor_graphics_receiver_at_line(program, analysis.line, Some(receiver))
        }
        _ => false,
    }
}

pub fn editor_graphics_receiver_at_line(
    program: &Program,
    line: usize,
    receiver: Option<&str>,
) -> bool {
    let Some(receiver) = receiver else {
        return false;
    };
    program.statements.iter().any(|statement| {
        let StmtKind::Function(function) = &statement.kind else {
            return false;
        };
        function.span.start.line <= line
            && function.span.end.line >= line
            && function.parameters.iter().any(|parameter| {
                parameter.name == receiver
                    && parameter.annotation.as_ref().is_some_and(|annotation| {
                        matches!(
                            &annotation.kind,
                            TypeExprKind::Named(name, arguments)
                                if name == "Graphics2D" && arguments.is_empty()
                        )
                    })
            })
    })
}

fn analyze_statements(
    source: &str,
    statements: &[Stmt],
    line: usize,
    jerimum_imported: bool,
    type_info: Option<&TypeInfo>,
) -> Option<EditorLineAnalysis> {
    for statement in statements {
        if statement.span.start.line == line {
            let analysis = analyze_statement(source, statement, jerimum_imported, type_info);
            if analysis.construct != EditorConstruct::Unrecognized {
                return Some(analysis);
            }
        }
        if let Some(analysis) =
            analyze_nested_statement(source, statement, line, jerimum_imported, type_info)
        {
            return Some(analysis);
        }
    }
    None
}

fn analyze_nested_statement(
    source: &str,
    statement: &Stmt,
    line: usize,
    jerimum_imported: bool,
    type_info: Option<&TypeInfo>,
) -> Option<EditorLineAnalysis> {
    match &statement.kind {
        StmtKind::Function(function) => {
            analyze_function_body(source, &function.body, line, jerimum_imported, type_info)
        }
        StmtKind::Type(declaration) => declaration.methods.iter().find_map(|method| {
            if method.span.start.line == line {
                let mut analysis =
                    empty_analysis(line, method.span.start.column, EditorConstruct::Function);
                analysis.name = Some(method.name.clone());
                analysis.return_type = method.return_type.as_ref().map(type_name);
                return Some(analysis);
            }
            analyze_function_body(source, &method.body, line, jerimum_imported, type_info)
        }),
        StmtKind::Block(block) => {
            analyze_statements(source, &block.statements, line, jerimum_imported, type_info)
        }
        StmtKind::While { condition, body } => {
            analyze_nested_expression(source, condition, line, jerimum_imported, type_info).or_else(
                || analyze_statements(source, &body.statements, line, jerimum_imported, type_info),
            )
        }
        StmtKind::For { generators, body } => {
            analyze_generators(source, generators, line, jerimum_imported, type_info).or_else(
                || analyze_statements(source, &body.statements, line, jerimum_imported, type_info),
            )
        }
        StmtKind::Expression(expression)
        | StmtKind::Binding {
            value: expression, ..
        }
        | StmtKind::Assignment {
            value: expression, ..
        }
        | StmtKind::Output {
            value: expression, ..
        }
        | StmtKind::Return(Some(expression)) => {
            analyze_nested_expression(source, expression, line, jerimum_imported, type_info)
        }
        _ => None,
    }
}

fn analyze_function_body(
    source: &str,
    body: &FunctionBody,
    line: usize,
    jerimum_imported: bool,
    type_info: Option<&TypeInfo>,
) -> Option<EditorLineAnalysis> {
    match body {
        FunctionBody::Block(block) => {
            analyze_statements(source, &block.statements, line, jerimum_imported, type_info)
        }
        FunctionBody::Expression(expression) => {
            if expression.span.start.line == line {
                let analysis = analyze_expression(source, expression, jerimum_imported);
                if analysis.construct != EditorConstruct::Unrecognized {
                    return Some(analysis);
                }
            }
            analyze_nested_expression(source, expression, line, jerimum_imported, type_info)
        }
        FunctionBody::Abstract => None,
    }
}

fn analyze_generators(
    source: &str,
    generators: &[ForGenerator],
    line: usize,
    jerimum_imported: bool,
    type_info: Option<&TypeInfo>,
) -> Option<EditorLineAnalysis> {
    generators.iter().find_map(|generator| {
        let expressions: Vec<&Expr> = match &generator.source {
            ForSource::Range { start, end, step } => {
                let mut expressions = vec![start, end];
                expressions.extend(step.iter());
                expressions
            }
            ForSource::Iterable(expression) => vec![expression],
        };
        if let Some(condition) = &generator.condition
            && condition.span.start.line == line
        {
            let mut analysis =
                empty_analysis(line, condition.span.start.column, EditorConstruct::Decision);
            analysis.name = Some("se".to_owned());
            return Some(analysis);
        }
        expressions.into_iter().find_map(|expression| {
            analyze_nested_expression(source, expression, line, jerimum_imported, type_info)
        })
    })
}

fn analyze_nested_expression(
    source: &str,
    expression: &Expr,
    line: usize,
    jerimum_imported: bool,
    type_info: Option<&TypeInfo>,
) -> Option<EditorLineAnalysis> {
    if line < expression.span.start.line || line > expression.span.end.line {
        return None;
    }
    match &expression.kind {
        ExprKind::Match { value, cases } => {
            if expression.span.start.line == line {
                let mut analysis = empty_analysis(
                    line,
                    expression.span.start.column,
                    EditorConstruct::Decision,
                );
                analysis.name = Some("escolha".to_owned());
                return Some(analysis);
            }
            analyze_nested_expression(source, value, line, jerimum_imported, type_info).or_else(
                || {
                    cases.iter().find_map(|case| {
                        if case.span.start.line == line {
                            let mut analysis = empty_analysis(
                                line,
                                case.span.start.column,
                                EditorConstruct::Decision,
                            );
                            analysis.name = Some("caso".to_owned());
                            return Some(analysis);
                        }
                        analyze_statements(
                            source,
                            &case.value.statements,
                            line,
                            jerimum_imported,
                            type_info,
                        )
                    })
                },
            )
        }
        ExprKind::Comprehension { generators, body } | ExprKind::For { generators, body } => {
            if expression.span.start.line == line {
                let mut analysis =
                    empty_analysis(line, expression.span.start.column, EditorConstruct::Loop);
                analysis.name = Some("gere".to_owned());
                return Some(analysis);
            }
            analyze_generators(source, generators, line, jerimum_imported, type_info).or_else(
                || analyze_statements(source, &body.statements, line, jerimum_imported, type_info),
            )
        }
        ExprKind::Lambda { body, .. } => {
            analyze_function_body(source, body, line, jerimum_imported, type_info)
        }
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => analyze_nested_expression(source, condition, line, jerimum_imported, type_info)
            .or_else(|| {
                analyze_statements(
                    source,
                    &then_branch.statements,
                    line,
                    jerimum_imported,
                    type_info,
                )
            })
            .or_else(|| {
                else_branch.as_ref().and_then(|block| {
                    analyze_statements(source, &block.statements, line, jerimum_imported, type_info)
                })
            }),
        ExprKind::While { condition, body } => {
            analyze_nested_expression(source, condition, line, jerimum_imported, type_info).or_else(
                || analyze_statements(source, &body.statements, line, jerimum_imported, type_info),
            )
        }
        ExprKind::Block(block) => {
            analyze_statements(source, &block.statements, line, jerimum_imported, type_info)
        }
        ExprKind::Binary { left, right, .. } => {
            analyze_nested_expression(source, left, line, jerimum_imported, type_info).or_else(
                || analyze_nested_expression(source, right, line, jerimum_imported, type_info),
            )
        }
        ExprKind::Unary { operand, .. }
        | ExprKind::Member {
            receiver: operand, ..
        } => analyze_nested_expression(source, operand, line, jerimum_imported, type_info),
        ExprKind::Call { callee, arguments } => analyze_nested_expression(
            source,
            callee,
            line,
            jerimum_imported,
            type_info,
        )
        .or_else(|| {
            arguments.iter().find_map(|argument| {
                analyze_nested_expression(source, argument, line, jerimum_imported, type_info)
            })
        }),
        ExprKind::Index { receiver, indices } => {
            analyze_nested_expression(source, receiver, line, jerimum_imported, type_info).or_else(
                || {
                    indices.iter().find_map(|index| {
                        analyze_nested_expression(source, index, line, jerimum_imported, type_info)
                    })
                },
            )
        }
        ExprKind::Tuple(items) | ExprKind::List(items) => items.iter().find_map(|item| {
            analyze_nested_expression(source, item, line, jerimum_imported, type_info)
        }),
        _ => None,
    }
}

fn analyze_statement(
    source: &str,
    statement: &Stmt,
    jerimum_imported: bool,
    type_info: Option<&TypeInfo>,
) -> EditorLineAnalysis {
    let line = statement.span.start.line;
    let column = statement.span.start.column;
    let mut analysis = empty_analysis(line, column, EditorConstruct::Unrecognized);
    match &statement.kind {
        StmtKind::Binding {
            pattern,
            annotation,
            mutable,
            value,
        } => {
            let input_call = call_in_expression(source, value, jerimum_imported);
            analysis.construct = if input_call.as_ref().is_some_and(is_potigol_input) {
                EditorConstruct::Input
            } else {
                match &value.kind {
                    ExprKind::Match { .. } => {
                        analysis.name = Some("escolha".to_owned());
                        EditorConstruct::Decision
                    }
                    ExprKind::Comprehension { .. } => {
                        analysis.name = Some("gere".to_owned());
                        EditorConstruct::Loop
                    }
                    _ => EditorConstruct::VariableDeclaration,
                }
            };
            analysis.variables = pattern_symbols(pattern, annotation.as_ref(), *mutable, type_info);
            analysis.call = input_call;
        }
        StmtKind::Assignment { target, value } => {
            analysis.call = call_in_expression(source, value, jerimum_imported);
            if let Some(call) = &analysis.call
                && is_potigol_input(call)
            {
                analysis.construct = EditorConstruct::Input;
                analysis.name = Some(call.member.clone());
            } else {
                analysis.construct = EditorConstruct::Assignment;
                analysis.name = expression_path(target);
            }
        }
        StmtKind::Function(function) => {
            analysis.construct = EditorConstruct::Function;
            analysis.name = Some(function.name.clone());
            analysis.return_type = function.return_type.as_ref().map(type_name);
            analysis.parameters = function
                .parameters
                .iter()
                .map(|parameter| EditorSymbol {
                    name: parameter.name.clone(),
                    type_name: parameter
                        .annotation
                        .as_ref()
                        .map(type_name)
                        .unwrap_or_else(|| "?".to_owned()),
                    is_constant: !parameter.mutable,
                    by_reference: false,
                    dimensions: Vec::new(),
                    initializer: None,
                })
                .collect();
        }
        StmtKind::Type(_) | StmtKind::TypeAlias { .. } => {}
        StmtKind::Import(library) => {
            analysis.construct = EditorConstruct::Import;
            analysis.name = Some(library.clone());
        }
        StmtKind::Block(block) => {
            analysis.construct = EditorConstruct::Unrecognized;
            if let Some(nested) =
                analyze_statements(source, &block.statements, line, jerimum_imported, type_info)
            {
                return nested;
            }
        }
        StmtKind::Output { newline, .. } => {
            analysis.construct = EditorConstruct::Output;
            analysis.name = Some(if *newline { "escreva" } else { "imprima" }.to_owned());
        }
        StmtKind::Return(_) => analysis.construct = EditorConstruct::Return,
        StmtKind::While { .. } => {
            analysis.construct = EditorConstruct::Loop;
            analysis.name = Some("enquanto".to_owned());
        }
        StmtKind::For { .. } => {
            analysis.construct = EditorConstruct::Loop;
            analysis.name = Some("para".to_owned());
        }
        StmtKind::Expression(expression) => {
            analysis = analyze_expression(source, expression, jerimum_imported);
        }
    }
    analysis
}

fn analyze_expression(
    source: &str,
    expression: &Expr,
    jerimum_imported: bool,
) -> EditorLineAnalysis {
    let mut analysis = empty_analysis(
        expression.span.start.line,
        expression.span.start.column,
        EditorConstruct::Unrecognized,
    );
    match &expression.kind {
        ExprKind::Identifier(name) if crate::type_checker::input_type(name).is_some() => {
            analysis.construct = EditorConstruct::Input;
            analysis.name = Some(name.clone());
            analysis.call = Some(EditorCall {
                receiver: None,
                member: name.clone(),
                arguments: Vec::new(),
                library: None,
            });
        }
        ExprKind::Call { callee, .. } => {
            let call = make_call(source, expression, callee, jerimum_imported);
            let is_input = is_potigol_input(&call);
            analysis.construct = if is_input {
                EditorConstruct::Input
            } else if call.receiver.is_some() {
                EditorConstruct::MethodCall
            } else {
                EditorConstruct::Call
            };
            if is_input {
                analysis.name = Some(call.member.clone());
            }
            analysis.call = Some(call);
        }
        ExprKind::Match { .. } => {
            analysis.construct = EditorConstruct::Decision;
            analysis.name = Some("escolha".to_owned());
        }
        ExprKind::Comprehension { .. } => {
            analysis.construct = EditorConstruct::Loop;
            analysis.name = Some("gere".to_owned());
        }
        ExprKind::Conditional { .. } => {
            analysis.construct = EditorConstruct::Decision;
            analysis.name = Some("se".to_owned());
        }
        ExprKind::While { .. } => {
            analysis.construct = EditorConstruct::Loop;
            analysis.name = Some("enquanto".to_owned());
        }
        ExprKind::For { .. } => {
            analysis.construct = EditorConstruct::Loop;
            analysis.name = Some("para".to_owned());
        }
        _ => {}
    }
    analysis
}

fn call_in_expression(
    source: &str,
    expression: &Expr,
    jerimum_imported: bool,
) -> Option<EditorCall> {
    match &expression.kind {
        ExprKind::Identifier(name) if crate::type_checker::input_type(name).is_some() => {
            Some(EditorCall {
                receiver: None,
                member: name.clone(),
                arguments: Vec::new(),
                library: None,
            })
        }
        ExprKind::Call { callee, .. } => {
            Some(make_call(source, expression, callee, jerimum_imported))
        }
        ExprKind::Binary { left, right, .. } => call_in_expression(source, left, jerimum_imported)
            .or_else(|| call_in_expression(source, right, jerimum_imported)),
        ExprKind::Unary { operand, .. } => call_in_expression(source, operand, jerimum_imported),
        ExprKind::Member { receiver, .. } | ExprKind::Index { receiver, .. } => {
            call_in_expression(source, receiver, jerimum_imported)
        }
        ExprKind::Conditional {
            condition,
            then_branch,
            else_branch,
        } => call_in_expression(source, condition, jerimum_imported)
            .or_else(|| {
                then_branch
                    .statements
                    .iter()
                    .find_map(|statement| call_in_statement(source, statement, jerimum_imported))
            })
            .or_else(|| {
                else_branch.as_ref().and_then(|block| {
                    block.statements.iter().find_map(|statement| {
                        call_in_statement(source, statement, jerimum_imported)
                    })
                })
            }),
        _ => None,
    }
}

fn call_in_statement(source: &str, statement: &Stmt, jerimum_imported: bool) -> Option<EditorCall> {
    match &statement.kind {
        StmtKind::Expression(expression)
        | StmtKind::Output {
            value: expression, ..
        }
        | StmtKind::Return(Some(expression)) => {
            call_in_expression(source, expression, jerimum_imported)
        }
        StmtKind::Binding { value, .. } | StmtKind::Assignment { value, .. } => {
            call_in_expression(source, value, jerimum_imported)
        }
        _ => None,
    }
}

fn make_call(source: &str, expression: &Expr, callee: &Expr, jerimum_imported: bool) -> EditorCall {
    let path = expression_path(callee).unwrap_or_else(|| "?".to_owned());
    let (receiver, member) = path
        .rsplit_once('.')
        .map_or((None, path.as_str()), |(receiver, member)| {
            (Some(receiver.to_owned()), member)
        });
    let arity = match &expression.kind {
        ExprKind::Call { arguments, .. } => arguments.len(),
        _ => 0,
    };
    let library = (jerimum_imported
        && receiver.as_deref().is_some_and(|owner| {
            crate::jerimum::imported_name(owner).is_some_and(|owner| {
                crate::jerimum::method_signature(&owner, member, arity).is_some()
            })
        }))
    .then(|| "jerimum".to_owned());
    EditorCall {
        receiver,
        member: member.to_owned(),
        arguments: crate::call_arguments(
            source,
            expression.span.start.line,
            expression.span.start.column,
        ),
        library,
    }
}

fn expression_path(expression: &Expr) -> Option<String> {
    match &expression.kind {
        ExprKind::Identifier(name) => Some(name.clone()),
        ExprKind::Member { receiver, name } => {
            Some(format!("{}.{}", expression_path(receiver)?, name))
        }
        _ => None,
    }
}

fn is_potigol_input(call: &EditorCall) -> bool {
    call.receiver.is_none()
        && (crate::type_checker::input_type(&call.member).is_some()
            || crate::type_checker::input_list_element_type(&call.member).is_some())
}

fn pattern_symbols(
    pattern: &Pattern,
    annotation: Option<&TypeExpr>,
    mutable: bool,
    type_info: Option<&TypeInfo>,
) -> Vec<EditorSymbol> {
    match &pattern.kind {
        PatternKind::Binding(name) => vec![EditorSymbol {
            name: name.clone(),
            type_name: annotation
                .map(type_name)
                .or_else(|| {
                    type_info
                        .and_then(|type_info| type_info.type_of(pattern.id))
                        .map(inferred_type_name)
                })
                .unwrap_or_else(|| "?".to_owned()),
            is_constant: !mutable,
            by_reference: false,
            dimensions: Vec::<EditorDimension>::new(),
            initializer: None,
        }],
        PatternKind::Tuple(patterns) | PatternKind::List(patterns) => patterns
            .iter()
            .flat_map(|pattern| pattern_symbols(pattern, annotation, mutable, type_info))
            .collect(),
        PatternKind::Constructor { fields, .. } => fields
            .iter()
            .flat_map(|pattern| pattern_symbols(pattern, annotation, mutable, type_info))
            .collect(),
        _ => Vec::new(),
    }
}

fn inferred_type_name(value_type: &ValueType) -> String {
    match value_type {
        ValueType::Variable(_) => "?".to_owned(),
        ValueType::Option(inner) => format!("Option[{}]", inferred_type_name(inner)),
        ValueType::List(inner) => format!("Lista[{}]", inferred_type_name(inner)),
        ValueType::MutableList(inner) => format!("Vetor[{}]", inferred_type_name(inner)),
        ValueType::Tuple(items) => format!(
            "({})",
            items
                .iter()
                .map(inferred_type_name)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ValueType::Function(arguments, result) => format!(
            "({}) -> {}",
            arguments
                .iter()
                .map(inferred_type_name)
                .collect::<Vec<_>>()
                .join(", "),
            inferred_type_name(result)
        ),
        value_type => value_type.to_string(),
    }
}

fn type_name(type_expr: &TypeExpr) -> String {
    match &type_expr.kind {
        TypeExprKind::Named(name, arguments) if arguments.is_empty() => name.clone(),
        TypeExprKind::Named(name, arguments) => format!(
            "{}[{}]",
            name,
            arguments
                .iter()
                .map(type_name)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeExprKind::Tuple(items) => format!(
            "({})",
            items.iter().map(type_name).collect::<Vec<_>>().join(", ")
        ),
        TypeExprKind::Function(arguments, result) => format!(
            "({}) -> {}",
            arguments
                .iter()
                .map(type_name)
                .collect::<Vec<_>>()
                .join(", "),
            type_name(result)
        ),
    }
}

fn empty_analysis(line: usize, column: usize, construct: EditorConstruct) -> EditorLineAnalysis {
    EditorLineAnalysis {
        line,
        column,
        construct,
        name: None,
        return_type: None,
        parameters: Vec::new(),
        variables: Vec::new(),
        call: None,
    }
}
