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
        self.info.node_types = self
            .info
            .node_types
            .clone()
            .into_iter()
            .map(|(node, value_type)| (node, self.resolve(value_type)))
            .collect();
        self.info.functions = self
            .info
            .functions
            .clone()
            .into_iter()
            .map(|(name, signature)| {
                (
                    name,
                    FunctionSignature {
                        parameters: signature
                            .parameters
                            .into_iter()
                            .map(|ty| self.resolve(ty))
                            .collect(),
                        return_type: self.resolve(signature.return_type),
                    },
                )
            })
            .collect();
        let mut classes = std::mem::take(&mut self.info.classes);
        for class in classes.values_mut() {
            for field in &mut class.fields {
                field.value_type = self.resolve(field.value_type.clone());
            }
            for method in class.methods.values_mut() {
                method.parameters = method
                    .parameters
                    .iter()
                    .cloned()
                    .map(|ty| self.resolve(ty))
                    .collect();
                method.return_type = self.resolve(method.return_type.clone());
            }
        }
        self.info.classes = classes;
    }

    pub(super) fn error(&self, message: impl Into<String>, span: SourceSpan) -> Diagnostic {
        Diagnostic::new(DiagnosticKind::Type, message, span)
    }
}
