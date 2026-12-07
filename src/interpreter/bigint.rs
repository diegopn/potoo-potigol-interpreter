use super::*;

pub(in crate::interpreter) fn normalize_big_integer(value: &str) -> Option<String> {
    crate::bigint::normalize(value)
}

pub(in crate::interpreter) fn bigint_repr(value: &Value) -> Option<String> {
    match value {
        Value::Integer(value) => Some(value.to_string()),
        Value::BigInteger(value) => Some(value.clone()),
        _ => None,
    }
}

pub(in crate::interpreter) fn compare_values(
    left: &Value,
    right: &Value,
) -> Option<std::cmp::Ordering> {
    match (left, right) {
        (Value::Integer(left), Value::Integer(right)) => Some(left.cmp(right)),
        (Value::Real(left), Value::Real(right)) => left.partial_cmp(right),
        (Value::Integer(left), Value::Real(right)) => (*left as f64).partial_cmp(right),
        (Value::Real(left), Value::Integer(right)) => left.partial_cmp(&(*right as f64)),
        (Value::Character(left), Value::Integer(right)) => Some(i32::from(*left).cmp(right)),
        (Value::Integer(left), Value::Character(right)) => Some(left.cmp(&i32::from(*right))),
        (Value::Character(left), Value::Real(right)) => f64::from(*left).partial_cmp(right),
        (Value::Real(left), Value::Character(right)) => left.partial_cmp(&f64::from(*right)),
        (Value::Logical(left), Value::Logical(right)) => Some(left.cmp(right)),
        (Value::BigInteger(left), Value::BigInteger(right)) => {
            Some(crate::bigint::compare(left, right))
        }
        (Value::Integer(left), Value::BigInteger(right)) => {
            Some(crate::bigint::compare(&left.to_string(), right))
        }
        (Value::BigInteger(left), Value::Integer(right)) => {
            Some(crate::bigint::compare(left, &right.to_string()))
        }
        (Value::BigInteger(left), Value::Character(right)) => {
            Some(crate::bigint::compare(left, &i32::from(*right).to_string()))
        }
        (Value::Character(left), Value::BigInteger(right)) => {
            Some(crate::bigint::compare(&i32::from(*left).to_string(), right))
        }
        (Value::BigInteger(left), Value::Real(right)) => compare_big_integer_real(left, *right),
        (Value::Real(left), Value::BigInteger(right)) => {
            compare_big_integer_real(right, *left).map(std::cmp::Ordering::reverse)
        }
        (Value::Character(left), Value::Character(right)) => Some(left.cmp(right)),
        (Value::Text(left), Value::Text(right)) => {
            Some(left.encode_utf16().cmp(right.encode_utf16()))
        }
        (Value::Tuple(left), Value::Tuple(right)) | (Value::List(left), Value::List(right)) => {
            compare_slices(left, right)
        }
        (Value::MutableList(left), Value::MutableList(right)) => {
            compare_slices(&left.borrow(), &right.borrow())
        }
        (Value::List(left), Value::MutableList(right)) => compare_slices(left, &right.borrow()),
        (Value::MutableList(left), Value::List(right)) => compare_slices(&left.borrow(), right),
        _ => None,
    }
}

