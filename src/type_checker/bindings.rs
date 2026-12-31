use super::*;

impl Checker {
    pub(super) fn define(
        &mut self,
        name: String,
        value_type: ValueType,
        mutable: bool,
        variables: Vec<u32>,
        span: SourceSpan,
    ) -> Result<(), Vec<Diagnostic>> {
        if self.is_defined_here(&name) {
            return Err(vec![
                self.error(format!("'{name}' já foi declarado neste escopo"), span),
            ]);
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(
                name,
                Binding {
                    scheme: Scheme {
                        variables,
                        value_type,
                    },
                    mutable,
                },
            );
        }
        Ok(())
    }

    pub(super) fn lookup(&self, name: &str) -> Option<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    pub(super) fn is_defined_here(&self, name: &str) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.contains_key(name))
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        if self.scopes.len() > 1 {
            self.scopes.pop();
        }
    }

    pub(super) fn resolve_type_info(&mut self) {
        let mut node_types = std::mem::take(&mut self.info.node_types);
        for value_type in node_types.values_mut() {
            *value_type = self.resolve(std::mem::replace(value_type, ValueType::Nothing));
        }
        self.info.node_types = node_types;
        let mut functions = std::mem::take(&mut self.info.functions);
        for signature in functions.values_mut() {
            signature.parameters = std::mem::take(&mut signature.parameters)
                .into_iter()
                .map(|ty| self.resolve(ty))
                .collect();
            signature.return_type = self.resolve(std::mem::replace(
                &mut signature.return_type,
                ValueType::Nothing,
            ));
        }
        self.info.functions = functions;
        let mut classes = std::mem::take(&mut self.info.classes);
        for class in classes.values_mut() {
            for field in &mut class.fields {
                field.value_type =
                    self.resolve(std::mem::replace(&mut field.value_type, ValueType::Nothing));
            }
            for method in class.methods.values_mut() {
                method.parameters = std::mem::take(&mut method.parameters)
                    .into_iter()
                    .map(|ty| self.resolve(ty))
                    .collect();
                method.return_type = self.resolve(std::mem::replace(
                    &mut method.return_type,
                    ValueType::Nothing,
                ));
            }
        }
        self.info.classes = classes;
    }

    pub(super) fn error(&self, message: impl Into<String>, span: SourceSpan) -> Diagnostic {
        Diagnostic::new(DiagnosticKind::Type, message, span)
    }
}
