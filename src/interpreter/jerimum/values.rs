use super::*;

pub(in crate::interpreter) fn jerimum_object_owner(object: &JerimumObject) -> &'static str {
    match object {
        JerimumObject::Color { .. } => "JerimumType:Cor",
        JerimumObject::AwtColor { .. } => "JerimumType:AwtColor",
        JerimumObject::Image { .. } => "JerimumType:Imagem",
        JerimumObject::ImageBuffer { .. } => "JerimumType:BufferedImage",
        JerimumObject::Animation { .. } => "JerimumType:Animacao",
        JerimumObject::Font { .. } => "JerimumType:Fonte",
        JerimumObject::Sound { music: true, .. } => "JerimumType:Musica",
        JerimumObject::Sound { music: false, .. } => "JerimumType:Som",
        JerimumObject::Screen { .. } => "JerimumType:Tela",
        JerimumObject::Frame { .. } => "JerimumType:Frame",
        JerimumObject::Canvas { .. } => "JerimumType:Canvas",
        JerimumObject::GraphicsContext { .. } => "JerimumType:Graphics2D",
    }
}

pub(in crate::interpreter) fn white_jerimum_color() -> Value {
    Value::JerimumObject(Rc::new(RefCell::new(JerimumObject::Color {
        red: 255,
        green: 255,
        blue: 255,
    })))
}

pub(in crate::interpreter) fn jerimum_color_value(value: &Value, span: SourceSpan) -> Option<i64> {
    let Value::JerimumObject(object) = value else {
        return None;
    };
    let color = object.borrow();
    let (red, green, blue) = match &*color {
        JerimumObject::Color { red, green, blue }
        | JerimumObject::AwtColor {
            red, green, blue, ..
        } => (red, green, blue),
        _ => return None,
    };
    if !(0..=255).contains(red) || !(0..=255).contains(green) || !(0..=255).contains(blue) {
        return None;
    }
    let _ = span;
    Some(i64::from(
        u32::from_be_bytes([255, *red as u8, *green as u8, *blue as u8]) as i32,
    ))
}

pub(in crate::interpreter) fn jerimum_key_code(name: &str) -> Option<i64> {
    match name {
        "TECLA_ESPACO" | "TECLA_ESPAÇO" => Some(32),
        "TECLA_ENTER" => Some(10),
        "TECLA_PARA_CIMA" => Some(38),
        "TECLA_PARA_BAIXO" => Some(40),
        "TECLA_PARA_ESQUERDA" => Some(37),
        "TECLA_PARA_DIREITA" => Some(39),
        _ => name
            .strip_prefix("TECLA_")
            .and_then(|key| (key.len() == 1).then(|| key.as_bytes()[0]))
            .filter(u8::is_ascii_alphanumeric)
            .map(i64::from),
    }
}

pub(in crate::interpreter) fn value_direct_payload_bytes(value: &Value) -> usize {
    match value {
        Value::BigInteger(value) | Value::Text(value) | Value::TypeName(value) => value.len(),
        Value::Option(Some(value)) => {
            std::mem::size_of::<Value>() + value_direct_payload_bytes(value)
        }
        Value::FieldReference(_, name) => name.len(),
        _ => 0,
    }
}

pub(in crate::interpreter) fn value_clone_bytes(value: &Value) -> Option<usize> {
    match value {
        Value::BigInteger(value) | Value::Text(value) | Value::TypeName(value) => Some(value.len()),
        Value::Tuple(values) | Value::List(values) => values
            .len()
            .checked_mul(std::mem::size_of::<Value>())
            .and_then(|bytes| {
                values.iter().try_fold(bytes, |total, value| {
                    total.checked_add(value_clone_bytes(value)?)
                })
            }),
        Value::Option(Some(value)) => {
            std::mem::size_of::<Value>().checked_add(value_clone_bytes(value)?)
        }
        Value::FieldReference(_, name) => Some(name.len()),
        Value::Integer(_)
        | Value::Real(_)
        | Value::Character(_)
        | Value::Logical(_)
        | Value::Nothing
        | Value::Option(None)
        | Value::MutableList(_)
        | Value::Function(_)
        | Value::Object(_)
        | Value::JerimumObject(_) => Some(0),
    }
}

pub(in crate::interpreter) fn value_clone_elements(value: &Value) -> Option<usize> {
    match value {
        Value::Tuple(values) | Value::List(values) => {
            values.iter().try_fold(values.len(), |total, value| {
                total.checked_add(value_clone_elements(value)?)
            })
        }
        Value::Option(Some(value)) => value_clone_elements(value),
        Value::Integer(_)
        | Value::Real(_)
        | Value::BigInteger(_)
        | Value::Text(_)
        | Value::Character(_)
        | Value::Logical(_)
        | Value::Nothing
        | Value::Option(None)
        | Value::MutableList(_)
        | Value::Function(_)
        | Value::TypeName(_)
        | Value::Object(_)
        | Value::JerimumObject(_)
        | Value::FieldReference(_, _) => Some(0),
    }
}