pub(in crate::interpreter) fn compare_big_integer_real(
    integer: &str,
    real: f64,
) -> Option<std::cmp::Ordering> {
    if real.is_nan() {
        return None;
    }
    if real.is_infinite() {
        return Some(if real.is_sign_positive() {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        });
    }
    let truncated = real.trunc();
    let truncated = if truncated == 0.0 {
        "0".to_owned()
    } else {
        format!("{truncated:.0}")
    };
    let order = crate::bigint::compare(integer, &truncated);
    Some(if order.is_eq() && real.fract() != 0.0 {
        if real.is_sign_positive() {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    } else {
        order
    })
}

pub(in crate::interpreter) fn compare_slices(
    left: &[Value],
    right: &[Value],
) -> Option<std::cmp::Ordering> {
    for (left, right) in left.iter().zip(right) {
        let order = compare_values(left, right)?;
        if order != std::cmp::Ordering::Equal {
            return Some(order);
        }
    }
    Some(left.len().cmp(&right.len()))
}

pub(in crate::interpreter) fn make_nested_list(sizes: &[usize], initial: &Value) -> Vec<Value> {
    let Some((&size, remainder)) = sizes.split_first() else {
        return Vec::new();
    };
    if remainder.is_empty() {
        (0..size).map(|_| initial.clone()).collect()
    } else {
        (0..size)
            .map(|_| Value::List(make_nested_list(remainder, initial)))
            .collect()
    }
}

pub(in crate::interpreter) fn nested_list_counts(sizes: &[usize]) -> Option<(usize, usize)> {
    sizes
        .iter()
        .try_fold((1usize, 0usize), |(product, total), size| {
            let product = product.checked_mul(*size)?;
            Some((product, total.checked_add(product)?))
        })
}

pub(in crate::interpreter) fn normalize_default_text_split(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut in_separator = false;
    for character in text.chars() {
        if matches!(character, ' ' | '\n') {
            if !in_separator {
                normalized.push(' ');
                in_separator = true;
            }
        } else {
            normalized.push(character);
            in_separator = false;
        }
    }
    normalized
}

pub(in crate::interpreter) fn split_text_regex(text: &str, pattern: &str) -> Option<Vec<String>> {
    if text.is_empty() {
        return Some(vec![String::new()]);
    }
    let mut builder = RegexBuilder::new(pattern);
    // shortcut: backtracking is capped at one million steps; raise only with an equivalent execution budget.
    builder.backtrack_limit(1_000_000);
    let regex = builder.build().ok()?;
    let mut pieces = Vec::new();
    let mut field_start = 0;
    let mut found_match = false;
    for result in regex.find_iter(text) {
        let separator = result.ok()?;
        if separator.start() == 0 && separator.end() == 0 && !found_match {
            continue;
        }
        pieces.push(text[field_start..separator.start()].to_owned());
        field_start = separator.end();
        found_match = true;
    }
    if !found_match {
        return Some(vec![text.to_owned()]);
    }
    pieces.push(text[field_start..].to_owned());
    while pieces.last().is_some_and(String::is_empty) {
        pieces.pop();
    }
    Some(pieces)
}

pub(in crate::interpreter) fn format_value(
    value: &Value,
    format: &str,
    maximum_bytes: usize,
) -> Result<Option<String>, ()> {
    let Some(start) = format.find('%') else {
        return Ok(None);
    };
    let (prefix, rest) = format.split_at(start);
    let Some((conversion_index, _)) = rest
        .char_indices()
        .skip(1)
        .find(|(_, character)| matches!(character, 'd' | 'i' | 'f' | 's'))
    else {
        return Ok(None);
    };
    let Some(conversion) = rest[conversion_index..].chars().next() else {
        return Ok(None);
    };
    let suffix = &rest[conversion_index + conversion.len_utf8()..];
    let specification = &rest[1..conversion_index];
    let left_aligned = specification.contains('-');
    let zero_padded = specification.contains('0') && !left_aligned;
    let width_text = specification
        .split_once('.')
        .map_or(specification, |(width, _)| width);
    let width_digits = width_text
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>();
    let width = if width_digits.is_empty() {
        0
    } else {
        width_digits.parse::<usize>().map_err(|_| ())?
    };
    let precision_text = specification.split_once('.').map(|(_, precision)| {
        precision
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
    });
    let precision = precision_text
        .filter(|precision| !precision.is_empty())
        .map(|precision| precision.parse::<usize>().map_err(|_| ()))
        .transpose()?;
    if precision.is_some_and(|precision| precision > maximum_bytes) {
        return Err(());
    }
    let raw = match conversion {
        'd' | 'i' => match value {
            Value::Integer(value) => value.to_string(),
            Value::BigInteger(value) => value.clone(),
            Value::Real(value) => (*value as i64).to_string(),
            _ => return Ok(None),
        },
        'f' => {
            let Some(number) = numeric_f64(value) else {
                return Ok(None);
            };
            match precision {
                Some(precision) => format_fixed_real(number, precision, maximum_bytes)?,
                None => number.to_string(),
            }
        }
        's' => match value {
            Value::Logical(value) => value.to_string(),
            _ => value.display(),
        },
        _ => return Ok(None),
    };
    let padding = width.saturating_sub(raw.chars().count());
    let output_bytes = prefix
        .len()
        .checked_add(raw.len())
        .and_then(|size| size.checked_add(padding))
        .and_then(|size| size.checked_add(suffix.len()))
        .ok_or(())?;
    if output_bytes > maximum_bytes {
        return Err(());
    }
    let padded = if left_aligned {
        format!("{raw}{}", " ".repeat(padding))
    } else if zero_padded && conversion != 's' {
        if raw.starts_with('-') {
            format!("-{}{}", "0".repeat(padding), &raw[1..])
        } else {
            format!("{}{}", "0".repeat(padding), raw)
        }
    } else {
        format!("{}{raw}", " ".repeat(padding))
    };
    Ok(Some(format!("{prefix}{padded}{suffix}")))
}

pub(in crate::interpreter) fn format_fixed_real(
    number: f64,
    precision: usize,
    maximum_bytes: usize,
) -> Result<String, ()> {
    if !number.is_finite() {
        return Ok(number.to_string());
    }

    let shortest = number.to_string();
    let (negative, shortest) = shortest
        .strip_prefix('-')
        .map_or((false, shortest.as_str()), |digits| (true, digits));
    let (mantissa, exponent) =
        shortest
            .split_once(['e', 'E'])
            .map_or(Ok((shortest, 0)), |(mantissa, exponent)| {
                exponent
                    .parse::<i64>()
                    .map(|exponent| (mantissa, exponent))
                    .map_err(|_| ())
            })?;
    let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut digits = integer.bytes().chain(fraction.bytes()).collect::<Vec<_>>();
    let decimal_exponent = exponent
        .checked_sub(i64::try_from(fraction.len()).map_err(|_| ())?)
        .ok_or(())?;
    let decimal_point = i64::try_from(digits.len())
        .map_err(|_| ())?
        .checked_add(decimal_exponent)
        .ok_or(())?;
    let integer_digits = usize::try_from(decimal_point.max(1)).map_err(|_| ())?;
    let decimal_bytes = if precision == 0 {
        0
    } else {
        precision.checked_add(1).ok_or(())?
    };
    let minimum_output_bytes = usize::from(negative)
        .checked_add(integer_digits)
        .and_then(|size| size.checked_add(decimal_bytes))
        .ok_or(())?;
    if minimum_output_bytes > maximum_bytes {
        return Err(());
    }

    let scale = decimal_exponent
        .checked_add(i64::try_from(precision).map_err(|_| ())?)
        .ok_or(())?;
    let mut rounded = if scale >= 0 {
        digits.resize(
            digits
                .len()
                .checked_add(usize::try_from(scale).map_err(|_| ())?)
                .ok_or(())?,
            b'0',
        );
        digits
    } else {
        let discarded_count = usize::try_from(scale.checked_neg().ok_or(())?).map_err(|_| ())?;
        let retained_count = digits.len().saturating_sub(discarded_count);
        let discarded = if discarded_count < digits.len() {
            &digits[retained_count..]
        } else {
            &[]
        };
        let mut retained = if retained_count == 0 {
            vec![b'0']
        } else {
            digits[..retained_count].to_vec()
        };
        let first_discarded = discarded.first().copied().unwrap_or(b'0');
        let remaining_nonzero = discarded
            .get(1..)
            .is_some_and(|digits| digits.iter().any(|digit| *digit != b'0'));
        let round_up = first_discarded > b'5'
            || (first_discarded == b'5'
                && (remaining_nonzero || retained.last().is_some_and(|digit| digit % 2 == 1)));
        if round_up {
            increment_decimal_digits(&mut retained);
        }
        retained
    };

    let minimum_digits = precision.checked_add(1).ok_or(())?;
    if rounded.len() < minimum_digits {
        rounded.splice(
            0..0,
            std::iter::repeat(b'0').take(minimum_digits - rounded.len()),
        );
    }
    let output_bytes = usize::from(negative)
        .checked_add(rounded.len())
        .and_then(|size| size.checked_add(usize::from(precision > 0)))
        .ok_or(())?;
    if output_bytes > maximum_bytes {
        return Err(());
    }

    let digits = String::from_utf8(rounded).map_err(|_| ())?;
    let raw = if precision == 0 {
        digits
    } else {
        let split = digits.len() - precision;
        format!("{}.{}", &digits[..split], &digits[split..])
    };
    Ok(if negative { format!("-{raw}") } else { raw })
}

pub(in crate::interpreter) fn increment_decimal_digits(digits: &mut Vec<u8>) {
    for digit in digits.iter_mut().rev() {
        if *digit < b'9' {
            *digit += 1;
            return;
        }
        *digit = b'0';
    }
    digits.insert(0, b'1');
}
