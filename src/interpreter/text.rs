fn utf16_units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn text_from_utf16(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

fn unit_subslice_position(haystack: &[u16], needle: &[u16]) -> Option<usize> {
    if needle.is_empty() {
        Some(0)
    } else {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }
}

fn join_utf16_units(units: &[u16], separator: &str) -> String {
    let separator = utf16_units(separator);
    let mut joined =
        Vec::with_capacity(units.len() + separator.len() * units.len().saturating_sub(1));
    for (index, unit) in units.iter().enumerate() {
        if index != 0 {
            joined.extend_from_slice(&separator);
        }
        joined.push(*unit);
    }
    text_from_utf16(&joined)
}

fn jvm_math_round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

fn parse_integer_prefix(source: &str) -> i32 {
    let bytes = source.as_bytes();
    let mut end = if bytes.first().is_some_and(|byte| *byte == b'-') {
        1
    } else {
        0
    };
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end == digits_start {
        0
    } else {
        source[..end].parse().unwrap_or(0)
    }
}

fn parse_integer_input(source: &str) -> Result<i32, ()> {
    let bytes = source.as_bytes();
    let mut end = usize::from(
        bytes
            .first()
            .is_some_and(|byte| matches!(byte, b'+' | b'-')),
    );
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end == digits_start {
        Err(())
    } else {
        source[..end].parse().map_err(|_| ())
    }
}

fn parse_real_input(source: &str) -> Result<f64, ()> {
    let bytes = source.as_bytes();
    let mut end = usize::from(
        bytes
            .first()
            .is_some_and(|byte| matches!(byte, b'+' | b'-')),
    );
    let integer_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut has_digits = end > integer_start;
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        let fraction_start = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        has_digits |= end > fraction_start;
    }
    if has_digits {
        source[..end].parse().map_err(|_| ())
    } else {
        Err(())
    }
}

fn parse_real_prefix(source: &str) -> f64 {
    let bytes = source.as_bytes();
    let mut end = 0;
    if bytes
        .first()
        .is_some_and(|byte| matches!(byte, b'+' | b'-'))
    {
        end = 1;
    }
    let integer_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut has_digits = end > integer_start;
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        let fraction_start = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        has_digits |= end > fraction_start;
    }
    if !has_digits {
        return 0.0;
    }
    source[..end].parse().unwrap_or(0.0)
}
