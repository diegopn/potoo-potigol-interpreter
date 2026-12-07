use super::*;

impl<'a> Interpreter<'a> {
    pub(in crate::interpreter) fn effective_type_fields(
        &self,
        type_name: &str,
    ) -> RuntimeResult<Vec<crate::ast::TypeField>> {
        let declaration = self.classes.get(type_name).ok_or_else(|| {
            vec![self.error(
                format!("tipo '{type_name}' não foi encontrado"),
                SourceSpan::default(),
            )]
        })?;
        let mut fields = Vec::<crate::ast::TypeField>::new();
        for parent in &declaration.parents {
            for field in self.effective_type_fields(parent)? {
                if let Some(existing) = fields.iter_mut().find(|item| item.name == field.name) {
                    existing.mutable |= field.mutable;
                    existing.constructor_parameter |= field.constructor_parameter;
                } else {
                    fields.push(field);
                }
            }
        }
        for field in &declaration.fields {
            if let Some(inherited) = fields.iter_mut().find(|item| item.name == field.name) {
                let mut field = field.clone();
                field.mutable |= inherited.mutable;
                *inherited = field;
            } else {
                fields.push(field.clone());
            }
        }
        Ok(fields)
    }

    pub(in crate::interpreter) fn method_declaration(
        &self,
        type_name: &str,
        method_name: &str,
    ) -> Option<(TypeDecl, FunctionDecl)> {
        let declaration = self.classes.get(type_name)?.clone();
        if let Some(method) = declaration
            .methods
            .iter()
            .find(|method| method.name == method_name)
            .cloned()
        {
            return Some((declaration, method));
        }
        for parent in &declaration.parents {
            if let Some(method) = self.method_declaration(parent, method_name) {
                return Some(method);
            }
        }
        None
    }

    pub(in crate::interpreter) fn construct(
        &mut self,
        declaration: &TypeDecl,
        environment: EnvironmentRef,
        arguments: Vec<Value>,
        span: SourceSpan,
    ) -> RuntimeResult<Value> {
        if declaration.abstract_type {
            return Err(vec![self.error(
                format!(
                    "o tipo abstrato '{}' não pode ser instanciado",
                    declaration.name
                ),
                span,
            )]);
        }
        let all_fields = self.effective_type_fields(&declaration.name)?;
        let fields = all_fields
            .iter()
            .filter(|field| field.constructor_parameter)
            .collect::<Vec<_>>();
        if arguments.len() != fields.len() {
            return Err(vec![self.error(
                format!("{} espera {} argumentos", declaration.name, fields.len()),
                span,
            )]);
        }
        let object = Rc::new(RefCell::new(ObjectValue {
            class_name: declaration.name.clone(),
            constructor_fields: fields.iter().map(|field| field.name.clone()).collect(),
            fields: HashMap::new(),
        }));
        let instance_environment = Environment::child(environment);
        for field in &all_fields {
            Environment::define(
                &instance_environment,
                field.name.clone(),
                Value::FieldReference(object.clone(), field.name.clone()),
                field.mutable,
            )
            .map_err(|message| vec![self.error(message, field.span)])?;
        }
        for (field, value) in fields.into_iter().zip(arguments) {
            let value = self.coerce_to_node(value, field.id, field.span)?;
            object.borrow_mut().fields.insert(field.name.clone(), value);
        }
        self.with_environment(instance_environment, |interpreter| {
            for field in &all_fields {
                if let Some(default) = &field.default_value {
                    let value = interpreter.evaluate_expression(default)?;
                    let value = interpreter.coerce_to_node(value, field.id, field.span)?;
                    object.borrow_mut().fields.insert(field.name.clone(), value);
                }
            }
            Ok(Value::Object(object.clone()))
        })
    }
}
