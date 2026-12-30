use std::collections::{HashMap, HashSet};

use crate::ast::{
    Block, Expr, ExprKind, ForGenerator, ForSource, FunctionBody, FunctionDecl, NodeId, Parameter,
    Pattern, PatternKind, Program, Stmt, StmtKind, StringPart, TypeDecl, TypeExpr, TypeExprKind,
};
use crate::jerimum;
use crate::types::{ClassInfo, FieldInfo, FunctionSignature, TypeInfo, ValueType};
use crate::{Diagnostic, DiagnosticKind, SourceSpan};

/// Infers and validates all declarations and expressions in a Potigol program.
pub fn check(program: &Program) -> Result<TypeInfo, Vec<Diagnostic>> {
    Checker::new().check_program(program)
}

#[derive(Clone)]
struct Scheme {
    variables: Vec<u32>,
    value_type: ValueType,
}

#[derive(Clone)]
struct Binding {
    scheme: Scheme,
    mutable: bool,
}

struct Checker {
    scopes: Vec<HashMap<String, Binding>>,
    substitutions: HashMap<u32, ValueType>,
    next_variable: u32,
    info: TypeInfo,
    known_types: HashSet<String>,
    class_declarations: HashMap<String, TypeDecl>,
    type_aliases: HashMap<String, TypeExpr>,
    resolving_aliases: HashSet<String>,
    function_types: HashMap<NodeId, ValueType>,
    return_types: Vec<ValueType>,
    current_classes: Vec<String>,
    placeholder_parameters: Vec<Vec<ValueType>>,
    jerimum_enabled: bool,
}

impl Checker {
    fn new() -> Self {
        let mut checker = Self {
            scopes: vec![HashMap::new()],
            substitutions: HashMap::new(),
            next_variable: 0,
            info: TypeInfo::default(),
            known_types: HashSet::new(),
            class_declarations: HashMap::new(),
            type_aliases: HashMap::new(),
            resolving_aliases: HashSet::new(),
            function_types: HashMap::new(),
            return_types: Vec::new(),
            current_classes: Vec::new(),
            placeholder_parameters: Vec::new(),
            jerimum_enabled: false,
        };
        checker.known_types.extend([
            "Inteiro".to_owned(),
            "Real".to_owned(),
            "Número".to_owned(),
            "Numero".to_owned(),
            "BigInt".to_owned(),
            "InteiroGrande".to_owned(),
            "Texto".to_owned(),
            "Caractere".to_owned(),
            "Lógico".to_owned(),
            "Nada".to_owned(),
            "Lista".to_owned(),
            "Matriz".to_owned(),
            "Cubo".to_owned(),
            "Vetor".to_owned(),
        ]);
        checker
    }

    fn check_program(mut self, program: &Program) -> Result<TypeInfo, Vec<Diagnostic>> {
        self.check_imports(program)?;
        self.collect_user_type_names(program)?;
        self.register_classes(program)?;
        self.register_top_level_functions(program)?;
        for statement in &program.statements {
            self.check_statement(statement)?;
        }
        self.resolve_type_info();
        Ok(self.info)
    }

    fn check_imports(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        for statement in &program.statements {
            if let StmtKind::Import(path) = &statement.kind {
                if path != "jerimum" {
                    return Err(vec![self.error(
                        format!("biblioteca '{path}' não está disponível"),
                        statement.span,
                    )]);
                }
                self.jerimum_enabled = true;
            }
        }
        Ok(())
    }

