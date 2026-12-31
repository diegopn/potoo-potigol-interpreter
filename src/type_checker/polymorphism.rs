use super::*;

impl Checker {
    pub(super) fn generalize(&mut self, value_type: &ValueType) -> Scheme {
        let mut variables = self.free_type_variables(value_type);
        if !variables.is_empty() {
            let environment = self.environment_free_variables();
            variables.retain(|variable| !environment.contains(variable));
        }
        Scheme {
            variables: variables.into_iter().collect(),
            value_type: self.resolve(value_type.clone()),
        }
    }

    pub(super) fn generalized_variables(&mut self, value_type: &ValueType) -> Vec<u32> {
        self.generalize(value_type).variables
    }

    pub(super) fn free_type_variables(&mut self, value_type: &ValueType) -> HashSet<u32> {
        match self.resolve(value_type.clone()) {
            ValueType::Variable(id) => HashSet::from([id]),
            ValueType::List(element) | ValueType::MutableList(element) => {
                self.free_type_variables(&element)
            }
            ValueType::Option(element) => self.free_type_variables(&element),
            ValueType::Tuple(elements) => {
                let mut variables = HashSet::new();
                for element in &elements {
                    variables.extend(self.free_type_variables(element));
                }
                variables
            }
            ValueType::Function(parameters, result) => {
                let mut variables = HashSet::new();
                for parameter in &parameters {
                    variables.extend(self.free_type_variables(parameter));
                }
                variables.extend(self.free_type_variables(&result));
                variables
            }
            _ => HashSet::new(),
        }
    }

    pub(super) fn environment_free_variables(&mut self) -> HashSet<u32> {
        let schemes = self
            .scopes
            .iter()
            .flat_map(|scope| scope.values().map(|binding| binding.scheme.clone()))
            .collect::<Vec<_>>();
        let mut variables = HashSet::new();
        for scheme in schemes {
            let mut free = self.free_type_variables(&scheme.value_type);
            for quantified in scheme.variables {
                free.remove(&quantified);
            }
            variables.extend(free);
        }
        variables
    }

    pub(super) fn instantiate(&mut self, scheme: &Scheme) -> ValueType {
        let replacements = scheme
            .variables
            .iter()
            .map(|variable| (*variable, self.fresh()))
            .collect::<HashMap<_, _>>();
        self.replace_variables(&scheme.value_type, &replacements)
    }

    pub(super) fn replace_variables(
        &mut self,
        value_type: &ValueType,
        replacements: &HashMap<u32, ValueType>,
    ) -> ValueType {
        match value_type {
            ValueType::Variable(id) => replacements
                .get(id)
                .cloned()
                .unwrap_or_else(|| value_type.clone()),
            ValueType::List(element) => {
                ValueType::List(Box::new(self.replace_variables(element, replacements)))
            }
            ValueType::MutableList(element) => {
                ValueType::MutableList(Box::new(self.replace_variables(element, replacements)))
            }
            ValueType::Option(element) => {
                ValueType::Option(Box::new(self.replace_variables(element, replacements)))
            }
            ValueType::Tuple(elements) => ValueType::Tuple(
                elements
                    .iter()
                    .map(|element| self.replace_variables(element, replacements))
                    .collect(),
            ),
            ValueType::Function(parameters, result) => ValueType::Function(
                parameters
                    .iter()
                    .map(|parameter| self.replace_variables(parameter, replacements))
                    .collect(),
                Box::new(self.replace_variables(result, replacements)),
            ),
            other => other.clone(),
        }
    }
}
