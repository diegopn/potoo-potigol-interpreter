use super::*;

pub(super) fn input_list_element_type(name: &str) -> Option<ValueType> {
    match name {
        "leia_inteiros" => Some(ValueType::Integer),
        "leia_reais" | "leia_numeros" | "leia_números" => Some(ValueType::Real),
        "leia_textos" => Some(ValueType::Text),
        _ => None,
    }
}

pub(super) fn input_type(name: &str) -> Option<ValueType> {
    match name {
        "leia_inteiro" => Some(ValueType::Integer),
        "leia_real" | "leia_numero" | "leia_número" => Some(ValueType::Real),
        "leia_texto" => Some(ValueType::Text),
        "leia_caractere" => Some(ValueType::Character),
        "leia_logico" => Some(ValueType::Logical),
        _ => None,
    }
}

pub(super) fn compatible_comparison_types(left: &ValueType, right: &ValueType) -> bool {
    let numeric = |value_type: &ValueType| {
        matches!(
            value_type,
            ValueType::Integer | ValueType::Real | ValueType::BigInteger | ValueType::Character
        )
    };
    left == right || (numeric(left) && numeric(right))
}

pub(super) fn can_implicitly_convert(actual: &ValueType, expected: &ValueType) -> bool {
    matches!(
        (actual, expected),
        (
            ValueType::Character,
            ValueType::Integer | ValueType::Real | ValueType::Text
        ) | (ValueType::Integer, ValueType::Real | ValueType::Text)
            | (
                ValueType::Real | ValueType::Logical | ValueType::BigInteger,
                ValueType::Text
            )
    )
}

pub(super) fn common_value_type(left: &ValueType, right: &ValueType) -> Option<ValueType> {
    if left == right {
        return Some(left.clone());
    }
    if matches!(left, ValueType::Variable(_)) || matches!(right, ValueType::Variable(_)) {
        return None;
    }
    let numeric = |value_type: &ValueType| {
        matches!(
            value_type,
            ValueType::Integer | ValueType::Real | ValueType::BigInteger | ValueType::Character
        )
    };
    if numeric(left) && numeric(right) {
        if matches!(left, ValueType::Real) || matches!(right, ValueType::Real) {
            return Some(ValueType::Real);
        }
        if matches!(left, ValueType::BigInteger) || matches!(right, ValueType::BigInteger) {
            return Some(ValueType::BigInteger);
        }
        return Some(ValueType::Integer);
    }
    if (matches!(left, ValueType::Text) && can_implicitly_convert(right, left))
        || (matches!(right, ValueType::Text) && can_implicitly_convert(left, right))
    {
        return Some(ValueType::Text);
    }
    match (left, right) {
        (ValueType::List(left), ValueType::List(right)) => {
            common_value_type(left, right).map(|element| ValueType::List(Box::new(element)))
        }
        (ValueType::MutableList(left), ValueType::MutableList(right)) => {
            common_value_type(left, right).map(|element| ValueType::MutableList(Box::new(element)))
        }
        (ValueType::Option(left), ValueType::Option(right)) => {
            common_value_type(left, right).map(|element| ValueType::Option(Box::new(element)))
        }
        (ValueType::Tuple(left), ValueType::Tuple(right)) if left.len() == right.len() => {
            Some(ValueType::Tuple(
                left.iter()
                    .zip(right)
                    .map(|(left, right)| common_value_type(left, right))
                    .collect::<Option<Vec<_>>>()?,
            ))
        }
        _ => Some(ValueType::Any),
    }
}
