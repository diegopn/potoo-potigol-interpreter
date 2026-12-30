use crate::ast::Program;

/// Names declared by the parsed program, including nested bindings.
pub fn editor_identifiers(program: &Program) -> Vec<String> {
    let mut names = Vec::new();
    collect_declarations(&program.statements, &mut names);
    names
}

fn collect_declarations(statements: &[crate::ast::Stmt], names: &mut Vec<String>) {
    use crate::ast::{FunctionBody, Pattern, PatternKind, StmtKind};

    fn add(names: &mut Vec<String>, name: &str) {
        if !names.iter().any(|existing| existing == name) {
            names.push(name.to_owned());
        }
    }

    fn pattern_names(pattern: &Pattern, names: &mut Vec<String>) {
        match &pattern.kind {
            PatternKind::Binding(name) => add(names, name),
            PatternKind::Tuple(items) | PatternKind::List(items) => {
                for item in items {
                    pattern_names(item, names);
                }
            }
            PatternKind::Cons(head, tail) => {
                pattern_names(head, names);
                pattern_names(tail, names);
            }
            PatternKind::Constructor { fields, .. } => {
                for field in fields {
                    pattern_names(field, names);
                }
            }
            _ => {}
        }
    }

    for statement in statements {
        match &statement.kind {
            StmtKind::Binding { pattern, .. } => pattern_names(pattern, names),
            StmtKind::Function(function) => {
                add(names, &function.name);
                for parameter in &function.parameters {
                    add(names, &parameter.name);
                }
                if let FunctionBody::Block(block) = &function.body {
                    collect_declarations(&block.statements, names);
                }
            }
            StmtKind::Type(declaration) => add(names, &declaration.name),
            StmtKind::TypeAlias { name, .. } => add(names, name),
            StmtKind::Block(block) => collect_declarations(&block.statements, names),
            StmtKind::While { body, .. } => collect_declarations(&body.statements, names),
            StmtKind::For { generators, body } => {
                for generator in generators {
                    pattern_names(&generator.pattern, names);
                }
                collect_declarations(&body.statements, names);
            }
            _ => {}
        }
    }
}