pub(in crate::interpreter) fn normalize_index(index: i32, length: usize) -> Option<usize> {
    let length = i32::try_from(length).ok()?;
    let index = if index > 0 {
        index.checked_sub(1)?
    } else if index < 0 {
        length.checked_add(index)?
    } else {
        return None;
    };
    usize::try_from(index)
        .ok()
        .filter(|index| *index < length as usize)
}

pub(in crate::interpreter) fn tuple_member_index(name: &str) -> Option<usize> {
    match name {
        "primeiro" => Some(0),
        "segundo" => Some(1),
        "terceiro" => Some(2),
        "quarto" => Some(3),
        "quinto" => Some(4),
        "sexto" => Some(5),
        "sétimo" | "setimo" => Some(6),
        "oitavo" => Some(7),
        "nono" => Some(8),
        "décimo" | "decimo" => Some(9),
        _ => None,
    }
}

pub(in crate::interpreter) fn numeric_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(value) => Some(*value as f64),
        Value::Real(value) => Some(*value),
        Value::BigInteger(value) => value.parse().ok(),
        Value::Character(value) => Some(f64::from(*value)),
        _ => None,
    }
}

pub(in crate::interpreter) fn numericize_character(value: Value) -> Value {
    match value {
        Value::Character(character) => Value::Integer(i32::from(character)),
        value => value,
    }
}

pub(in crate::interpreter) fn runtime_needs_coercion(value: &Value, expected: &ValueType) -> bool {
    match (value, expected) {
        (Value::Character(_), ValueType::Integer | ValueType::Real | ValueType::Text)
        | (Value::Integer(_), ValueType::Real | ValueType::Text)
        | (Value::Real(_) | Value::BigInteger(_) | Value::Logical(_), ValueType::Text) => true,
        (Value::Tuple(values), ValueType::Tuple(expected)) if values.len() == expected.len() => {
            values
                .iter()
                .zip(expected)
                .any(|(value, expected)| runtime_needs_coercion(value, expected))
        }
        (Value::List(values), ValueType::List(expected)) => values
            .iter()
            .any(|value| runtime_needs_coercion(value, expected)),
        (Value::MutableList(values), ValueType::MutableList(expected)) => values
            .borrow()
            .iter()
            .any(|value| runtime_needs_coercion(value, expected)),
        _ => false,
    }
}

pub(in crate::interpreter) fn runtime_type_name(value: &Value) -> String {
    match value {
        Value::Integer(_) => "Inteiro".to_owned(),
        Value::Real(_) => "Real".to_owned(),
        Value::BigInteger(_) => "InteiroGrande".to_owned(),
        Value::Text(_) => "Texto".to_owned(),
        Value::Character(_) => "Character".to_owned(),
        Value::Logical(_) => "Logico".to_owned(),
        Value::Nothing => "BoxedUnit".to_owned(),
        Value::Tuple(_) => "Tupla".to_owned(),
        Value::List(_) => "Lista".to_owned(),
        Value::MutableList(_) => "Vetor".to_owned(),
        Value::Option(Some(_)) => "Some".to_owned(),
        Value::Option(None) => "None".to_owned(),
        Value::Function(_) => "Função".to_owned(),
        Value::TypeName(name) => name.clone(),
        Value::Object(object) => object.borrow().class_name.clone(),
        Value::JerimumObject(object) => match &*object.borrow() {
            JerimumObject::Color { .. } => "Cor".to_owned(),
            JerimumObject::AwtColor { .. } => "Color".to_owned(),
            JerimumObject::Image { .. } => "Imagem".to_owned(),
            JerimumObject::ImageBuffer { .. } => "BufferedImage".to_owned(),
            JerimumObject::Animation { .. } => "Animacao".to_owned(),
            JerimumObject::Font { .. } => "Fonte".to_owned(),
            JerimumObject::Sound { music: true, .. } => "Musica".to_owned(),
            JerimumObject::Sound { music: false, .. } => "Som".to_owned(),
            JerimumObject::Screen { .. } => "Tela".to_owned(),
            JerimumObject::Frame { .. } => "JFrame".to_owned(),
            JerimumObject::Canvas { .. } => "Canvas".to_owned(),
            JerimumObject::GraphicsContext { .. } => "Graphics2D".to_owned(),
        },
        Value::FieldReference(_, _) => "Atributo".to_owned(),
    }
}