    fn collect_user_type_names(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        for statement in &program.statements {
            match &statement.kind {
                StmtKind::Type(declaration) => {
                    if !self.known_types.insert(declaration.name.clone()) {
                        return Err(vec![self.error(
                            format!("o tipo '{}' já está definido", declaration.name),
                            declaration.span,
                        )]);
                    }
                    self.class_declarations
                        .insert(declaration.name.clone(), declaration.clone());
                }
                StmtKind::TypeAlias { name, target } => {
                    if !self.known_types.insert(name.clone()) {
                        return Err(vec![self.error(
                            format!("o tipo '{name}' já está definido"),
                            statement.span,
                        )]);
                    }
                    self.type_aliases.insert(name.clone(), target.clone());
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn register_classes(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        let mut ordered = Vec::new();
        let mut visiting = HashSet::new();
        let mut visited = HashSet::new();
        for statement in &program.statements {
            let StmtKind::Type(declaration) = &statement.kind else {
                continue;
            };
            self.order_type_declaration(
                &declaration.name,
                &mut visiting,
                &mut visited,
                &mut ordered,
                declaration.span,
            )?;
        }

        for declaration in ordered {
            let mut fields = Vec::new();
            for field in &declaration.fields {
                let field_type = if let Some(annotation) = &field.annotation {
                    self.type_from_annotation(annotation)?
                } else {
                    self.fresh()
                };
                self.info.node_types.insert(field.id, field_type.clone());
                fields.push(FieldInfo {
                    name: field.name.clone(),
                    value_type: field_type,
                    mutable: field.mutable,
                    constructor_parameter: field.constructor_parameter,
                });
            }

            let mut effective_fields = Vec::<FieldInfo>::new();
            let mut methods = HashMap::<String, FunctionSignature>::new();
            for parent in &declaration.parents {
                let inherited = self.info.classes.get(parent).cloned().ok_or_else(|| {
                    vec![self.error(
                        format!("tipo pai '{parent}' não foi declarado"),
                        declaration.span,
                    )]
                })?;
                for field in inherited.fields {
                    if let Some(existing) = effective_fields
                        .iter_mut()
                        .find(|existing| existing.name == field.name)
                    {
                        self.unify_assignable(
                            &existing.value_type,
                            &field.value_type,
                            declaration.span,
                        )?;
                        existing.mutable |= field.mutable;
                        existing.constructor_parameter |= field.constructor_parameter;
                    } else {
                        effective_fields.push(field);
                    }
                }
                for (name, method) in inherited.methods {
                    if let Some(existing) = methods.get(&name) {
                        let existing = ValueType::Function(
                            existing.parameters.clone(),
                            Box::new(existing.return_type.clone()),
                        );
                        let inherited =
                            ValueType::Function(method.parameters, Box::new(method.return_type));
                        self.unify_assignable(&existing, &inherited, declaration.span)?;
                    } else {
                        methods.insert(name, method);
                    }
                }
            }
            for field in fields {
                if let Some(existing) = effective_fields
                    .iter_mut()
                    .find(|existing| existing.name == field.name)
                {
                    self.unify_assignable(
                        &existing.value_type,
                        &field.value_type,
                        declaration.span,
                    )?;
                    let inherited_mutability = existing.mutable;
                    *existing = FieldInfo {
                        mutable: inherited_mutability || field.mutable,
                        ..field
                    };
                } else {
                    effective_fields.push(field);
                }
            }

            for method in &declaration.methods {
                let method_type = self.function_type_for_declaration(method)?;
                if let Some(inherited) = methods.get(&method.name) {
                    let inherited = ValueType::Function(
                        inherited.parameters.clone(),
                        Box::new(inherited.return_type.clone()),
                    );
                    self.unify_assignable(&inherited, &method_type, method.span)?;
                }
                self.function_types.insert(method.id, method_type.clone());
                methods.insert(
                    method.name.clone(),
                    self.signature_from_function_type(method_type),
                );
            }
            self.info.classes.insert(
                declaration.name.clone(),
                ClassInfo {
                    name: declaration.name.clone(),
                    parents: declaration.parents.clone(),
                    abstract_type: declaration.abstract_type,
                    fields: effective_fields.clone(),
                    methods,
                },
            );
            let constructor_parameters = effective_fields
                .iter()
                .filter(|field| field.constructor_parameter)
                .map(|field| field.value_type.clone())
                .collect();
            let constructor = ValueType::Function(
                constructor_parameters,
                Box::new(ValueType::Named(declaration.name.clone())),
            );
            self.define(
                declaration.name.clone(),
                constructor,
                false,
                Vec::new(),
                declaration.span,
            )?;
        }
        Ok(())
    }

    fn order_type_declaration(
        &self,
        name: &str,
        visiting: &mut HashSet<String>,
        visited: &mut HashSet<String>,
        ordered: &mut Vec<TypeDecl>,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        if visited.contains(name) {
            return Ok(());
        }
        if !visiting.insert(name.to_owned()) {
            return Err(vec![self.error("herança circular de tipos", span)]);
        }
        let declaration = self.class_declarations.get(name).ok_or_else(|| {
            vec![self.error(format!("tipo pai '{name}' não foi declarado"), span)]
        })?;
        for parent in &declaration.parents {
            if !self.class_declarations.contains_key(parent) {
                return Err(vec![self.error(
                    format!("tipo pai '{parent}' não foi declarado"),
                    declaration.span,
                )]);
            }
            self.order_type_declaration(parent, visiting, visited, ordered, declaration.span)?;
        }
        visiting.remove(name);
        visited.insert(name.to_owned());
        ordered.push(declaration.clone());
        Ok(())
    }

    fn register_top_level_functions(&mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        for statement in &program.statements {
            if let StmtKind::Function(function) = &statement.kind {
                let function_type = self.function_type_for_declaration(function)?;
                self.function_types
                    .insert(function.id, function_type.clone());
                let signature = self.signature_from_function_type(function_type.clone());
                self.info.functions.insert(function.name.clone(), signature);
                self.define(
                    function.name.clone(),
                    function_type,
                    false,
                    Vec::new(),
                    function.span,
                )?;
            }
        }
        Ok(())
    }

    fn function_type_for_declaration(
        &mut self,
        declaration: &FunctionDecl,
    ) -> Result<ValueType, Vec<Diagnostic>> {
        let parameters = declaration
            .parameters
            .iter()
            .map(|parameter| self.parameter_type(parameter))
            .collect::<Result<Vec<_>, _>>()?;
        let return_type = if let Some(annotation) = &declaration.return_type {
            self.type_from_annotation(annotation)?
        } else {
            self.fresh()
        };
        Ok(ValueType::Function(parameters, Box::new(return_type)))
    }

    fn parameter_type(&mut self, parameter: &Parameter) -> Result<ValueType, Vec<Diagnostic>> {
        match &parameter.annotation {
            Some(annotation) => self.type_from_annotation(annotation),
            None => Ok(self.fresh()),
        }
    }

    fn signature_from_function_type(&mut self, value_type: ValueType) -> FunctionSignature {
        match self.resolve(value_type) {
            ValueType::Function(parameters, result) => FunctionSignature {
                parameters,
                return_type: *result,
            },
            _ => FunctionSignature {
                parameters: Vec::new(),
                return_type: ValueType::Nothing,
            },
        }
    }
}

mod bindings;
mod collections;
mod expressions;
mod factories;
mod helpers;
pub(crate) use helpers::{input_list_element_type, input_type};
mod members;
mod operators;
mod polymorphism;
mod statements;
mod text;
mod type_compatibility;
mod type_construction;
mod unification;

use helpers::*;
