#[cfg(test)]
mod format_value_tests {
    use super::super::{format_value, value_clone_bytes, value_direct_payload_bytes};
    use crate::value::Value;

    #[test]
    fn format_width_and_precision_respect_the_string_limit_before_padding() {
        assert_eq!(
            format_value(&Value::Integer(7), "%1000000000d", 16),
            Err(())
        );
        assert_eq!(
            format_value(&Value::Real(1.25), "%.1000000000f", 16),
            Err(())
        );
        assert_eq!(
            format_value(&Value::Integer(7), "%4d", 16),
            Ok(Some("   7".to_owned()))
        );
    }

    #[test]
    fn moving_a_nested_collection_does_not_count_its_payload_twice() {
        let nested = Value::List(vec![Value::Integer(1), Value::Text("a".to_owned())]);

        assert_eq!(value_direct_payload_bytes(&nested), 0);
        assert_eq!(
            value_clone_bytes(&nested),
            Some(std::mem::size_of::<Value>() * 2 + 1)
        );
    }
}
