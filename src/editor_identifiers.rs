use crate::ast::Program;
use std::collections::HashSet;

/// Names declared by the parsed program, including nested bindings.
pub fn editor_identifiers(program: &Program) -> Vec<String> {
    let mut names = Vec::new();
    collect_declarations(&program.statements, &mut names, &mut HashSet::new());
    names
}

fn collect_declarations<'a>(
    statements: &'a [crate::ast::Stmt],
    names: &mut Vec<String>,
    seen: &mut HashSet<&'a str>,
) {
    use crate::ast::{FunctionBody, Pattern, PatternKind, StmtKind};

    fn add<'a>(names: &mut Vec<String>, seen: &mut HashSet<&'a str>, name: &'a str) {
        if seen.insert(name) {
            names.push(name.to_owned());
        }
    }

    fn pattern_names<'a>(
        pattern: &'a Pattern,
        names: &mut Vec<String>,
        seen: &mut HashSet<&'a str>,
    ) {
        match &pattern.kind {
            PatternKind::Binding(name) => add(names, seen, name),
            PatternKind::Tuple(items) | PatternKind::List(items) => {
                for item in items {
                    pattern_names(item, names, seen);
                }
            }
            PatternKind::Cons(head, tail) => {
                pattern_names(head, names, seen);
                pattern_names(tail, names, seen);
            }
            PatternKind::Constructor { fields, .. } => {
                for field in fields {
                    pattern_names(field, names, seen);
                }
            }
            _ => {}
        }
    }

    for statement in statements {
        match &statement.kind {
            StmtKind::Binding { pattern, .. } => pattern_names(pattern, names, seen),
            StmtKind::Function(function) => {
                add(names, seen, &function.name);
                for parameter in &function.parameters {
                    add(names, seen, &parameter.name);
                }
                if let FunctionBody::Block(block) = &function.body {
                    collect_declarations(&block.statements, names, seen);
                }
            }
            StmtKind::Type(declaration) => add(names, seen, &declaration.name),
            StmtKind::TypeAlias { name, .. } => add(names, seen, name),
            StmtKind::Block(block) => collect_declarations(&block.statements, names, seen),
            StmtKind::While { body, .. } => collect_declarations(&body.statements, names, seen),
            StmtKind::For { generators, body } => {
                for generator in generators {
                    pattern_names(&generator.pattern, names, seen);
                }
                collect_declarations(&body.statements, names, seen);
            }
            _ => {}
        }
    }
}
